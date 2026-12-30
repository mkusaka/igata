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
// gives imported globals and linkable definitions a cell at their original index.
pub(super) fn with_globals(runtime: &str) -> String {
    runtime
        .replace(
            "roots.extend_from_slice(&self.globals);",
            "roots.extend_from_slice(&self.globals);
             for cell in self.bound_globals.iter().flatten() {
                 roots.push(*cell.lock().map_err(|_| Trap::ResourceLimitExceeded)? as u64);
             }",
        )
        .replace(
            "pub trait Host {",
            "pub type GlobalCell = std::sync::Arc<std::sync::Mutex<u128>>;
             impl Runtime {
                 pub fn bound_global(&self, index: usize) -> Option<&GlobalCell> {
                     self.bound_globals.get(index).and_then(Option::as_ref)
                 }
                 pub fn bind_exports(&mut self, indices: &[usize]) {
                     self.bound_globals.resize(self.globals.len(), None);
                     for &i in indices {
                         let value = u128::from(self.globals[i]) | (u128::from(self.high_globals[i]) << 64);
                         self.bound_globals[i] = Some(std::sync::Arc::new(std::sync::Mutex::new(value)));
                     }
                 }
             }
             pub trait Host {
             fn bound_globals(&self) -> Result<Vec<GlobalCell>,Trap> { Err(Trap::UnknownImport) }",
        )
        .replace(
            "// @dynamic-field",
            "pub bound_globals: Vec<Option<GlobalCell>>,\n    // @dynamic-field",
        )
        .replace(
            "// @dynamic-init",
            "bound_globals: Vec::new(),\n            // @dynamic-init",
        )
}

// Hold one cell lock across the complete dynamic atomic update. Clone
// the Arc before locking so the table and heap arms may still borrow rt.
pub(super) fn with_atomic_globals(source: &str) -> String {
    source
        .replace(
            "// @lock-global",
            "let handle = if let Self::Global(g) = self {
                 g.check(rt)?;
                 rt.bound_global(g.index).cloned()
             } else { None };
             let mut bound = handle.as_ref().map(|c|c.lock()).transpose()
                 .map_err(|_| Trap::ResourceLimitExceeded)?;",
        )
        .replace(
            "// @read-global",
            "Self::Global(_) if bound.is_some() => **bound.as_ref().unwrap() as u64,",
        )
        .replace(
            "// @write-global",
            "Self::Global(_) if bound.is_some() => **bound.as_mut().unwrap() = new as u128,",
        )
}

