//! Advisory WebAssembly custom sections. No hint is validation evidence.
use super::{Module, Res};
use std::collections::{BTreeMap, BTreeSet};
use wasmparser::{BinaryReader, KnownCustom, Name, Operator, Parser, Payload};

const PRIORITY: &str = "metadata.code.compilation_priority";
const FREQUENCY: &str = "metadata.code.instr_freq";
const TARGETS: &str = "metadata.code.call_targets";

#[derive(Debug)]
enum Hint {
    Priority {
        compilation: u32,
        optimization: Option<u32>,
    },
    Frequency(u8),
    Targets(BTreeMap<u32, u32>),
}

// Parse only the known prefix of extensible records. Never allocate according
// to a count in an untrusted custom section.
fn hint(name: &str, offset: u32, mut value: BinaryReader<'_>) -> Option<Hint> {
    match name {
        PRIORITY if offset == 0 => {
            let compilation = value.read_var_u32().ok()?;
            let optimization = if value.eof() {
                None
            } else {
                Some(value.read_var_u32().ok()?)
            };
            Some(Hint::Priority {
                compilation,
                optimization,
            })
        }
        FREQUENCY => {
            let n = value.read_u8().ok()?;
            matches!(n, 0..=64 | 127).then_some(Hint::Frequency(n))
        }
        TARGETS => {
            let mut targets = BTreeMap::new();
            let mut remaining = 100_u32;
            while !value.eof() {
                let id = value.read_var_u32().ok()?;
                let share = value.read_var_u32().ok()?;
                remaining = remaining.checked_sub(share)?;
                if targets.insert(id, share).is_some() {
                    return None;
                }
            }
            Some(Hint::Targets(targets))
        }
        _ => None,
    }
}

type Hints = BTreeMap<(u32, u32), Hint>;

fn decode(name: &str, bytes: &[u8]) -> Option<Hints> {
    let mut input = BinaryReader::new(bytes, 0);
    let mut hints = Hints::new();
    let mut last = None;
    for _ in 0..input.read_var_u32().ok()? {
        let func = input.read_var_u32().ok()?;
        if last.is_some_and(|i| func <= i) {
            return None;
        }
        last = Some(func);
        let mut prev = None;
        for _ in 0..input.read_var_u32().ok()? {
            let offset = input.read_var_u32().ok()?;
            if prev.is_some_and(|o| offset <= o) {
                return None;
            }
            prev = Some(offset);
            let value = input.read_reader().ok()?;
            if let Some(h) = hint(name, offset, value) {
                hints.insert((func, offset), h);
            }
        }
    }
    input.eof().then_some(hints)
}

