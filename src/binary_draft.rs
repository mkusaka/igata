//! Explicit decoding for draft encodings that overlap ratified instructions.
//! Keep ordinary modules on the standard validation and compilation path.
use super::*;
use std::collections::BTreeMap;
use wast::lexer::{Lexer, TokenKind};

type Providers = BTreeMap<String, String>;

// Transport assigned view types through the core printer using disjoint
// shared heap types. Replace only typed lexical tokens, never payload text.
fn string_heap(tag: u8) -> u8 {
    match tag {
        0x64 => 0x6f,
        0x63 => 0x6c,
        0x62 => 0x6b,
        0x61 => 0x6a,
        _ => unreachable!(),
    }
}
fn restore_views(text: &str, positions: Option<&std::collections::BTreeSet<usize>>) -> Res<String> {
    let mut out = String::new();
    let mut at = 0;
    let mut last = [""; 3];
    for token in Lexer::new(text).iter(0) {
        let t = token?;
        if matches!(
            t.kind,
            TokenKind::Whitespace | TokenKind::BlockComment | TokenKind::LineComment
        ) {
            continue;
        }
        let w = t.src(text);
        if matches!(last, ["null" | "ref.null", "(", "shared"])
            && positions.is_none_or(|set| set.contains(&t.offset))
        {
            let draft = match w {
                "extern" => "string",
                "i31" => "stringview_wtf8",
                "struct" => "stringview_wtf16",
                "array" => "stringview_iter",
                _ => return Err("unexpected shared marker in stringref encoding".into()),
            };
            let start = text[..t.offset].rfind('(').ok_or("missing heap type")?;
            let end = t.offset + t.len as usize;
            if !text[end..].starts_with(')') {
                return Err("incomplete shared marker".into());
            }
            out.push_str(&text[at..start]);
            out.push_str(draft);
            at = end + 1;
        }
        last = [last[1], last[2], w];
    }
    out.push_str(&text[at..]);
    Ok(out)
}

fn leb(out: &mut Vec<u8>, mut n: u32) {
    while n >= 128 {
        out.push(128 | n as u8);
        n >>= 7;
    }
    out.push(n as u8);
}
fn bytes(out: &mut Vec<u8>, data: &[u8]) -> Res<()> {
    leb(out, data.len().try_into()?);
    out.extend_from_slice(data);
    Ok(())
}
fn blob<'a>(r: &mut BinaryReader<'a>) -> Res<&'a [u8]> {
    let n = r.read_var_u32()?;
    Ok(r.read_bytes(n as usize)?)
}
fn done(r: &BinaryReader) -> Res<()> {
    if !r.eof() {
        return Err("trailing bytes in draft section".into());
    }
    Ok(())
}

