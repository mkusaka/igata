//! Resolve draft core modules independently of the component shell.
use super::*;
use wasm_encoder::Encode;
use wast::lexer::{Lexer, TokenKind};

const SOURCE: &str = "igata.core-source.v1";
const SLOT: &str = "igata.core-slot.v1";

fn lower(text: &str) -> Res<(Vec<u8>, constructors::Map, string_text::Globals)> {
    let mut globals = string_text::Globals::new();
    let (bytes, helpers) = match wat::parse_str(text) {
        Ok(bytes) => (bytes, constructors::Map::new()),
        Err(e) => half_text::fallback(text, &mut globals, e)?,
    };
    if !Parser::is_core_wasm(&bytes) {
        return Err("expected a core module".into());
    }
    Ok((bytes, helpers, globals))
}

fn custom(bytes: &mut Vec<u8>, name: &str, data: &[u8]) {
    bytes.push(0);
    wasm_encoder::CustomSection {
        name: Cow::Borrowed(name),
        data: Cow::Borrowed(data),
    }
    .encode(bytes);
}

fn rewrite(
    bytes: &[u8],
    depth: usize,
    visit: &mut impl FnMut(&[u8]) -> Res<Option<Vec<u8>>>,
) -> Res<Vec<u8>> {
    if depth > 100 || !Parser::is_component(bytes) {
        return Err("invalid or deeply nested component".into());
    }
    let mut out = bytes[..8].to_vec();
    let mut sections = BinaryReader::new(&bytes[8..], 8);
    while !sections.eof() {
        let id = sections.read_u8()?;
        let len = sections.read_var_u32()? as usize;
        let raw = sections.read_bytes(len)?;
        let replacement = match id {
            1 => visit(raw)?,
            4 => Some(rewrite(raw, depth + 1, visit)?),
            _ => None,
        };
        out.push(id);
        replacement.as_deref().unwrap_or(raw).encode(&mut out);
    }
    Ok(out)
}

fn slot(raw: &[u8]) -> Res<Option<usize>> {
    if !Parser::is_core_wasm(raw) {
        return Err("invalid nested core module".into());
    }
    let mut r = BinaryReader::new(&raw[8..], 8);
    while !r.eof() {
        let id = r.read_u8()?;
        let mut section = r.read_reader()?;
        if id == 0 && section.read_string()? == SLOT {
            let key = std::str::from_utf8(section.read_bytes(section.bytes_remaining())?)?;
            return Ok(Some(key.parse()?));
        }
    }
    Ok(None)
}

pub(crate) fn wat(text: &str) -> Res<Option<Vec<u8>>> {
    with_providers(text, &Default::default())
}