// Only C guests carry table bindings. Preserve the usual direct local-table
// access when an index falls outside the imported prefix.
pub(super) fn with_tables(runtime: &str) -> String {
    let mut source = runtime
        .replace(
            "pub trait Host {",
            "pub trait Host {
             fn register_import(&mut self, _:&str, _:usize, _:usize, _:usize, _:&mut[u64], _:&mut[u64])->Option<Result<(),Trap>> { None }
             fn callback_exception(&mut self, _:u32, _:&mut Runtime) -> Result<Option<u64>,Trap> { Ok(None) }
             fn escaped_exception(&mut self, _:u64, _:&GuestException) {}
             fn bound_tags(&self) -> Vec<u64> { Vec::new() }
             fn bind_tables(&self, _: &mut Runtime) -> Result<(),Trap> { Err(Trap::UnknownImport) }",
        )
        .replace(
            "// @dynamic-field",
            "pub trace_id: usize, pub trace_pc: usize, pub trace_ex: Option<(u64,Vec<(usize,usize)>)>,\n    pub bound_tags: Vec<u64>, bound_tables: Vec<Option<BoundTable>>, table_codec:TableCodec, table_quota: Arc<Mutex<u64>>,\n    // @dynamic-field",
        )
        .replace(
            "// @dynamic-init",
            "trace_id: 0, trace_pc: 0, trace_ex: None,\n            bound_tags: Vec::new(), bound_tables: Vec::new(), table_codec:Default::default(), table_quota: Default::default(),\n            // @dynamic-init",
        );
    source = source.replace(
        "// @bound-tags",
        "if let (Some(x),Some(y))=(self.bound_tags.get(a as usize),self.bound_tags.get(b as usize)){ return x==y; }",
    );
    for (marker, code) in [
        (
            "roots",
            "for table in self.bound_tables.iter().flatten() { roots.extend_from_slice(&table.lock().values); }
             let tokens = self.table_codec.tokens.lock().unwrap_or_else(|e| e.into_inner());
             for &(function,value) in tokens.encode.keys() { if !function { roots.push(value); } }
             drop(tokens);",
        ),
        (
            "array",
            "if let Some(t)=self.bound_table(table) { let values=self.table_codec.decode_all(&t.lock().values)?; return self.heap.array_new_elem(ty, &values, src, len); }",
        ),
        (
            "size",
            "if let Some(table)=self.bound_table(t) { return table.size(); }",
        ),
        (
            "grow",
            "if !self.bound_tables.is_empty() { return self.linked_grow(t, init, delta); }",
        ),
        (
            "get",
            "if let Some(table)=self.bound_table(t) { return table.get(index).map(|v| self.table_codec.decode(v.0)); }",
        ),
        (
            "set",
            "if let Some(table)=self.bound_table(t) { return self.fill_elements(table,index,val,1); }",
        ),
        (
            "copy",
            "if self.bound_table(dt).is_some() || self.bound_table(st).is_some() { return self.linked_copy(dt,st,dst,src,len); }",
        ),
        (
            "fill",
            "if let Some(table)=self.bound_table(t) { return self.fill_elements(table,dst,val,len); }",
        ),
        (
            "init",
            "if let Some(table)=self.bound_table(t) { return self.write_elements(table,dst,&data[from]); }",
        ),
    ] {
        source = source.replace(&format!("// @table-{marker}"), code);
    }
    source.push_str(include_str!("c_api/tables.in"));
    source.push_str(include_str!("c_api/memories.in"));
    source
}

fn reference_expr(
    expr: wasmparser::ConstExpr<'_>,
    refs: &mut std::collections::BTreeSet<u32>,
) -> Res<()> {
    for op in expr.get_operators_reader() {
        if let wasmparser::Operator::RefFunc { function_index } = op? {
            refs.insert(function_index);
        }
    }
    Ok(())
}

pub(super) struct Adapter {
    slots: usize,
    references: String,
    globals: bool,
    module: Vec<u8>,
    offsets: Vec<u8>,
    descriptors: String,
    entities: String,
    imports: String,
    functions: String,
}

