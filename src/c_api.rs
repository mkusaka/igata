//! Generate a separate static library adapter for a core module.
//! The compiler and guest never receive pointers into a native caller.
use super::{Res, output::Output};
use std::{fmt::Write, path::Path};
use wasmparser::{ExternalKind, Parser, Payload, RefType, TypeRef, ValType};

pub fn generate(input: &Path, out: &Path) -> Result<(), String> {
    super::emit_inner(input, out, &super::Options::default(), true)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// Preserve the executable binary for matching an AOT module handle. Do not
// copy producer, name, source map or DWARF sections into the C archive.
pub(super) fn core_sections(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut output = bytes.get(..8).ok_or("missing core module header")?.to_vec();
    let mut reader = wasmparser::BinaryReader::new(&bytes[8..], 8);
    while !reader.eof() {
        let start = reader.original_position() as usize;
        let id = reader.read_u8()?;
        reader.read_reader()?;
        if id != 0 {
            output.extend_from_slice(&bytes[start..reader.original_position() as usize]);
        }
    }
    Ok(output)
}

fn literal(bytes: &[u8]) -> String {
    let mut s = String::from("\"");
    for byte in bytes {
        write!(s, "\\x{byte:02x}").unwrap();
    }
    s.push('"');
    s
}

fn value_kind(ty: ValType) -> Res<u8> {
    match ty {
        ValType::I32 => Ok(0),
        ValType::I64 => Ok(1),
        ValType::F32 => Ok(2),
        ValType::F64 => Ok(3),
        ValType::V128 => Ok(4),
        ValType::Ref(RefType::EXTERNREF) => Ok(128),
        ValType::Ref(RefType::FUNCREF) => Ok(129),
        _ => Err("C adapter requires numbers, vectors, funcref or externref".into()),
    }
}

fn types(values: &[ValType]) -> Res<String> {
    if values.len() > 64 {
        return Err("C adapter supports up to 64 parameters and 64 results".into());
    }
    let mut codes = vec![];
    for ty in values {
        codes.push(value_kind(*ty)?);
    }
    Ok(literal(&codes))
}

// Keep the ordinary guest runtime free of embedding storage. This method
// supplies one cell per imported global in the core global index space.
pub(super) fn with_globals(runtime: &str) -> String {
    runtime
        .replace(
            "pub trait Host {",
            "pub type GlobalCell = std::sync::Arc<std::sync::Mutex<u128>>;
             pub trait Host {
             fn bound_globals(&self) -> Result<Vec<GlobalCell>,Trap> { Err(Trap::UnknownImport) }",
        )
        .replace(
            "// @dynamic-field",
            "pub bound_globals: Vec<GlobalCell>,\n    // @dynamic-field",
        )
        .replace(
            "// @dynamic-init",
            "bound_globals: Vec::new(),\n            // @dynamic-init",
        )
}

// Only C guests carry table bindings. Preserve the usual direct local-table
// access when an index falls outside the imported prefix.
pub(super) fn with_tables(runtime: &str) -> String {
    let mut source = runtime
        .replace(
            "pub trait Host {",
            "pub trait Host {
             fn callback_exception(&mut self, _:u32, _:&mut Runtime) -> Result<Option<u64>,Trap> { Ok(None) }
             fn escaped_exception(&mut self, _:&GuestException) {}
             fn bound_tags(&self) -> Vec<u64> { Vec::new() }
             fn bind_tables(&self, _: &mut Runtime) -> Result<(),Trap> { Err(Trap::UnknownImport) }",
        )
        .replace(
            "// @dynamic-field",
            "pub bound_tags: Vec<u64>, bound_tables: Vec<BoundTable>, table_quota: Arc<Mutex<u64>>,\n    // @dynamic-field",
        )
        .replace(
            "// @dynamic-init",
            "bound_tags: Vec::new(), bound_tables: Vec::new(), table_quota: Default::default(),\n            // @dynamic-init",
        );
    source = source.replace(
        "// @bound-tags",
        "if let (Some(x),Some(y))=(self.bound_tags.get(a as usize),self.bound_tags.get(b as usize)){ return x==y; }",
    );
    for (marker, code) in [
        (
            "roots",
            "for table in &self.bound_tables { roots.extend_from_slice(&table.lock().values); }",
        ),
        (
            "array",
            "if let Some(t)=self.bound_tables.get(table) { return self.heap.array_new_elem(ty, &t.lock().values, src, len); }",
        ),
        (
            "size",
            "if let Some(table)=self.bound_tables.get(t) { return table.size(); }",
        ),
        (
            "grow",
            "if !self.bound_tables.is_empty() { return self.linked_grow(t, init, delta); }",
        ),
        (
            "get",
            "if let Some(table)=self.bound_tables.get(t) { return table.get(index).map(|v| v.0); }",
        ),
        (
            "set",
            "if let Some(table)=self.bound_tables.get(t) { return table.set(index, val, None); }",
        ),
        (
            "copy",
            "if dt<self.bound_tables.len() || st<self.bound_tables.len() { return self.linked_copy(dt,st,dst,src,len); }",
        ),
        (
            "fill",
            "if let Some(table)=self.bound_tables.get(t) { return table.fill(dst,val,len); }",
        ),
        (
            "init",
            "if let Some(table)=self.bound_tables.get(t) { return table.write(dst,&data[from]); }",
        ),
    ] {
        source = source.replace(&format!("// @table-{marker}"), code);
    }
    source.push_str(include_str!("c_api/tables.in"));
    source
}

pub(super) struct Adapter {
    globals: bool,
    module: Vec<u8>,
    descriptors: String,
    entities: String,
    imports: String,
    functions: String,
}

impl Adapter {
    pub(super) fn new(m: &mut super::Module, bytes: &[u8], module: Vec<u8>) -> Res<Self> {
        let mut exports = Vec::new();
        let mut tables = Vec::new();
        let mut imports = String::new();
        let mut global_slots = Vec::new();
        let mut memory_slots = Vec::new();
        let mut table_slots = Vec::new();
        let mut tag_slots = Vec::new();
        let mut tag_arities = Vec::new();
        let mut slot = 0;
        let mut function = 0;
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::ImportSection(section) => {
                    for import in section.into_imports() {
                        let import = import?;
                        let (mut min, mut max, mut flags, mut page) = (0, u32::MAX, 0, 0);
                        let (kind, writable, params, results) = match import.ty {
                            TypeRef::Func(_) | TypeRef::FuncExact(_) => {
                                let ty = m.sig(function);
                                let params = ty.params().to_vec();
                                let results = ty.results().to_vec();
                                m.imports[function as usize] =
                                    ("igata.capi".into(), slot.to_string());
                                function += 1;
                                (0, 0, params, results)
                            }
                            TypeRef::Global(g)
                                if !g.shared
                                    && (!matches!(g.content_type, ValType::Ref(_))
                                        || (!g.mutable
                                            && g.content_type == ValType::EXTERNREF)) =>
                            {
                                global_slots.push(slot);
                                (1, u8::from(g.mutable), vec![], vec![g.content_type])
                            }
                            TypeRef::Tag(t) => {
                                let ty = &m.types[t.func_type_idx as usize];
                                tag_slots.push(slot);
                                tag_arities.push(ty.params().len());
                                (4, 0, ty.params().to_vec(), ty.results().to_vec())
                            }
                            TypeRef::Table(t) if !t.shared => {
                                min = u32::try_from(t.initial)?;
                                if let Some(limit) = t.maximum {
                                    max = u32::try_from(limit)?;
                                }
                                flags = u8::from(t.table64) << 1;
                                table_slots.push(slot);
                                tables.push(t);
                                (2, 0, vec![], vec![ValType::Ref(t.element_type)])
                            }
                            TypeRef::Memory(memory) => {
                                min = u32::try_from(memory.initial)?;
                                if let Some(limit) = memory.maximum {
                                    max = u32::try_from(limit)?;
                                }
                                flags = u8::from(memory.shared) | (u8::from(memory.memory64) << 1);
                                page = memory.page_size_log2();
                                memory_slots.push(slot);
                                (3, 0, vec![], vec![])
                            }
                            _ => return Err("unsupported C import kind".into()),
                        };
                        writeln!(
                            imports,
                            "    {{{}, {}, {{{}, {}, {}, {}, {}, {}}}, {kind}, {writable}, {{{min}u, {max}u}}, {flags}, {page}}},",
                            literal(import.module.as_bytes()),
                            import.module.len(),
                            literal(import.name.as_bytes()),
                            import.name.len(),
                            types(&params)?,
                            params.len(),
                            types(&results)?,
                            results.len()
                        )?;
                        slot += 1;
                    }
                }
                Payload::TableSection(section) => {
                    for table in section {
                        tables.push(table?.ty);
                    }
                }
                Payload::ExportSection(section) => {
                    for export in section {
                        exports.push(export?);
                    }
                }
                _ => {}
            }
        }
        m.capi_globals = global_slots.len();
        m.capi_memories = memory_slots.len();
        m.capi_tables = table_slots.len();
        if exports.is_empty() {
            return Err("expected a core export".into());
        }
        let mut descriptors = String::new();
        let mut entities = String::new();
        let mut resources = String::from("static RESOURCES:&[Resource]=&[\n");
        let mut functions = String::from("static FUNCTIONS:&[(&str,usize,usize,bool)]=&[\n");
        for export in exports {
            let index = export.index as usize;
            let name = export.name;
            let mut value = 0;
            let mut mutable = false;
            let mut shared = false;
            let mut wide = false;
            let mut min = 0;
            let mut max = None;
            let mut page = 0;
            let (kind, descriptor, signature) = match export.kind {
                ExternalKind::Func => (0, "Function".into(), Some(m.sig(export.index))),
                ExternalKind::Global => {
                    let ty = m.global_types[index];
                    value = value_kind(ty.content_type)?;
                    mutable = ty.mutable;
                    shared = ty.shared;
                    (1, format!("Global({index},{mutable},{shared})"), None)
                }
                ExternalKind::Table => {
                    let ty = tables[index];
                    value = match ty.element_type {
                        RefType::FUNCREF => 129,
                        RefType::EXTERNREF => 128,
                        _ => return Err("C table exports require funcref or externref".into()),
                    };
                    min = ty.initial;
                    max = ty.maximum;
                    shared = ty.shared;
                    wide = ty.table64;
                    (2, format!("Table({index},{shared})"), None)
                }
                ExternalKind::Memory => {
                    let ty = m.memories[index];
                    min = ty.initial;
                    max = ty.maximum;
                    shared = ty.shared;
                    wide = ty.memory64;
                    page = ty.page_size_log2();
                    (3, format!("Memory({index},{wide})"), None)
                }
                ExternalKind::Tag => (4, "Tag".into(), Some(&m.types[m.tags[index] as usize])),
                _ => return Err("unsupported C export kind".into()),
            };
            let (params, results) =
                signature.map_or((&[][..], &[][..]), |ty| (ty.params(), ty.results()));
            let p = params.len();
            let r = results.len();
            let vector = params.contains(&ValType::V128) || results.contains(&ValType::V128);
            writeln!(functions, "({name:?},{p},{r},{vector}),")?;
            writeln!(resources, "Resource::{descriptor},")?;
            writeln!(
                entities,
                "    {{{kind},{index},{value},{},{},{},{page},UINT64_C({min}),UINT64_C({})}},",
                u8::from(mutable),
                u8::from(shared),
                u8::from(wide),
                max.unwrap_or(u64::MAX)
            )?;
            writeln!(
                descriptors,
                "    {{{}, {}, {}, {}, {}, {}}},",
                literal(name.as_bytes()),
                name.len(),
                types(params)?,
                p,
                types(results)?,
                r
            )?;
        }
        functions.push_str("];\n");
        writeln!(functions, "static GLOBAL_SLOTS:&[usize]=&{global_slots:?};")?;
        writeln!(functions, "static MEMORY_SLOTS:&[usize]=&{memory_slots:?};")?;
        writeln!(functions, "static TAG_ARITIES:&[usize]=&{tag_arities:?};")?;
        writeln!(functions, "static TAG_SLOTS:&[usize]=&{tag_slots:?};")?;
        writeln!(functions, "static TABLE_SLOTS:&[usize]=&{table_slots:?};")?;
        // The host backing is lock-protected even for ordinary private
        // memories. Keep the original declaration in the C descriptors.
        for mem in &mut m.memories[..m.capi_memories] {
            mem.shared = true;
        }
        functions.push_str(&resources);
        functions.push_str("];\n");
        Ok(Self {
            globals: m.capi_globals > 0,
            module,
            descriptors,
            entities,
            imports,
            functions,
        })
    }
    pub(super) fn stage(self, out: &Path, files: &mut Output) -> Res<()> {
        let Self {
            globals,
            module,
            descriptors,
            entities,
            imports,
            functions,
        } = self;
        let dir = out.join("capi");
        files.put(&dir.join("module.wasm"), module)?;
        files.put(&dir.join("wasm.h"), "#include \"igata.h\"\n")?;
        files.put(
            &dir.join("Cargo.toml"),
            r#"[package]
name = "igata-c-api"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["staticlib"]

[dependencies]
igata-guest = { path = ".." }
"#,
        )?;
        files.put(
            &dir.join("src/lib.rs"),
            format!("{}\n{functions}", include_str!("c_api/adapter.in")).replace(
                "/* global cells */",
                if globals {
                    "fn bound_globals(&self) -> Result<Vec<CellHandle>, Trap> { Ok(self.globals.clone()) }"
                } else {
                    ""
                },
            ),
        )?;
        files.put(
            &dir.join("igata.h"),
            include_str!("c_api/igata.h")
                .replace("/* signatures */", &descriptors)
                .replace("/* imports */", &imports)
                .replace("/* entities */", &entities)
                .replace("/* resources */", include_str!("c_api/resources.h"))
                .replace("/* module */", include_str!("c_api/module.h"))
                .replace("/* types */", include_str!("c_api/types.h"))
                .replace("/* foreign */", include_str!("c_api/foreign.h"))
                .replace("/* exceptions */", include_str!("c_api/exceptions.h")),
        )?;
        files.put(&dir.join("igata.hpp"), include_str!("c_api/igata.hpp"))?;
        Ok(())
    }
}
