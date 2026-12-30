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

pub(super) struct Adapter {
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
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::ImportSection(section) => {
                    for import in section.into_imports() {
                        if !matches!(import?.ty, TypeRef::Func(_) | TypeRef::FuncExact(_)) {
                            return Err("C adapter requires function imports".into());
                        }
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
        let mut imports = String::new();
        for (i, (module, name)) in m.imports.iter().enumerate() {
            let ty = m.sig(i as u32);
            writeln!(
                imports,
                "    {{{}, {}, {{{}, {}, {}, {}, {}, {}}}}},",
                literal(module.as_bytes()),
                module.len(),
                literal(name.as_bytes()),
                name.len(),
                types(ty.params())?,
                ty.params().len(),
                types(ty.results())?,
                ty.results().len()
            )?;
        }
        // Only the C adapter's private guest sees ordinal slots. Original
        // names stay in the header, even for duplicate imports and NULs.
        for (i, slot) in m.imports.iter_mut().enumerate() {
            *slot = ("igata.capi".into(), i.to_string());
        }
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
        functions.push_str(&resources);
        functions.push_str("];\n");
        Ok(Self {
            module,
            descriptors,
            entities,
            imports,
            functions,
        })
    }
    pub(super) fn stage(self, out: &Path, files: &mut Output) -> Res<()> {
        let Self {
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
            format!("{}\n{functions}", include_str!("c_api/adapter.in")),
        )?;
        files.put(
            &dir.join("igata.h"),
            include_str!("c_api/igata.h")
                .replace("/* signatures */", &descriptors)
                .replace("/* imports */", &imports)
                .replace("/* entities */", &entities)
                .replace("/* resources */", include_str!("c_api/resources.h"))
                .replace("/* module */", include_str!("c_api/module.h"))
                .replace("/* types */", include_str!("c_api/types.h")),
        )?;
        files.put(&dir.join("igata.hpp"), include_str!("c_api/igata.hpp"))?;
        Ok(())
    }
}