pub(super) fn apply(bytes: &[u8], m: &mut Module) -> Res<()> {
    let mut sections = BTreeMap::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CustomSection(s) = payload?
            && matches!(s.name(), PRIORITY | FREQUENCY | TARGETS)
        {
            // An ambiguous duplicate has no effect, regardless of order.
            sections
                .entry(s.name())
                .and_modify(|v| *v = None)
                .or_insert_with(|| decode(s.name(), s.data()));
        }
    }
    if sections.is_empty() {
        return Ok(());
    }
    let mut sites = BTreeMap::<u32, BTreeMap<u32, Site>>::new();
    let mut priorities = BTreeMap::new();
    let mut once = BTreeSet::new();
    let defined = |id: u32| (m.imports.len()..m.funcs.len()).contains(&(id as usize));
    for ((func, offset), h) in sections.into_values().flatten().flatten() {
        if !defined(func) {
            continue;
        }
        match h {
            Hint::Priority {
                optimization: Some(127),
                ..
            } => {
                once.insert(func as usize);
            }
            Hint::Priority {
                compilation,
                optimization,
            } => {
                // Prefer sampled optimization priority over startup order.
                priorities.insert(
                    func,
                    (optimization.is_none(), optimization.unwrap_or(compilation)),
                );
            }
            Hint::Frequency(n) => {
                sites
                    .entry(func)
                    .or_default()
                    .entry(offset)
                    .or_default()
                    .freq = Some(n)
            }
            Hint::Targets(t) => {
                sites
                    .entry(func)
                    .or_default()
                    .entry(offset)
                    .or_default()
                    .targets = t
            }
        }
    }
    if let Some(&best) = priorities.values().min() {
        m.hot.extend(
            priorities
                .into_iter()
                .filter(|(_, p)| *p == best)
                .map(|(f, _)| f as usize),
        );
    }
    if sites.is_empty() {
        return Ok(());
    }
    let mut id = m.imports.len() as u32;
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = payload? else {
            continue;
        };
        let func = id;
        id += 1;
        let Some(hints) = sites.get(&func) else {
            continue;
        };
        let mut freq = 32;
        for op in body.get_operators_reader()?.into_iter_with_offsets() {
            let (op, position) = op?;
            let offset = (position - body.range().start) as u32;
            let site = hints.get(&offset);
            if let Some(n) = site.and_then(|s| s.freq) {
                freq = n;
            }
            use Operator::*;
            match op {
                Call { function_index } if freq > 32 && defined(function_index) => {
                    m.hot.insert(function_index as usize);
                }
                Loop { .. } if freq > 32 => {
                    m.hot.insert(func as usize);
                }
                CallIndirect { type_index, .. } | CallRef { type_index } if freq >= 32 => {
                    if let Some(site) = site {
                        for (&target, &share) in &site.targets {
                            // This only changes the code generation budget. The
                            // original table lookup and signature check remain.
                            if defined(target)
                                && likely(freq, share)
                                && m.signatures.get(type_index as usize)
                                    == Some(&m.canonical(m.funcs[target as usize]))
                            {
                                m.hot.insert(target as usize);
                            }
                        }
                    }
                }
                Br { .. }
                | BrIf { .. }
                | BrTable { .. }
                | If { .. }
                | Else
                | End
                | Return
                | Unreachable
                | Throw { .. }
                | ThrowRef
                | ReturnCall { .. }
                | ReturnCallRef { .. }
                | ReturnCallIndirect { .. }
                | BrOnNull { .. }
                | BrOnNonNull { .. }
                | BrOnCast { .. }
                | BrOnCastFail { .. } => freq = 32,
                _ => {}
            }
        }
    }
    m.hot.retain(|id| !once.contains(id));
    Ok(())
}

#[derive(Default)]
struct Site {
    freq: Option<u8>,
    targets: BTreeMap<u32, u32>,
}

fn likely(freq: u8, share: u32) -> bool {
    // At least half a call per entry. Cap the shift once 1% suffices.
    (share << (freq - 32).min(6)) >= 50
}

fn debug_name(name: &str) -> String {
    if name.contains(['/', '\\']) {
        return "\"<path>\"".into();
    }
    format!("{name:?}")
}

fn names(subsection: Name<'_>) {
    use Name::*;
    let (kind, direct, indirect) = match subsection {
        Module { name, .. } => {
            println!("name module {}", debug_name(name));
            return;
        }
        Function(m) => ("function", Some(m), None),
        Local(m) => ("local", None, Some(m)),
        Label(m) => ("label", None, Some(m)),
        Type(m) => ("type", Some(m), None),
        Table(m) => ("table", Some(m), None),
        Memory(m) => ("memory", Some(m), None),
        Global(m) => ("global", Some(m), None),
        Element(m) => ("element", Some(m), None),
        Data(m) => ("data", Some(m), None),
        Field(m) => ("field", None, Some(m)),
        Tag(m) => ("tag", Some(m), None),
        Parameter(m) => ("parameter", None, Some(m)),
        TagParameter(m) => ("tag-parameter", None, Some(m)),
        Unknown { .. } => return,
    };
    for n in direct.into_iter().flatten().map_while(Result::ok) {
        println!("name {kind} {} {}", n.index, debug_name(n.name));
    }
    for group in indirect.into_iter().flatten().map_while(Result::ok) {
        for n in group.names.map_while(Result::ok) {
            println!(
                "name {kind} {}.{} {}",
                group.index,
                n.index,
                debug_name(n.name)
            );
        }
    }
}

pub(super) fn inspect(bytes: &[u8]) {
    for payload in Parser::new(0).parse_all(bytes).map_while(Result::ok) {
        let Payload::CustomSection(s) = payload else {
            continue;
        };
        match s.name() {
            "name" => {
                if let KnownCustom::Name(reader) = s.as_known() {
                    for subsection in reader.map_while(Result::ok) {
                        names(subsection)
                    }
                }
            }
            PRIORITY | FREQUENCY | TARGETS => {
                if let Some(hints) = decode(s.name(), s.data()) {
                    for ((func, offset), hint) in hints {
                        println!("hint {func}+{offset} {hint:?}")
                    }
                }
            }
            _ => {}
        }
    }
}