// Bits from low to high correspond to i8, i16, i32, i64, f32 and f64.
// Keep the integer and floating-point opcode spaces distinct.
fn vector(prefix: u8, r: &mut BinaryReader) -> Res<String> {
    let lane = 0x7a - prefix;
    let op = r.read_var_u32()?;
    let (mask, name) = match op {
        0x00 => (0b111111u8, "length"),
        0x10 => (0b111111u8, "splat"),
        0x11 => (0b111111u8, "extract_lane_imm_u"),
        0x12 => (0b111111u8, "extract_lane_imm_s"),
        0x13 => (0b111111u8, "replace_lane_imm"),
        0x14 => (0b111111u8, "extract_lane_u"),
        0x15 => (0b111111u8, "extract_lane_s"),
        0x16 => (0b111111u8, "replace_lane"),
        0x17 => (0b111111u8, "extract_lane_mod_u"),
        0x18 => (0b111111u8, "extract_lane_mod_s"),
        0x19 => (0b111111u8, "replace_lane_mod"),
        0x20 => (0b111111u8, "lshl"),
        0x21 => (0b111111u8, "lshr"),
        0x22 => (0b111111u8, "concat_lower_lower"),
        0x23 => (0b111111u8, "concat_lower_upper"),
        0x24 => (0b111111u8, "concat_upper_lower"),
        0x25 => (0b111111u8, "concat_upper_upper"),
        0x26 => (0b111111u8, "concat_even"),
        0x27 => (0b111111u8, "concat_odd"),
        0x28 => (0b111111u8, "oddeven"),
        0x29 => (0b111110u8, "reverse"),
        0x2a => (0b111100u8, "dup_odd"),
        0x30 => (0b001111u8, "add"),
        0x31 => (0b001111u8, "sub"),
        0x32 => (0b001111u8, "mul"),
        0x33 => (0b001111u8, "neg"),
        0x34 => (0b001111u8, "min_u"),
        0x35 => (0b001111u8, "min_s"),
        0x36 => (0b001111u8, "max_u"),
        0x37 => (0b001111u8, "max_s"),
        0x38 => (0b001111u8, "avgr_u"),
        0x39 => (0b001111u8, "abs"),
        0x40 => (0b001111u8, "add_sat_u"),
        0x41 => (0b001111u8, "add_sat_s"),
        0x42 => (0b001111u8, "sub_sat_u"),
        0x43 => (0b001111u8, "sub_sat_s"),
        0x50 => (0b001111u8, "shl"),
        0x51 => (0b001111u8, "shr_u"),
        0x52 => (0b001111u8, "shr_s"),
        0x53 => (0b000001u8, "and"),
        0x54 => (0b000001u8, "or"),
        0x55 => (0b000001u8, "xor"),
        0x56 => (0b000001u8, "not"),
        0x57 => (0b000001u8, "andnot"),
        0x58 => (0b000001u8, "bitselect"),
        0x60 => (0b000111u8, "any_true"),
        0x61 => (0b000111u8, "all_true"),
        0x70 => (0b111111u8, "eq"),
        0x71 => (0b111111u8, "ne"),
        0x72 => (0b001111u8, "lt_u"),
        0x73 => (0b001111u8, "lt_s"),
        0x74 => (0b110000u8, "lt"),
        0x75 => (0b001111u8, "le_u"),
        0x76 => (0b001111u8, "le_s"),
        0x77 => (0b110000u8, "le"),
        0x78 => (0b001111u8, "gt_s"),
        0x79 => (0b001111u8, "gt_u"),
        0x7a => (0b110000u8, "gt"),
        0x7b => (0b001111u8, "ge_u"),
        0x7c => (0b001111u8, "ge_s"),
        0x7d => (0b110000u8, "ge"),
        0x80 => (0b111111u8, "load"),
        0x87 => (0b111111u8, "store"),
        0x90 => (0b110000u8, "neg"),
        0x91 => (0b110000u8, "abs"),
        0x92 => (0b110000u8, "pmin"),
        0x93 => (0b110000u8, "pmax"),
        0x94 => (0b110000u8, "add"),
        0x95 => (0b110000u8, "sub"),
        0x96 => (0b110000u8, "div"),
        0x97 => (0b110000u8, "mul"),
        0x98 => (0b110000u8, "sqrt"),
        0xa0 => (0b110000u8, "convert_s"),
        0xa1 => (0b001110u8, "narrow_s"),
        0xa2 => (0b001110u8, "narrow_u"),
        0xa3 => (0b000111u8, "widen_low_u"),
        0xa4 => (0b000111u8, "widen_low_s"),
        0xa5 => (0b000111u8, "widen_high_u"),
        0xa6 => (0b000111u8, "widen_high_s"),
        _ => return Err("unassigned flexible vector opcode".into()),
    };
    if mask & (1 << lane) == 0 {
        return Err("invalid vector lane type".into());
    }
    let ty = ["i8", "i16", "i32", "i64", "f32", "f64"][lane as usize];
    let mut text = format!("vec.{ty}.{name}");
    if matches!(op, 0x11..=0x13) {
        let n = r.read_u8()?;
        if n >= [16, 8, 4, 2, 4, 2][lane as usize] {
            return Err("invalid lane index".into());
        }
        write!(text, " {n}")?;
    }
    Ok(text)
}

fn quoted(b: &[u8]) -> String {
    let mut text = String::from("\"");
    for x in b {
        write!(text, "\\{x:02x}").unwrap();
    }
    text.push('"');
    text
}

