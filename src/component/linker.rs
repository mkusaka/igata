//! Resolve the static core instance graph in instantiation order. Imported
//! entities point to their defining indices, preserving memory/table identity.
use super::*;
use std::collections::BTreeMap;
use wasm_encoder::{
    self as enc,
    reencode::{Error, Reencode},
};
mod direct;
type Failure = Error<std::io::Error>;

#[derive(Clone, Copy, Debug)]
pub(super) enum Symbol {
    Defined(u32),
    Import(usize),
}

impl Symbol {
    pub(super) fn defined(self) -> Res<u32> {
        match self {
            Self::Defined(i) => Ok(i),
            _ => Err("expected a defined core object".into()),
        }
    }
}

pub(super) type Exports<'a> = BTreeMap<&'a str, Symbol>;
// A component finishes linking after all of its children. Keep only
// not-yet-captured imports in the lookup set so each scope processes its
// own symbols without scanning every previously instantiated sibling.
#[derive(Default)]
pub(super) struct FunctionExports {
    names: BTreeMap<String, Symbol>,
    pending: std::collections::BTreeSet<usize>,
}

impl FunctionExports {
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn insert(&mut self, name: String, symbol: Symbol) {
        if let Symbol::Import(i) = symbol {
            self.pending.insert(i);
        }
        self.names.insert(name, symbol);
    }
}

#[derive(Default)]
pub(super) struct Linker<'a> {
    modules: Vec<Part<'a>>,
    totals: [u32; 5],
    type_count: u32,
    data_count: u32,
    element_count: u32,
    imports: BTreeMap<usize, (u32, u32)>,
    direct: BTreeMap<u64, direct::Direct>,
    pub exports: FunctionExports,
    pub public_items: Vec<(&'a str, ExternalKind, u32)>,
    pub start: Option<Symbol>,
    pub memory64: Vec<bool>,
    pub after_start: bool,
    pub staged_limits: bool,
    pub core_starts: Vec<Symbol>,
    pub gc_abi: bool,
    pub compact_strings: bool,
}

struct Part<'a> {
    module: &'a [u8],
    types: u32,
    data: u32,
    elements: u32,
    barrier: bool,
    start: Option<Symbol>,
    items: [Vec<Symbol>; 5],
}

fn add(x: &mut u32, count: u32) -> Res<()> {
    *x = x.checked_add(count).ok_or("component index overflow")?;
    Ok(())
}

