//! Ahead-of-time loader for position-independent Wasm libraries.
//!
//! All dependencies come from a caller-supplied set of binaries. The loader
//! never opens a file named by a guest or executes guest code at link time.
use crate::Res;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use wasm_encoder::reencode::{Reencode, RoundtripReencoder};
use wasmparser::{
    Dylink0Subsection as Sub, ExternalKind as Kind, FuncType, GlobalType, Import, KnownCustom,
    Parser, Payload, RefType, SymbolFlags as Flags, TypeRef, ValType, Validator, WasmFeatures,
};

/// Space below the libraries for the downward-growing stack and after them
/// for an initial heap. The first table entry is always the null function.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub stack_bytes: u64,
    pub heap_bytes: u64,
    pub spare_table_entries: u64,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            stack_bytes: 65536,
            heap_bytes: 0,
            spare_table_entries: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Allocation {
    pub memory_base: u64,
    pub table_base: u64,
    /// Byte offset within one agent's TLS block.
    pub tls_offset: Option<u64>,
}

/// A closed core module and its load map in dependency initialization order.
#[derive(Debug)]
pub struct Image {
    pub wasm: Vec<u8>,
    pub libraries: Vec<(String, Allocation)>,
    pub heap_base: u64,
    pub tls_base: u64,
    pub tls_bytes: u64,
    pub tls_alignment: u64,
}

/// Resolve the root and its transitive `dylink.0` dependencies. Each selected
/// module must import its memory and function table if it uses those resources.
pub fn link(root: &str, libraries: &[(&str, &[u8])], layout: Layout) -> Result<Image, String> {
    build(root, libraries, layout).map_err(|e| e.to_string())
}

#[derive(Default)]
struct Library<'a> {
    name: &'a str,
    bytes: &'a [u8],
    needs: Vec<&'a str>,
    paths: Vec<&'a str>,
    arch: Option<bool>,
    size: (u32, u32),
    alignment: (u32, u32),
    weak: BTreeSet<(&'a str, &'a str)>,
    flags: BTreeMap<&'a str, Flags>,
    types: Vec<FuncType>,
    funcs: Vec<u32>,
    imported_funcs: Vec<&'a str>,
    imported_globals: Vec<&'a str>,
    globals: Vec<GlobalType>,
    constants: BTreeMap<u32, u64>,
    imports: Vec<Import<'a>>,
    exports: BTreeMap<&'a str, (Kind, u32)>,
    start: Option<u32>,
    at: Allocation,
}