#[derive(Default)]
struct Draft<'a> {
    relocate: Option<&'a type_link::Relocation>,
    flex: bool,
    alternate: bool,
    string: bool,
    jit: bool,
    literals: Vec<&'a [u8]>,
    envs: Vec<String>,
    // Reserved out-of-range indices are temporary placeholders. Resolve
    // them only in call operands, never in a string, comment or data byte.
    calls: Vec<String>,
    expanded: usize,
    globals: string_text::Globals,
    max_source_func: Option<u32>,
}
impl Draft<'_> {
    fn marker(&self, heap: u8) -> u8 {
        if !self.alternate {
            heap
        } else if heap == 0x6c {
            0x6b
        } else {
            0x6c
        }
    }
    fn val(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        let tag = r.clone().read_u8()?;
        if self.flex && matches!(tag, 0x75..=0x7a) {
            r.read_u8()?;
            out.extend([
                0x63,
                0x65,
                self.marker(flex::lanes::MARKERS[(0x7a - tag) as usize]),
            ]);
        } else if self.string && matches!(tag, 0x61..=0x64) {
            r.read_u8()?;
            out.extend([0x63, 0x65, self.marker(string_heap(tag))]);
        } else {
            let mut p = r.clone();
            r.read::<ValType>()?;
            out.extend_from_slice(p.read_bytes(p.bytes_remaining() - r.bytes_remaining())?);
        }
        Ok(())
    }

    fn types(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        if r.clone().read_u8()? == 0x4e {
            out.push(r.read_u8()?);
            let count = r.read_var_u32()?;
            leb(out, count);
            for _ in 0..count {
                self.subtype(r, out)?;
            }
            Ok(())
        } else {
            self.subtype(r, out)
        }
    }

    fn subtype(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        let mut start = r.clone();
        if matches!(r.clone().read_u8()?, 0x4f | 0x50) {
            out.push(r.read_u8()?);
            let count = r.read_var_u32()?;
            leb(out, count);
            for _ in 0..count {
                leb(out, r.read_var_u32()?);
            }
            start = r.clone();
        }
        if r.clone().read_u8()? == 0x65 {
            out.push(r.read_u8()?);
            start = r.clone();
        }
        match r.clone().read_u8()? {
            0x5e | 0x5f => {
                let form = r.read_u8()?;
                out.push(form);
                let count = if form == 0x5f {
                    let count = r.read_var_u32()?;
                    leb(out, count);
                    count
                } else {
                    1
                };
                for _ in 0..count {
                    if matches!(r.clone().read_u8()?, 0x77 | 0x78) && !self.flex {
                        out.push(r.read_u8()?);
                    } else {
                        self.val(r, out)?;
                    }
                    out.push(r.read_u8()?);
                }
                return Ok(());
            }
            0x60 => {}
            _ => {
                r.read::<CompositeType>()?;
                out.extend_from_slice(
                    start.read_bytes(start.bytes_remaining() - r.bytes_remaining())?,
                );
                return Ok(());
            }
        }
        out.push(r.read_u8()?);
        for _ in 0..2 {
            let n = r.read_var_u32()?;
            leb(out, n);
            for _ in 0..n {
                self.val(r, out)?;
            }
        }
        Ok(())
    }
    fn literal(&self, r: &mut BinaryReader) -> Res<&[u8]> {
        Ok(self
            .literals
            .get(r.read_var_u32()? as usize)
            .ok_or("string literal index out of range")?)
    }

    fn expr(&mut self, r: &mut BinaryReader, out: &mut Vec<u8>, global: bool) -> Res<()> {
        while !r.eof() {
            let mut p = r.clone();
            let tag = p.read_u8()?;
            let mut site = None;
            if self.flex && matches!(tag, 0x75..=0x7a) {
                site = Some(vector(tag, &mut p)?);
            } else if matches!(tag, 0xfc | 0xfd) {
                site = super::half_text::binary(tag, &mut p, self.relocate)?;
            } else if tag == 0xfb {
                let op = p.read_var_u32()?;
                if self.string && (0x80..=0xb7).contains(&op) {
                    let (name, memory) =
                        string_text::binary(op as u8).ok_or("unknown string instruction")?;
                    let mut text = name.to_owned();
                    if op == 0x82 {
                        let lit = self.literal(&mut p)?;
                        let total = self.expanded.saturating_add(lit.len());
                        if total > 32 << 20 {
                            return Err("expanded string literals exceed 32 MiB".into());
                        }
                        write!(text, " {}", quoted(lit))?;
                        self.expanded = total;
                    } else if memory {
                        write!(text, " {}", p.read_var_u32()?)?;
                    }
                    site = Some(text);
                } else if self.jit && op == 39 {
                    if p.read_u8()? != 0 {
                        return Err("invalid func.new flag".into());
                    }
                    let mem = p.read_var_u32()?;
                    let ty = p.read_var_u32()?;
                    let env = p.read_var_u32()?;
                    if env as usize >= self.envs.len() {
                        return Err("unknown func.new environment".into());
                    }
                    site = Some(format!("func.new {mem} {ty} $env_{env}"));
                }
            } else if tag == 0x10 && p.read_var_u32()? >= 0x8000_0000 {
                return Err("invalid source call index".into());
            } else if matches!(tag, 2..=4 | 6 | 0x1f) {
                let next = p.clone().read_u8()?;
                if (self.flex && matches!(next, 0x75..=0x7a))
                    || (self.string && matches!(next, 0x61..=0x64))
                {
                    out.push(tag);
                    self.val(&mut p, out)?;
                    if tag == 0x1f {
                        let n = p.read_var_u32()?;
                        leb(out, n);
                        for _ in 0..n {
                            let mut start = p.clone();
                            p.read::<Catch>()?;
                            out.extend_from_slice(
                                start.read_bytes(start.bytes_remaining() - p.bytes_remaining())?,
                            );
                        }
                    }
                    *r = p;
                    continue;
                }
            } else if tag == 0x1c {
                out.push(tag);
                let n = p.read_var_u32()?;
                leb(out, n);
                for _ in 0..n {
                    self.val(&mut p, out)?;
                }
                *r = p;
                continue;
            } else if self.string && tag == 0xd0 && (0x61..=0x64).contains(&p.clone().read_u8()?) {
                let heap = self.marker(string_heap(p.read_u8()?));
                out.extend([0xd0, 0x65, heap]);
                *r = p;
                continue;
            }
            if matches!(tag, 0x10 | 0x12 | 0xd2) {
                let mut index = r.clone();
                index.read_u8()?;
                let id = index.read_var_u32()?;
                self.max_source_func = self.max_source_func.max(Some(id));
            }
            if let Some(text) = site {
                out.push(0x10);
                leb(out, u32::MAX - self.calls.len() as u32);
                self.calls.push(text);
                *r = p;
            } else {
                let mut start = r.clone();
                r.visit_operator(&mut half_lower::Skip(tag))?;
                out.extend_from_slice(
                    start.read_bytes(start.bytes_remaining() - r.bytes_remaining())?,
                );
            }
            if global && tag == 0x0b {
                return Ok(());
            }
        }
        if global {
            return Err("missing initializer end".into());
        }
        Ok(())
    }

    fn table(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        self.val(r, out)?;
        let mut start = r.clone();
        let flags = r.read_u8()?;
        r.read_var_u64()?;
        if flags & 1 == 1 {
            r.read_var_u64()?;
        }
        out.extend_from_slice(start.read_bytes(start.bytes_remaining() - r.bytes_remaining())?);
        Ok(())
    }

    fn import_type(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        match r.clone().read_u8()? {
            1 => {
                out.push(r.read_u8()?);
                self.table(r, out)?;
            }
            3 => {
                out.push(r.read_u8()?);
                self.val(r, out)?;
                out.push(r.read_u8()?);
            }
            _ => {
                let mut start = r.clone();
                r.read::<TypeRef>()?;
                out.extend_from_slice(
                    start.read_bytes(start.bytes_remaining() - r.bytes_remaining())?,
                );
            }
        }
        Ok(())
    }

    fn imports(&self, r: &mut BinaryReader, out: &mut Vec<u8>) -> Res<()> {
        bytes(out, r.read_string()?.as_bytes())?;
        match import_form(r)? {
            ImportForm::Single(name) => {
                bytes(out, name.as_bytes())?;
                self.import_type(r, out)?;
            }
            ImportForm::Items(count) => {
                out.extend([0, 0x7f]);
                leb(out, count);
                for _ in 0..count {
                    bytes(out, r.read_string()?.as_bytes())?;
                    self.import_type(r, out)?;
                }
            }
            ImportForm::Shared => {
                out.extend([0, 0x7e]);
                self.import_type(r, out)?;
                let count = r.read_var_u32()?;
                leb(out, count);
                for _ in 0..count {
                    bytes(out, r.read_string()?.as_bytes())?;
                }
            }
        }
        Ok(())
    }

    fn rewrite(&mut self, id: u8, raw: &[u8]) -> Res<Vec<u8>> {
        let mut r = BinaryReader::new(raw, 0);
        let mut out = vec![];
        let n = r.read_var_u32()?;
        leb(&mut out, n);
        for ordinal in 0..n {
            match id {
                1 => self.types(&mut r, &mut out)?,
                2 => self.imports(&mut r, &mut out)?,
                4 => {
                    let expr = r.clone().read_u8()? == 0x40;
                    if expr {
                        out.extend_from_slice(r.read_bytes(2)?);
                    }
                    self.table(&mut r, &mut out)?;
                    if expr {
                        self.expr(&mut r, &mut out, true)?;
                    }
                }
                6 => {
                    let original = r.clone().read_u8()?;
                    self.val(&mut r, &mut out)?;
                    out.push(r.read_u8()?);
                    let mut p = r.clone();
                    if self.string && p.read_u8()? == 0xfb && p.read_var_u32()? == 0x82 {
                        if original != 0x64 {
                            return Err("string.const requires a string global".into());
                        }
                        let lit = self.literal(&mut p)?;
                        let total = self.expanded.saturating_add(lit.len());
                        if total > 32 << 20 {
                            return Err("expanded string literals exceed 32 MiB".into());
                        }
                        if p.read_u8()? != 0x0b {
                            return Err("expected a single literal initializer".into());
                        }
                        self.globals.insert(ordinal as usize, lit.to_vec());
                        self.expanded = total;
                        r = p;
                        out.extend_from_slice(&[0xd0, 0x65, self.marker(0x6f), 0x0b]);
                    } else {
                        self.expr(&mut r, &mut out, true)?;
                    }
                }
                9 => {
                    let flags = r.read_var_u32()?;
                    if flags > 7 {
                        return Err("invalid element segment flags".into());
                    }
                    leb(&mut out, flags);
                    if flags & 3 == 2 {
                        leb(&mut out, r.read_var_u32()?);
                    }
                    if flags & 1 == 0 {
                        self.expr(&mut r, &mut out, true)?;
                    }
                    if flags & 3 != 0 {
                        if flags & 4 != 0 {
                            self.val(&mut r, &mut out)?;
                        } else {
                            out.push(r.read_u8()?);
                        }
                    }
                    let len = r.read_var_u32()?;
                    leb(&mut out, len);
                    for _ in 0..len {
                        if flags & 4 != 0 {
                            self.expr(&mut r, &mut out, true)?;
                        } else {
                            leb(&mut out, r.read_var_u32()?);
                        }
                    }
                }
                10 => {
                    let mut b = r.read_reader()?;
                    let mut dst = Vec::new();
                    let groups = b.read_var_u32()?;
                    leb(&mut dst, groups);
                    for _ in 0..groups {
                        leb(&mut dst, b.read_var_u32()?);
                        self.val(&mut b, &mut dst)?;
                    }
                    self.expr(&mut b, &mut dst, false)?;
                    bytes(&mut out, &dst)?;
                }
                _ => unreachable!(),
            }
        }
        done(&r)?;
        Ok(out)
    }

    fn render(&self, wasm: &[u8], alternate: Option<&[u8]>) -> Res<String> {
        use TokenKind::{BlockComment, LineComment, Whitespace};
        let text = wasmprinter::print_bytes(wasm)?;
        // User-authored shared references can have the same spelling as
        // the printer markers. In that case a second projection changes
        // only compiler-owned markers. Match by token, never by bytes.
        let positions = if let Some(alt) = alternate {
            let other = wasmprinter::print_bytes(alt)?;
            let secondary = Lexer::new(&other);
            let mut rhs = secondary.iter(0);
            let mut changed = std::collections::BTreeSet::new();
            for item in Lexer::new(&text).iter(0) {
                let a = item?;
                let b = rhs.next().ok_or("incomplete marker projection")??;
                if a.src(&text) != b.src(&other) {
                    changed.insert(a.offset);
                }
            }
            if rhs.next().is_some() {
                return Err("extra marker projection tokens".into());
            }
            Some(changed)
        } else {
            None
        };
        let text = if self.string {
            restore_views(&text, positions.as_ref())?
        } else if self.flex {
            flex::lanes::restore(&text, positions.as_ref())?
        } else {
            text
        };
        let mut out = String::new();
        let mut at = 0;
        let mut count = 0;
        let mut data = 0;
        let lexer = Lexer::new(&text);
        let mut ts = lexer
            .iter(0)
            .filter(|t| !matches!(t,Ok(t) if matches!(t.kind,Whitespace|LineComment|BlockComment)));
        while let Some(t) = ts.next() {
            let t = t?;
            match t.src(&text) {
                "call" => {
                    let idx = ts.next().ok_or("missing call target")??;
                    let index = idx.src(&text).parse::<u32>()?;
                    if index >= 0x8000_0000 {
                        out.push_str(&text[at..t.offset]);
                        out.push_str(
                            self.calls
                                .get((u32::MAX - index) as usize)
                                .ok_or("invalid call marker")?,
                        );
                        at = idx.offset + idx.len as usize;
                        count += 1;
                    }
                }
                "data" if self.jit => {
                    at_insert(&mut out, &text, &mut at, t.offset + t.len as usize);
                    write!(out, " $code_{data}")?;
                    data += 1;
                }
                _ => {}
            }
        }
        if count != self.calls.len() {
            return Err("unresolved draft instructions".into());
        }
        out.push_str(&text[at..]);
        let end = out.rfind(')').ok_or("missing module end")?;
        out.insert_str(end, &self.envs.join(" "));
        Ok(out)
    }
}
fn at_insert(out: &mut String, text: &str, at: &mut usize, end: usize) {
    out.push_str(&text[*at..end]);
    *at = end;
}