impl<'a> Linker<'a> {
    pub fn instantiate(
        &mut self,
        module: &'a [u8],
        args: &[InstantiationArg<'a>],
        instances: &[Exports<'a>],
    ) -> Res<Exports<'a>> {
        use ExternalKind as K;
        let mut part = Part {
            module,
            types: self.type_count,
            data: self.data_count,
            elements: self.element_count,
            barrier: false,
            start: None,
            items: Default::default(),
        };
        let mut result = Exports::new();
        let mut bounds = 0usize;
        for p in Parser::new(0).parse_all(module) {
            use Payload::*;
            let (kind, count) = match p? {
                TypeSection(s) => {
                    for g in s {
                        add(&mut self.type_count, g?.types().len() as u32)?;
                    }
                    continue;
                }
                ImportSection(s) => {
                    for item in s.into_imports() {
                        let Import { module, name, ty } = item?;
                        let inst = args
                            .iter()
                            .find(|a| a.name == module)
                            .ok_or("missing component instantiation argument")?;
                        let sym = *instances[inst.index as usize]
                            .get(name)
                            .ok_or("missing core instance export")?;
                        if self.staged_limits {
                            part.barrier |= matches!(ty, TypeRef::Table(t) if t.initial != 0)
                                || matches!(ty, TypeRef::Memory(m) if m.initial != 0);
                        }
                        let kind = match ty {
                            TypeRef::Func(t) | TypeRef::FuncExact(t) => {
                                if let Symbol::Import(i) = sym {
                                    let n = self.imports.len() as u32;
                                    self.imports.entry(i).or_insert((n, part.types + t));
                                }
                                K::Func
                            }
                            TypeRef::Memory(_) => K::Memory,
                            TypeRef::Table(_) => K::Table,
                            TypeRef::Global(_) => K::Global,
                            TypeRef::Tag(_) => K::Tag,
                        };
                        part.items[kind as usize].push(sym);
                    }
                    continue;
                }
                FunctionSection(s) => (K::Func, s.count()),
                MemorySection(s) => {
                    let count = s.count();
                    for mem in s {
                        self.memory64.push(mem?.memory64);
                    }
                    (K::Memory, count)
                }
                TableSection(s) => (K::Table, s.count()),
                GlobalSection(s) => (K::Global, s.count()),
                TagSection(s) => (K::Tag, s.count()),
                ElementSection(s) => {
                    add(&mut self.element_count, s.count())?;
                    if self.after_start {
                        for seg in s {
                            part.barrier |= matches!(seg?.kind, ElementKind::Active { .. });
                        }
                    }
                    continue;
                }
                DataSection(s) => {
                    add(&mut self.data_count, s.count())?;
                    if self.after_start {
                        for seg in s {
                            part.barrier |= matches!(seg?.kind, DataKind::Active { .. });
                        }
                    }
                    continue;
                }
                ExportSection(s) => {
                    for export in s {
                        let export = export?;
                        result.insert(
                            export.name,
                            part.items[super::core_space(export.kind)][export.index as usize],
                        );
                    }
                    continue;
                }
                StartSection { func, .. } => {
                    self.start = Some(part.items[K::Func as usize][func as usize]);
                    continue;
                }
                _ => continue,
            };
            bounds += count as usize;
            if bounds > 2_000_000 {
                return Err("too many linked core definitions".into());
            }
            let total = &mut self.totals[kind as usize];
            let first = *total;
            add(total, count)?;
            part.items[kind as usize].extend((first..*total).map(Symbol::Defined));
        }
        if part.barrier {
            // Insert a private initializer after this module's functions.
            // Reserve its index before assigning any later module indices.
            let count = &mut self.totals[K::Func as usize];
            part.start = self.start.replace(Symbol::Defined(*count));
            add(count, 1)?;
        }
        self.modules.push(part);
        Ok(result)
    }

    pub fn encode(self) -> Res<Vec<u8>> {
        Ok(self.encode_drafts(&draft::Drafts::default())?.0)
    }

    pub fn encode_drafts(mut self, drafts: &draft::Drafts) -> Res<(Vec<u8>, draft::Overlay)> {
        use enc::{EntityType, ExportKind};
        let mut module = enc::Module::new();
        let mut types = enc::TypeSection::new();
        let mut imports = enc::ImportSection::new();
        let mut functions = enc::FunctionSection::new();
        let mut tables = enc::TableSection::new();
        // The table section precedes defined globals. A formerly imported
        // immutable function reference can now refer to a later global.
        let mut constants = BTreeMap::new();
        let mut memories = enc::MemorySection::new();
        let mut tags = enc::TagSection::new();
        let mut globals = enc::GlobalSection::new();
        let mut exports = enc::ExportSection::new();
        let mut elements = enc::ElementSection::new();
        let mut code = enc::CodeSection::new();
        let mut data = enc::DataSection::new();
        let direct = self.direct_groups()?;
        let mut lowered = self.imports.iter().collect::<Vec<_>>();
        lowered.sort_unstable_by_key(|(_, pair)| pair.0);
        for (i, &(_, ty)) in lowered {
            imports.import("igata:component", &i.to_string(), EntityType::Function(ty));
        }
        let resolve = |s| match s {
            Symbol::Defined(i) => Ok(i + imports.len()),
            Symbol::Import(i) => self
                .imports
                .get(&i)
                .map(|x| x.0)
                .ok_or("missing validated canonical function signature"),
        };
        for (name, &symbol) in &self.exports.names {
            exports.export(name, ExportKind::Func, resolve(symbol)?);
        }
        for (name, kind, index) in self.public_items {
            exports.export(name, kind.into(), index);
        }
        let mut result = draft::Overlay::default();
        let mut identities = draft::Identities::default();
        if self
            .modules
            .iter()
            .any(|p| drafts.get(p.module).is_some_and(|o| !o.private.is_empty()))
        {
            for part in &self.modules {
                identities.reserve(part.module)?;
            }
        }
        let init_type = self.type_count;
        for part in &self.modules {
            let mut init = enc::Function::new([]);
            let mut map = Map {
                part,
                imports: &self.imports,
            };
            let overlay = drafts.get(part.module);
            if let Some(o) = overlay {
                for (&index, helper) in &o.helpers {
                    let id = map.function_index(index)?;
                    let mut helper = helper.clone();
                    helper.relocate(id, part.types, |kind, i| Ok(map.item(kind, i)?))?;
                    result.helpers.insert(id, helper);
                }
                for (&index, literal) in &o.literals {
                    let id = map.global_index(index as u32)?;
                    result.literals.insert(id as usize, literal.clone());
                }
                result
                    .private
                    .extend(o.private.iter().map(|i| i + part.types));
            }
            for p in Parser::new(0).parse_all(part.module) {
                match p? {
                    Payload::TypeSection(s) => {
                        if let Some(o) = overlay
                            && !o.private.is_empty()
                        {
                            map.private_groups(&mut types, s, o, &mut identities)?;
                        } else {
                            map.parse_type_section(&mut types, s)?;
                        }
                    }
                    Payload::FunctionSection(s) => map.parse_function_section(&mut functions, s)?,
                    Payload::ImportSection(s) if self.staged_limits => {
                        use enc::Instruction as I;
                        let (mut table, mut memory) = (0, 0);
                        for import in s.into_imports() {
                            let (size, min, wide) = match import?.ty {
                                wasmparser::TypeRef::Memory(m) => {
                                    let id = map.memory_index(memory)?;
                                    memory += 1;
                                    (I::MemorySize(id), m.initial, m.memory64)
                                }
                                wasmparser::TypeRef::Table(t) => {
                                    let id = map.table_index(table)?;
                                    table += 1;
                                    (I::TableSize(id), t.initial, t.table64)
                                }
                                _ => continue,
                            };
                            if min != 0 {
                                init.instruction(&size);
                                if wide {
                                    init.instruction(&I::I64Const(min as i64))
                                        .instruction(&I::I64LtU);
                                } else {
                                    init.instruction(&I::I32Const(min as i32))
                                        .instruction(&I::I32LtU);
                                }
                                init.instruction(&I::If(enc::BlockType::Empty))
                                    .instruction(&I::Unreachable)
                                    .instruction(&I::End);
                            }
                        }
                    }
                    Payload::TableSection(s) => {
                        for table in s {
                            let table = table?;
                            if let wasmparser::TableInit::Expr(expr) = &table.init {
                                let mut init = vec![];
                                for op in expr.get_operators_reader() {
                                    let op = op?;
                                    match op {
                                        wasmparser::Operator::End => break,
                                        wasmparser::Operator::GlobalGet { global_index } => {
                                            let id = map.global_index(global_index)?;
                                            init.push(constants.get(&id).cloned().ok_or("table initializer needs a relocatable immutable constant")?);
                                        }
                                        _ => init.push(map.instruction(op)?),
                                    }
                                }
                                tables.table_with_init(
                                    map.table_type(table.ty)?,
                                    &enc::ConstExpr::extended(init),
                                );
                                continue;
                            }
                            map.parse_table(&mut tables, table)?;
                        }
                    }
                    Payload::MemorySection(s) => map.parse_memory_section(&mut memories, s)?,
                    Payload::TagSection(s) => map.parse_tag_section(&mut tags, s)?,
                    Payload::GlobalSection(s) => {
                        for g in s {
                            let g = g?;
                            let mut ops = g.init_expr.get_operators_reader();
                            if !g.ty.mutable {
                                let value = ops.read()?;
                                if matches!(
                                    value,
                                    wasmparser::Operator::I32Const { .. }
                                        | wasmparser::Operator::I64Const { .. }
                                        | wasmparser::Operator::RefFunc { .. }
                                        | wasmparser::Operator::RefNull { .. }
                                ) && matches!(ops.read()?, wasmparser::Operator::End)
                                {
                                    constants.insert(globals.len(), map.instruction(value)?);
                                }
                            }
                            map.parse_global(&mut globals, g)?;
                        }
                    }
                    Payload::ElementSection(s) if part.barrier => {
                        for entry in s {
                            let seg = entry?;
                            if let ElementKind::Active {
                                table_index,
                                offset_expr,
                            } = seg.kind
                            {
                                let table = map.table_index(table_index.unwrap_or(0))?;
                                let len = match &seg.items {
                                    ElementItems::Functions(f) => f.count(),
                                    ElementItems::Expressions(_, e) => e.count(),
                                };
                                let elem_index = elements.len();
                                elements.passive(map.element_items(seg.items)?);
                                map.offset(&mut init, offset_expr, len)?;
                                init.instruction(&enc::Instruction::TableInit {
                                    elem_index,
                                    table,
                                })
                                .instruction(&enc::Instruction::ElemDrop(elem_index));
                            } else {
                                map.parse_element(&mut elements, seg)?;
                            }
                        }
                    }
                    Payload::ElementSection(s) => map.parse_element_section(&mut elements, s)?,
                    Payload::CodeSectionEntry(b) => {
                        if let Some(o) = overlay
                            && half_lower::affected(&o.sites, &b)
                        {
                            map.draft_body(&mut code, b, &o.sites)?;
                        } else {
                            map.parse_function_body(&mut code, b)?;
                        }
                    }
                    Payload::DataSection(s) if part.barrier => {
                        for entry in s {
                            let seg = entry?;
                            if let DataKind::Active {
                                memory_index,
                                offset_expr,
                            } = seg.kind
                            {
                                let mem = map.memory_index(memory_index)?;
                                let data_index = data.len();
                                data.passive(seg.data.iter().copied());
                                map.offset(&mut init, offset_expr, seg.data.len().try_into()?)?;
                                init.instruction(&enc::Instruction::MemoryInit { mem, data_index })
                                    .instruction(&enc::Instruction::DataDrop(data_index));
                            } else {
                                map.parse_data(&mut data, seg)?;
                            }
                        }
                    }
                    Payload::DataSection(s) => map.parse_data_section(&mut data, s)?,
                    _ => {}
                }
            }
            if part.barrier {
                if let Some(f) = part.start {
                    init.instruction(&enc::Instruction::Call(resolve(f)?));
                }
                init.instruction(&enc::Instruction::End);
                functions.function(init_type);
                code.function(&init);
            }
        }
        for group in direct {
            types.ty().rec(group);
        }
        let mut driver = None;
        if !self.core_starts.is_empty() {
            driver = Some(imports.len() + functions.len());
            let mut init = enc::Function::new([]);
            for f in &self.core_starts {
                init.instruction(&enc::Instruction::Call(resolve(*f)?));
            }
            init.instruction(&enc::Instruction::End);
            functions.function(init_type);
            code.function(&init);
        }
        if driver.is_some() || self.modules.iter().any(|p| p.barrier) {
            types.ty().function([], []);
        }
        if self.compact_strings {
            // Canonical private immutable array types. Append them after all
            // relocated definitions, even when guest code only uses arrayref.
            types.ty().array(&enc::StorageType::I8, false);
            types.ty().array(&enc::StorageType::I16, false);
        }
        module
            .section(&types)
            .section(&imports)
            .section(&functions)
            .section(&tables)
            .section(&memories);
        if !tags.is_empty() {
            module.section(&tags);
        }
        module.section(&globals).section(&exports);
        if let Some(function_index) = driver {
            module.section(&enc::StartSection { function_index });
        }
        module
            .section(&elements)
            .section(&enc::DataCountSection { count: data.len() })
            .section(&code)
            .section(&data);
        if !result.private.is_empty() {
            let ids = result
                .private
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            module.section(&enc::CustomSection {
                name: Cow::Borrowed(private::SECTION),
                data: Cow::Borrowed(ids.as_bytes()),
            });
        }
        Ok((module.finish(), result))
    }
}

struct Map<'a> {
    part: &'a Part<'a>,
    imports: &'a BTreeMap<usize, (u32, u32)>,
}

