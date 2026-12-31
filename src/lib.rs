#![cfg_attr(not(feature = "native-simd"), forbid(unsafe_code))]
#![deny(unsafe_code)]
mod binary_draft;
pub mod build;
pub mod c_api;
#[cfg(feature = "components")]
pub mod component;
mod constructors;
mod custom_metadata;
#[cfg(feature = "components")]
pub mod dylink;
mod flex;
mod fold;
mod freeze;
mod function_env;
pub mod gc;
pub mod half;
mod half_lower;
mod half_text;
pub mod legacy_text;
pub use custom_metadata::validate_metadata;
mod initializers;
mod lower;
mod metadata;
mod reflect;
pub use reflect::interface;
mod objects;
mod phase;
mod private;
pub mod rounding;
pub mod runtime;
pub mod simd;
mod string_text;
pub mod stringref;
pub mod strings;
mod type_link;
const STRING_ARRAYS: &[(&str, &str, u32, u8)] = &[];
pub use runtime::*;
pub mod wasi;

use std::{fmt::Write, path::Path};
use wasmparser::*;
type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Default)]
struct Module {
    array_mut: std::collections::BTreeSet<usize>,
    private: std::collections::BTreeSet<usize>,
    arrays: std::collections::BTreeMap<usize, StorageType>,
    constructors: std::collections::BTreeMap<u32, constructors::Constructor>,
    relaxed_dead_code: bool,
    packed_arrays: Vec<(u32, u8)>,
    string_constants: bool,
    half: half_lower::Sites,
    descriptors: Vec<Option<u32>>,
    shared_types: Vec<bool>,
    has_entities: bool,
    global_types: Vec<GlobalType>,
    dylink_agent: bool,
    capi_trace: bool,
    capi_globals: usize,
    capi_global_exports: Vec<usize>,
    capi_memories: usize,
    capi_memory_exports: Vec<(usize, bool)>,
    capi_tables: usize,
    capi_table_exports: Vec<(usize, bool)>,
    capi_refs: Vec<u32>,
    capi_native: Vec<u32>,
    shared_tables: Vec<usize>,
    wide: bool,
    continuations: std::collections::BTreeMap<u32, u32>,
    hot: std::collections::BTreeSet<usize>,
    inline: Vec<Option<usize>>,
    types: Vec<FuncType>,
    tags: Vec<u32>,
    tag_ids: Vec<u32>,
    exceptions: bool,
    fields: Vec<Vec<objects::Field>>,
    object: Vec<bool>,
    parents: Vec<Option<u32>>,
    signatures: Vec<usize>,
    cm_closures: Vec<u8>,
    funcs: Vec<u32>,
    imports: Vec<(String, String)>,
    forwarded: std::collections::BTreeMap<usize, invoke::Target>,
    exact_imports: std::collections::BTreeSet<u32>,
    exports: Vec<(String, u32)>,
    start: Option<u32>,
    init: String,
    memories: Vec<MemoryType>,
    has_table: bool,
    table_init: String,
    imported_table_init: String,
    table_count: usize,
    table64: Vec<bool>,
    table_refs: Vec<RefType>,
    table: (u64, u64),
    data: Vec<u8>,
    has_data: bool,
}
impl Module {
    fn bound_global(&self, index: usize) -> bool {
        index < self.capi_globals || self.capi_global_exports.binary_search(&index).is_ok()
    }
    fn entities(&self) -> bool {
        self.has_entities
    }
    fn table(&mut self, a: TableType) -> Res<()> {
        if a.shared {
            self.shared_tables.push(self.table_count);
        }
        self.table64.push(a.table64);
        self.table_refs.push(a.element_type);
        let max = a
            .maximum
            .unwrap_or(u64::from(u32::MAX))
            .min(u64::from(u32::MAX));
        let min = a.initial.min(u64::from(u32::MAX));
        self.table_count += 1;
        if self.has_table {
            writeln!(self.table_init, "rt.add_table({},{})?;", min, max)?;
            return Ok(());
        }
        self.has_table = true;
        self.table = (min, max);
        Ok(())
    }
    fn sig(&self, i: u32) -> &FuncType {
        &self.types[self.funcs[i as usize] as usize]
    }
    fn canonical(&self, t: u32) -> usize {
        self.signatures[t as usize]
    }
}
type Body<'a> = (FuncToValidate<ValidatorResources>, FunctionBody<'a>);
fn parse(bytes: &[u8]) -> Res<(Module, Vec<Body<'_>>)> {
    parse_profile(bytes, "full", &Default::default())
}
fn core_features() -> WasmFeatures {
    WasmFeatures::WASM2
        | WasmFeatures::EXCEPTIONS
        | WasmFeatures::LEGACY_EXCEPTIONS
        | WasmFeatures::GC
        | WasmFeatures::FUNCTION_REFERENCES
        | WasmFeatures::RELAXED_SIMD
        | WasmFeatures::TAIL_CALL
        | WasmFeatures::MULTI_MEMORY
        | WasmFeatures::STACK_SWITCHING
        | WasmFeatures::SHARED_EVERYTHING_THREADS
        | WasmFeatures::THREADS
        | WasmFeatures::MEMORY64
        | WasmFeatures::EXTENDED_CONST
        | WasmFeatures::WIDE_ARITHMETIC
        | WasmFeatures::CUSTOM_PAGE_SIZES
        | WasmFeatures::MEMORY_CONTROL
        | WasmFeatures::CUSTOM_DESCRIPTORS
        | WasmFeatures::COMPACT_IMPORTS
        | WasmFeatures::ACQUIRE_RELEASE_ATOMICS
        | WasmFeatures::MULTIBYTE_ARRAY_ACCESS
}
fn parse_profile<'a>(
    bytes: &'a [u8],
    profile: &str,
    literals: &string_text::Globals,
) -> Res<(Module, Vec<Body<'a>>)> {
    parse_with_bindings(bytes, profile, literals, false)
}
fn parse_with_bindings<'a>(
    bytes: &'a [u8],
    profile: &str,
    literals: &string_text::Globals,
    positional: bool,
) -> Res<(Module, Vec<Body<'a>>)> {
    let mut features = core_features();
    match profile {
        "" | "full" => {}
        "shared-draft" => {}
        "threads-v1" => {
            features = WasmFeatures::WASM1
                | WasmFeatures::THREADS
                | WasmFeatures::MULTI_VALUE
                | WasmFeatures::MUTABLE_GLOBAL
        }
        "legacy-eh" => {
            'scan: for section in Parser::new(0).parse_all(bytes) {
                if let Payload::CodeSectionEntry(body) = section? {
                    let mut ops = body.get_operators_reader()?;
                    while !ops.eof() {
                        if matches!(
                            ops.read()?,
                            wasmparser::Operator::Try { .. } | wasmparser::Operator::Rethrow { .. }
                        ) {
                            features.remove(
                                WasmFeatures::WIDE_ARITHMETIC | WasmFeatures::COMPACT_IMPORTS,
                            );
                            // EXCEPTIONS also gates tags and throw, shared by both
                            // dialects. Check all typed immediates, including locals,
                            // heap types and unreachable code, on printer output.
                            let printed = wasmprinter::print_bytes(bytes)?;
                            for token in wast::lexer::Lexer::new(&printed).iter(0) {
                                if matches!(
                                    token?.src(&printed),
                                    "try_table"
                                        | "throw_ref"
                                        | "exn"
                                        | "noexn"
                                        | "exnref"
                                        | "nullexnref"
                                ) {
                                    return Err(
                                        "legacy and standard exception handling in one module"
                                            .into(),
                                    );
                                }
                            }
                            break 'scan;
                        }
                    }
                }
            }
        }
        "core3" => features = WasmFeatures::WASM3,
        "scalar" => features.remove(WasmFeatures::SIMD | WasmFeatures::RELAXED_SIMD),
        "deterministic" => features.remove(
            WasmFeatures::FLOATS
                | WasmFeatures::RELAXED_SIMD
                | WasmFeatures::THREADS
                | WasmFeatures::SHARED_EVERYTHING_THREADS
                | WasmFeatures::ACQUIRE_RELEASE_ATOMICS,
        ),
        _ => return Err(format!("unknown Wasm language profile {profile}").into()),
    }
    let mut v = Validator::new_with_features(features);
    let mut m = Module::default();
    let mut tag_names = std::collections::HashMap::new();
    let mut bodies = Vec::new();
    let mut parser = Parser::new(0);
    parser.set_features(*v.features());
    for p in parser.parse_all(bytes) {
        let p = p?;
        match v.payload(&p)? {
            ValidPayload::Func(f, b) => {
                bodies.push((f, b));
                continue;
            }
            ValidPayload::End(types) => {
                let mut seen = std::collections::HashMap::new();
                for i in 0..m.types.len() {
                    let key = types.as_ref().core_type_at_in_module(i as u32);
                    m.signatures.push(*seen.entry(key).or_insert(i));
                }
            }
            _ => {}
        }
        use Payload::*;
        match p {
            CustomSection(c) if c.name() == "igata.dylink.agent" => {
                if m.dylink_agent || c.data() != [1] {
                    return Err("invalid agent initialization marker".into());
                }
                m.dylink_agent = true;
            }
            CustomSection(c) if c.name() == private::SECTION => {
                for id in std::str::from_utf8(c.data())?.split_ascii_whitespace() {
                    m.private
                        .insert(id.split_once(':').map_or(id, |p| p.0).parse()?);
                }
            }
            TypeSection(s) => {
                for group in s {
                    let group = group?;
                    let singleton = group.types().len() == 1;
                    for ty in group.into_types() {
                        m.shared_types.push(ty.composite_type.shared);
                        m.descriptors.push(
                            ty.composite_type
                                .descriptor_idx
                                .and_then(|i| i.as_module_index()),
                        );
                        m.parents
                            .push(ty.supertype_idxs.first().and_then(|i| i.as_module_index()));
                        let mut fields = Vec::new();
                        let f = match ty.composite_type.inner {
                            CompositeInnerType::Func(f) => Some(f),
                            CompositeInnerType::Struct(s) => {
                                fields.extend(s.fields.iter().copied().map(objects::Field::new));
                                None
                            }
                            CompositeInnerType::Array(a) => {
                                m.arrays.insert(m.types.len(), a.0.element_type);
                                if a.0.mutable {
                                    m.array_mut.insert(m.types.len());
                                }
                                if singleton
                                    && ty.is_final
                                    && ty.supertype_idxs.is_empty()
                                    && !ty.composite_type.shared
                                    && a.0.mutable
                                    && matches!(
                                        a.0.element_type,
                                        StorageType::I8 | StorageType::I16
                                    )
                                {
                                    m.packed_arrays.push((
                                        m.types.len() as u32,
                                        if a.0.element_type == StorageType::I8 {
                                            8
                                        } else {
                                            16
                                        },
                                    ));
                                }
                                fields.push(objects::Field::new(a.0));
                                None
                            }
                            CompositeInnerType::Cont(ct) => {
                                let ty =
                                    ct.0.as_module_index()
                                        .ok_or("expected a continuation signature")?;
                                m.continuations.insert(m.types.len() as u32, ty);
                                None
                            }
                        };
                        m.fields.push(fields);
                        m.object.push(
                            f.is_none() && !m.continuations.contains_key(&(m.types.len() as u32)),
                        );
                        m.types.push(f.unwrap_or_else(|| FuncType::new([], [])));
                    }
                }
            }
            ImportSection(s) => {
                for imp in s.into_imports() {
                    let i = imp?;
                    if let TypeRef::Global(g) = i.ty {
                        m.global_types.push(g);
                    }
                    match i.ty {
                        TypeRef::Func(t) | TypeRef::FuncExact(t) => {
                            if matches!(i.ty, TypeRef::FuncExact(_)) {
                                m.exact_imports.insert(m.funcs.len() as u32);
                            }
                            m.imports.push((i.module.into(), i.name.into()));
                            m.funcs.push(t);
                        }
                        TypeRef::Memory(a) => m.memories.push(a),
                        TypeRef::Table(a) => {
                            if !positional && a.element_type.is_nullable() {
                                writeln!(
                                    m.imported_table_init,
                                    "if let Some(size)=host.imported_table_size({:?},{:?})?{{\
                                     let delta=size.checked_sub({}).ok_or(Trap::InvalidArguments)?;\
                                     if delta!=0 && rt.table_grow_at({},u64::MAX,delta)==u64::from(u32::MAX){{\
                                     return Err(Trap::ResourceLimitExceeded)}}}}",
                                    i.module, i.name, a.initial, m.table_count
                                )?;
                            }
                            m.table(a)?;
                        }
                        TypeRef::Global(g) if g.content_type == ValType::V128 => {
                            m.wide = true;
                            writeln!(
                                m.init,
                                "let v=host.global128({:?},{:?})?;rt.high_globals.push((v>>64) as u64);rt.globals.push(v as u64);",
                                i.module, i.name
                            )?;
                        }
                        TypeRef::Global(g)
                            if !positional
                                && i.module == "strings"
                                && !g.mutable
                                && matches!(g.content_type,ValType::Ref(r) if r.heap_type()==HeapType::EXTERN) =>
                        {
                            m.string_constants = true;
                            writeln!(
                                m.init,
                                "rt.high_globals.push(0);rt.globals.push(host.string_constant({:?})?);",
                                i.name
                            )?;
                        }
                        TypeRef::Global(_) => writeln!(
                            m.init,
                            "rt.high_globals.push(0);rt.globals.push(host.global({:?},{:?})?);",
                            i.module, i.name
                        )?,
                        TypeRef::Tag(t) => {
                            m.exceptions = true;
                            let id = if positional {
                                m.tags.len() as u32
                            } else {
                                *tag_names
                                    .entry((i.module, i.name))
                                    .or_insert(m.tags.len() as u32)
                            };
                            if let Some(old) = m.tags.get(id as usize)
                                && m.types[*old as usize] != m.types[t.func_type_idx as usize]
                            {
                                return Err("conflicting tag imports".into());
                            }
                            m.tag_ids.push(id);
                            m.tags.push(t.func_type_idx)
                        }
                    }
                }
            }
            TagSection(s) => {
                m.exceptions = true;
                for tag in s {
                    m.tag_ids.push(m.tags.len() as u32);
                    m.tags.push(tag?.func_type_idx)
                }
            }
            FunctionSection(s) => {
                for t in s {
                    m.funcs.push(t?)
                }
            }
            MemorySection(s) => {
                for a in s {
                    let a = a?;
                    m.memories.push(a)
                }
            }
            TableSection(s) => {
                for a in s {
                    let a = a?;
                    let index = m.table_count;
                    m.table(a.ty)?;
                    if let TableInit::Expr(e) = a.init {
                        let val = initializers::value(&m, e)?;
                        writeln!(
                            m.init,
                            "let value={val};rt.table_fill_at({index},0,value as u64,{})?;",
                            a.ty.initial
                        )?;
                    }
                }
            }
            GlobalSection(s) => {
                let mut literals_run = Vec::new();
                for (ordinal, g) in s.into_iter().enumerate() {
                    let g = g?;
                    if profile == "shared-draft" && g.ty.shared {
                        for op in g.init_expr.get_operators_reader() {
                            if let Operator::GlobalGet { global_index } = op?
                                && !m
                                    .global_types
                                    .get(global_index as usize)
                                    .is_some_and(|g| g.shared)
                            {
                                return Err(
                                    "shared global initializer requires shared global".into()
                                );
                            }
                        }
                    }
                    m.global_types.push(g.ty);
                    m.wide |= g.ty.content_type == ValType::V128;
                    let val = if let Some(lit) = literals.get(&ordinal) {
                        let mut ops = g.init_expr.get_operators_reader();
                        if !matches!(ops.read()?, Operator::RefNull { .. })
                            || !matches!(ops.read()?, Operator::End)
                        {
                            return Err("string literal must be the entire initializer".into());
                        }
                        format!(
                            "stringref::eval(&mut rt,130,0,&{lit:?},&[],STRING_TYPES)?[0] as u128"
                        )
                    } else {
                        initializers::value(&m, g.init_expr)?
                    };
                    if let Some(value) = val.strip_suffix("u128").and_then(|val| val.parse().ok()) {
                        literals_run.push(value);
                        continue;
                    }
                    flush_globals(&mut m.init, &mut literals_run)?;
                    writeln!(
                        m.init,
                        "let value={val};rt.high_globals.push((value>>64) as u64);rt.globals.push(value as u64);"
                    )?;
                }
                flush_globals(&mut m.init, &mut literals_run)?;
            }
            ExportSection(s) => {
                for e in s {
                    let e = e?;
                    if e.kind == ExternalKind::Func {
                        m.exports.push((e.name.into(), e.index))
                    }
                }
            }
            StartSection { func, .. } => m.start = Some(func),
            ElementSection(s) => {
                for (i, e) in s.into_iter().enumerate() {
                    let e = e?;
                    let count = match e.items {
                        ElementItems::Functions(f) => {
                            let items = f.into_iter().collect::<Result<Vec<_>, _>>()?;
                            writeln!(
                                m.init,
                                "rt.elements.push(std::borrow::Cow::Borrowed(&{items:?}));"
                            )?;
                            items.len()
                        }
                        ElementItems::Expressions(element, f) => {
                            let count = f.count() as usize;
                            writeln!(
                                m.init,
                                "let mut segment=Vec::<u64>::new();segment.try_reserve_exact({count}).map_err(|_|Trap::ResourceLimitExceeded)?;"
                            )?;
                            for expr in f {
                                let expr = expr?;
                                if profile == "shared-draft"
                                    && match element.heap_type() {
                                        wasmparser::HeapType::Abstract { shared, .. } => shared,
                                        wasmparser::HeapType::Concrete(i)
                                        | wasmparser::HeapType::Exact(i) => i
                                            .as_module_index()
                                            .is_some_and(|n| m.shared_types[n as usize]),
                                    }
                                {
                                    for op in expr.get_operators_reader() {
                                        if let wasmparser::Operator::GlobalGet { global_index } =
                                            op?
                                            && !m.global_types[global_index as usize].shared
                                        {
                                            return Err(
                                                "shared element requires shared global".into()
                                            );
                                        }
                                    }
                                }
                                let value = initializers::value(&m, expr)?;
                                writeln!(m.init, "segment.push({value} as u64);")?;
                            }
                            writeln!(
                                m.init,
                                "rt.elements.push(std::borrow::Cow::Owned(segment));"
                            )?;
                            count
                        }
                    };
                    match e.kind {
                        ElementKind::Active {
                            offset_expr,
                            table_index,
                        } => writeln!(
                            m.init,
                            "rt.table_init_at({},{i},{} as u64,0,{})?;rt.elements[{i}]=std::borrow::Cow::Borrowed(&[]);",
                            table_index.unwrap_or(0),
                            initializers::value(&m, offset_expr)?,
                            count
                        )?,
                        ElementKind::Declared => {
                            writeln!(m.init, "rt.elements[{i}]=std::borrow::Cow::Borrowed(&[]);")?
                        }
                        _ => {}
                    }
                }
            }
            DataSection(s) => {
                // Pack data in one file. Run adjacent constant initializers in a
                // loop to keep rustc's control-flow graph small on C++ modules.
                m.has_data = true;
                m.init
                    .push_str("let packed: &'static [u8]=include_bytes!(\"data.bin\");\n");
                let mut run = String::new();
                for d in s {
                    let d = d?;
                    let start = m.data.len();
                    m.data.extend_from_slice(d.data);
                    let end = m.data.len();
                    let (mem, offset) = match d.kind {
                        DataKind::Passive => (None, "0u128".to_string()),
                        DataKind::Active {
                            offset_expr,
                            memory_index,
                        } => (Some(memory_index), initializers::value(&m, offset_expr)?),
                    };
                    if let Some(literal) = offset
                        .strip_suffix("u128")
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        writeln!(run, "({start}usize,{end}usize,{mem:?},{literal}u64),")?;
                    } else {
                        flush_data(&mut m.init, &mut run)?;
                        let mem = mem.ok_or("dynamic passive segment")?;
                        writeln!(
                            m.init,
                            "{{let i=rt.data.len();rt.data.push(&packed[{start}..{end}]);rt.init_at({mem},i,{offset} as u64,0,{})?;rt.data[i]=&[];}}",
                            d.data.len()
                        )?;
                    }
                }
                flush_data(&mut m.init, &mut run)?;
            }
            _ => {}
        }
    }
    for t in &m.funcs {
        let sig = &m.types[*t as usize];
        if sig.params().contains(&ValType::V128) || sig.results().contains(&ValType::V128) {
            m.wide = true;
        }
    }
    for (_, body) in &bodies {
        if m.wide && m.exceptions {
            break;
        }
        let data = body.as_bytes();
        if (m.wide || !data.contains(&0xfd))
            && (m.exceptions
                || (!data.contains(&0x1f) && !data.contains(&0x0a) && !data.contains(&6)))
        {
            continue;
        }
        let mut ops = body.get_operators_reader()?;
        while !ops.eof() {
            match bytes[ops.original_position() as usize] {
                0xfd => m.wide = true,
                0x1f | 0x0a | 6 => m.exceptions = true,
                _ => {}
            }
            ops.read()?;
        }
    }
    m.has_entities = !m.shared_tables.is_empty()
        || m.shared_types.contains(&true)
        || m.global_types.iter().any(|g| g.shared);
    Ok((m, bodies))
}
/// Decode a named type provider supplied as WAT or a type-imports draft binary.
pub fn type_provider(input: &[u8]) -> Result<String, String> {
    binary_draft::provider(input).map_err(|e| e.to_string())
}