pub(super) fn lower(
    input: &[u8],
    mode: &str,
    providers: &Providers,
    globals: &mut string_text::Globals,
) -> Res<String> {
    if !Parser::is_core_wasm(input) {
        return Err("expected a core binary module".into());
    }
    if mode == "type-imports" {
        return import_types(input, providers);
    }
    if !providers.is_empty() {
        return Err("providers require type-imports binary mode".into());
    }
    let mut d = Draft::default();
    match mode {
        "flexible-vectors" => d.flex = true,
        "stringref" => d.string = true,
        "jit-interface" => d.jit = true,
        _ => return Err("unknown binary draft".into()),
    }
    let mut alternate = ((d.flex || d.string)
        && input.windows(2).any(|w| matches!(w, [0x63 | 0xd0, 0x65])))
    .then(|| {
        (
            Draft {
                flex: d.flex,
                string: d.string,
                alternate: true,
                ..Default::default()
            },
            input[..8].to_vec(),
        )
    });
    let mut out = input[..8].to_vec();
    let mut r = BinaryReader::new(&input[8..], 8);
    let mut seen = false;
    let mut after = false;
    while !r.eof() {
        let id = r.read_u8()?;
        let raw = blob(&mut r)?;
        if id == 0 {
            continue;
        }
        if id == 14 {
            let mut s = BinaryReader::new(raw, 0);
            if s.read_u8()? != 0 {
                return Err("invalid section 14 flag".into());
            }
            let n = s.read_var_u32()?;
            if d.string {
                if seen || after {
                    return Err("duplicate or misplaced string section".into());
                }
                seen = true;
                for _ in 0..n {
                    let b = blob(&mut s)?;
                    stringref::decode(b, 2).map_err(|_| "invalid WTF-8 in string section")?;
                    d.literals.push(b);
                    if let Some((alt, _)) = &mut alternate {
                        alt.literals.push(b);
                    }
                }
            } else if d.jit {
                let mut env = format!("(env $env_{}", d.envs.len());
                for _ in 0..n {
                    let kind = match s.read_u8()? {
                        0 => "func",
                        1 => "table",
                        2 => "memory",
                        3 => "global",
                        4 => "tag",
                        5 => "type",
                        _ => return Err("unsupported AOT environment binding".into()),
                    };
                    write!(env, " ({kind} {})", s.read_var_u32()?)?;
                }
                env.push(')');
                d.envs.push(env);
            } else {
                return Err("unexpected draft section".into());
            }
            done(&s)?;
            continue;
        }
        if seen && matches!(id, 1..=5 | 13) {
            return Err("misplaced string section".into());
        }
        after |= matches!(id, 6..=12);
        let rewrite = matches!(id, 1 | 2 | 4 | 6 | 10) || (d.string && id == 9);
        if let Some((alt, other)) = &mut alternate {
            other.push(id);
            if rewrite {
                bytes(other, &alt.rewrite(id, raw)?)?;
            } else {
                bytes(other, raw)?;
            }
        }
        out.push(id);
        if rewrite {
            bytes(&mut out, &d.rewrite(id, raw)?)?;
        } else {
            bytes(&mut out, raw)?;
        }
    }
    validate_projection(&out, &d)?;
    let text = d.render(&out, alternate.as_ref().map(|(_, b)| b.as_slice()))?;
    *globals = d.globals;
    Ok(text)
}

