#![forbid(unsafe_code)]
pub mod build;
mod lower;
pub mod runtime;
pub use runtime::*;
pub mod wasi;

use std::{fmt::Write, fs, path::Path};
use wasmparser::*;
type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Default)]
struct Module {
    inline: Vec<Option<usize>>,
    types: Vec<FuncType>,
    signatures: Vec<usize>,
    funcs: Vec<u32>,
    imports: Vec<(String, String)>,
    exports: Vec<(String, u32)>,
    start: Option<u32>,
    init: String,
    memories: Vec<MemoryType>,
    has_table: bool,
    table: (u64, u64),
    data: Vec<Vec<u8>>,
}
impl Module {
    fn table(&mut self, a: TableType) -> Res<()> {
        if self.has_table || a.table64 {
            return Err("requires a single wasm32 table".into());
        }
        self.has_table = true;
        self.table = (a.initial, a.maximum.unwrap_or(u32::MAX.into()));
        Ok(())
    }
    fn sig(&self, i: u32) -> &FuncType {
        &self.types[self.funcs[i as usize] as usize]
    }
    fn canonical(&self, t: u32) -> usize {
        self.signatures[t as usize]
    }
}
fn init_value(e: ConstExpr) -> Res<String> {
    if let Operator::GlobalGet { global_index } = e.get_operators_reader().read()? {
        return Ok(format!("rt.globals[{global_index}]"));
    }
    Ok(constant(e)?.to_string())
}
fn constant(e: ConstExpr) -> Res<u64> {
    use Operator::*;
    Ok(match e.get_operators_reader().read()? {
        I32Const { value } => value as u32 as u64,
        I64Const { value } => value as u64,
        F32Const { value } => value.bits() as u64,
        F64Const { value } => value.bits(),
        RefNull { .. } => u64::MAX,
        RefFunc { function_index } => function_index as u64,
        _ => return Err("unsupported initializer".into()),
    })
}
type Body<'a> = (FuncToValidate<ValidatorResources>, FunctionBody<'a>);
fn parse(bytes: &[u8]) -> Res<(Module, Vec<Body<'_>>)> {
    let mut v = Validator::new_with_features(
        (WasmFeatures::WASM2 - WasmFeatures::SIMD)
            | WasmFeatures::TAIL_CALL
            | WasmFeatures::MULTI_MEMORY
            | WasmFeatures::MEMORY64,
    );
    let mut m = Module::default();
    let mut bodies = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        let p = p?;
        if let ValidPayload::Func(f, b) = v.payload(&p)? {
            bodies.push((f, b));
            continue;
        }
        use Payload::*;
        match p {
            TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    m.types.push(ty?)
                }
            }
            ImportSection(s) => {
                for imp in s {
                    let i = imp?;
                    match i.ty {
                        TypeRef::Func(t) => {
                            m.imports.push((i.module.into(), i.name.into()));
                            m.funcs.push(t);
                        }
                        TypeRef::Memory(a) => m.memories.push(a),
                        TypeRef::Table(a) => m.table(a)?,
                        TypeRef::Global(_) => writeln!(
                            m.init,
                            "rt.globals.push(host.global({:?},{:?})?);",
                            i.module, i.name
                        )?,
                        _ => return Err("unsupported import".into()),
                    }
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
                if s.count() > 1 {
                    return Err("multiple tables are unsupported".into());
                }
                for a in s {
                    let a = a?.ty;
                    m.table(a)?
                }
            }
            GlobalSection(s) => {
                for g in s {
                    writeln!(m.init, "rt.globals.push({});", init_value(g?.init_expr)?)?
                }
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
                    let items = match e.items {
                        ElementItems::Functions(f) => f
                            .into_iter()
                            .map(|x| Ok(x? as u64))
                            .collect::<Res<Vec<_>>>()?,
                        ElementItems::Expressions(_, f) => f
                            .into_iter()
                            .map(|x| constant(x?))
                            .collect::<Res<Vec<_>>>()?,
                    };
                    writeln!(m.init, "rt.elements.push(&{items:?});")?;
                    match e.kind {
                        ElementKind::Active { offset_expr, .. } => writeln!(
                            m.init,
                            "rt.table_init({i},{},0,{})?;rt.elements[{i}]=&[];",
                            init_value(offset_expr)?,
                            items.len()
                        )?,
                        ElementKind::Declared => writeln!(m.init, "rt.elements[{i}]=&[];")?,
                        _ => {}
                    }
                }
            }
            DataSection(s) => {
                for (i, d) in s.into_iter().enumerate() {
                    let d = d?;
                    m.data.push(d.data.to_vec());
                    writeln!(m.init, "rt.data.push(include_bytes!(\"data{i}.bin\"));")?;
                    if let DataKind::Active {
                        offset_expr,
                        memory_index,
                    } = d.kind
                    {
                        writeln!(
                            m.init,
                            "rt.init_at({memory_index},{i},{},0,{})?;rt.data[{i}]=&[];",
                            init_value(offset_expr)?,
                            d.data.len()
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    let mut seen = std::collections::HashMap::new();
    for (i, ty) in m.types.iter().enumerate() {
        m.signatures.push(*seen.entry(ty).or_insert(i));
    }
    Ok((m, bodies))
}
pub fn compile(input: &Path, output: &Path) -> Result<(), String> {
    generate(input, output, &Options::default())
}
#[derive(Default)]
pub struct Options {
    pub jobs: usize,
    pub split: usize,
    pub profile: String,
    pub entries: Vec<String>,
}
pub fn generate(input: &Path, output: &Path, opts: &Options) -> Result<(), String> {
    emit(input, output, opts).map_err(|e| e.to_string())
}
fn put(path: &Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    if fs::read(path).ok().as_deref() != Some(data.as_ref()) {
        fs::write(path, data)?
    }
    Ok(())
}
fn emit(input: &Path, out: &Path, o: &Options) -> Res<()> {
    let bytes = wat::parse_file(input)?;
    let (mut m, bodies) = parse(&bytes)?;
    if !o.entries.is_empty() {
        for name in &o.entries {
            if !m.exports.iter().any(|e| &e.0 == name) {
                return Err(format!("unknown entry {name:?}").into());
            }
        }
        m.exports.retain(|e| o.entries.contains(&e.0));
    }
    let dir = out.join("src");
    if out.exists()
        && fs::read_dir(out)?.next().is_some()
        && !out.join(".igata-generated").is_file()
    {
        return Err("refusing to overwrite an unrelated directory".into());
    }
    let jobs = if o.jobs == 0 {
        std::thread::available_parallelism().map_or(1, usize::from)
    } else {
        o.jobs
    }
    .clamp(1, 64);
    let split = if o.split == 0 { 128 } else { o.split };
    let mut root = String::from(
        "#![forbid(unsafe_code)]\n#![allow(dead_code,unused_variables,unused_mut,unused_assignments,unreachable_code)]\nmod runtime; pub use runtime::*; pub mod wasi;\n",
    );
    root.push_str(include_str!("driver.in"));
    root.push_str(include_str!("snapshot.in"));
    root.push_str("fn export(name:&str)->Option<usize>{match name{\n");
    for (name, id) in &m.exports {
        writeln!(root, "{name:?}=>Some({id}),")?
    }
    root.push_str("_=>None}}\nimpl<H:Host> Instance<H>{ pub fn new(mut host:H,limits:Limits)->Result<Self,Trap>{\n");
    let pages = m.memories.iter().map(|a| a.initial).sum::<u64>();
    if pages != 0 {
        writeln!(
            root,
            "if {pages}u64 > u64::from(limits.max_pages){{return Err(Trap::ResourceLimitExceeded)}}"
        )?;
    }
    let init = |a: &MemoryType| {
        format!(
            "Runtime::{}(limits.clone(),{},{},",
            if a.memory64 { "new64" } else { "new" },
            a.initial,
            a.maximum
                .unwrap_or(if a.memory64 { 1 << 48 } else { 65536 })
        )
    };
    let primary = m
        .memories
        .first()
        .map(init)
        .unwrap_or_else(|| "Runtime::new(limits.clone(),0,0,".into());
    writeln!(root, "let mut rt={primary}{},{})?;", m.table.0, m.table.1)?;
    for a in m.memories.iter().skip(1) {
        writeln!(root, "rt.extra.push({}0,0)?);", init(a))?
    }
    root.push_str(&m.init);
    root.push_str("let mut instance=Self{rt,host,values:Vec::new(),frames:Vec::new()};\n");
    if let Some(id) = m.start {
        writeln!(root, "instance.execute({id},&[])?;")?
    }
    root.push_str("Ok(instance)}\n");
    for (name, id) in &m.exports {
        typed(&mut root, name, m.sig(*id), *id)?
    }
    root.push_str("}\nstatic FUNCS:&[Func]=&[\n");
    let mut code = String::new();
    let mut files = 0;
    let plan = plan_functions(&m, &bodies)?;
    m.inline = vec![None; m.funcs.len()];
    if !matches!(o.profile.as_str(), "fast-build" | "size") {
        for (f, b) in &bodies {
            let i = f.index as usize;
            if b.as_bytes().len() > 32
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
                m.inline[i] = plan[i];
            }
        }
    }
    let mut iter = bodies.into_iter();
    let mut id = 0;
    for (module, name) in &m.imports {
        metadata(
            &mut root,
            &m,
            id,
            0,
            "None",
            &format!("Some(({module:?},{name:?}))"),
        )?;
        id += 1;
    }
    let mut sizes = vec![0; m.funcs.len()];
    while iter.len() > 0 {
        let chunk = iter.by_ref().take(jobs * 32).collect::<Vec<_>>();
        let outputs = std::thread::scope(|scope| {
            let mut workers = vec![];
            let mut it = chunk.into_iter();
            let n = it.len().div_ceil(jobs);
            while it.len() > 0 {
                let part = it.by_ref().take(n).collect::<Vec<_>>();
                let module = &m;
                let raw = bytes.as_slice();
                let plan = &plan;
                workers.push(scope.spawn(move || {
                    part.into_iter()
                        .map(|(f, b)| {
                            if plan[f.index as usize] != Some(f.index as usize) {
                                f.into_validator(Default::default()).validate(&b)?;
                                return Ok((0, String::new()));
                            }
                            lower::lower(module, f, b, raw)
                        })
                        .collect::<Res<Vec<_>>>()
                }));
            }
            workers
                .into_iter()
                .map(|w| w.join().unwrap())
                .collect::<Res<Vec<_>>>()
        })?;
        for (slots, src) in outputs.into_iter().flatten() {
            sizes[id] = slots;
            if let Some(original) = plan[id] {
                metadata(
                    &mut root,
                    &m,
                    id,
                    sizes[original],
                    &format!("Some(f{original})"),
                    "None",
                )?;
            } else {
                metadata(&mut root, &m, id, 0, "None", "None")?;
            }
            code.push_str(&src);
            id += 1;
            if (id - m.imports.len()).is_multiple_of(split)
                || code.len() > 2_000_000
                || id == m.funcs.len()
            {
                fs::create_dir_all(&dir)?;
                put(&out.join(".igata-generated"), "1\n")?;
                put(&dir.join(format!("part{files}.rs")), &code)?;
                files += 1;
                code.clear();
            }
        }
    }
    root.push_str("];\n");
    for i in 0..files {
        writeln!(root, "include!(\"part{i}.rs\");")?
    }
    fs::create_dir_all(&dir)?;
    put(&out.join(".igata-generated"), "1\n")?;
    for (i, d) in m.data.iter().enumerate() {
        put(&dir.join(format!("data{i}.bin")), d)?
    }
    put(&dir.join("lib.rs"), root)?;
    put(&dir.join("runtime.rs"), include_str!("runtime.rs"))?;
    put(&dir.join("wasi.rs"), include_str!("wasi.rs"))?;
    let profile = match o.profile.as_str() {
        "fast-build" => "opt-level = 1\ncodegen-units = 64",
        "size" => "opt-level = \"z\"\nlto = true\nstrip = true",
        "speed" => "opt-level = 3\nlto = \"thin\"\ncodegen-units = 1",
        "" | "balanced" => "opt-level = 3",
        _ => return Err("unknown profile".into()),
    };
    put(
        &out.join("Cargo.toml"),
        format!(
            "[package]\nname = \"igata-guest\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[profile.release]\n{profile}\n"
        ),
    )?;
    Ok(())
}
fn metadata(s: &mut String, m: &Module, id: usize, n: usize, code: &str, imp: &str) -> Res<()> {
    let sig = m.sig(id as u32);
    let p = sig.params().len();
    let r = sig.results().len();
    writeln!(
        s,
        "Func{{params:{p},results:{r},sig:{},slots:{},code:{code},import:{imp}}},",
        m.canonical(m.funcs[id]),
        n.max(p).max(r)
    )?;
    Ok(())
}
fn typed(s: &mut String, name: &str, sig: &FuncType, id: u32) -> Res<()> {
    if !name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_')
        || sig
            .params()
            .iter()
            .chain(sig.results())
            .any(|x| x.is_reference_type())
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
    let bytes = wat::parse_file(path).map_err(|e| e.to_string())?;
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
    Ok(())
}

// Keep original indices for tables. Every omitted body is still validated.
// An indirect call can target a function supplied by the host, so retain all
// bodies in that case. Deduplicate code only for byte-identical, typed bodies.
fn plan_functions(m: &Module, bodies: &[Body<'_>]) -> Res<Vec<Option<usize>>> {
    let mut pending: Vec<_> = m.exports.iter().map(|e| e.1).chain(m.start).collect();
    let mut live = vec![false; m.funcs.len()];
    'visit: while let Some(id) = pending.pop() {
        let i = id as usize;
        if *live.get(i).ok_or("invalid function index")? {
            continue;
        }
        live[i] = true;
        let Some(j) = i.checked_sub(m.imports.len()) else {
            continue;
        };
        for op in bodies[j].1.get_operators_reader()? {
            match op? {
                Operator::Call { function_index } | Operator::ReturnCall { function_index } => {
                    pending.push(function_index)
                }
                Operator::CallIndirect { .. } | Operator::ReturnCallIndirect { .. } => {
                    live.fill(true);
                    break 'visit;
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
                    .entry((m.canonical(m.funcs[i]), b.as_bytes()))
                    .or_insert(i),
            );
        }
    }
    Ok(plan)
}