impl Map<'_> {
    fn item(&self, k: ExternalKind, i: u32) -> Result<u32, Failure> {
        match self.part.items[k as usize].get(i as usize) {
            Some(Symbol::Defined(d)) => {
                return Ok(if k == ExternalKind::Func {
                    *d + self.imports.len() as u32
                } else {
                    *d
                });
            }
            Some(Symbol::Import(n)) => {
                if let Some((f, _)) = self.imports.get(n) {
                    return Ok(*f);
                }
            }
            _ => {}
        }
        Err(Error::UserError(std::io::Error::other(
            "unknown linked index",
        )))
    }
}

impl Map<'_> {
    fn draft_body(
        &mut self,
        code: &mut enc::CodeSection,
        body: FunctionBody<'_>,
        sites: &half_lower::Sites,
    ) -> Res<()> {
        use enc::Encode;
        let mut f = self.new_function_with_parsed_locals(&body)?;
        let mut reader = body.get_operators_reader()?;
        while !reader.eof() {
            let at = reader.original_position() as usize;
            let op = reader.read()?;
            let Some(&(id, lane)) = sites.get(&at) else {
                f.instruction(&self.instruction(op)?);
                continue;
            };
            if id == 0 {
                continue;
            }
            let mut bytes = vec![match id {
                4 => 0xfe,
                0x120.. => 0xfd,
                _ => 0xfc,
            }];
            id.encode(&mut bytes);
            match id {
                0x30 | 0x31 => {
                    let memarg = match self.instruction(op)? {
                        enc::Instruction::F32Load(arg) | enc::Instruction::F32Store(arg) => arg,
                        _ => return Err("missing binary16 memory operand".into()),
                    };
                    memarg.encode(&mut bytes);
                }
                0x121 | 0x122 => bytes.push(lane),
                _ => {}
            }
            f.raw(bytes);
        }
        code.function(&f);
        Ok(())
    }

    fn private_groups(
        &mut self,
        types: &mut enc::TypeSection,
        groups: TypeSectionReader<'_>,
        overlay: &draft::Overlay,
        ids: &mut draft::Identities,
    ) -> Res<()> {
        let mut next = 0;
        let mut markers = overlay.private.iter().copied().peekable();
        for group in groups {
            let group = group?;
            let end = next + group.types().len() as u32;
            if markers.peek().is_some_and(|&i| i < end) {
                while let Some(i) = markers.next_if(|&i| i < end) {
                    if i < next || i + 1 == end {
                        return Err("invalid private group".into());
                    }
                }
                let mut members = group
                    .into_types()
                    .map(|ty| self.sub_type(ty))
                    .collect::<Result<Vec<_>, _>>()?;
                let last = members.last_mut().ok_or("missing private marker")?;
                let enc::CompositeInnerType::Func(marker) = &mut last.composite_type.inner else {
                    return Err("invalid private marker".into());
                };
                if marker.params().len() != 32 || !marker.results().is_empty() {
                    return Err("invalid private type marker".into());
                }
                if !overlay.opaque.contains_key(&next) {
                    *marker = ids.fresh()?;
                }
                types.ty().rec(members);
            } else {
                self.parse_recursive_type_group(types.ty(), group)?;
            }
            next = end;
        }
        if markers.next().is_some() {
            return Err("private index outside module".into());
        }
        Ok(())
    }

    fn offset(&mut self, init: &mut enc::Function, expr: ConstExpr<'_>, len: u32) -> Res<()> {
        for op in expr.get_operators_reader() {
            let op = op?;
            if matches!(op, Operator::End) {
                break;
            }
            init.instruction(&self.instruction(op)?);
        }
        init.instruction(&enc::Instruction::I32Const(0))
            .instruction(&enc::Instruction::I32Const(len as i32));
        Ok(())
    }
}

impl Reencode for Map<'_> {
    type Error = std::io::Error;
    fn type_index(&mut self, i: u32) -> Result<u32, Failure> {
        Ok(i + self.part.types)
    }
    fn data_index(&mut self, i: u32) -> Result<u32, Failure> {
        Ok(i + self.part.data)
    }
    fn element_index(&mut self, i: u32) -> Result<u32, Failure> {
        Ok(i + self.part.elements)
    }
    fn function_index(&mut self, i: u32) -> Result<u32, Failure> {
        self.item(ExternalKind::Func, i)
    }
    fn memory_index(&mut self, i: u32) -> Result<u32, Failure> {
        self.item(ExternalKind::Memory, i)
    }
    fn global_index(&mut self, i: u32) -> Result<u32, Failure> {
        self.item(ExternalKind::Global, i)
    }
    fn table_index(&mut self, i: u32) -> Result<u32, Failure> {
        self.item(ExternalKind::Table, i)
    }
    fn tag_index(&mut self, i: u32) -> Result<u32, Failure> {
        self.item(ExternalKind::Tag, i)
    }
}