pub fn compile(input: &Path, output: &Path) -> Result<(), String> {
    generate(input, output, &Options::default())
}
#[derive(Default)]
pub struct Options {
    /// Opt in to a draft binary instruction assignment.
    pub binary_draft: String,
    /// Static type provider modules, indexed by import module. Values are WAT source.
    pub type_providers: std::collections::BTreeMap<String, String>,
    /// Input language subset, independent of the Cargo build profile.
    pub wasm_profile: String,
    /// Permit the experimental stack-polymorphic dead code rules.
    pub relaxed_dead_code: bool,
    pub jobs: usize,
    pub split: usize,
    pub split_crates: usize,
    pub profile: String,
    pub entries: Vec<String>,
    /// Explicit env.invoke_* wrappers forwarded through table zero.
    pub forward_invoke: Vec<String>,
    pub profile_funcs: bool,
    pub hot_funcs: Vec<usize>,
    pub debug_map: bool,
    pub extract_core: Option<usize>,
}
pub fn generate(input: &Path, output: &Path, opts: &Options) -> Result<(), String> {
    emit(input, output, opts)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
mod invoke;
mod output;
mod table_callbacks;
fn emit(input: &Path, out: &Path, o: &Options) -> Res<Vec<std::path::PathBuf>> {
    emit_inner(input, out, o, false)
}
fn emit_inner(input: &Path, out: &Path, o: &Options, capi: bool) -> Res<Vec<std::path::PathBuf>> {
    let mut literals = string_text::Globals::new();
    let (bytes, mut constructors) = if o.binary_draft.is_empty() && o.type_providers.is_empty() {
        half_text::read_with_globals(input, &mut literals)?
    } else {
        let data = std::fs::read(input)?;
        #[cfg(feature = "components")]
        let nested = if o.binary_draft.is_empty() {
            component::draft::with_providers(std::str::from_utf8(&data)?, &o.type_providers)?
        } else if Parser::is_component(&data) {
            Some(component::draft::binary(&data, o)?)
        } else {
            None
        };
        #[cfg(not(feature = "components"))]
        let nested: Option<Vec<u8>> = None;
        if let Some(bytes) = nested {
            (bytes, constructors::Map::new())
        } else {
            let text = if o.binary_draft.is_empty() {
                type_link::link(std::str::from_utf8(&data)?, &o.type_providers)?
            } else {
                binary_draft::lower(&data, &o.binary_draft, &o.type_providers, &mut literals)?
            };
            match wat::parse_str(&text) {
                Ok(bytes) => (bytes, constructors::Map::new()),
                Err(e) => half_text::fallback(&text, &mut literals, e)?,
            }
        }
    };
    #[cfg(feature = "components")]
    let mut bytes = bytes;
    #[cfg(feature = "components")]
    let mut component_plan = None;
    if let Some(index) = o.extract_core {
        #[cfg(feature = "components")]
        {
            bytes = component::modules(&bytes)?
                .get(index)
                .ok_or("unknown nested module index")?
                .to_vec();
            let overlay = component::draft::metadata(&bytes)?;
            constructors = overlay.helpers;
            literals = overlay.literals;
        }
        #[cfg(not(feature = "components"))]
        {
            let _ = index;
            return Err("rebuild Igata with --features components".into());
        }
    } else if Parser::is_component(&bytes) {
        if capi {
            return Err("C adapter requires a core module".into());
        }
        #[cfg(feature = "components")]
        {
            if !o.entries.is_empty() {
                return Err("component bindings require all canonical entry points".into());
            }
            let linked = component::link(&bytes, o.wasm_profile == "shared-draft")?;
            bytes = linked.wasm;
            constructors = linked.overlay.helpers;
            literals = linked.overlay.literals;
            component_plan = Some((linked.bindings, linked.threads));
        }
        #[cfg(not(feature = "components"))]
        return Err("rebuild Igata with --features components".into());
    }

    #[cfg(not(feature = "components"))]
    let mut bytes = bytes;
    // Record the input code before applying validation-only substitutions.
    let capi_module = capi.then(|| c_api::core_sections(&bytes)).transpose()?;
    let mut half = half_lower::decode(&mut bytes)?;
    let (mut m, mut bodies) = parse_with_bindings(&bytes, &o.wasm_profile, &literals, capi)?;
    if matches!(o.wasm_profile.as_str(), "scalar" | "deterministic") {
        function_env::restrict_hints(
            &m,
            &mut bodies,
            &mut constructors,
            &mut half,
            o.wasm_profile == "deterministic",
        );
    }
    if o.wasm_profile == "deterministic" && !half.is_empty() {
        return Err("floating point and pause disabled by deterministic profile".into());
    }
    private::validate(&m, &bodies, &bytes)?;
    let dynamic = constructors.values().any(|c| c.bindings().is_some());
    for name in &o.forward_invoke {
        #[cfg(feature = "components")]
        if component_plan.is_some() {
            return Err("invoke forwarding requires a core module".into());
        }
        if capi {
            return Err("invoke forwarding is unavailable for C bindings".into());
        }
        m.forward_invoke(name, !dynamic)?;
    }
    #[cfg(feature = "components")]
    if matches!(component_plan, Some((_, true))) {
        m.cm_closures = m
            .funcs
            .iter()
            .map(|&ty| {
                let sig = &m.types[ty as usize];
                match (sig.params(), sig.results()) {
                    ([ValType::I32], []) if m.shared_types[ty as usize] => 128 | 32,
                    ([ValType::I32], []) => 32,
                    ([ValType::I64], []) if m.shared_types[ty as usize] => 128 | 64,
                    ([ValType::I64], []) => 64,
                    _ => 0,
                }
            })
            .collect();
    }
    m.half = half;
    m.wide |= dynamic;
    m.constructors = constructors;
    m.relaxed_dead_code = o.relaxed_dead_code;
    if !o.entries.is_empty() {
        for name in &o.entries {
            if !m.exports.iter().any(|e| &e.0 == name) {
                return Err(format!("unknown entry {name:?}").into());
            }
        }
        m.exports.retain(|e| {
            o.entries.contains(&e.0) || (m.dylink_agent && e.0 == "__igata_prepare_agent")
        });
    }
    if o.hot_funcs.iter().any(|&id| id >= m.funcs.len()) {
        return Err("profile references an unknown function".into());
    }
    if o.hot_funcs.is_empty()
        && !o.profile_funcs
        && !matches!(o.profile.as_str(), "fast-build" | "size")
    {
        metadata::apply(&bytes, &mut m)?;
    }
    m.hot.extend(&o.hot_funcs);
    let dir = out.join("src");
    let adapter = capi_module
        .map(|module| c_api::Adapter::new(&mut m, &bytes, module))
        .transpose()?;
    let mut output = output::Output::new(out)?;
    if let Some(adapter) = adapter {
        adapter.stage(out, &mut output)?;
    }
    let jobs = if o.jobs == 0 {
        std::thread::available_parallelism().map_or(1, usize::from)
    } else {
        o.jobs
    }
    .clamp(1, 64);
    let shards = o.split_crates.min(256).min(bodies.len());
    let split = if o.split == 0 { 128 } else { o.split };
    let split = if shards > 1 {
        split.min(bodies.len().div_ceil(shards))
    } else {
        split
    };
    let header = "#![forbid(unsafe_code)]\n#![allow(dead_code,unused_variables,unused_mut,unused_assignments,unreachable_code,unused_imports)]\n";
    let simd_header = header.replace(
        "#![forbid(unsafe_code)]",
        r#"#![cfg_attr(not(feature="native-simd"),forbid(unsafe_code))]
#![deny(unsafe_code)]"#,
    );
    let support_header = if m.wide { simd_header.as_str() } else { header };
    let mut root = String::from(if shards > 1 { header } else { support_header });
    writeln!(root, "const HAS_HEAP:bool={};", m.object.iter().any(|&b| b))?;
    writeln!(root, "const PROFILE_FUNCS:bool={};", o.profile_funcs)?;
    let mut support = String::from("pub mod gc;mod runtime;pub use runtime::*;\n");
    if dynamic || m.half.values().any(|&(op, _)| (128..188).contains(&op)) {
        output.put(&dir.join("rounding.rs"), include_str!("rounding.rs"))?;
        support.push_str("pub mod rounding;\n");
    }
    if dynamic
        || m.half
            .values()
            .any(|&(op, _)| matches!(op, 48 | 49 | 288..))
    {
        output.put(&dir.join("half.rs"), include_str!("half.rs"))?;
        support.push_str("pub mod half;\n");
    }
    if !literals.is_empty()
        || m.constructors
            .values()
            .any(constructors::Constructor::is_string)
    {
        let arrays = m
            .arrays
            .iter()
            .filter_map(|(&i, t)| {
                let width = match t {
                    StorageType::I8 => 1,
                    StorageType::I16 => 2,
                    _ => return None,
                };
                Some((m.canonical(i as u32), width, m.array_mut.contains(&i)))
            })
            .collect::<Vec<_>>();
        output.put(&dir.join("stringref.rs"), include_str!("stringref.rs"))?;
        writeln!(
            support,
            "pub mod stringref;pub const STRING_TYPES:&[(u32,usize,bool)]=&{arrays:?};"
        )?;
    }
    writeln!(support, "pub const WIDE:bool={};", m.wide)?;
    if m.wide {
        support.push_str("pub mod simd;\n");
        support.push_str(include_str!("vector.in"));
    }
    let signatures = m.funcs.iter().map(|&t| m.canonical(t)).collect::<Vec<_>>();
    writeln!(support, "pub static SIGNATURES:&[usize]=&{signatures:?};")?;
    objects::emit_subtyping(&m, &mut support)?;
    if dynamic || !m.private.is_empty() {
        let ids = m.private.iter().copied().collect::<Vec<_>>();
        writeln!(
            support,
            "#[inline] pub fn gc_private(id:u32)->bool{{let ids:&[u32]=&{ids:?};ids.binary_search(&id).is_ok()}}"
        )?;
    }
    let mut driver = std::borrow::Cow::Borrowed(include_str!("driver.in"));
    #[cfg(feature = "components")]
    if component_plan.is_some() {
        driver = std::borrow::Cow::Owned(
            driver
                .replace("// @component-lock", "self.component_check_entry()?;")
                .replace(
                    "// @component-trap",
                    "if result.is_err() { self.component_trap(); }",
                ),
        );
    }
    let mut dispatch = std::borrow::Cow::Borrowed(include_str!("support.in"));
    if dynamic {
        dispatch = std::borrow::Cow::Owned(dispatch.replace(
            "// @runtime-transfer",
            "RuntimeTransfer(std::sync::Arc<dynamic::Event>),",
        ));
        driver = std::borrow::Cow::Owned(driver.replace("// @runtime-transfer","Step::RuntimeTransfer(ev) => { (id, base, pc) = self.transfer(id, base, &ev.transfer, Some(ev.handlers.clone()))?; }"));
    }
    support.push_str(&dispatch);
    if dynamic {
        let source = include_str!("dynamic.in");
        if m.capi_globals > 0 {
            output.put(
                &dir.join("dynamic.rs"),
                source.replace(
                    "// @bound-globals",
                    "if let Some(cell) = rt.bound_global(i) {
                        let mut value = cell.lock().map_err(|_| Trap::ResourceLimitExceeded)?;
                        if store {
                            *value = rt.encode_global(i,u128::from(x[h-1]) | (u128::from(high) << 64))?;
                        } else {
                            let decoded = rt.decode_global(i,*value);
                            x[h] = decoded as u64;
                            hi[h] = (decoded >> 64) as u64;
                        }
                        return Ok(());
                    }",
                ),
            )?;
        } else {
            output.put(&dir.join("dynamic.rs"), source)?;
        }
        output.put(
            &dir.join("dynamic/continuation.rs"),
            include_str!("dynamic_cont.in"),
        )?;
        let gc = include_str!("dynamic_gc.in");
        if m.capi_globals > 0 {
            output.put(
                &dir.join("dynamic/gc_ops.rs"),
                c_api::with_atomic_globals(gc),
            )?;
        } else {
            output.put(&dir.join("dynamic/gc_ops.rs"), gc)?;
        }
        writeln!(
            support,
            "pub mod dynamic;pub use dynamic::function_signature;pub const DYNAMIC_PROFILE:&str={:?};",
            o.wasm_profile
        )?;
        writeln!(
            support,
            "pub const DYNAMIC_RELAXED:bool={};",
            m.relaxed_dead_code
        )?;
        for constructor in m.constructors.values() {
            constructor.declare_dynamic(&m, &mut support)?;
        }
        root.push_str(include_str!("dynamic_driver.in"));
    } else {
        #[cfg(feature = "components")]
        let core = component_plan.is_none();
        #[cfg(not(feature = "components"))]
        let core = true;
        if !(core && !capi && m.emit_table_callbacks(&mut root, &mut support)?) {
            support.push_str("#[inline(always)]pub fn function_signature(_: &Runtime,i:usize)->Option<usize>{SIGNATURES.get(i).copied()}\n");
            root.push_str(
                r#"
#[inline(always)]
fn dispatch_target(_: &Runtime,id:usize)->Result<&'static Func,Trap>{Ok(&FUNCS[id])}
"#,
            );
        }
        root.push_str(r#"
#[inline(always)]
fn dispatch_code(code:Option<Code>,rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],pc:usize,base:usize,_:usize)->Result<Step,Trap>{
    code.ok_or(Trap::UnknownImport)?(rt,x,hi,pc,base)
}
"#);
    }
    if !m.capi_native.is_empty() {
        c_api::native_callbacks(&m, &mut support, &mut root, dynamic)?;
    }
    let mut deps = String::new();
    if shards > 1 {
        output.put(
            &dir.join("support/Cargo.toml"),
            r#"[package]
name="igata-support"
version="0.1.0"
edition="2024"
[lib]
path="../support.rs"
[features]
native-simd=[]
"#,
        )?;
        root.push_str("pub use igata_support::*;\n");
        deps.push_str("[dependencies]\nigata-support={path='src/support'}\n");
    } else {
        root.push_str(&support)
    }
    root.push_str("pub mod wasi;\n");
    if m.string_constants || m.imports.iter().any(|(module, _)| strings::builtin(module)) {
        root.push_str("pub mod strings;\nconst STRING_ARRAYS:&[(&str,&str,u32,u8)]=&[");
        for &(i, bits) in &m.packed_arrays {
            let id = PackedIndex::from_module_index(i).ok_or("invalid array type index")?;
            let nullable = RefType::concrete(true, id).to_string();
            let required = RefType::concrete(false, id).to_string();
            writeln!(
                root,
                "({nullable:?},{required:?},{},{bits}),",
                m.canonical(i)
            )?;
        }
        root.push_str("];\n");
        output.put(&dir.join("strings.rs"), include_str!("strings.rs"))?;
    }
    let host_tags = m
        .tags
        .iter()
        .enumerate()
        .map(|(i, t)| {
            m.types[*t as usize]
                .params()
                .is_empty()
                .then_some(m.tag_ids[i])
        })
        .collect::<Vec<_>>();
    writeln!(root, "static EMPTY_TAGS:&[Option<u32>]=&{host_tags:?};")?;
    writeln!(
        root,
        "const CAN_SWITCH:bool={};",
        !m.continuations.is_empty()
    )?;
    writeln!(root, "const HOST_NEEDS_MEMORY:bool={};", !capi)?;
    if capi {
        root.push_str(include_str!("c_api/invoke.in"));
        driver = std::borrow::Cow::Owned(
            driver
                .replace(
                    "// @trace-head",
                    "self.rt.trace_id=id;self.rt.trace_pc=pc;",
                )
                .replace("// @trace-throw", "self.record_throw(ex);")
                .replace(
                    "// @register-import",
                    "let regs=&mut self.values[base..base+f.slots];
                    let hi=if WIDE{&mut self.high[base..base+f.slots]}else{&mut [][..]};
                    if let Some(result)=self.host.register_import(n,self.rt.trace_id,f.params,f.results,regs,hi){return result;}",
                )
                .replace(
                    "// @callback-exception",
                    "if let Some(ex)=self.host.callback_exception(tag,&mut self.rt)? { Step::Unwind(ex) } else",
                )
                .replace(
                    "// @escaped-exception",
                    "self.host.escaped_exception(ex,self.rt.exception(ex)?);",
                ),
        );
    }
    root.push_str(&driver);
    root.push_str(include_str!("switch.in"));
    root.push_str(include_str!("snapshot.in"));
    root.push_str(include_str!("worker.in"));
    if m.entities() || m.memories.iter().any(|mem| mem.shared) {
        // The opt-in WASI thread host only accepts the standard scalar ABI.
        // A custom host can still implement an unrelated extension of its own.
        let valid_spawn = m.imports.iter().enumerate().all(|(i, (module, name))| {
            if module != "wasi" || name != "thread-spawn" {
                return true;
            }
            let sig = m.sig(i as u32);
            sig.params() == [ValType::I32] && sig.results() == [ValType::I32]
        });
        let valid_start = m.exports.iter().any(|(name, id)| {
            let sig = m.sig(*id);
            name == "wasi_thread_start"
                && sig.params() == [ValType::I32, ValType::I32]
                && sig.results().is_empty()
        });
        writeln!(
            root,
            "const VALID_THREAD_ABI:bool={};",
            valid_spawn && valid_start
        )?;
        let threads = include_str!("threads.in");
        if m.dylink_agent {
            let &(_, id) = m
                .exports
                .iter()
                .find(|(name, _)| name == "__igata_prepare_agent")
                .ok_or("missing thread-local initializer")?;
            let ty = m.sig(id);
            if !ty.params().is_empty() || !ty.results().is_empty() {
                return Err("invalid thread-local initializer type".into());
            }
            root.push_str(&threads.replace("// @agent-tls", &format!("child.execute({id},&[])?;")));
        } else {
            root.push_str(threads);
        }
    }
    root.push_str("fn export(name:&str)->Option<usize>{match name{\n");
    for (name, id) in &m.exports {
        writeln!(root, "{name:?}=>Some({id}),")?
    }
    root.push_str("_=>None}}\nimpl<H:Host> Instance<H>{ pub fn new(mut host:H,limits:Limits)->Result<Self,Trap>{\n");
    // Validate the declared host ABI before global initializers or the start
    // function can trigger side effects. Use static type names, never guest code.
    for (i, (module, name)) in m.imports.iter().enumerate() {
        if m.forwarded.contains_key(&i) {
            continue;
        }
        let sig = m.sig(i as u32);
        let types = |values: &[ValType]| values.iter().map(ToString::to_string).collect::<Vec<_>>();
        writeln!(
            root,
            "host.validate_import({module:?},{name:?},&{:?},&{:?})?;",
            types(sig.params()),
            types(sig.results())
        )?;
    }
    let pages = m
        .memories
        .iter()
        .fold(0u64, |n, a| n.saturating_add(a.initial));
    if pages != 0 {
        writeln!(
            root,
            "if {pages}u64 > u64::from(limits.max_pages){{return Err(Trap::ResourceLimitExceeded)}}"
        )?;
    }
    let init = |a: &MemoryType, table: (u64, u64)| {
        let max = a.maximum.unwrap_or_else(|| {
            (if a.memory64 { 1u128 << 64 } else { 1u128 << 32 })
                .checked_shr(a.page_size_log2())
                .unwrap_or(0)
                .min(u64::MAX as u128) as u64
        });
        format!(
            "Runtime::with_layout(limits.clone(),({},{}),{table:?},{},{})?",
            a.initial,
            max,
            a.memory64,
            a.page_size_log2()
        )
    };
    let primary = m
        .memories
        .first()
        .map(|a| init(a, m.table))
        .unwrap_or_else(|| {
            format!(
                "Runtime::new(limits.clone(),0,0,{},{})?",
                m.table.0, m.table.1
            )
        });
    writeln!(root, "let mut rt={primary};")?;
    for a in m.memories.iter().skip(1) {
        writeln!(root, "rt.extra.push({});", init(a, (0, 0)))?
    }
    if o.profile_funcs {
        writeln!(root, "rt.function_counts.resize({},0);", m.funcs.len())?;
    }
    root.push_str(&m.table_init);
    root.push_str(&m.imported_table_init);
    if m.init.contains("init_types[") {
        writeln!(root, "let init_types: &[u32]=&{:?};", m.signatures)?;
    }
    if m.entities() {
        root.push_str("rt.prepare_entities();");
    }
    if capi && !m.tags.is_empty() {
        root.push_str("rt.bound_tags=host.bound_tags();");
    }
    if m.capi_tables > 0 || m.capi_globals > 0 {
        root.push_str("host.bind_tables(&mut rt)?;");
    }
    if m.capi_memories > 0 {
        root.push_str("host.bind_memory(0,&mut rt)?;");
        for index in 1..m.capi_memories {
            writeln!(
                root,
                "host.bind_memory({index},&mut rt.extra[{}])?;",
                index - 1
            )?;
        }
        root.push_str("if rt.total_pages()>u64::from(limits.max_pages){return Err(Trap::ResourceLimitExceeded)}");
    }
    if m.capi_globals > 0 {
        root.push_str("rt.bound_globals = host.bound_globals()?.into_iter().map(Some).collect();rt.bound_links=host.bound_links();");
    }
    root.push_str(&m.init);
    if !m.capi_table_exports.is_empty() {
        writeln!(root, "rt.publish_tables(&{:?})?;", m.capi_table_exports)?;
    }
    if !m.capi_global_exports.is_empty() {
        writeln!(root, "rt.bind_exports(&{:?});", m.capi_global_exports)?;
    }
    if m.entities() {
        let globals = m
            .global_types
            .iter()
            .enumerate()
            .filter_map(|(i, g)| g.shared.then_some(i))
            .collect::<Vec<_>>();
        writeln!(
            root,
            "rt.publish_entities(&{globals:?},&{:?})?;",
            m.shared_tables
        )?;
    }
    let shared = m
        .memories
        .iter()
        .enumerate()
        .skip(m.capi_memories)
        .filter_map(|(i, m)| m.shared.then_some(i))
        .collect::<Vec<_>>();
    if m.capi_memories > 0 || !shared.is_empty() {
        writeln!(root, "rt.share_memories(&{shared:?})?;")?;
        for &(index, shared) in &m.capi_memory_exports {
            writeln!(root, "rt.register_export({index},{shared})?;")?;
        }
    }

    root.push_str(
        "let mut instance=Self{rt,host,values:Vec::new(),high:Vec::new(),frames:Vec::new()};\n",
    );
    if let Some(id) = m.start {
        writeln!(root, "instance.execute({id},&[])?;")?
    }
    #[cfg(feature = "components")]
    if component_plan.is_some() {
        root.push_str("instance.start_components()?;\n");
    }
    root.push_str("Ok(instance)}\n");
    for (name, id) in &m.exports {
        typed(&mut root, name, m.sig(*id), *id)?
    }
    root.push_str("}\n");
    m.emit_invoke_wrappers(&mut root)?;
    root.push_str("static FUNCS:&[Func]=&[\n");
    // Profiled split builds keep cold and hot code in separate files
    // so stable Cargo can choose optimization levels per package.
    let guided = shards > 1 && !m.hot.is_empty() && matches!(o.profile.as_str(), "" | "balanced");
    let mut buffers: [Option<output::SourcePart>; 2] = [None, None];
    let mut file_sizes = Vec::new();
    let mut hot_files = std::collections::BTreeSet::new();
    let mut dispatchers = String::new();
    let mut direct = vec![false; if shards > 1 { m.funcs.len() } else { 0 }];
    let mut operator_counts = vec![0; m.funcs.len()];
    let plan = plan_functions(&m, &bodies, &mut direct, &mut operator_counts)?;
    if o.debug_map {
        let map=bodies.iter().map(|(f,b)|serde_json::json!({"index":f.index,"source_start":b.range().start,"source_end":b.range().end,"emitted":plan[f.index as usize]})).collect::<Vec<_>>();
        output.put(
            &out.join("functions.json"),
            serde_json::to_vec_pretty(&map)?,
        )?;
    }
    // Both embedded hints and explicit profiles can name an alias. Keep
    // its canonical emitted body hot regardless of the hint source.
    let originals = m.hot.iter().filter_map(|&id| plan[id]).collect::<Vec<_>>();
    m.hot.extend(originals);
    m.inline = vec![None; m.funcs.len()];
    if !o.profile_funcs
        && m.continuations.is_empty()
        && !m.wide
        && !matches!(o.profile.as_str(), "fast-build" | "size")
    {
        // Keep the shared dependency small even for modules with thousands
        // of short exported routines. Only directly invoked bodies need a
        // cross-package helper. Prefer hot targets within this bound.
        let mut budget = if shards > 1 { 256 } else { usize::MAX };
        let hot = |i: usize| {
            m.hot.contains(&i) || plan[i].is_some_and(|original| m.hot.contains(&original))
        };
        let prioritize = shards > 1 && !m.hot.is_empty();
        // Stream two passes only when prioritizing. Ordinary builds do
        // not allocate a second copy of the full function index.
        let candidates = bodies
            .iter()
            .filter(|(f, _)| shards <= 1 || direct[f.index as usize]);
        let preferred = candidates.clone().filter(|(f, _)| hot(f.index as usize));
        let others = candidates.filter(|(f, _)| !prioritize || !hot(f.index as usize));
        for (f, b) in prioritize
            .then_some(preferred)
            .into_iter()
            .flatten()
            .chain(others)
        {
            let i = f.index as usize;
            let Some(original) = plan[i] else {
                continue;
            };
            if m.inline[original].is_some() {
                m.inline[i] = Some(original);
                continue;
            }
            if budget == 0
                || half_lower::affected(&m.half, b)
                || b.as_bytes().len() > (if hot(i) { 96 } else { 32 })
                || m.sig(f.index).params().len() > 8
                || m.sig(f.index).results().len() > 4
            {
                continue;
            }
            if b.get_locals_reader()?.get_count() != 0 {
                continue;
            }
            // Leaf-only substitution bounds native stack usage independently of recursion.
            if b.get_operators_reader()?.into_iter().all(|op| {
                matches!(
                    op,
                    Ok(Operator::End
                        | Operator::LocalGet { .. }
                        | Operator::I32Const { .. }
                        | Operator::I64Const { .. }
                        | Operator::I32Add
                        | Operator::I32Sub
                        | Operator::I32Mul
                        | Operator::I32Xor
                        | Operator::I32And
                        | Operator::I32Or
                        | Operator::I32Rotl
                        | Operator::I32Rotr
                        | Operator::I64Add
                        | Operator::I64Sub
                        | Operator::I64Mul
                        | Operator::I64Xor
                        | Operator::I64And
                        | Operator::I64Or
                        | Operator::I64Rotl
                        | Operator::I64Rotr)
                )
            }) {
                budget -= 1;
                m.inline[i] = Some(original);
                m.inline[original] = Some(original);
            }
        }
    }
    let mut iter = bodies.into_iter();
    let mut id = 0;
    for (module, name) in &m.imports {
        if m.forwarded.contains_key(&id) {
            metadata(&mut root, &m, id, 0, &format!("Some(forward_{id})"), "None")?;
        } else {
            metadata(
                &mut root,
                &m,
                id,
                0,
                "None",
                &format!("Some(({module:?},{name:?}))"),
            )?;
        }
        root.push_str(",\n");
        id += 1;
    }
    let mut unused = std::collections::BTreeMap::new();
    let mut sizes = vec![0; m.funcs.len()];
    while iter.len() > 0 {
        let outputs = partition::lower_batch(&mut iter, jobs, |(f, b)| {
            let operator_capacity = operator_counts[f.index as usize];
            if plan[f.index as usize] != Some(f.index as usize) {
                if m.relaxed_dead_code {
                    lower::lower(&m, f, b, &bytes, false, operator_capacity)?;
                } else {
                    f.into_validator(Default::default()).validate(&b)?;
                }
                return Ok(lower::Lowered::default());
            }
            lower::lower(&m, f, b, &bytes, shards > 1, operator_capacity)
        })?;
        for lowered in outputs {
            if let Some(helper) = lowered.shared_leaf {
                support.push_str(&helper);
            }
            sizes[id] = lowered.slots;
            if let Some(original) = plan[id] {
                metadata(
                    &mut root,
                    &m,
                    id,
                    sizes[original],
                    &format!("Some(f{original})"),
                    "None",
                )?;
                root.push_str(",\n");
            } else {
                let ty = m.funcs[id];
                unused.entry(ty).or_insert(id);
                writeln!(root, "UNUSED{ty},")?;
            }
            let hot = guided && m.hot.contains(&id);
            if lowered.groups.is_empty() {
                if !lowered.function.is_empty() {
                    let buffer = &mut buffers[usize::from(hot)];
                    if buffer.is_none() {
                        *buffer = Some(output.source_part()?);
                    }
                    buffer.as_mut().unwrap().push(&lowered.function)?;
                }
            } else {
                dispatchers.push_str(&lowered.function);
                for group in lowered.groups {
                    if hot {
                        hot_files.insert(file_sizes.len());
                    }
                    output.put(&dir.join(format!("part{}.rs", file_sizes.len())), &group)?;
                    file_sizes.push(group.len());
                }
            }
            id += 1;
            let boundary = (id - m.imports.len()).is_multiple_of(split) || id == m.funcs.len();
            for (kind, buffer) in buffers.iter_mut().enumerate() {
                if buffer.as_ref().is_some_and(|part| {
                    boundary || part.len > if shards > 1 { 300_000 } else { 2_000_000 }
                }) {
                    let part = buffer.take().unwrap();
                    if kind == 1 {
                        hot_files.insert(file_sizes.len());
                    }
                    let len = part.len;
                    output
                        .put_source_part(&dir.join(format!("part{}.rs", file_sizes.len())), part)?;
                    file_sizes.push(len);
                }
            }
        }
    }
    root.push_str("];\n");
    for (ty, id) in unused {
        write!(root, "const UNUSED{ty}:Func=")?;
        metadata(&mut root, &m, id, 0, "None", "None")?;

        root.push_str(";\n");
    }
    root.push_str(&dispatchers);
    let mut overrides = String::new();
    if shards > 1 {
        output.put(
            &dir.join("support.rs"),
            format!("{support_header}{support}"),
        )?;
        let (groups, first_cold) = partition::groups(&file_sizes, shards, &hot_files);
        for (shard, files) in groups.into_iter().enumerate() {
            if shard >= first_cold {
                writeln!(
                    overrides,
                    "[profile.release.package.igata-group{shard}]\nopt-level = \"s\""
                )?;
            }
            let mut part = format!("{header}use igata_support::*;\n");
            for i in files {
                writeln!(part, "include!(\"part{i}.rs\");")?;
            }
            output.put(&dir.join(format!("group{shard}.rs")), part)?;
            output.put(&dir.join(format!("group{shard}/Cargo.toml")),format!("[package]\nname=\"igata-group{shard}\"\nversion=\"0.1.0\"\nedition=\"2024\"\n[lib]\npath=\"../group{shard}.rs\"\n[dependencies]\nigata-support={{path=\"../support\"}}\n"))?;
            writeln!(root, "use igata_group{shard}::*;")?;
            writeln!(deps, "igata-group{shard}={{path=\"src/group{shard}\"}}")?;
        }
    } else {
        for i in 0..file_sizes.len() {
            writeln!(root, "include!(\"part{i}.rs\");")?
        }
    }
    if m.has_data {
        output.put(&dir.join("data.bin"), &m.data)?
    }
    #[cfg(feature = "components")]
    let bindings = component_plan.map(|(source, _)| source);
    #[cfg(not(feature = "components"))]
    let bindings: Option<String> = None;
    if let Some(source) = bindings {
        writeln!(root, "static CM_CLOSURES:&[u8]=&{:?};", m.cm_closures)?;
        writeln!(
            root,
            "const CM_DETERMINISTIC:bool={};",
            o.wasm_profile == "deterministic"
        )?;
        root.push_str(&source);
    } else {
        root.push_str(include_str!("core_import.in"));
    }
    output.put(&dir.join("lib.rs"), root)?;
    if m.wide {
        output.put(&dir.join("simd.rs"), include_str!("simd.rs"))?;
    }
    output.put(
        &dir.join("component_state.rs"),
        include_str!("component_state.rs"),
    )?;
    output.put(&dir.join("fibers.rs"), include_str!("fibers.rs"))?;
    output.put(&dir.join("gc.rs"), include_str!("gc.rs"))?;
    // The private wait-queue test belongs to the compiler, not generated guests.
    let threads = include_str!("threads.rs")
        .trim_end()
        .strip_suffix(r#"include!("threads_tests.rs");"#)
        .and_then(|source| source.trim_end().strip_suffix("#[cfg(test)]"))
        .expect("missing native wait test include");
    output.put(&dir.join("threads.rs"), threads)?;
    let runtime = include_str!("runtime.rs");
    let tables;
    let runtime = if capi {
        tables = c_api::with_tables(runtime);
        tables.as_str()
    } else {
        runtime
    };
    let bound;
    let runtime = if m.capi_globals > 0 {
        bound = c_api::with_globals(runtime);
        bound.as_str()
    } else {
        runtime
    };
    if dynamic {
        output.put(
            &dir.join("runtime.rs"),
            runtime
                .replace(
                    "// @dynamic-field",
                    "pub(crate) dynamic: crate::dynamic::Store,",
                )
                .replace("// @dynamic-init", "dynamic: Default::default(),"),
        )?;
    } else {
        output.put(&dir.join("runtime.rs"), runtime)?;
    }
    output.put(&dir.join("wasi.rs"), include_str!("wasi.rs"))?;
    if shards > 1 {
        deps.push_str("[features]\nnative-simd = [\"igata-support/native-simd\"]\n");
    } else {
        deps.push_str("[features]\nnative-simd = []\n");
    }
    let profile = match o.profile.as_str() {
        "fast-build" => "opt-level = 1\ncodegen-units = 64",
        "size" => "opt-level = \"z\"\nlto = true\nstrip = true",
        "speed" => "opt-level = 3\nlto = \"thin\"\ncodegen-units = 1",
        "" | "balanced" => "opt-level = 3",
        _ => return Err("unknown profile".into()),
    };
    output.put(
        &out.join("Cargo.toml"),
        format!(
            "[package]\nname = \"igata-guest\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n{deps}\n[profile.release]\n{profile}\n{overrides}"
        ),
    )?;
    let files = std::mem::take(&mut output.files);
    output.commit()?;
    Ok(files)
}
mod partition;

// Large runs of literals belong in static data. One loop keeps the generated
// constructor's control-flow graph independent of the number of globals.
fn flush_globals(init: &mut String, run: &mut Vec<u128>) -> Res<()> {
    if !run.is_empty() {
        writeln!(
            init,
            "{{static VALUES:&[u128]=&{run:?};
        for &value in VALUES {{
            rt.high_globals.push((value>>64) as u64);
            rt.globals.push(value as u64);
        }} }}"
        )?;
        run.clear();
    }
    Ok(())
}

