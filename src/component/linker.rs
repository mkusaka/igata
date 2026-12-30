//! Resolve the static core instance graph in instantiation order. Imported
//! entities point to their defining indices, preserving memory/table identity.
use super::*;
use std::collections::BTreeMap;
use wasm_encoder::{
    self as enc,
    reencode::{Error, Reencode},
};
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
#[derive(Default)]
pub(super) struct Linker<'a> {
    modules: Vec<Part<'a>>,
    totals: [u32; 5],
    type_count: u32,
    data_count: u32,
    element_count: u32,
    imports: BTreeMap<usize, (u32, u32)>,
    pub exports: BTreeMap<String, Symbol>,
    pub public_items: Vec<(&'a str, ExternalKind, u32)>,
    pub start: Option<Symbol>,
    pub memory64: Vec<bool>,
    pub after_start: bool,
    pub gc_abi: bool,
    pub compact_strings: bool,
}

struct Part<'a> {
    module: &'a [u8],
    types: u32,
    data: u32,
    elements: u32,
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
                        // Module initialization is fused before replaying starts. A
                        // later imported memory/table/global could make that observable.
                        if self.after_start
                            && matches!(
                                ty,
                                TypeRef::Memory(_) | TypeRef::Table(_) | TypeRef::Global(_)
                            )
                        {
                            return Err(
                                "cannot share state through a later module after a start".into()
                            );
                        }
                        let inst = args
                            .iter()
                            .find(|a| a.name == module)
                            .ok_or("missing component instantiation argument")?;
                        let sym = *instances[inst.index as usize]
                            .get(name)
                            .ok_or("missing core instance export")?;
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
                    continue;
                }
                DataSection(s) => {
                    add(&mut self.data_count, s.count())?;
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
        self.modules.push(part);
        Ok(result)
    }

    pub fn encode(self) -> Res<Vec<u8>> {
        use enc::{EntityType, ExportKind};
        let mut module = enc::Module::new();
        let mut types = enc::TypeSection::new();
        let mut imports = enc::ImportSection::new();
        let mut functions = enc::FunctionSection::new();
        let mut tables = enc::TableSection::new();
        let mut memories = enc::MemorySection::new();
        let mut tags = enc::TagSection::new();
        let mut globals = enc::GlobalSection::new();
        let mut exports = enc::ExportSection::new();
        let mut elements = enc::ElementSection::new();
        let mut code = enc::CodeSection::new();
        let mut data = enc::DataSection::new();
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
                .ok_or("a lifted host import requires a core instance"),
        };
        for (name, &symbol) in &self.exports {
            exports.export(name, ExportKind::Func, resolve(symbol)?);
        }
        for (name, kind, index) in self.public_items {
            exports.export(name, kind.into(), index);
        }
        for part in &self.modules {
            let mut map = Map {
                part,
                imports: &self.imports,
            };
            for p in Parser::new(0).parse_all(part.module) {
                match p? {
                    Payload::TypeSection(s) => map.parse_type_section(&mut types, s)?,
                    Payload::FunctionSection(s) => map.parse_function_section(&mut functions, s)?,
                    Payload::TableSection(s) => map.parse_table_section(&mut tables, s)?,
                    Payload::MemorySection(s) => map.parse_memory_section(&mut memories, s)?,
                    Payload::TagSection(s) => map.parse_tag_section(&mut tags, s)?,
                    Payload::GlobalSection(s) => map.parse_global_section(&mut globals, s)?,
                    Payload::ElementSection(s) => map.parse_element_section(&mut elements, s)?,
                    Payload::CodeSectionEntry(b) => map.parse_function_body(&mut code, b)?,
                    Payload::DataSection(s) => map.parse_data_section(&mut data, s)?,
                    _ => {}
                }
            }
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
        module
            .section(&elements)
            .section(&enc::DataCountSection { count: data.len() })
            .section(&code)
            .section(&data);
        Ok(module.finish())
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