impl<'a> Library<'a> {
    fn parse(name: &'a str, bytes: &'a [u8]) -> Res<Self> {
        if !Parser::is_core_wasm(bytes) {
            return Err("expected a core library".into());
        }
        Validator::new_with_features(WasmFeatures::all()).validate_all(bytes)?;
        let mut lib = Self {
            name,
            bytes,
            ..Self::default()
        };
        let mut seen = false;
        for part in Parser::new(0).parse_all(bytes) {
            match part? {
                Payload::Version { .. } => {}
                Payload::CustomSection(s) if s.name() == "dylink.0" => {
                    if seen {
                        return Err("duplicate dylink.0 section".into());
                    }
                    seen = true;
                    let KnownCustom::Dylink0(reader) = s.as_known() else {
                        return Err("invalid dylink.0 section".into());
                    };
                    let mut sections = BTreeSet::new();
                    for sub in reader {
                        let sub = sub?;
                        let key = match sub {
                            Sub::MemInfo(m) => {
                                lib.size = (m.memory_size, m.table_size);
                                lib.alignment = (m.memory_alignment, m.table_alignment);
                                1
                            }
                            Sub::Needed(v) => {
                                lib.needs = v;
                                2
                            }
                            Sub::ExportInfo(v) => {
                                for symbol in v {
                                    if lib.flags.insert(symbol.name, symbol.flags).is_some() {
                                        return Err("duplicate export metadata".into());
                                    }
                                }
                                3
                            }
                            Sub::ImportInfo(v) => {
                                for symbol in v {
                                    if symbol.flags.contains(Flags::BINDING_WEAK) {
                                        lib.weak.insert((symbol.module, symbol.field));
                                    }
                                }
                                4
                            }
                            Sub::RuntimePath(v) => {
                                lib.paths = v;
                                5
                            }
                            Sub::TargetArch(arch) => {
                                lib.arch = Some(match arch {
                                    "wasm32" => false,
                                    "wasm64" => true,
                                    _ => return Err("unknown target architecture".into()),
                                });
                                6
                            }
                            Sub::Unknown { .. } => continue,
                        };
                        if !matches!(key, 3 | 4) && !sections.insert(key) {
                            return Err("duplicate dylink.0 subsection".into());
                        }
                    }
                }
                _ if !seen => return Err("expected dylink.0 as the first section".into()),
                Payload::TypeSection(s) => {
                    lib.types = s.into_iter_err_on_gc_types().collect::<Result<_, _>>()?;
                }
                Payload::ImportSection(s) => {
                    for item in s.into_imports() {
                        let item = item?;
                        match item.ty {
                            TypeRef::Func(i) => {
                                lib.funcs.push(i);
                                lib.imported_funcs.push(item.name);
                            }
                            TypeRef::Global(g) => {
                                lib.globals.push(g);
                                lib.imported_globals.push(item.name);
                            }
                            TypeRef::Memory(m) if item.module == "env" && item.name == "memory" => {
                                if m.page_size_log2() != 16 {
                                    return Err("incompatible page size".into());
                                }
                            }
                            TypeRef::Table(t)
                                if item.module == "env"
                                    && item.name == "__indirect_function_table"
                                    && t.element_type == RefType::FUNCREF
                                    && !t.shared => {}
                            _ => {
                                return Err(format!(
                                    "unsupported library import {}.{}",
                                    item.module, item.name
                                )
                                .into());
                            }
                        }
                        lib.imports.push(item);
                    }
                }
                Payload::FunctionSection(s) => {
                    for ty in s {
                        lib.funcs.push(ty?);
                    }
                }
                Payload::GlobalSection(s) => {
                    for g in s {
                        use wasmparser::Operator;
                        let g = g?;
                        let mut reader = g.init_expr.get_operators_reader();
                        let literal = match reader.read()? {
                            Operator::I32Const { value } => Some(u64::from(value as u32)),
                            Operator::I64Const { value } => Some(value as u64),
                            _ => None,
                        };
                        if let Some(n) = literal
                            && !g.ty.mutable
                            && matches!(reader.read()?, Operator::End)
                        {
                            lib.constants.insert(lib.globals.len() as u32, n);
                        }
                        lib.globals.push(g.ty);
                    }
                }
                Payload::ExportSection(s) => {
                    for item in s {
                        let e = item?;
                        lib.exports.insert(e.name, (e.kind, e.index));
                    }
                }
                Payload::StartSection { func, .. } => lib.start = Some(func),
                Payload::MemorySection(s) if s.count() != 0 => {
                    return Err("library defines private memory".into());
                }
                Payload::TableSection(s) if s.count() != 0 => {
                    return Err("library defines a private table".into());
                }
                _ => {}
            }
        }
        Ok(lib)
    }

    fn constant(&self, name: &str) -> Res<Option<u64>> {
        match self.exports.get(name) {
            None => Ok(None),
            Some((Kind::Global, i)) if self.constants.contains_key(i) => {
                Ok(Some(self.constants[i]))
            }
            _ => Err(format!("expected an immutable integer constant for {name}").into()),
        }
    }

    fn function(&self, i: u32) -> &FuncType {
        &self.types[self.funcs[i as usize] as usize]
    }

    fn rewrite(&self, imports: wasm_encoder::ImportSection) -> Res<Vec<u8>> {
        let mut out = wasm_encoder::Module::new();
        let mut exports = wasm_encoder::ExportSection::new();
        for (&name, &(kind, index)) in &self.exports {
            exports.export(name, RoundtripReencoder.export_kind(kind)?, index);
        }
        if let Some(start) = self.start {
            if self.exports.contains_key(START) {
                return Err("reserved initializer name".into());
            }
            exports.export(START, wasm_encoder::ExportKind::Func, start);
        }
        let mut emitted = false;
        for p in Parser::new(0).parse_all(self.bytes) {
            match p? {
                Payload::CustomSection(_) => {}
                Payload::ImportSection(_) => {
                    out.section(&imports);
                }
                Payload::ExportSection(_) | Payload::StartSection { .. } => {
                    if !emitted {
                        out.section(&exports);
                        emitted = true;
                    }
                }
                other => {
                    if let Some((id, range)) = other.as_section() {
                        out.section(&wasm_encoder::RawSection {
                            id,
                            data: &self.bytes[range.start as usize..range.end as usize],
                        });
                    }
                }
            }
        }
        Ok(out.finish())
    }
}