fn validate_projection(out: &[u8], d: &Draft<'_>) -> Res<()> {
    // Check original section order, exports, start, indices and initializers
    // before printing. Bodies are validated with their true stack effects by
    // the ordinary compiler once the placeholder calls have been resolved.
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    let mut parser = Parser::new(0);
    parser.set_features(WasmFeatures::all());
    for part in parser.parse_all(out) {
        let part = part?;
        if matches!(part, Payload::CodeSectionStart { .. }) {
            let n = validator
                .types(0)
                .ok_or("missing module types")?
                .function_count();
            if d.max_source_func.is_some_and(|i| i >= n) {
                return Err("source function index out of bounds".into());
            }
        }
        validator.payload(&part)?;
    }
    Ok(())
}

// Provider types may move to satisfy supertype ordering. Only the
// consumer's type-index space needs relocation, including block signatures,
// GC instruction operands and recursive references within local definitions.
struct Relocate {
    indices: type_link::Relocation,
    groups: u32,
}
impl wasm_encoder::reencode::Reencode for Relocate {
    type Error = std::io::Error;
    fn type_index(
        &mut self,
        index: u32,
    ) -> Result<u32, wasm_encoder::reencode::Error<Self::Error>> {
        self.indices.index(index).ok_or_else(|| {
            wasm_encoder::reencode::Error::UserError(std::io::Error::other("type index overflow"))
        })
    }
    fn heap_type(
        &mut self,
        heap: HeapType,
    ) -> Result<wasm_encoder::HeapType, wasm_encoder::reencode::Error<Self::Error>> {
        let heap = if let HeapType::Concrete(index) = heap
            && let Some(i) = index.as_module_index()
            && let Some(a) = self.indices.heaps.get(&i)
        {
            HeapType::Abstract {
                shared: a.shared,
                ty: a.ty,
            }
        } else {
            heap
        };
        wasm_encoder::reencode::utils::heap_type(self, heap)
    }
    fn parse_type_section(
        &mut self,
        to: &mut wasm_encoder::TypeSection,
        section: TypeSectionReader<'_>,
    ) -> Result<(), wasm_encoder::reencode::Error<Self::Error>> {
        for (i, group) in section.into_iter().enumerate() {
            if i < self.groups as usize {
                let mut original = Relocate {
                    indices: Default::default(),
                    groups: 0,
                };
                original.parse_recursive_type_group(to.ty(), group?)?;
            } else {
                self.parse_recursive_type_group(to.ty(), group?)?;
            }
        }
        Ok(())
    }
}