fn flush_data(init: &mut String, run: &mut String) -> Res<()> {
    if !run.is_empty() {
        writeln!(
            init,
            "{{static SEGMENTS:&[(usize,usize,Option<usize>,u64)]=&[{run}];
        for &(start,end,mem,dst) in SEGMENTS {{
            let i=rt.data.len();
            rt.data.push(&packed[start..end]);
            if let Some(mem)=mem {{
                rt.init_at(mem,i,dst,0,(end-start) as u64)?;
                rt.data[i]=&[];
            }}
        }} }}"
        )?;
        run.clear();
    }
    Ok(())
}
fn metadata(s: &mut String, m: &Module, id: usize, n: usize, code: &str, imp: &str) -> Res<()> {
    let sig = m.sig(id as u32);
    let p = sig.params().len();
    let r = sig.results().len();
    let vectors = sig
        .results()
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (*t == ValType::V128).then_some(i))
        .collect::<Vec<_>>();
    let vector_params = sig
        .params()
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (*t == ValType::V128).then_some(i))
        .collect::<Vec<_>>();
    let vector_abi = !vectors.is_empty() || sig.params().contains(&ValType::V128);
    let slots = n.max(p).max(r);
    if !vector_abi && imp == "None" {
        write!(s, "Func::scalar({p},{r},{slots},{code})")?;
        return Ok(());
    }
    write!(
        s,
        "Func{{vector_params:&{vector_params:?},vectors:&{vectors:?},vector_abi:{vector_abi},params:{p},results:{r},slots:{slots},code:{code},import:{imp}}}"
    )?;
    Ok(())
}
fn typed(s: &mut String, name: &str, sig: &FuncType, id: u32) -> Res<()> {
    if !name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_')
        || sig
            .params()
            .iter()
            .chain(sig.results())
            .any(|x| x.is_reference_type() || *x == ValType::V128)
    {
        return Ok(());
    }
    let mut args = String::new();
    let mut input = String::new();
    let mut output = vec![];
    let mut ty = vec![];
    for (i, t) in sig.params().iter().enumerate() {
        write!(args, ",a{i}:{t}")?;
        let suffix = match t {
            ValType::F32 | ValType::F64 => ".to_bits()",
            ValType::I32 => " as u32",
            _ => "",
        };
        write!(input, "a{i}{suffix} as u64,")?;
    }
    for (i, t) in sig.results().iter().enumerate() {
        ty.push(t.to_string());
        output.push(match t {
            ValType::F32 | ValType::F64 => format!("{t}::from_bits(v[{i}] as _)"),
            _ => format!("v[{i}] as {t}"),
        });
    }
    let group = |v: Vec<String>| {
        if v.len() == 1 {
            v[0].clone()
        } else {
            format!("({})", v.join(","))
        }
    };
    writeln!(
        s,
        "#[allow(non_snake_case)] pub fn export_{name}(&mut self{args})->Result<{},Trap>{{let v=self.execute({id},&[{input}])?;Ok({})}}",
        group(ty),
        group(output)
    )?;
    Ok(())
}
pub fn inspect(path: &Path) -> Result<(), String> {
    let (bytes, _) = half_text::read(path).map_err(|e| e.to_string())?;
    #[cfg(feature = "components")]
    if Parser::is_component(&bytes) {
        for (i, module) in component::modules(&bytes)
            .map_err(|e| e.to_string())?
            .iter()
            .enumerate()
        {
            println!("core {i} {} bytes", module.len());
        }
        return Ok(());
    }
    let mut bytes = bytes;
    half_lower::decode(&mut bytes).map_err(|e| e.to_string())?;
    let (m, bodies) = parse(&bytes).map_err(|e| e.to_string())?;
    for (f, b) in bodies {
        f.into_validator(Default::default())
            .validate(&b)
            .map_err(|e| e.to_string())?
    }
    println!(
        "{} functions, {} imports, {} initial pages",
        m.funcs.len(),
        m.imports.len(),
        m.memories.iter().map(|m| m.initial).sum::<u64>()
    );
    for (n, i) in &m.exports {
        println!("{n:?} {}", m.sig(*i))
    }
    metadata::inspect(&bytes);
    Ok(())
}