impl Adapter {
    pub(super) fn new(m: &mut super::Module, bytes: &[u8], module: Vec<u8>) -> Res<Self> {
        m.capi_trace = true;
        let mut offsets = Vec::new();
        let mut ranges = String::new();
        let mut plain = Vec::new();
        let mut exports = Vec::new();
        let mut refs = std::collections::BTreeSet::new();
        let mut exposes_refs = false;
        let mut tables = Vec::new();
        let mut imports = String::new();
        let mut global_slots = Vec::new();
        let mut memory_slots = Vec::new();
        let mut table_slots = Vec::new();
        let mut tag_slots = Vec::new();
        let mut tag_arities = Vec::new();
        // Resource operations use slot zero even in modules with no
        // callable exports. Include every signature crossing the C ABI.
        let mut slots = 1;
        let mut slot = 0;
        let mut function = 0;
        let mut function_slots = Vec::new();
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::TypeSection(types) => {
                    for group in types {
                        let group = group?;
                        let single = group.types().len() == 1;
                        for ty in group.types() {
                            plain.push(
                                single
                                    && ty.is_final
                                    && ty.supertype_idxs.is_empty()
                                    && !ty.composite_type.shared
                                    && matches!(
                                        ty.composite_type.inner,
                                        wasmparser::CompositeInnerType::Func(_)
                                    ),
                            );
                        }
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    // Keep the original byte offsets even for deduplicated
                    // bodies. Program counters exclude fp16 padding bytes.
                    let start = offsets.len();
                    let base = u32::try_from(body.range().start)?;
                    for entry in body.get_operators_reader()?.into_iter_with_offsets() {
                        let (_, pos) = entry?;
                        if !super::half_lower::padding(&m.half, pos) {
                            offsets.extend_from_slice(&u32::try_from(pos)?.to_le_bytes());
                        }
                    }
                    writeln!(ranges, "({base},{start},{}),", offsets.len())?;
                }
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
                                function_slots.push(slot);
                                function += 1;
                                (0, 0, params, results)
                            }
                            TypeRef::Global(g) => {
                                flags = u8::from(g.shared);
                                let local = g.mutable && matches!(g.content_type, ValType::Ref(_));
                                global_slots.push((slot, local));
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
                        slots = slots.max(params.len()).max(results.len());
                        exposes_refs |= params.contains(&ValType::FUNCREF)
                            || results.contains(&ValType::FUNCREF);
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
                        let table = table?;
                        if let wasmparser::TableInit::Expr(expr) = table.init {
                            reference_expr(expr, &mut refs)?;
                        }
                        tables.push(table.ty);
                    }
                }
                Payload::GlobalSection(section) => {
                    for global in section {
                        reference_expr(global?.init_expr, &mut refs)?;
                    }
                }
                Payload::ElementSection(section) => {
                    for element in section {
                        match element?.items {
                            wasmparser::ElementItems::Functions(items) => {
                                for item in items {
                                    refs.insert(item?);
                                }
                            }
                            wasmparser::ElementItems::Expressions(_, items) => {
                                for expr in items {
                                    reference_expr(expr?, &mut refs)?;
                                }
                            }
                        }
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
        let mut functions = String::new();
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
                ExternalKind::Func => {
                    refs.remove(&export.index);
                    (0, format!("Function({index})"), Some(m.sig(export.index)))
                }
                ExternalKind::Global => {
                    let ty = m.global_types[index];
                    value = value_kind(ty.content_type)?;
                    if m.capi_globals != 0
                        && index >= m.capi_globals
                        && !matches!(ty.content_type, ValType::Ref(_))
                    {
                        m.capi_global_exports.push(index);
                    }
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
                    if m.capi_tables != 0 && index >= m.capi_tables && !shared {
                        m.capi_table_exports.push((index, value == 129));
                    }
                    (2, format!("Table({index},{shared})"), None)
                }
                ExternalKind::Memory => {
                    let ty = m.memories[index];
                    min = ty.initial;
                    max = ty.maximum;
                    shared = ty.shared;
                    wide = ty.memory64;
                    page = ty.page_size_log2();
                    if m.capi_memories != 0 && index >= m.capi_memories {
                        m.capi_memory_exports.push((index, shared));
                    }
                    (3, format!("Memory({index},{wide},{shared})"), None)
                }
                ExternalKind::Tag => (4, "Tag".into(), Some(&m.types[m.tags[index] as usize])),
                _ => return Err("unsupported C export kind".into()),
            };
            let (params, results) =
                signature.map_or((&[][..], &[][..]), |ty| (ty.params(), ty.results()));
            let p = params.len();
            let r = results.len();
            slots = slots.max(p).max(r);
            exposes_refs |= value == 129
                || params.contains(&ValType::FUNCREF)
                || results.contains(&ValType::FUNCREF);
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
        let mut references = String::from("static const igata_signature_t igata_ref_types[]={\n");
        let mut ids = String::new();
        if exposes_refs {
            // ref.func requires a declaration. Element segments, globals and
            // table initializers can expose private functions to the caller.
            let mut seen = std::collections::BTreeMap::new();
            for id in refs {
                let ty = m.sig(id);
                let key = m.canonical(m.funcs[id as usize]);
                let entry = if let Some(&entry) = seen.get(&key) {
                    entry
                } else {
                    let (Ok(args), Ok(results)) = (types(ty.params()), types(ty.results())) else {
                        continue;
                    };
                    slots = slots.max(ty.params().len()).max(ty.results().len());
                    let entry = seen.len();
                    seen.insert(key, entry);
                    writeln!(
                        references,
                        "    {{NULL,0,{args},{},{results},{}}},",
                        ty.params().len(),
                        ty.results().len()
                    )?;
                    entry
                };
                writeln!(ids, "    {{{id}u,{entry}u}},")?;
                writeln!(resources, "Resource::Function({id}),")?;
                m.capi_refs.push(id);
            }
        }
        references.push_str(
            "    {NULL,0,NULL,0,NULL,0}};\nstatic const igata_ref_slot_t igata_ref_slots[]={\n",
        );
        references.push_str(&ids);
        references.push_str("    {UINT32_MAX,0}};\n");
        references.push_str("static const igata_signature_t igata_callbacks[]={\n");
        if exposes_refs {
            let mut seen = std::collections::BTreeSet::new();
            for (i, eligible) in plain.into_iter().enumerate() {
                if !eligible || m.private.contains(&i) || !seen.insert(m.canonical(i as u32)) {
                    continue;
                }
                let ty = &m.types[i];
                let (Ok(args), Ok(results)) = (types(ty.params()), types(ty.results())) else {
                    continue;
                };
                slots = slots.max(ty.params().len()).max(ty.results().len());
                m.capi_native.push(i as u32);
                m.wide |=
                    ty.params().contains(&ValType::V128) || ty.results().contains(&ValType::V128);
                writeln!(
                    references,
                    "    {{NULL,0,{args},{},{results},{}}},",
                    ty.params().len(),
                    ty.results().len()
                )?;
            }
        }
        references.push_str("    {NULL,0,NULL,0,NULL,0}};\n");
        let sigs: Vec<_> = m.capi_native.iter().map(|&t| m.canonical(t)).collect();
        writeln!(functions, "static DYNAMIC_SIGS:&[usize]=&{sigs:?};")?;
        writeln!(functions, "const ABI_SLOTS:usize={slots};")?;
        writeln!(
            functions,
            "static FUNCTION_SLOTS:&[u32]=&{function_slots:?};"
        )?;
        writeln!(
            functions,
            "static GLOBAL_SLOTS:&[(usize,bool)]=&{global_slots:?};"
        )?;
        writeln!(functions, "static MEMORY_SLOTS:&[usize]=&{memory_slots:?};")?;
        for &ty in &m.tags[tag_arities.len()..] {
            tag_arities.push(m.types[ty as usize].params().len());
        }
        writeln!(functions, "static TAG_ARITIES:&[usize]=&{tag_arities:?};")?;
        writeln!(functions, "static TAG_SLOTS:&[usize]=&{tag_slots:?};")?;
        writeln!(functions, "static TABLE_SLOTS:&[usize]=&{table_slots:?};")?;
        // The host backing is lock-protected even for ordinary private
        // memories. Keep the original declaration in the C descriptors.
        for mem in &mut m.memories[..m.capi_memories] {
            mem.shared = true;
        }
        // Exported definitions can be imported by another instance of
        // the same archive. Never emit private slices into aliased storage.
        m.capi_table_exports.sort_unstable();
        m.capi_table_exports.dedup();
        m.capi_memory_exports.sort_unstable();
        m.capi_memory_exports.dedup();
        for &(index, _) in &m.capi_memory_exports {
            m.memories[index].shared = true;
        }
        m.capi_global_exports.sort_unstable();
        m.capi_global_exports.dedup();
        functions.push_str(if m.capi_global_exports.is_empty() {
            "fn linked_global(_: &Runtime, _: usize) -> Option<CellHandle> { None }\n"
        } else {
            "fn linked_global(rt: &Runtime, i: usize) -> Option<CellHandle> { rt.bound_global(i).cloned() }\n"
        });
        functions.push_str(&resources);
        functions.push_str("];\n");
        writeln!(
            functions,
            "const TRACE_FIRST:usize={function};\nstatic TRACE_BODIES:&[(u32,usize,usize)]=&[{ranges}];"
        )?;
        Ok(Self {
            offsets,
            slots,
            references,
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
            offsets,
            slots,
            references,
            globals,
            module,
            descriptors,
            entities,
            imports,
            functions,
        } = self;
        let dir = out.join("capi");
        files.put(&dir.join("offsets.bin"), offsets)?;
        files.put(&dir.join("module.wasm"), module)?;
        files.put(&dir.join("wasm.h"), include_str!("c_api/wasm.h"))?;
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
                .replace("/* slots */", &slots.to_string())
                .replace("/* signatures */", &descriptors)
                .replace("/* references */", &references)
                .replace("/* imports */", &imports)
                .replace("/* entities */", &entities)
                .replace("/* resources */", include_str!("c_api/resources.h"))
                .replace("/* callbacks */", include_str!("c_api/callbacks.h"))
                .replace("/* frames */", include_str!("c_api/frames.h"))
                .replace("/* module */", include_str!("c_api/module.h"))
                .replace("/* types */", include_str!("c_api/types.h"))
                .replace("/* foreign */", include_str!("c_api/foreign.h"))
                .replace("/* exceptions */", include_str!("c_api/exceptions.h")),
        )?;
        files.put(&dir.join("igata.hpp"), include_str!("c_api/igata.hpp"))?;
        Ok(())
    }
}