const START: &str = "__igata_dylink_start";
type Sources<'a> = BTreeMap<&'a str, &'a [u8]>;

fn dependencies<'a>(root: &str, sources: &Sources<'a>) -> Res<Vec<Library<'a>>> {
    let mut done = Vec::new();
    let mut pending = vec![(root, None)];
    let mut seen = BTreeSet::new();
    while let Some((requested, finish)) = pending.pop() {
        if let Some(lib) = finish {
            done.push(lib);
            continue;
        }
        let (&name, &bytes) = sources
            .get_key_value(requested)
            .ok_or_else(|| format!("missing library {requested}"))?;
        if !seen.insert(name) {
            continue;
        }
        let lib = Library::parse(name, bytes)?;
        let mut needs = vec![];
        for &need in &lib.needs {
            let path = if need.contains('/') {
                None
            } else {
                lib.paths.iter().find_map(|dir| {
                    let origin = name.rsplit_once('/').map_or(".", |(dir, _)| dir);
                    let dir = dir.replace("${ORIGIN}", origin).replace("$ORIGIN", origin);
                    let key = format!("{}/{need}", dir.trim_end_matches('/'));
                    let key = key.strip_prefix("./").unwrap_or(&key);
                    sources.get_key_value(key).map(|(&n, _)| n)
                })
            };
            needs.push(path.unwrap_or(need));
        }
        pending.push((name, Some(lib)));
        pending.extend(needs.into_iter().rev().map(|n| (n, None)));
    }
    Ok(done)
}

#[derive(Default)]
struct Bounds {
    wide: Option<bool>,
    shared: Option<bool>,
    minimum: u64,
    maximum: Option<u64>,
}

impl Bounds {
    fn add(&mut self, wide: bool, shared: bool, min: u64, max: Option<u64>) -> Res<()> {
        if self.wide.is_some_and(|v| v != wide) || self.shared.is_some_and(|v| v != shared) {
            return Err("incompatible resource width or sharing".into());
        }
        self.wide = Some(wide);
        self.shared = Some(shared);
        self.minimum = self.minimum.max(min);
        if let Some(max) = max {
            self.maximum = Some(self.maximum.unwrap_or(max).min(max));
        }
        Ok(())
    }
    fn limits(&self, required: u64) -> Res<String> {
        let initial = self.minimum.max(required);
        if self.maximum.is_some_and(|n| n < initial) {
            return Err("linked layout exceeds resource maximum".into());
        }
        Ok(format!(
            "{}{} {} {}",
            if self.wide == Some(true) { "i64 " } else { "" },
            initial,
            self.maximum.map(|n| n.to_string()).unwrap_or_default(),
            if self.shared == Some(true) {
                "shared"
            } else {
                ""
            }
        ))
    }
    fn word(&self) -> &'static str {
        if self.wide == Some(true) {
            "i64"
        } else {
            "i32"
        }
    }
}

fn reserve(at: &mut u64, size: u64, align: u32) -> Res<u64> {
    let mask = 1u64.checked_shl(align).ok_or("invalid library alignment")? - 1;
    let base = at.checked_add(mask).ok_or("alignment overflow")? & !mask;
    *at = base.checked_add(size).ok_or("layout overflow")?;
    Ok(base)
}

fn quote(name: &str) -> String {
    let mut out = String::from("\"");
    for byte in name.bytes() {
        write!(out, "\\{byte:02x}").unwrap();
    }
    out.push('"');
    out
}