pub(crate) fn with_providers(
    text: &str,
    providers: &BTreeMap<String, String>,
) -> Res<Option<Vec<u8>>> {
    if !text.contains("component") {
        return Ok(None);
    }
    let mut words = Vec::new();
    for t in Lexer::new(text).iter(0) {
        let t = t?;
        if !matches!(
            t.kind,
            TokenKind::Whitespace | TokenKind::BlockComment | TokenKind::LineComment
        ) {
            words.push((t.src(text), t.offset));
        }
    }
    if !matches!(words.as_slice(), [("(", _), ("component", _), ..]) {
        return Ok(None);
    }
    let mut shell = String::new();
    let mut modules = BTreeMap::new();
    let mut stack = Vec::new();
    let mut at = 0;
    for (end, &(word, finish)) in words.iter().enumerate() {
        if word == "(" {
            stack.push(end);
        }
        if word != ")" {
            continue;
        }
        let start = stack.pop().ok_or("unexpected closing parenthesis")?;
        let Some(&parent) = stack.last() else {
            continue;
        };
        if words[parent + 1].0 != "component"
            || !matches!(
                &words[start..end],
                [("(", _), ("core", _), ("module", _), ..]
            )
        {
            continue;
        }
        let mut i = start + 3;
        if words[i].0.starts_with('$') {
            i += 1;
        }
        // Inline component exports belong to the shell, not to the core.
        while matches!(
            &words[i..end],
            [("(", _), ("export", _), (_, _), (")", _), ..]
        ) {
            i += 4;
        }
        let pos = words[i].1;
        let mut module = format!("(module {})", &text[pos..finish]);
        if wat::parse_str(&module).is_ok() {
            continue;
        }
        if !providers.is_empty()
            && type_link::fields(&module)?
                .iter()
                .any(|f| matches!(f.tokens.as_slice(), ["(", "import", _, _, "(", "type", ..]))
        {
            module = type_link::link(&module, providers)?;
        }
        let (mut bytes, helpers, globals) = lower(&module)?;
        if !helpers.is_empty() || !globals.is_empty() {
            custom(&mut bytes, SOURCE, module.as_bytes());
        }
        let index = modules.len();
        modules.insert(index, bytes);
        shell.push_str(&text[at..pos]);
        write!(shell, r#" (@custom "{SLOT}" "{index}")"#)?;
        at = finish;
    }
    if modules.is_empty() {
        return Ok(None);
    }
    shell.push_str(&text[at..]);
    let bytes = match wat::parse_str(&shell) {
        Ok(bytes) => bytes,
        Err(e) => gc_wait::wat(&shell)?.ok_or(e)?,
    };
    let result = rewrite(&bytes, 0, &mut |raw| {
        if let Some(i) = slot(raw)? {
            return Ok(Some(modules.remove(&i).ok_or("duplicate core slot")?));
        }
        Ok(None)
    })?;
    if !modules.is_empty() {
        return Err("missing core definition".into());
    }
    Ok(Some(result))
}

// Ambiguous wire assignments are opt-in for the whole component. Core
// modules without a leading type-import section keep their original bytes.
pub(crate) fn binary(bytes: &[u8], opts: &Options) -> Res<Vec<u8>> {
    let mode = opts.binary_draft.as_str();
    if !matches!(
        mode,
        "type-imports" | "stringref" | "jit-interface" | "flexible-vectors"
    ) {
        return Err("unknown binary draft".into());
    }
    let mut count = 0;
    let out = rewrite(bytes, 0, &mut |raw| {
        if !Parser::is_core_wasm(raw) {
            return Err("invalid component core binary".into());
        }
        let mut sections = BinaryReader::new(&raw[8..], 8);
        while !sections.eof() {
            let id = sections.read_u8()?;
            let mut section = sections.read_reader()?;
            if id == 0 && matches!(section.read_string()?, SOURCE | private::SECTION) {
                return Ok(None);
            }
        }
        if mode == "type-imports" {
            let mut r = BinaryReader::new(&raw[8..], 8);
            loop {
                if r.eof() {
                    return Ok(None);
                }
                let id = r.read_u8()?;
                let mut section = r.read_reader()?;
                if id == 0 {
                    continue;
                }
                if id != 2 || section.read_var_u32()? == 0 {
                    return Ok(None);
                }
                section.read_string()?;
                section.read_string()?;
                if section.read_u8()? != 5 {
                    return Ok(None);
                }
                break;
            }
        }
        let mut globals = string_text::Globals::new();
        let text = binary_draft::lower(raw, mode, &opts.type_providers, &mut globals)?;
        let (mut core, helpers, literals) = lower(&text)?;
        if !globals.is_empty() {
            custom(&mut core, SOURCE, raw);
        } else if !helpers.is_empty() || !literals.is_empty() {
            custom(&mut core, SOURCE, text.as_bytes());
        }
        count += 1;
        Ok(Some(core))
    })?;
    if mode == "type-imports" && count == 0 {
        return Err("missing binary type imports".into());
    }
    Ok(out)
}

#[derive(Default)]
pub(crate) struct Overlay {
    pub sites: half_lower::Sites,
    pub helpers: constructors::Map,
    pub literals: string_text::Globals,
    pub private: Vec<u32>,
    pub opaque: BTreeMap<u32, String>,
}
#[derive(Default)]
pub(super) struct Drafts {
    base: usize,
    modules: BTreeMap<usize, Overlay>,
}
impl Drafts {
    pub fn get(&self, module: &[u8]) -> Option<&Overlay> {
        let offset = (module.as_ptr() as usize).checked_sub(self.base)?;
        self.modules.get(&offset)
    }
}

pub(crate) fn metadata(bytes: &[u8]) -> Res<Overlay> {
    let mut overlay = Overlay::default();
    let mut r = BinaryReader::new(&bytes[8..], 8);
    while !r.eof() {
        let at = r.original_position() as usize;
        let id = r.read_u8()?;
        let mut s = r.read_reader()?;
        if id != 0 {
            continue;
        }
        match s.read_string()? {
            SLOT => return Err("unresolved core slot".into()),
            SOURCE => {
                if !r.eof() {
                    return Err("component core source must be last".into());
                }
                let source = s.read_bytes(s.bytes_remaining())?;
                let (compiled, helpers, literals) = if Parser::is_core_wasm(source) {
                    let mut globals = string_text::Globals::new();
                    let text = binary_draft::lower(
                        source,
                        "stringref",
                        &Default::default(),
                        &mut globals,
                    )?;
                    let (bytes, helpers, extra) = lower(&text)?;
                    globals.extend(extra);
                    (bytes, helpers, globals)
                } else {
                    lower(std::str::from_utf8(source)?)?
                };
                if compiled != bytes[..at] {
                    return Err("component core source mismatch".into());
                }
                overlay.helpers = helpers;
                overlay.literals = literals;
            }
            private::SECTION => {
                let data = std::str::from_utf8(s.read_bytes(s.bytes_remaining())?)?;
                for i in data.split_ascii_whitespace() {
                    if let Some((id, name)) = i.split_once(':') {
                        let id = id.parse()?;
                        overlay.private.push(id);
                        overlay.opaque.insert(id, name.to_owned());
                    } else {
                        overlay.private.push(i.parse()?);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(overlay)
}

pub(super) fn prepare(bytes: &[u8]) -> Res<(Cow<'_, [u8]>, Drafts)> {
    let mut normalized = Cow::Borrowed(bytes);
    let mut result = Drafts::default();
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::ModuleSection {
            unchecked_range: r, ..
        } = p?
        {
            let range = usize::try_from(r.start)?..usize::try_from(r.end)?;
            let raw = bytes
                .get(range.clone())
                .ok_or("invalid nested module range")?;
            if !Parser::is_core_wasm(raw) {
                return Err("invalid nested module".into());
            }
            let mut overlay = metadata(raw)?;
            let (sites, patches) = half_lower::scan(raw)?;
            overlay.sites = sites;
            for (pos, patch) in patches {
                let at = range.start + pos;
                normalized.to_mut()[at..at + patch.len()].copy_from_slice(&patch);
            }
            if !overlay.sites.is_empty()
                || !overlay.helpers.is_empty()
                || !overlay.literals.is_empty()
                || !overlay.private.is_empty()
            {
                result.modules.insert(range.start, overlay);
            }
        }
    }
    if result.modules.values().any(|m| !m.opaque.is_empty()) {
        bind_origins(bytes, &mut normalized, &result)?;
    }
    result.base = normalized.as_ptr() as usize;
    Ok((normalized, result))
}

/// Each private definition is fresh at instantiation. Reserve marker
/// signatures from the whole linked program before choosing replacements.
#[derive(Default)]
pub(super) struct Identities {
    used: BTreeSet<u32>,
    next: u32,
}
impl Identities {
    pub fn reserve(&mut self, module: &[u8]) -> Res<()> {
        for p in Parser::new(0).parse_all(module) {
            if let Payload::TypeSection(reader) = p? {
                for group in reader {
                    let group = group?;
                    let Some(last) = group.types().last() else {
                        continue;
                    };
                    if let CompositeInnerType::Func(f) = &last.composite_type.inner
                        && f.params().len() == 32
                    {
                        let key = f
                            .params()
                            .iter()
                            .fold(0, |key, &ty| key << 1 | u32::from(ty == ValType::I64));
                        self.used.insert(key);
                    }
                }
                break;
            }
        }
        Ok(())
    }
    fn key(&mut self) -> Res<u32> {
        while !self.used.insert(self.next) {
            self.next = self
                .next
                .checked_add(1)
                .ok_or("too many nominal identities")?;
        }
        Ok(self.next)
    }
    pub fn fresh(&mut self) -> Res<wasm_encoder::FuncType> {
        let key = self.key()?;
        let params = (0..32).rev().map(|bit| {
            if key & (1 << bit) == 0 {
                wasm_encoder::ValType::I32
            } else {
                wasm_encoder::ValType::I64
            }
        });
        Ok(wasm_encoder::FuncType::new(params, []))
    }
}

// Assign opaque imports before component validation. Their identity follows
// the exporting declaration, independently of its position in each client.
// Fixed-size marker arguments preserve every section and instruction offset.
fn bind_origins(bytes: &[u8], output: &mut Cow<'_, [u8]>, drafts: &Drafts) -> Res<()> {
    let mut ids = Identities::default();
    let mut markers = Vec::new();
    for part in Parser::new(0).parse_all(bytes) {
        let Payload::ModuleSection {
            unchecked_range: r, ..
        } = part?
        else {
            continue;
        };
        let base = usize::try_from(r.start)?;
        let raw = &bytes[base..usize::try_from(r.end)?];
        ids.reserve(raw)?;
        let Some(meta) = drafts.modules.get(&base).filter(|o| !o.opaque.is_empty()) else {
            continue;
        };
        let mut current = 0;
        let mut count = 0;
        for section in Parser::new(0).parse_all(raw) {
            let Payload::TypeSection(types) = section? else {
                continue;
            };
            for group in types {
                let group = group?;
                let n = group.types().len() as u32;
                if let Some(origin) = meta.opaque.get(&current) {
                    if n != 2 {
                        return Err("invalid opaque provider group".into());
                    }
                    let (offset, _) = group
                        .into_types_and_offsets()
                        .nth(1)
                        .ok_or("missing provider marker")?;
                    let start = usize::try_from(offset)?;
                    let marker = raw
                        .get(start..start + 35)
                        .ok_or("invalid provider marker")?;
                    if marker[..2] != [0x60, 32]
                        || marker[34] != 0
                        || !marker[2..34].iter().all(|v| matches!(v, 0x7e | 0x7f))
                    {
                        return Err("invalid provider marker".into());
                    }
                    markers.push((base + start + 2, origin));
                    count += 1;
                }
                current += n;
            }
        }
        if count != meta.opaque.len() {
            return Err("missing provider group".into());
        }
    }
    let mut keys = BTreeMap::new();
    for (start, origin) in markers {
        let key = match keys.entry(origin) {
            std::collections::btree_map::Entry::Occupied(entry) => *entry.get(),
            std::collections::btree_map::Entry::Vacant(entry) => *entry.insert(ids.key()?),
        };
        for (i, byte) in output.to_mut()[start..start + 32].iter_mut().enumerate() {
            *byte = 0x7f - ((key >> (31 - i)) & 1) as u8;
        }
    }
    Ok(())
}
