//! Optional validation of debugging metadata. Core execution does not
//! require understanding custom sections, so callers opt into this check.
use crate::Res;
use std::collections::BTreeSet;
use wasmparser::{BinaryReader, CompositeInnerType, Operator, Parser, Payload, TypeRef};

#[derive(Default)]
struct Spaces {
    counts: [u32; 14],
    types: Vec<(Option<u32>, Option<u32>)>,
    functions: Vec<u32>,
    tags: Vec<u32>,
    locals: Vec<u32>,
    labels: Vec<u32>,
    hints: BTreeSet<(u32, u32)>,
}

fn next(input: &mut BinaryReader<'_>, previous: &mut Option<u32>, bound: u32) -> Res<u32> {
    let id = input.read_var_u32()?;
    if id >= bound || previous.is_some_and(|prev| id <= prev) {
        return Err("out of bounds, duplicate or unordered metadata index".into());
    }
    *previous = Some(id);
    Ok(id)
}

impl Spaces {
    fn params(&self, ty: u32) -> Res<u32> {
        self.types
            .get(ty as usize)
            .and_then(|t| t.0)
            .ok_or_else(|| "expected function type".into())
    }

    fn nested(&self, section: u8, index: u32) -> Res<u32> {
        let i = index as usize;
        Ok(match section {
            2 => self
                .params(self.functions[i])?
                .checked_add(self.locals[i])
                .ok_or("local count overflow")?,
            3 => self.labels[i],
            10 => self.types[i].1.ok_or("expected struct type")?,
            12 => self.params(index)?,
            13 => self.params(self.tags[i])?,
            _ => unreachable!(),
        })
    }

    fn names(&self, mut data: BinaryReader<'_>) -> Res<()> {
        let mut last = None;
        while !data.eof() {
            let section = data.read_u8()?;
            if section > 13 || last.is_some_and(|x| section <= x) {
                return Err("invalid name subsection id".into());
            }
            last = Some(section);
            let size = data.read_var_u32()? as usize;
            let start = data.original_position();
            let mut body = BinaryReader::new(data.read_bytes(size)?, start);
            if section == 0 {
                body.read_string()?;
            } else {
                let mut previous = None;
                for _ in 0..body.read_var_u32()? {
                    let id = next(&mut body, &mut previous, self.counts[section as usize])?;
                    if matches!(section, 2 | 3 | 10 | 12 | 13) {
                        let bound = self.nested(section, id)?;
                        let mut prev = None;
                        for _ in 0..body.read_var_u32()? {
                            next(&mut body, &mut prev, bound)?;
                            body.read_string()?;
                        }
                    } else {
                        body.read_string()?;
                    }
                }
            }
            if !body.eof() {
                return Err("trailing bytes in name map".into());
            }
        }
        Ok(())
    }

    fn branches(&self, mut data: BinaryReader<'_>) -> Res<()> {
        let mut previous = None;
        for _ in 0..data.read_var_u32()? {
            let function = next(&mut data, &mut previous, self.counts[1])?;
            let mut prev = None;
            for _ in 0..data.read_var_u32()? {
                let offset = next(&mut data, &mut prev, u32::MAX)?;
                if !self.hints.contains(&(function, offset))
                    || data.read_var_u32()? != 1
                    || data.read_u8()? > 1
                {
                    return Err("invalid branch hint".into());
                }
            }
        }
        if !data.eof() {
            return Err("trailing branch hint data".into());
        }
        Ok(())
    }
}

/// Validate extended name maps and conditional branch hint targets in a core module.
pub fn validate_metadata(bytes: &[u8]) -> Result<(), String> {
    validate(bytes).map_err(|e| e.to_string())
}

fn validate(bytes: &[u8]) -> Res<()> {
    if !Parser::is_core_wasm(bytes) {
        return Err("expected a core module".into());
    }
    let mut s = Spaces::default();
    let mut custom = Vec::new();
    for section in Parser::new(0).parse_all(bytes) {
        match section? {
            Payload::CustomSection(c)
                if matches!(c.name(), "name" | "metadata.code.branch_hint") =>
            {
                custom.push(c)
            }
            Payload::TypeSection(types) => {
                for group in types {
                    for ty in group?.into_types() {
                        s.types.push(match ty.composite_type.inner {
                            CompositeInnerType::Func(f) => (Some(f.params().len() as u32), None),
                            CompositeInnerType::Struct(t) => (None, Some(t.fields.len() as u32)),
                            _ => (None, None),
                        });
                    }
                }
            }
            Payload::ImportSection(imports) => {
                for entry in imports.into_imports() {
                    match entry?.ty {
                        TypeRef::Func(i) | TypeRef::FuncExact(i) => {
                            s.functions.push(i);
                            s.locals.push(0);
                            s.labels.push(0);
                        }
                        TypeRef::Tag(t) => s.tags.push(t.func_type_idx),
                        TypeRef::Table(_) => s.counts[5] += 1,
                        TypeRef::Memory(_) => s.counts[6] += 1,
                        TypeRef::Global(_) => s.counts[7] += 1,
                    }
                }
            }
            Payload::FunctionSection(f) => {
                for ty in f {
                    s.functions.push(ty?);
                }
            }
            Payload::TableSection(t) => s.counts[5] += t.count(),
            Payload::MemorySection(m) => s.counts[6] += m.count(),
            Payload::GlobalSection(g) => s.counts[7] += g.count(),
            Payload::ElementSection(e) => s.counts[8] = e.count(),
            Payload::DataSection(d) => s.counts[9] = d.count(),
            Payload::TagSection(t) => {
                for ty in t {
                    s.tags.push(ty?.func_type_idx);
                }
            }
            Payload::CodeSectionEntry(body) => {
                let index = s.locals.len() as u32;
                let mut locals = 0u32;
                for l in body.get_locals_reader()? {
                    locals = locals.checked_add(l?.0).ok_or("local overflow")?;
                }
                let mut labels = 0;
                for op in body.get_operators_reader()?.into_iter_with_offsets() {
                    let (op, at) = op?;
                    if matches!(op, Operator::If { .. } | Operator::BrIf { .. }) {
                        s.hints.insert((index, (at - body.range().start) as u32));
                    }
                    if matches!(
                        op,
                        Operator::Block { .. }
                            | Operator::Loop { .. }
                            | Operator::If { .. }
                            | Operator::TryTable { .. }
                            | Operator::Try { .. }
                    ) {
                        labels += 1;
                    }
                }
                s.locals.push(locals);
                s.labels.push(labels);
            }
            _ => {}
        }
    }
    if s.locals.len() != s.functions.len() {
        return Err("missing code bodies".into());
    }
    s.counts[1..4].fill(s.functions.len() as u32);
    for i in [4, 10, 12] {
        s.counts[i] = s.types.len() as u32;
    }
    s.counts[11] = s.tags.len() as u32;
    s.counts[13] = s.counts[11];
    for section in custom {
        let data = BinaryReader::new(section.data(), section.data_offset());
        if section.name() == "name" {
            s.names(data)?;
        } else {
            s.branches(data)?;
        }
    }
    Ok(())
}