// Keep original indices for tables. Every omitted body is still validated.
// Retain every compatible signature for indirect calls. Host-provided references
// may target any matching function. Only identical, typed bodies share code.
fn plan_functions(
    m: &Module,
    bodies: &[Body<'_>],
    direct: &mut [bool],
    operator_counts: &mut [usize],
) -> Res<Vec<Option<usize>>> {
    let mut pending: Vec<_> = m.exports.iter().map(|e| e.1).chain(m.start).collect();
    pending.extend_from_slice(&m.capi_refs);
    for calls in m.constructors.values().filter_map(|c| c.bindings()) {
        pending.extend_from_slice(calls);
    }
    // thread.new-indirect reaches table entries outside the core call graph.
    for (i, &width) in m.cm_closures.iter().enumerate() {
        if width != 0 {
            pending.push(i as u32);
        }
    }
    let mut live = vec![false; m.funcs.len()];
    let mut by_type = vec![vec![]; m.types.len()];
    for (id, &t) in m.funcs.iter().enumerate() {
        let mut at = Some(t);
        while let Some(ty) = at {
            by_type[m.canonical(ty)].push(id as u32);
            at = m.parents[ty as usize];
        }
    }
    while let Some(id) = pending.pop() {
        let i = id as usize;
        if *live.get(i).ok_or("invalid function index")? {
            continue;
        }
        live[i] = true;
        if let Some(&target) = m.forwarded.get(&i) {
            match target {
                invoke::Target::Table(sig) => pending.append(&mut by_type[sig]),
                invoke::Target::DynCall(function) => pending.push(function),
            }
        }
        let Some(j) = i.checked_sub(m.imports.len()) else {
            continue;
        };
        // Lowering reserves from this count without decoding the body again.
        // Bodies skipped by discovery keep zero and grow only if needed.
        for op in bodies[j].1.get_operators_reader()? {
            operator_counts[i] += 1;
            match op? {
                Operator::Call { function_index } => {
                    if let Some(target) = direct.get_mut(function_index as usize) {
                        *target = true;
                    }
                    pending.push(function_index)
                }
                Operator::ReturnCall { function_index } => pending.push(function_index),
                Operator::ContNew { cont_type_index } => {
                    pending.append(
                        &mut by_type[m.canonical(
                            *m.continuations
                                .get(&cont_type_index)
                                .ok_or("invalid continuation type")?,
                        )],
                    );
                }
                Operator::CallIndirect { type_index, .. }
                | Operator::ReturnCallIndirect { type_index, .. }
                | Operator::CallRef { type_index }
                | Operator::ReturnCallRef { type_index } => {
                    // Discovery runs before per-function validation.
                    let signature = *m
                        .signatures
                        .get(type_index as usize)
                        .ok_or("invalid call signature")?;
                    pending.append(&mut by_type[signature]);
                }
                _ => {}
            }
        }
    }
    let mut seen = std::collections::HashMap::new();
    let mut plan = vec![None; m.funcs.len()];
    for (f, b) in bodies {
        let i = f.index as usize;
        if live[i] {
            plan[i] = Some(
                *seen
                    .entry((
                        m.canonical(m.funcs[i]),
                        b.as_bytes(),
                        if !half_lower::affected(&m.half, b) {
                            0
                        } else {
                            b.range().start
                        },
                    ))
                    .or_insert(i),
            );
        }
    }
    Ok(plan)
}