fn sig(ty: &FuncType) -> String {
    let mut s = String::new();
    for ty in ty.params() {
        write!(s, " (param {ty})").unwrap();
    }
    for ty in ty.results() {
        write!(s, " (result {ty})").unwrap();
    }
    s
}

fn global(g: GlobalType) -> String {
    let value = g.content_type;
    let mutable = if g.mutable { "mut " } else { "" };
    if g.shared {
        format!("(shared {mutable}{value})")
    } else if g.mutable {
        format!("(mut {value})")
    } else {
        value.to_string()
    }
}

#[derive(Default)]
struct Loader {
    memory: Bounds,
    table: Bounds,
    next_slot: u64,
    slots: BTreeMap<(usize, u32), u64>,
    env: String,
    imports: String,
    bindings: BTreeMap<(usize, String), usize>,
    elements: String,
    fixups: String,
    tls_fixups: String,
    exports: String,
}

impl Loader {
    fn require(&mut self, id: usize, name: &str, keyword: &str, ty: &str) -> Res<usize> {
        let key = (id, name.to_owned());
        if let Some(&slot) = self.bindings.get(&key) {
            return Ok(slot);
        }
        let slot = self.bindings.len();
        self.bindings.insert(key, slot);
        writeln!(
            self.imports,
            "(import \"m{id}\" {} ({keyword} $r{slot} {ty}))",
            quote(name)
        )?;
        Ok(slot)
    }
    fn slot(&mut self, id: usize, lib: &Library<'_>, name: &str, function: u32) -> Res<u64> {
        if let Some(&slot) = self.slots.get(&(id, function)) {
            return Ok(slot);
        }
        let slot = reserve(&mut self.next_slot, 1, 0)?;
        self.slots.insert((id, function), slot);
        let reference = self.require(id, name, "func", &sig(lib.function(function)))?;
        writeln!(
            self.elements,
            "(elem (table $table) ({}.const {slot}) func $r{reference})",
            self.table.word()
        )?;
        Ok(slot)
    }