enum ImportForm<'a> {
    Single(&'a str),
    Items(u32),
    Shared,
}

// The compact discriminators only apply to an empty field name. Leave a
// regular import descriptor unread so the selected dialect can decode it.
fn import_form<'a>(r: &mut BinaryReader<'a>) -> Res<ImportForm<'a>> {
    let name = r.read_string()?;
    match (name, r.clone().read_u8()?) {
        ("", 0x7f) => {
            r.read_u8()?;
            Ok(ImportForm::Items(r.read_var_u32()?))
        }
        ("", 0x7e) => {
            r.read_u8()?;
            Ok(ImportForm::Shared)
        }
        _ => Ok(ImportForm::Single(name)),
    }
}

pub(super) fn starts_type_imports(mut s: BinaryReader) -> Res<bool> {
    for _ in 0..s.read_var_u32()? {
        s.read_string()?;
        match import_form(&mut s)? {
            ImportForm::Items(0) => continue,
            ImportForm::Items(_) => {
                s.read_string()?;
            }
            _ => {}
        }
        return Ok(s.read_u8()? == 5);
    }
    Ok(false)
}

fn type_bound(s: &mut BinaryReader) -> Res<type_link::Abstract> {
    if s.read_u8()? != 5 || s.read_u8()? != 0 {
        return Err("invalid binary type import".into());
    }
    let HeapType::Abstract { shared, ty } = s.read()? else {
        return Err("unsupported type import bound".into());
    };
    Ok(type_link::Abstract { shared, ty })
}