// A store token encodes a signature ordinal and the C-owned callback
// slot. Host pointers never enter the guest or the Rust runtime.
pub(super) fn native_callbacks(
    m: &super::Module,
    support: &mut String,
    root: &mut String,
    dynamic: bool,
) -> Res<()> {
    let signatures: Vec<_> = m.capi_native.iter().map(|&t| m.canonical(t)).collect();
    writeln!(
        support,
        "#[inline]pub fn callback_type(id:usize)->Option<usize>{{
            let raw=id as u64;
            if raw>>59!=7{{return None;}}
            Some(((raw>>32)&0x7ff_ffff) as usize)
        }}
        const CALLBACK_SIGS:&[usize]=&{signatures:?};
        #[inline]pub fn function_signature(rt:&Runtime,id:usize)->Option<usize>{{
            if let Some(i)=callback_type(id){{return CALLBACK_SIGS.get(i).copied()}}
            base_signature(rt,id)
        }}"
    )?;
    if dynamic {
        *support = support.replace(
            "pub use dynamic::function_signature;",
            "use dynamic::function_signature as base_signature;",
        );
        *root = root.replace(
            "let (params, results, slots) = match dynamic::layout(rt, id)? {",
            "if let Some(i)=callback_type(id){return CALLBACKS.get(i).copied().ok_or(Trap::InvalidReference)}
             let (params, results, slots) = match dynamic::layout(rt, id)? {",
        );
    } else {
        *support = support.replace(
            "pub fn function_signature(_: &Runtime,i:usize)",
            "fn base_signature(_: &Runtime,i:usize)",
        );
        *root = root.replace(
            "{Ok(&FUNCS[id])}",
            "{if let Some(i)=callback_type(id){return CALLBACKS.get(i).ok_or(Trap::InvalidReference)}Ok(&FUNCS[id])}",
        );
    }
    root.push_str("static CALLBACKS:&[Func]=&[\n");
    for &i in &m.capi_native {
        let ty = &m.types[i as usize];
        let p = ty.params().len();
        let r = ty.results().len();
        writeln!(
            root,
            "Func{{vector_params:&[],vectors:&[],vector_abi:false,params:{p},results:{r},slots:{},code:None,import:Some((\"igata.callback\",\"\"))}},",
            p.max(r)
        )?;
    }
    root.push_str("];\n");
    Ok(())
}