    fn bind(
        &mut self,
        libs: &[Library<'_>],
        id: usize,
        ordinal: usize,
        import: &Import<'_>,
        symbols: &BTreeMap<&str, usize>,
    ) -> Res<(String, String)> {
        let lib = &libs[id];
        let name = import.name;
        let field = format!("slot_{id}_{ordinal}");
        let local = lib
            .flags
            .get(name)
            .is_some_and(|f| f.intersects(Flags::BINDING_LOCAL | Flags::VISIBILITY_HIDDEN));
        let target = if local && lib.exports.contains_key(name) {
            Some(id)
        } else {
            symbols.get(name).copied()
        };
        let weak = lib.weak.contains(&(import.module, name));
        let word = self.memory.word();
        let table_word = self.table.word();
        match (import.module, import.ty) {
            ("env", TypeRef::Memory(_) | TypeRef::Table(_)) => {
                return Ok(("env".into(), name.into()));
            }
            ("env", TypeRef::Global(_)) if matches!(name, "__stack_pointer" | "__heap_base") => {
                return Ok(("env".into(), name.into()));
            }
            ("env", TypeRef::Global(g))
                if matches!(name, "__memory_base" | "__table_base" | "__table_base32") =>
            {
                // LLVM 18 uses a 32-bit table even in a memory64 DSO.
                // Address calculations consume the wide base while active
                // element segments use the explicit 32-bit view.
                let (ty, base) = match name {
                    "__memory_base" => (word, lib.at.memory_base),
                    "__table_base32" => ("i32", lib.at.table_base),
                    _ if g.content_type == ValType::I64 => ("i64", lib.at.table_base),
                    _ => (table_word, lib.at.table_base),
                };
                if ty == "i32" && base > u64::from(u32::MAX) {
                    return Err("library base exceeds 32 bits".into());
                }
                writeln!(
                    self.env,
                    "(global (export \"{field}\") {ty} ({ty}.const {base}))"
                )?;
            }
            ("env", TypeRef::Func(ty)) => {
                let expected = &lib.types[ty as usize];
                let Some(provider) = target else {
                    if !weak {
                        return Err(format!("missing function {name}").into());
                    }
                    writeln!(
                        self.env,
                        "(func (export \"{field}\") {} unreachable)",
                        sig(expected)
                    )?;
                    return Ok(("env".into(), field));
                };
                let source = &libs[provider];
                let (Kind::Func, function) = source.exports[name] else {
                    return Err("expected a function symbol".into());
                };
                if source.function(function) != expected {
                    return Err(format!("signature mismatch for {name}").into());
                }
                if provider < id {
                    return Ok((format!("m{provider}"), name.into()));
                }
                // Forward and cyclic calls dispatch through the final function
                // address. All slots are populated before initializers run.
                let slot = self.slot(provider, source, name, function)?;
                let signature = sig(expected);
                write!(self.env, "(func (export \"{field}\") {signature}")?;
                for i in 0..expected.params().len() {
                    write!(self.env, " local.get {i}")?;
                }
                writeln!(
                    self.env,
                    " {table_word}.const {slot} call_indirect {signature})"
                )?;
            }
            ("GOT.mem" | "GOT.func", TypeRef::Global(g)) => {
                if !g.mutable || g.shared || !matches!(g.content_type, ValType::I32 | ValType::I64)
                {
                    return Err("GOT entries require mutable integer globals".into());
                }
                let ty = g.content_type;
                let mut value = 0;
                if let Some(provider) = target {
                    let source = &libs[provider];
                    let flags = source.flags.get(name).copied().unwrap_or_else(Flags::empty);
                    if flags.contains(Flags::TLS)
                        && (flags.contains(Flags::ABSOLUTE) || import.module != "GOT.mem")
                    {
                        return Err("invalid TLS symbol kind".into());
                    }
                    match (import.module, source.exports[name]) {
                        ("GOT.func", (Kind::Func, function)) => {
                            value = self.slot(provider, source, name, function)?;
                        }
                        ("GOT.mem", (Kind::Global, i)) => {
                            let actual = source.globals[i as usize];
                            if actual.mutable
                                || actual.shared
                                || actual.content_type != ty
                                || ty.to_string() != word
                            {
                                return Err("incompatible data address".into());
                            }
                            let base = if flags.contains(Flags::ABSOLUTE) {
                                0
                            } else {
                                source.at.memory_base
                            };
                            let reference =
                                self.require(provider, name, "global", &ty.to_string())?;
                            writeln!(
                                self.imports,
                                "(import \"env\" \"{field}\" (global $got_{field} (mut {ty})))"
                            )?;
                            if flags.contains(Flags::TLS) {
                                let offset = source
                                    .at
                                    .tls_offset
                                    .ok_or("TLS symbol lacks size metadata")?;
                                writeln!(
                                    self.tls_fixups,
                                    "local.get 0 {ty}.const {offset} {ty}.add global.get $r{reference} {ty}.add global.set $got_{field}"
                                )?;
                            } else {
                                writeln!(
                                    self.fixups,
                                    "global.get $r{reference} {ty}.const {base} {ty}.add global.set $got_{field}"
                                )?;
                            }
                        }
                        _ => return Err(format!("wrong symbol kind for {name}").into()),
                    }
                } else if !weak {
                    return Err(format!("unresolved GOT symbol {name}").into());
                }
                writeln!(
                    self.env,
                    "(global (export \"{field}\") (mut {ty}) ({ty}.const {value}))"
                )?;
            }
            _ => return Err(format!("unresolved import {}.{name}", import.module).into()),
        }
        Ok(("env".into(), field))
    }
}

fn build(root: &str, libraries: &[(&str, &[u8])], layout: Layout) -> Res<Image> {
    let mut sources = Sources::new();
    for &(name, bytes) in libraries {
        if sources.insert(name, bytes).is_some() {
            return Err("duplicate library name".into());
        }
    }
    let mut libs = dependencies(root, &sources)?;
    let mut loader = Loader {
        next_slot: 1,
        ..Loader::default()
    };
    let mut stack = layout.stack_bytes;
    reserve(&mut stack, 0, 4)?;
    let mut address = stack;
    let mut tls_bytes = 0;
    let mut tls_alignment = 1;
    for lib in &mut libs {
        if let Some(size) = lib.constant("__tls_size")?
            && size != 0
        {
            let align = lib.constant("__tls_align")?.unwrap_or(1);
            if !align.is_power_of_two() {
                return Err("invalid TLS alignment".into());
            }
            tls_alignment = tls_alignment.max(align);
            lib.at.tls_offset = Some(reserve(&mut tls_bytes, size, align.trailing_zeros())?);
        }
        lib.at.memory_base = reserve(&mut address, u64::from(lib.size.0), lib.alignment.0)?;
        lib.at.table_base = reserve(
            &mut loader.next_slot,
            u64::from(lib.size.1),
            lib.alignment.1,
        )?;
        if let Some(wide) = lib.arch
            && loader.memory.wide.replace(wide).is_some_and(|w| w != wide)
        {
            return Err("mixed target architectures".into());
        }
        for import in &lib.imports {
            match import.ty {
                TypeRef::Memory(m) => loader
                    .memory
                    .add(m.memory64, m.shared, m.initial, m.maximum)?,
                TypeRef::Table(t) => loader
                    .table
                    .add(t.table64, t.shared, t.initial, t.maximum)?,
                _ => {}
            }
        }
    }
    let tls_base = reserve(&mut address, tls_bytes, tls_alignment.trailing_zeros())?;
    let heap_base = reserve(&mut address, layout.heap_bytes, 4)?;
    let word = loader.memory.word();
    if word == "i32" && (address > 1u64 << 32 || heap_base >= 1u64 << 32) {
        return Err("memory32 layout overflow".into());
    }
    let memory = loader.memory.limits(address.div_ceil(65536))?;
    let root_id = libs.len() - 1;
    let mut symbols = BTreeMap::new();
    // Root exports take precedence. Strong definitions displace weak ones.
    for weak in [false, true] {
        for id in std::iter::once(root_id).chain(0..root_id) {
            let lib = &libs[id];
            for (&name, &(kind, index)) in &lib.exports {
                // Re-exporting the imported field under its original name
                // must not turn the import into a self-recursive trampoline.
                if matches!(kind, Kind::Func)
                    && lib.imported_funcs.get(index as usize) == Some(&name)
                    || matches!(kind, Kind::Global)
                        && lib.imported_globals.get(index as usize) == Some(&name)
                {
                    continue;
                }
                let flags = lib.flags.get(name).copied().unwrap_or_else(Flags::empty);
                if flags.contains(Flags::BINDING_WEAK) == weak
                    && !flags.intersects(Flags::BINDING_LOCAL | Flags::VISIBILITY_HIDDEN)
                {
                    symbols.entry(name).or_insert(id);
                }
            }
        }
    }
    let mut modules = Vec::new();
    for (id, lib) in libs.iter().enumerate() {
        let mut imports = wasm_encoder::ImportSection::new();
        for (i, import) in lib.imports.iter().enumerate() {
            let (module, field) = loader.bind(&libs, id, i, import, &symbols)?;
            imports.import(&module, &field, RoundtripReencoder.entity_type(import.ty)?);
        }
        modules.push((format!("m{id}"), lib.rewrite(imports)?));
    }
    reserve(&mut loader.next_slot, layout.spare_table_entries, 0)?;
    if loader.table.word() == "i32" && loader.next_slot > u64::from(u32::MAX) {
        return Err("table32 layout overflow".into());
    }
    let table = loader.table.limits(loader.next_slot)?;
    let env = wat::parse_str(format!(
        r#"(module
        (memory (export "memory") {memory})
        (table (export "__indirect_function_table") {table} funcref)
        (global (export "__stack_pointer") (mut {word}) ({word}.const {stack}))
        (global (export "__heap_base") {word} ({word}.const {heap_base}))
        {})"#,
        loader.env
    ))?;
    let main = &libs[root_id];
    for (&symbol, &(kind, index)) in &main.exports {
        let name = quote(symbol);
        let (keyword, ty) = match kind {
            Kind::Func => ("func", sig(main.function(index))),
            Kind::Global => ("global", global(main.globals[index as usize])),
            Kind::Memory => {
                writeln!(loader.exports, "(export {name} (memory $memory))")?;
                continue;
            }
            Kind::Table => {
                writeln!(loader.exports, "(export {name} (table $table))")?;
                continue;
            }
            _ => return Err("unsupported dynamic export".into()),
        };
        let reference = loader.require(root_id, symbol, keyword, &ty)?;
        writeln!(loader.exports, "(export {name} ({keyword} $r{reference}))")?;
    }
    let agent = tls_bytes != 0 && loader.memory.shared == Some(true);
    if tls_bytes != 0 {
        if !agent {
            return Err("per-thread TLS requires shared memory".into());
        }
        let mut init = String::new();
        for (id, lib) in libs.iter().enumerate() {
            let Some(offset) = lib.at.tls_offset else {
                continue;
            };
            let Some(&(Kind::Func, i)) = lib.exports.get("__wasm_init_tls") else {
                return Err("missing __wasm_init_tls".into());
            };
            let signature = sig(lib.function(i));
            if signature != format!(" (param {word})") {
                return Err("invalid TLS initializer".into());
            }
            let reference = loader.require(id, "__wasm_init_tls", "func", &signature)?;
            writeln!(
                init,
                "local.get 0 {word}.const {offset} {word}.add call $r{reference}"
            )?;
        }
        // Growth returns the old page count atomically even when multiple
        // agents prepare at once. Round the TLS base independently of the
        // chosen stack size and keep the stack pointer 16-byte aligned.
        let mask = tls_alignment - 1;
        let pages = stack
            .checked_add(mask)
            .and_then(|n| n.checked_add(tls_bytes))
            .ok_or("TLS layout overflow")?
            .div_ceil(65536);
        writeln!(
            loader.imports,
            "(import \"env\" \"__stack_pointer\" (global $sp (mut {word})))"
        )?;
        writeln!(
            loader.exports,
            r#"
            (func $tls (param {word}) {} {init})
            (func (export "__igata_prepare_agent") (local $p {word})
                {word}.const {pages} memory.grow local.tee $p
                {word}.const -1 {word}.eq if unreachable end
                local.get $p {word}.const 16 {word}.shl {word}.const {stack} {word}.add
                local.tee $p global.set $sp
                local.get $p {word}.const {mask} {word}.add
                {word}.const -{tls_alignment} {word}.and call $tls)"#,
            loader.tls_fixups
        )?;
    } else if !loader.tls_fixups.is_empty() {
        return Err("TLS symbol lacks storage".into());
    }
    for entry in ["__wasm_apply_data_relocs", START, "__wasm_call_ctors"] {
        if agent && entry == "__wasm_call_ctors" {
            writeln!(loader.fixups, "{word}.const {tls_base} call $tls")?;
        }
        for (id, lib) in libs.iter().enumerate() {
            let present = if entry == START {
                lib.start.is_some()
            } else {
                lib.exports.contains_key(entry)
            };
            if present {
                if entry != START
                    && !matches!(lib.exports[entry],(Kind::Func,i) if lib.function(i).params().is_empty() && lib.function(i).results().is_empty())
                {
                    return Err(format!("invalid initializer {entry}").into());
                }
                let reference = loader.require(id, entry, "func", "")?;
                writeln!(loader.fixups, "call $r{reference}")?;
            }
        }
    }
    let driver = wat::parse_str(format!(
        r#"(module
        (import "env" "memory" (memory $memory {memory}))
        (import "env" "__indirect_function_table" (table $table {table} funcref))
        {} {} {}
        (func $initialize {})
        (start $initialize))"#,
        loader.imports, loader.elements, loader.exports, loader.fixups
    ))?;
    let mut providers = vec![("env", env.as_slice())];
    providers.extend(
        modules
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
    );
    let mut wasm = crate::component::link_core(&providers, &driver)?;
    if agent {
        use wasm_encoder::{Encode, Section};
        let marker = wasm_encoder::CustomSection {
            name: "igata.dylink.agent".into(),
            data: (&[1u8][..]).into(),
        };
        wasm.push(marker.id());
        marker.encode(&mut wasm);
    }
    Ok(Image {
        wasm,
        libraries: libs
            .into_iter()
            .map(|lib| (lib.name.into(), lib.at))
            .collect(),
        heap_base,
        tls_base,
        tls_bytes,
        tls_alignment,
    })
}