fn read_type_imports(raw: &[u8], imports: &mut String, prefix: &str) -> Res<u32> {
    let mut s = BinaryReader::new(raw, 0);
    let mut index = 0u32;
    let mut expanded = 0usize;
    for _ in 0..s.read_var_u32()? {
        let module = quoted(s.read_string()?.as_bytes());
        let mut item = |name: &str, bound: type_link::Abstract| -> Res<()> {
            let name = quoted(name.as_bytes());
            write!(
                imports,
                "(import {module} {name} (type ${prefix}{index} (sub {bound})))"
            )?;
            index = index.checked_add(1).ok_or("too many type imports")?;
            Ok(())
        };
        let (count, shared) = match import_form(&mut s)? {
            ImportForm::Single(name) => {
                item(name, type_bound(&mut s)?)?;
                continue;
            }
            ImportForm::Items(n) => (n, None),
            ImportForm::Shared => {
                let bound = type_bound(&mut s)?;
                (s.read_var_u32()?, Some(bound))
            }
        };
        // Compact groups can repeat a large module name for every byte of
        // input. Bound the repeated text before expanding any group.
        expanded = expanded.saturating_add(
            module
                .len()
                .saturating_mul(count.saturating_sub(1) as usize),
        );
        if expanded > 32 << 20 {
            return Err("expanded type import names exceed 32 MiB".into());
        }
        for _ in 0..count {
            let name = s.read_string()?;
            let bound = match shared {
                Some(ty) => ty,
                None => type_bound(&mut s)?,
            };
            item(name, bound)?;
        }
    }
    done(&s)?;
    Ok(index)
}

fn import_types(input: &[u8], providers: &Providers) -> Res<String> {
    let mut r = BinaryReader::new(&input[8..], 8);
    let mut out = input[..8].to_vec();
    let mut imports = String::from("(module ");
    let mut found = false;
    let mut first = true;
    let mut types = vec![];
    let mut total = 0u32;
    let mut relocate = None;
    let mut opaque = BTreeMap::new();
    let mut projected = Draft::default();
    while !r.eof() {
        let id = r.read_u8()?;
        let raw = blob(&mut r)?;
        if id == 0 {
            continue;
        }
        if id == 2 && first {
            first = false;
            read_type_imports(raw, &mut imports, "t")?;
            imports.push(')');
            let (text, indices) = type_link::expand(&imports, providers)?;
            let text = if text.contains("igata.opaque") {
                private::transport(&text, &mut opaque, false)?
            } else {
                text
            };
            let linked = wat::parse_str(text)?;
            let mut section = BinaryReader::new(&linked[8..], 8);
            if section.eof() && !indices.heaps.is_empty() {
                total = 0;
                relocate = Some(Relocate { indices, groups: 0 });
                continue;
            }
            if section.read_u8()? != 1 {
                return Err("missing imported types".into());
            }
            let mut group = section.read_reader()?;
            // The local section counts recursion groups, not individual imports.
            total = group.read_var_u32()?;
            if !indices.identity() {
                relocate = Some(Relocate {
                    indices,
                    groups: total,
                });
            }
            types.extend_from_slice(group.read_bytes(group.bytes_remaining())?);
            continue;
        }
        if first {
            return Err("binary type imports must be first".into());
        }
        if !found {
            let mut local = 0;
            if id == 1 {
                let mut s = BinaryReader::new(raw, 0);
                local = s.read_var_u32()?;
                types.extend_from_slice(s.read_bytes(s.bytes_remaining())?);
            }
            let mut data = vec![];
            leb(&mut data, total.checked_add(local).ok_or("type overflow")?);
            data.append(&mut types);
            out.push(1);
            bytes(&mut out, &data)?;
            found = true;
            if id == 1 {
                continue;
            }
        }
        out.push(id);
        if id == 10 && raw.iter().any(|b| matches!(b, 0xfc | 0xfd)) {
            let mut d = Draft {
                relocate: relocate.as_ref().map(|pass| &pass.indices),
                ..Default::default()
            };
            bytes(&mut out, &d.rewrite(id, raw)?)?;
            projected.calls = d.calls;
            projected.max_source_func = d.max_source_func;
        } else {
            bytes(&mut out, raw)?;
        }
    }
    if !found {
        if first {
            return Err("missing type imports".into());
        }
        let mut data = vec![];
        leb(&mut data, total);
        data.append(&mut types);
        out.push(1);
        bytes(&mut out, &data)?;
    }
    if let Some(mut pass) = relocate {
        use wasm_encoder::reencode::Reencode;
        let mut module = wasm_encoder::Module::new();
        let mut parser = Parser::new(0);
        parser.set_features(WasmFeatures::all());
        pass.parse_core_module(&mut module, parser, &out)?;
        out = module.finish();
    }
    let text = if projected.calls.is_empty() {
        Validator::new_with_features(WasmFeatures::all()).validate_all(&out)?;
        wasmprinter::print_bytes(out)?
    } else {
        validate_projection(&out, &projected)?;
        projected.render(&out, None)?
    };
    if opaque.is_empty() {
        Ok(text)
    } else {
        private::transport(&text, &mut opaque, true)
    }
}

// Read only the declared layouts and exported type names. Provider code is
// never instantiated. Kind 5 is interpreted only in this provider path.
pub(super) fn provider(input: &[u8]) -> Res<String> {
    if !Parser::is_core_wasm(input) {
        return Ok(std::str::from_utf8(input)?.to_owned());
    }
    let mut r = BinaryReader::new(&input[8..], 8);
    let mut module = input[..8].to_vec();
    let mut exports = BTreeMap::new();
    let mut seen = false;
    let mut result = String::from("(module ");
    let mut imported = 0usize;
    let mut first = true;
    while !r.eof() {
        let id = r.read_u8()?;
        let raw = blob(&mut r)?;
        if id == 0 {
            continue;
        }
        if first && id == 2 {
            // Regular value imports can occur without a preceding type
            // section. Only kind 5 in the initial section names a type.
            if starts_type_imports(BinaryReader::new(raw, 0))? {
                imported = read_type_imports(raw, &mut result, "provider_")? as usize;
            }
        }
        first = false;
        if id == 1 {
            if module.len() != 8 {
                return Err("duplicate provider type section".into());
            }
            module.push(1);
            bytes(&mut module, raw)?;
        } else if id == 7 {
            if seen {
                return Err("duplicate provider export section".into());
            }
            seen = true;
            let mut s = BinaryReader::new(raw, 0);
            for _ in 0..s.read_var_u32()? {
                let name = s.read_string()?;
                match s.read_u8()? {
                    5 => {
                        let idx = s.read::<HeapType>()?;
                        if exports.insert(name, idx).is_some() {
                            return Err("duplicate type export".into());
                        }
                    }
                    0..=4 => {
                        s.read_var_u32()?;
                    }
                    _ => return Err("unexpected export kind".into()),
                }
            }
            done(&s)?;
        }
    }
    // Open layouts depend on another provider's definitions. Their
    // references are validated together after the graph is resolved.
    if imported == 0 {
        Validator::new_with_features(WasmFeatures::all()).validate_all(&module)?;
    }
    let text = wasmprinter::print_bytes(module)?;
    let fields = type_link::declarations(&type_link::fields(&text)?)?;
    for (i, f) in fields.iter().enumerate() {
        let i = imported + i;
        let ["(", "type", body @ .., ")"] = f.as_slice() else {
            return Err("expected a closed type declaration".into());
        };
        write!(result, "(type $provider_{i} ")?;
        for token in body {
            if let Ok(index) = token.parse::<usize>() {
                write!(result, "$provider_{index} ")?
            } else {
                write!(result, "{token} ")?
            }
        }
        result.push(')');
    }
    for (name, heap) in exports {
        let target = match heap {
            HeapType::Abstract { shared, ty } => type_link::Abstract { shared, ty }.to_string(),
            HeapType::Concrete(i) => {
                let index = i.as_module_index().ok_or("invalid type export")? as usize;
                if index >= imported + fields.len() {
                    return Err("type export out of bounds".into());
                }
                format!("$provider_{index}")
            }
            HeapType::Exact(_) => return Err("exact type export is not a heap layout".into()),
        };
        write!(
            result,
            "(export {} (type {target}))",
            quoted(name.as_bytes())
        )?;
    }
    result.push(')');
    Ok(result)
}
