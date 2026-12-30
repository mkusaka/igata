//! Specialize known func.new bodies ahead of time. A miss goes through
//! the generated runtime decoder using the same explicit bindings.
use super::*;
use std::collections::BTreeMap;
use wast::lexer::{Lexer, TokenKind};
#[derive(Default)]
struct Env<'a> {
    funcs: Vec<&'a str>,
    private_types: std::collections::BTreeSet<u32>,
    globals: Vec<&'a str>,
    guards: BTreeMap<usize, (String, u32, bool)>,
    memories: Vec<&'a str>,
    types: Vec<&'a str>,
    tables: Vec<&'a str>,
    tags: Vec<&'a str>,
}

// Keep typed binding indices until code generation. Component instantiation
// can move every index space and canonicalize equivalent types together.
#[derive(Clone)]
pub(super) struct Bindings {
    id: usize,
    memory: u32,
    ty: u32,
    functions: Vec<u32>,
    hints: Vec<(Vec<u8>, u32)>,
    globals: Vec<u32>,
    guards: BTreeMap<usize, (u32, u32, bool)>,
    memories: Vec<u32>,
    types: Vec<u32>,
    tables: Vec<u32>,
    tags: Vec<u32>,
}
// Candidate data is advisory. A restricted language profile may reject a
// body that was valid in the full profile used to discover specializations.
// Remove only those private helpers from dispatch. Their indices and offsets
// must stay stable for other helpers, exports and component relocations.
pub(super) fn restrict_hints(
    m: &Module,
    bodies: &mut [Body<'_>],
    constructors: &mut constructors::Map,
    half: &mut half_lower::Sites,
    deterministic: bool,
) {
    let mut accepted = BTreeMap::new();
    let mut checker = private::BodyChecker::default();
    for (site, calls) in constructors.values_mut().filter_map(|c| c.dynamic_mut()) {
        site.hints.retain(|&(_, target)| {
            *accepted.entry(target).or_insert_with(|| {
                let body = &mut bodies[target as usize - m.imports.len()];
                if !(deterministic && half_lower::affected(half, &body.1))
                    && checker.check(m, body).is_ok()
                {
                    return true;
                }
                let span = body.1.range();
                let keys = half
                    .range(span.start as usize..span.end as usize)
                    .map(|(&k, _)| k)
                    .collect::<Vec<_>>();
                for k in keys {
                    half.remove(&k);
                }
                // A polymorphic trap is valid for any function signature.
                body.1 = FunctionBody::new(BinaryReader::new(&[0, 0, 11], span.start));
                false
            })
        });
        calls.retain(|id| accepted.get(id) != Some(&false));
    }
}

impl Bindings {
    #[cfg(feature = "components")]
    pub(super) fn relocate(
        &mut self,
        id: u32,
        base: u32,
        mut item: impl FnMut(ExternalKind, u32) -> Res<u32>,
    ) -> Res<()> {
        self.id = id as usize;
        self.ty += base;
        for t in &mut self.types {
            *t += base;
        }
        self.memory = item(ExternalKind::Memory, self.memory)?;
        for (_, target) in &mut self.hints {
            *target = item(ExternalKind::Func, *target)?;
        }
        for (clock, _, _) in self.guards.values_mut() {
            *clock = item(ExternalKind::Global, *clock)?;
        }
        for (kind, indices) in [
            (ExternalKind::Func, &mut self.functions),
            (ExternalKind::Global, &mut self.globals),
            (ExternalKind::Memory, &mut self.memories),
            (ExternalKind::Table, &mut self.tables),
            (ExternalKind::Tag, &mut self.tags),
        ] {
            for i in indices {
                *i = item(kind, *i)?;
            }
        }
        Ok(())
    }
    pub(super) fn name(&self) -> String {
        format!("IGATA_DYNAMIC_SITE_{}", self.id)
    }

    pub(super) fn declare(&self, m: &Module, out: &mut String) -> Res<()> {
        let mut functions = String::new();
        for &f in &self.functions {
            let exact = f as usize >= m.imports.len() || m.exact_imports.contains(&f);
            write!(
                functions,
                "({f},{},{}),",
                concrete(m, m.funcs[f as usize]) | (u64::from(exact) << 10),
                signature(m, m.sig(f))
            )?;
        }
        let mut vars = String::new();
        for (j, &g) in self.globals.iter().enumerate() {
            let v = &m.global_types[g as usize];
            let mut ty = value_type(m, v.content_type);
            let mut mutable = v.mutable;
            let guard = if let Some((clock, start, frozen)) = self.guards.get(&j) {
                if *frozen {
                    ty |= 0x200;
                    mutable = false;
                }
                Some((*clock, *start))
            } else {
                None
            };
            write!(
                vars,
                "dynamic::Global{{index:{g},ty:{ty},mutable:{mutable},shared:{},guard:{guard:?}}},",
                v.shared
            )?;
        }
        let mut memories = String::new();
        for &mem in &self.memories {
            write!(
                memories,
                "({mem},{}),",
                value_type(m, m.memories[mem as usize].index_type())
            )?;
        }
        let mut types = String::new();
        for &t in &self.types {
            let mut fields = String::new();
            for field in &m.fields[t as usize] {
                let (ty, bits) = match field.ty.element_type {
                    StorageType::I8 => (0x7f, 8),
                    StorageType::I16 => (0x7f, 16),
                    StorageType::Val(v) => (value_type(m, v), 0),
                };
                write!(
                    fields,
                    "dynamic::Field{{ty:{ty},bits:{bits},mutable:{}}},",
                    field.ty.mutable
                )?;
            }
            let target = m.continuations.get(&t).copied();
            write!(
                types,
                "dynamic::Layout{{continuation:{:?},descriptor:{:?},ty:{},signature:{},fields:&[{fields}]}},",
                target.map(|f| concrete(m, f)),
                m.descriptors[t as usize].map(|i| concrete(m, i)),
                concrete(m, t),
                signature(m, &m.types[target.unwrap_or(t) as usize])
            )?;
        }
        let mut tables = String::new();
        for &table in &self.tables {
            let index = table as usize;
            let r = m.table_refs[index];
            let callable = match r.heap_type() {
                HeapType::Abstract {
                    ty: AbstractHeapType::Func | AbstractHeapType::NoFunc,
                    ..
                } => true,
                HeapType::Concrete(idx) | HeapType::Exact(idx) => idx
                    .as_module_index()
                    .is_some_and(|id| !m.object[id as usize] && !m.continuations.contains_key(&id)),
                _ => false,
            };
            let element = value_type(m, ValType::Ref(r));
            let addr = if m.table64[index] { 0x7e } else { 0x7f };
            write!(
                tables,
                "dynamic::Table{{index:{index}, addr:{addr}, shared:{}, callable:{callable}, element:{element}}},",
                m.shared_tables.contains(&index)
            )?;
        }
        let mut tags = String::new();
        for &tag in &self.tags {
            let i = tag as usize;
            write!(
                tags,
                "({},{}),",
                m.tag_ids[i],
                signature(m, &m.types[m.tags[i] as usize])
            )?;
        }
        let mut hints = String::new();
        for (bytes, target) in &self.hints {
            write!(hints, "(&{bytes:?},{target}),")?;
        }
        let (i, index, t) = (self.id, self.memory, self.ty);
        let decl = format!(
            "&dynamic::Site{{id:{i}, hints:&[{hints}], code:{index}, ty:{}, signature:{}, functions:&[{functions}], globals:&[{vars}], memories:&[{memories}],tables:&[{tables}],tags:&[{tags}],types:&[{types}]}}",
            m.canonical(t),
            signature(m, &m.types[t as usize])
        );
        writeln!(out, "pub static {}:&dynamic::Site={decl};", self.name())?;
        Ok(())
    }
}

fn binding<'a>(items: &[&'a str], index: u32) -> Res<&'a str> {
    items
        .get(index as usize)
        .copied()
        .ok_or_else(|| "index outside environment".into())
}

impl Env<'_> {
    fn heap(&self, ht: HeapType) -> Res<String> {
        Ok(match ht {
            HeapType::Abstract { shared, ty } => type_link::Abstract { shared, ty }.to_string(),
            HeapType::Concrete(i) | HeapType::Exact(i) => {
                let index = i.as_module_index().ok_or("invalid environment type")?;
                let t = binding(&self.types, index)?;
                if matches!(ht, HeapType::Exact(_)) {
                    format!("(exact {t})")
                } else {
                    t.to_owned()
                }
            }
        })
    }

    fn value(&self, ty: ValType) -> Res<String> {
        Ok(match ty {
            ValType::Ref(r) => {
                let null = if r.is_nullable() { "null " } else { "" };
                format!("(ref {null}{})", self.heap(r.heap_type())?)
            }
            _ => ty.to_string(),
        })
    }

    fn block(&self, s: &mut String, ty: BlockType) -> Res<()> {
        match ty {
            BlockType::Empty => {}
            BlockType::Type(t) => write!(s, " (result {})", self.value(t)?)?,
            BlockType::FuncType(i) => write!(s, " (type {})", binding(&self.types, i)?)?,
        }
        Ok(())
    }

    fn handlers(&self, s: &mut String, table: wasmparser::ResumeTable) -> Res<()> {
        for handler in table.handlers {
            match handler {
                wasmparser::Handle::OnLabel { tag, label } => {
                    write!(s, " (on {} {label})", binding(&self.tags, tag)?)?;
                }
                wasmparser::Handle::OnSwitch { tag } => {
                    write!(s, " (on {} switch)", binding(&self.tags, tag)?)?;
                }
            }
        }
        Ok(())
    }

    fn layout(&self, index: u32) -> Res<&str> {
        if self.private_types.contains(&index) {
            return Err("private layout outside environment".into());
        }
        binding(&self.types, index)
    }

    fn global(
        &self,
        s: &mut String,
        index: u32,
        op: &str,
        order: Option<wasmparser::Ordering>,
    ) -> Res<()> {
        let name = binding(&self.globals, index)?;
        let guard = self.guards.get(&(index as usize));
        if let Some((clock, start, frozen)) = guard {
            if *frozen && !matches!(op, "global.get" | "global.atomic.get") {
                return Err("frozen global is immutable".into());
            }
            let cmp = if *frozen { "lt_u" } else { "ne" };
            write!(
                s,
                " global.get {clock} i32.const {start} i32.{cmp} if unreachable end"
            )?;
        }
        write!(s, " {op}")?;
        if let Some(order) = order {
            write!(s, " {}", order_name(order))?;
        }
        write!(s, " {name}")?;
        if guard.is_some_and(|g| g.2) {
            s.push_str(" ref.as_non_null");
        }
        Ok(())
    }

    fn memory(&self, index: u32) -> Res<&str> {
        self.memories
            .get(index as usize)
            .copied()
            .ok_or_else(|| "memory outside environment".into())
    }

    fn access(&self, s: &mut String, name: &str, arg: MemArg) -> Res<()> {
        // The binary reader decodes proposal flags as well. Never erase an
        // ordering, array target or invalid alignment during WAT conversion.
        if arg.align > arg.max_align {
            return Err("invalid environment memory access".into());
        }
        write!(s, " {name} ")?;
        match arg.target {
            MemArgTarget::Memory(index) => s.push_str(self.memory(index)?),
            MemArgTarget::Array(index) => write!(s, "(type {})", self.layout(index)?)?,
        }
        write!(s, " offset={} align={}", arg.offset, 1u32 << arg.align)?;
        if let Some(MemArgOrdering::Op(order) | MemArgOrdering::Rmw(order)) = arg.ordering {
            write!(s, " {}", order_name(order))?;
        }
        Ok(())
    }
}

// Emit an integer significand and binary exponent, preserving every bit
// including negative zero and the original sign and payload of each NaN.
fn float_literal(bits: u64, fraction_bits: u32, exponent_bits: u32) -> String {
    let sign = if bits >> (fraction_bits + exponent_bits) == 0 {
        ""
    } else {
        "-"
    };
    let mask = (1 << exponent_bits) - 1;
    let exponent = (bits >> fraction_bits) & mask;
    let implicit = 1 << fraction_bits;
    let fraction = bits & (implicit - 1);
    if exponent == mask {
        if fraction == 0 {
            return format!("{sign}inf");
        }
        return format!("{sign}nan:0x{fraction:x}");
    }
    let significand = if exponent == 0 {
        fraction
    } else {
        fraction | implicit
    };
    let power = exponent.max(1) as i32 - (mask / 2) as i32 - fraction_bits as i32;
    format!("{sign}0x{significand:x}p{power}")
}

fn order_name(order: wasmparser::Ordering) -> &'static str {
    match order {
        wasmparser::Ordering::SeqCst => "seqcst",
        wasmparser::Ordering::AcqRel => "acqrel",
    }
}

// The parser's visitor table provides the complete instruction spelling
// and operand shape. Restrict it to known proposals and immediates. In
// particular, no new module index can pass through without a binding.
fn intrinsic(op: Operator<'_>, env: &Env, s: &mut String) -> Res<()> {
    enum Operand {
        Unsupported,
        None,
        Memory(MemArg, Option<u8>),
        Lane(u8),
        Bytes([u8; 16]),
        Bound(String),
        Global(wasmparser::Ordering, u32),
    }
    macro_rules! operand {
        (mvp []) => {Operand::None};
        (sign_extension []) => {Operand::None};
        (saturating_float_to_int []) => {Operand::None};
        (simd []) => {Operand::None};
        (relaxed_simd []) => {Operand::None};
        (wide_arithmetic []) => {Operand::None};
        (acquire_release_atomics []) => {Operand::None};
        (gc []) => {Operand::None};
        (gc [struct_type_index] $i:ident) => {Operand::Bound(env.layout($i)?.to_owned())};
        (gc [struct_type_index field_index] $i:ident $f:ident) => {
            Operand::Bound(format!("{} {}", env.layout($i)?, $f))
        };
        (gc [array_type_index] $i:ident) => {Operand::Bound(env.layout($i)?.to_owned())};
        (gc [array_type_index array_size] $i:ident $n:ident) => {
            Operand::Bound(format!("{} {}", env.layout($i)?, $n))
        };
        (gc [array_type_index_dst array_type_index_src] $d:ident $src:ident) => {
            Operand::Bound(format!("{} {}", env.layout($d)?, env.layout($src)?))
        };
        (custom_descriptors [struct_type_index] $i:ident) => {Operand::Bound(env.layout($i)?.to_owned())};
        (custom_descriptors [type_index] $i:ident) => {Operand::Bound(env.layout($i)?.to_owned())};
        (threads [ordering] $order:ident) => {Operand::Bound(order_name($order).to_owned())};
        (shared_everything_threads []) => {Operand::None};
        (shared_everything_threads [ordering global_index] $order:ident $i:ident) => {
            Operand::Global($order, $i)
        };
        (shared_everything_threads [ordering table_index] $order:ident $i:ident) => {
            Operand::Bound(format!("{} {}", order_name($order), binding(&env.tables, $i)?))
        };
        (shared_everything_threads [ordering struct_type_index field_index] $order:ident $i:ident $f:ident) => {
            Operand::Bound(format!("{} {} {}", order_name($order), env.layout($i)?, $f))
        };
        (shared_everything_threads [ordering array_type_index] $order:ident $i:ident) => {
            Operand::Bound(format!("{} {}", order_name($order), env.layout($i)?))
        };
        (mvp [memarg] $mem:ident) => {Operand::Memory($mem,None)};
        (threads [memarg] $mem:ident) => {Operand::Memory($mem,None)};
        (simd [memarg] $mem:ident) => {Operand::Memory($mem,None)};
        (simd [memarg lane] $mem:ident $lane:ident) => {Operand::Memory($mem,Some($lane))};
        (simd [lane] $lane:ident) => {Operand::Lane($lane)};
        (simd [lanes] $lanes:ident) => {Operand::Bytes($lanes)};
        (simd [value] $value:ident) => {Operand::Bytes(*$value.bytes())};
        ($proposal:ident [$($field:ident)*] $($arg:ident)*) => {{
            $(let _ = $arg;)*
            Operand::Unsupported
        }};
    }
    macro_rules! decode {
        ($( @$proposal:ident $name:ident $({ $($arg:ident: $ty:ty),* })? => $visit:ident ($($ann:tt)*))*) => {
            match op {
                $(Operator::$name $({ $($arg),* })? => {
                    let immediate=operand!($proposal [$($($arg)*)?] $($($arg)*)?);
                    (stringify!($visit),immediate)
                })*
                _ => return Err("unsupported environment instruction".into()),
            }
        }
    }
    let (visitor, operand) = wasmparser::for_each_operator!(decode);
    let raw = visitor
        .strip_prefix("visit_")
        .ok_or("invalid operator name")?;
    // The first separator follows the value type. Atomic memory
    // operations also separate the atomic and optional RMW groups.
    let dots = if raw.contains("_atomic_rmw") {
        3
    } else if raw.contains("_atomic_") {
        2
    } else {
        1
    };
    let name = raw.replacen('_', ".", dots);
    if let Operand::Global(order, index) = operand {
        env.global(s, index, &name, Some(order))?;
    } else if let Operand::Memory(arg, lane) = operand {
        env.access(s, &name, arg)?;
        if let Some(i) = lane {
            write!(s, " {i}")?;
        }
    } else {
        write!(s, " {name}")?;
        match operand {
            Operand::Unsupported => return Err("outside the AOT environment subset".into()),
            Operand::Bytes(bytes) => {
                if raw == "v128_const" {
                    s.push_str(" i8x16");
                }
                for b in bytes {
                    write!(s, " {b}")?;
                }
            }
            Operand::Lane(i) => write!(s, " {i}")?,
            Operand::Bound(value) => write!(s, " {value}")?,
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
fn body(data: &[u8], env: &Env) -> Res<String> {
    candidate_body(data, env, &mut Default::default())
}

fn candidate_body(
    data: &[u8],
    env: &Env,
    references: &mut std::collections::BTreeSet<u32>,
) -> Res<String> {
    use Operator::*;
    let b = FunctionBody::new(BinaryReader::new(data, 0));
    let mut s = String::new();
    let mut slots = 0;
    for local in b.get_locals_reader()? {
        let (n, t) = local?;
        if n > 256 - slots {
            return Err("too many environment locals".into());
        }
        let t = env.value(t)?;
        slots += n;
        for _ in 0..n {
            write!(s, "(local {t})")?
        }
    }
    // Preserve byte offsets so the ordinary operator reader still checks
    // nesting, including legacy exception blocks. Replace only the exact
    // instructions it cannot parse, leaving their original spelling at the
    // start of each temporary run of nops.
    let mut projected = std::borrow::Cow::Borrowed(data);
    let mut sites = BTreeMap::new();
    if data
        .windows(2)
        .any(|v| matches!(v,[0xfd,0xa0..=0xa2|0xb0..=0xcf]|[0xfc,0x30|0x31|0x80..=0xbb]))
    {
        let mut raw = b.get_operators_reader()?.get_binary_reader();
        while !raw.eof() {
            let start = raw.original_position() as usize;
            let tag = data[start];
            if matches!(tag, 0xfc | 0xfd) {
                let mut p = raw.clone();
                p.read_u8()?;
                if let Some(text) = half_text::bound_binary(tag, &mut p, |array, i| {
                    let values = if array { &env.types } else { &env.memories };
                    Ok(binding(values, i)?.to_owned())
                })? {
                    let end = p.original_position() as usize;
                    projected.to_mut()[start..end].fill(1);
                    sites.insert(start, (end, text));
                    raw = p;
                    continue;
                }
            }
            raw.visit_operator(&mut half_lower::Skip(tag))?;
        }
    }
    let body = FunctionBody::new(BinaryReader::new(&projected, 0));
    let mut r = body.get_operators_reader()?;
    while !r.eof() {
        if !sites.is_empty()
            && let Some((end, text)) = sites.get(&(r.original_position() as usize))
        {
            while (r.original_position() as usize) < *end {
                r.read()?;
            }
            write!(s, " {text}")?;
            continue;
        }
        let op = r.read()?;
        match op {
            End if r.eof() => {
                // An end closing an inner block cannot also close the function.
                r.finish()?;
                return Ok(s);
            }
            Operator::BrTable { targets } => {
                s.push_str(" br_table");
                for target in targets.targets() {
                    write!(s, " {}", target?)?;
                }
                write!(s, " {}", targets.default())?;
            }
            TypedSelect { ty } => write!(s, " select (result {})", env.value(ty)?)?,
            Block { blockty } | Loop { blockty } | If { blockty } | Try { blockty } => {
                let keyword = match op {
                    Block { .. } => "block",
                    Loop { .. } => "loop",
                    Try { .. } => "try",
                    _ => "if",
                };
                write!(s, " {keyword}")?;
                env.block(&mut s, blockty)?;
            }
            TryTable { try_table } => {
                s.push_str(" try_table");
                env.block(&mut s, try_table.ty)?;
                for clause in try_table.catches {
                    use wasmparser::Catch::*;
                    match clause {
                        One { tag, label } => {
                            write!(s, " (catch {} {label})", binding(&env.tags, tag)?)?
                        }
                        OneRef { tag, label } => {
                            write!(s, " (catch_ref {} {label})", binding(&env.tags, tag)?)?
                        }
                        All { label } => write!(s, " (catch_all {label})")?,
                        AllRef { label } => write!(s, " (catch_all_ref {label})")?,
                    }
                }
            }
            Throw { tag_index } => write!(s, " throw {}", binding(&env.tags, tag_index)?)?,
            ThrowRef => s.push_str(" throw_ref"),
            Catch { tag_index } => write!(s, " catch {}", binding(&env.tags, tag_index)?)?,
            CatchAll => s.push_str(" catch_all"),
            Rethrow { relative_depth } => write!(s, " rethrow {relative_depth}")?,
            Delegate { relative_depth } => write!(s, " delegate {relative_depth}")?,
            BrOnCast {
                relative_depth,
                from_ref_type,
                to_ref_type,
            }
            | BrOnCastFail {
                relative_depth,
                from_ref_type,
                to_ref_type,
            }
            | BrOnCastDescEq {
                relative_depth,
                from_ref_type,
                to_ref_type,
            }
            | BrOnCastDescEqFail {
                relative_depth,
                from_ref_type,
                to_ref_type,
            } => {
                let name = match op {
                    BrOnCast { .. } => "br_on_cast",
                    BrOnCastFail { .. } => "br_on_cast_fail",
                    BrOnCastDescEq { .. } => "br_on_cast_desc_eq",
                    _ => "br_on_cast_desc_eq_fail",
                };
                write!(
                    s,
                    " {name} {relative_depth} {} {}",
                    env.value(ValType::Ref(from_ref_type))?,
                    env.value(ValType::Ref(to_ref_type))?
                )?;
            }
            RefCastDescEqNonNull { hty } => {
                write!(s, " ref.cast_desc_eq (ref {})", env.heap(hty)?)?
            }
            RefCastDescEqNullable { hty } => {
                write!(s, " ref.cast_desc_eq (ref null {})", env.heap(hty)?)?
            }
            ContNew { cont_type_index } => {
                write!(s, " cont.new {}", binding(&env.types, cont_type_index)?)?
            }
            ContBind {
                argument_index,
                result_index,
            } => write!(
                s,
                " cont.bind {} {}",
                binding(&env.types, argument_index)?,
                binding(&env.types, result_index)?
            )?,
            Suspend { tag_index } => write!(s, " suspend {}", binding(&env.tags, tag_index)?)?,
            Switch {
                cont_type_index,
                tag_index,
            } => write!(
                s,
                " switch {} {}",
                binding(&env.types, cont_type_index)?,
                binding(&env.tags, tag_index)?
            )?,
            Resume {
                cont_type_index,
                resume_table,
            } => {
                write!(s, " resume {}", binding(&env.types, cont_type_index)?)?;
                env.handlers(&mut s, resume_table)?;
            }
            ResumeThrowRef {
                cont_type_index,
                resume_table,
            } => {
                write!(
                    s,
                    " resume_throw_ref {}",
                    binding(&env.types, cont_type_index)?
                )?;
                env.handlers(&mut s, resume_table)?;
            }
            ResumeThrow {
                cont_type_index,
                tag_index,
                resume_table,
            } => {
                write!(
                    s,
                    " resume_throw {} {}",
                    binding(&env.types, cont_type_index)?,
                    binding(&env.tags, tag_index)?
                )?;
                env.handlers(&mut s, resume_table)?;
            }
            RefFunc { function_index } => {
                references.insert(function_index);
                write!(s, " ref.func {}", binding(&env.funcs, function_index)?)?
            }
            RefCastNonNull { hty } => write!(s, " ref.cast (ref {})", env.heap(hty)?)?,
            RefCastNullable { hty } => write!(s, " ref.cast (ref null {})", env.heap(hty)?)?,
            RefTestNonNull { hty } => write!(s, " ref.test (ref {})", env.heap(hty)?)?,
            RefTestNullable { hty } => write!(s, " ref.test (ref null {})", env.heap(hty)?)?,
            RefNull { hty } => write!(s, " ref.null {}", env.heap(hty)?)?,
            RefIsNull => s.push_str(" ref.is_null"),
            RefAsNonNull => s.push_str(" ref.as_non_null"),
            BrOnNull { relative_depth } => write!(s, " br_on_null {relative_depth}")?,
            BrOnNonNull { relative_depth } => write!(s, " br_on_non_null {relative_depth}")?,
            CallRef { type_index } => write!(s, " call_ref {}", binding(&env.types, type_index)?)?,
            ReturnCallRef { type_index } => {
                write!(s, " return_call_ref {}", binding(&env.types, type_index)?)?
            }
            CallIndirect {
                type_index,
                table_index,
            }
            | ReturnCallIndirect {
                type_index,
                table_index,
            } => {
                let prefix = if matches!(op, CallIndirect { .. }) {
                    ""
                } else {
                    "return_"
                };
                write!(
                    s,
                    " {prefix}call_indirect {} (type {})",
                    binding(&env.tables, table_index)?,
                    binding(&env.types, type_index)?
                )?;
            }
            TableGet { table }
            | TableSet { table }
            | TableGrow { table }
            | TableSize { table }
            | TableFill { table } => {
                let name = match op {
                    TableGet { .. } => "get",
                    TableSet { .. } => "set",
                    TableGrow { .. } => "grow",
                    TableSize { .. } => "size",
                    _ => "fill",
                };
                write!(s, " table.{name} {}", binding(&env.tables, table)?)?;
            }
            TableCopy {
                dst_table,
                src_table,
            } => write!(
                s,
                " table.copy {} {}",
                binding(&env.tables, dst_table)?,
                binding(&env.tables, src_table)?
            )?,
            MemoryDiscard { mem } => write!(s, " memory.discard {}", env.memory(mem)?)?,
            LocalGet { local_index } => write!(s, " local.get {local_index}")?,
            LocalSet { local_index } => write!(s, " local.set {local_index}")?,
            LocalTee { local_index } => write!(s, " local.tee {local_index}")?,
            I32Const { value } => write!(s, " i32.const {value}")?,
            I64Const { value } => write!(s, " i64.const {value}")?,
            F32Const { value } => write!(
                s,
                " f32.const {}",
                float_literal(value.bits().into(), 23, 8)
            )?,
            F64Const { value } => write!(s, " f64.const {}", float_literal(value.bits(), 52, 11))?,
            MemorySize { mem } => write!(s, " memory.size {}", env.memory(mem)?)?,
            MemoryGrow { mem } => write!(s, " memory.grow {}", env.memory(mem)?)?,
            MemoryFill { mem } => write!(s, " memory.fill {}", env.memory(mem)?)?,
            MemoryCopy { dst_mem, src_mem } => write!(
                s,
                " memory.copy {} {}",
                env.memory(dst_mem)?,
                env.memory(src_mem)?
            )?,
            Br { relative_depth } => write!(s, " br {relative_depth}")?,
            BrIf { relative_depth } => write!(s, " br_if {relative_depth}")?,
            Call { function_index } | ReturnCall { function_index } => write!(
                s,
                " {} {}",
                if matches!(op, Call { .. }) {
                    "call"
                } else {
                    "return_call"
                },
                env.funcs
                    .get(function_index as usize)
                    .ok_or("function outside environment")?
            )?,
            GlobalGet { global_index } => env.global(&mut s, global_index, "global.get", None)?,
            GlobalSet { global_index } => env.global(&mut s, global_index, "global.set", None)?,
            other => intrinsic(other, env, &mut s)?,
        }
    }
    Err("missing end".into())
}
// Runtime type words carry the original abstract heap kind, shared,
// non-null and exact bits, then the canonical module type index plus one.
fn concrete(m: &Module, t: u32) -> u64 {
    let i = t as usize;
    let kind = if m.arrays.contains_key(&i) {
        0x6a
    } else if m.private.contains(&i) {
        0x6e
    } else if m.object[i] {
        0x6b
    } else if m.continuations.contains_key(&t) {
        0x68
    } else {
        0x70
    };
    ((1 + m.canonical(t) as u64) << 12) | kind | ((m.shared_types[i] as u64) << 8)
}
fn value_type(m: &Module, t: ValType) -> u64 {
    match t {
        ValType::I32 => 0x7f,
        ValType::I64 => 0x7e,
        ValType::F32 => 0x7d,
        ValType::F64 => 0x7c,
        ValType::V128 => 0x7b,
        ValType::Ref(r) => {
            let ty = match r.heap_type() {
                HeapType::Abstract { shared, ty } => {
                    use AbstractHeapType::*;
                    let kind = match ty {
                        Func => 0x70,
                        Extern => 0x6f,
                        Any => 0x6e,
                        Eq => 0x6d,
                        I31 => 0x6c,
                        Struct => 0x6b,
                        Array => 0x6a,
                        Exn => 0x69,
                        Cont => 0x68,
                        None => 0x71,
                        NoExtern => 0x72,
                        NoFunc => 0x73,
                        NoExn => 0x74,
                        NoCont => 0x75,
                    };
                    kind | ((shared as u64) << 8)
                }
                HeapType::Concrete(i) | HeapType::Exact(i) => {
                    let Some(t) = i.as_module_index() else {
                        return 0;
                    };
                    concrete(m, t) | (u64::from(matches!(r.heap_type(), HeapType::Exact(_))) << 10)
                }
            };
            ty | (u64::from(!r.is_nullable()) << 9)
        }
    }
}
fn signature(m: &Module, sig: &FuncType) -> String {
    let types = |vals: &[ValType]| vals.iter().map(|&v| value_type(m, v)).collect::<Vec<_>>();
    format!(
        "dynamic::Signature{{params:&{:?},results:&{:?}}}",
        types(sig.params()),
        types(sig.results())
    )
}

pub fn encode(text: &str, globals: &mut string_text::Globals) -> Res<(Vec<u8>, constructors::Map)> {
    encode_with_phase(text, globals, None)
}
pub(super) fn encode_with_phase(
    text: &str,
    globals: &mut string_text::Globals,
    phase: Option<&phase::Environment>,
) -> Res<(Vec<u8>, constructors::Map)> {
    use TokenKind::{BlockComment, Id, LineComment, RParen, Whitespace};
    let mut tokens = vec![];
    for t in Lexer::new(text).iter(0) {
        let t = t?;
        if !matches!(t.kind, LineComment | BlockComment | Whitespace) {
            tokens.push(t)
        }
    }
    let mut prefix = "$__igata_dynamic".to_string();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    let name = |i: usize| -> Res<&str> {
        let t = tokens
            .get(i)
            .filter(|t| matches!(t.kind, Id | TokenKind::Integer(_)))
            .ok_or("expected named environment operand")?;
        Ok(t.src(text))
    };
    let word = |i: usize| tokens.get(i).map(|t| t.src(text)).unwrap_or("");
    let mut i = 0;
    let mut s = String::new();
    let mut envs = BTreeMap::new();
    let mut sites = vec![];
    let mut site_ids = BTreeMap::new();
    let mut call_ranges = Vec::new();
    let mut candidates = vec![];
    while i + 1 < tokens.len() {
        if word(i) == "(" && word(i + 1) == "env" {
            let id = name(i + 2)?;
            i += 3;
            let mut env = Env::default();
            while word(i) == "(" {
                let dest = match word(i + 1) {
                    "func" => &mut env.funcs,
                    "global" => &mut env.globals,
                    "memory" => &mut env.memories,
                    "type" => &mut env.types,
                    "table" => &mut env.tables,
                    "tag" => &mut env.tags,
                    _ => return Err("unsupported AOT environment kind".into()),
                };
                i += 2;
                while word(i) != ")" {
                    dest.push(name(i)?);
                    i += 1;
                }
                i += 1;
            }
            if word(i) != ")" || envs.insert(id, env).is_some() {
                return Err("invalid environment".into());
            }
            i += 1;
            continue;
        }
        if word(i) == "func.new" {
            // Reuse only within a single module. Code memory, expected
            // signature and environment all contribute to cache identity.
            let key = (name(i + 1)?, name(i + 2)?, name(i + 3)?);
            let id = site_ids.entry(key).or_insert_with(|| {
                sites.push(key);
                sites.len() - 1
            });
            let begin = s.len();
            write!(s, "call {prefix}{id} ")?;
            call_ranges.push(begin..s.len());
            i += 4;
            continue;
        }
        if word(i) == "(" && word(i + 1) == "data" && word(i + 2).starts_with("$code_") {
            let mut depth = 1;
            let mut bytes = Vec::new();
            for t in &tokens[i + 3..] {
                match t.kind {
                    TokenKind::LParen => depth += 1,
                    RParen => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    TokenKind::String if depth == 1 => bytes.extend_from_slice(&t.string(text)),
                    _ => {}
                }
            }
            if bytes.len() <= 4096 && candidates.len() < 64 && !candidates.contains(&bytes) {
                candidates.push(bytes);
            }
        }
        s.push_str(word(i));
        s.push(' ');
        i += 1;
    }
    if tokens.last().is_none_or(|t| t.kind != RParen) {
        return Err("invalid function environment".into());
    }
    // Candidate segments are optional hints. Bound compile-time work
    // without rejecting modules that can use the generated decoder.
    candidates.truncate(64 / sites.len().max(1));
    let mut probe = s.clone();
    // Resolve every binding even if no valid candidate happens to use it.
    // Probe exports are never present in the generated guest.
    for (i, env) in envs.values().enumerate() {
        for (kind, names) in [
            ("func", &env.funcs),
            ("global", &env.globals),
            ("memory", &env.memories),
            ("tag", &env.tags),
            ("table", &env.tables),
        ] {
            for (j, id) in names.iter().enumerate() {
                write!(probe, r#"(export "{prefix}_{kind}_{i}_{j}" ({kind} {id}))"#)?;
            }
        }
    }
    // A numeric type binding cannot refer to the implicit signatures of
    // the private probe functions. Count types before adding any probes.
    // At this stage only declarations matter, so the eventual calls can
    // be replaced with nops. Named imports use the WAT resolver directly.
    let numeric = envs
        .values()
        .flat_map(|e| &e.types)
        .any(|t| !t.starts_with('$'));
    let mut unused = None;
    let type_limit = if sites.is_empty() || numeric {
        let mut decls = String::with_capacity(s.len() + 1);
        let mut at = 0;
        for range in call_ranges {
            decls.push_str(&s[at..range.start]);
            decls.push_str("nop ");
            at = range.end;
        }
        decls.push_str(&s[at..]);
        decls.push(')');
        let original = if sites.is_empty() {
            freeze::encode(&decls, globals)?
        } else {
            freeze::encode(&decls, &mut Default::default())?
        };
        let mut count = 0;
        for section in Parser::new(0).parse_all(&original.0) {
            match section? {
                Payload::TypeSection(types) => {
                    for group in types {
                        count += group?.types().len();
                    }
                    break;
                }
                Payload::CodeSectionStart { .. } => break,
                _ => {}
            }
        }
        if sites.is_empty() {
            unused = Some(original);
        }
        count
    } else {
        usize::MAX
    };
    if let Some(p) = phase
        && !sites.is_empty()
    {
        write!(probe, r#"(export "{prefix}_clock" (global {}))"#, p.clock)?;
    }
    for i in 0..sites.len().max(1) {
        if let Some((mem, ty, _)) = sites.get(i) {
            write!(
                probe,
                "(func {prefix}{i} (param i32 i32) (result (ref {ty})) memory.size {mem} drop "
            )?;
        } else {
            probe.push_str("(func ");
        }
        if i == 0 {
            // Core WAT cannot export types. Let its name resolver resolve
            // references in the body of a throwaway probe instead.
            for env in envs.values() {
                for name in &env.types {
                    write!(probe, "ref.null {name} drop ")?;
                }
            }
        }
        probe.push_str("unreachable)");
    }
    probe.push(')');
    let (mut bytes, nested) = freeze::encode(&probe, &mut Default::default())?;
    half_lower::decode(&mut bytes)?;
    let (m, bodies) = parse(&bytes)?;
    let offset = bodies
        .len()
        .checked_sub(sites.len().max(1) + nested.len())
        .ok_or("invalid site count")?;
    // Numeric bindings must not reach the private site functions appended
    // to the probe. Parse WAT numbers exactly, including hexadecimal indices.
    for env in envs.values() {
        for id in &env.funcs {
            if !id.starts_with('$') {
                let buf = wast::parser::ParseBuffer::new(id)?;
                if wast::parser::parse::<u32>(&buf)? as usize
                    >= phase.map_or(m.imports.len() + offset, |p| p.functions)
                {
                    return Err("function outside original module".into());
                }
            }
        }
    }
    let mut bindings = BTreeMap::new();
    for item in Parser::new(0).parse_all(&bytes) {
        if let Payload::ExportSection(exports) = item? {
            for entry in exports {
                let entry = entry?;
                bindings.insert(entry.name, entry.index);
            }
            break;
        }
    }
    if let Some(p) = phase {
        for (i, env) in envs.values_mut().enumerate() {
            for j in 0..env.globals.len() {
                let index = bindings
                    .get(format!("{prefix}_global_{i}_{j}").as_str())
                    .ok_or("missing phase binding")?;
                if let Some((start, frozen)) = p
                    .globals
                    .get(*index as usize)
                    .ok_or("global outside original module")?
                {
                    env.guards.insert(j, (p.clock.clone(), *start, *frozen));
                }
            }
        }
    }
    let mut bound_types = Vec::new();
    let mut refs = bodies[offset].1.get_operators_reader()?;
    if !sites.is_empty() {
        refs.read()?;
        refs.read()?;
    }
    let type_count = type_limit.min(m.types.len());
    for env in envs.values_mut() {
        let mut ids = Vec::new();
        for _ in &env.types {
            let Operator::RefNull {
                hty: HeapType::Concrete(idx),
            } = refs.read()?
            else {
                return Err("missing type binding".into());
            };
            let id = idx.as_module_index().ok_or("invalid type binding")?;
            if id as usize >= type_count {
                return Err("type outside original module".into());
            }
            if m.private.contains(&(id as usize)) {
                env.private_types.insert(ids.len() as u32);
            }
            ids.push(id);
            refs.read()?;
        }
        bound_types.push(ids);
    }
    if let Some(original) = unused {
        return Ok(original);
    }
    let mut dynamic = constructors::Map::new();
    let mut funcs = String::new();
    // Lower each (environment, signature, body) once. Separate sites
    // still receive separate identity and code-memory checks.
    let mut code_memories = Vec::new();
    let mut matches = BTreeMap::new();
    let mut pending = Vec::new();
    for (i, &(_, ty, id)) in sites.iter().enumerate() {
        let env = envs.get(id).ok_or("unknown environment")?;
        let Operator::MemorySize { mem: index } =
            bodies[offset + i].1.get_operators_reader()?.read()?
        else {
            return Err("invalid code memory".into());
        };
        let memory = m.memories.get(index as usize).ok_or("unknown memory")?;
        code_memories.push((index, memory));
        if matches.contains_key(&(id, ty)) {
            continue;
        }
        matches.insert((id, ty), Vec::new());
        for (j, data) in candidates.iter().enumerate() {
            let mut references = std::collections::BTreeSet::new();
            let Ok(code) = candidate_body(data, env, &mut references) else {
                continue;
            };
            let label = format!("{prefix}{i}_{j}");
            let mut f = format!("(func {label} (type {ty}) {code})(elem declare func {label}");
            for target in references {
                write!(f, " {}", binding(&env.funcs, target)?)?;
            }
            f.push(')');
            pending.push(((id, ty), data, f));
        }
    }
    if !pending.is_empty() {
        // One module parse supplies independent validators for every
        // candidate. Rejecting a body does not disqualify its neighbors.
        probe.pop();
        for (_, _, f) in &pending {
            probe.push_str(f);
        }
        probe.push(')');
        let (mut trial, nested) = freeze::encode(&probe, &mut Default::default())?;
        half_lower::decode(&mut trial)?;
        let (candidate_module, fs) = parse(&trial)?;
        let start = fs
            .len()
            .checked_sub(nested.len() + pending.len())
            .ok_or("invalid candidate count")?;
        let mut checker = private::BodyChecker::default();
        let mut target = u32::try_from(m.imports.len() + offset + sites.len())?;
        for ((key, data, f), candidate) in pending.into_iter().zip(fs.into_iter().skip(start)) {
            if checker.check(&candidate_module, &candidate).is_ok() {
                funcs.push_str(&f);
                matches
                    .get_mut(&key)
                    .ok_or("missing candidate site")?
                    .push((data.clone(), target));
                target = target.checked_add(1).ok_or("too many code hints")?;
            }
        }
    }
    // Compare the checked input range to a compact table. The runtime
    // uses this exact ordering on both private and shared snapshots.
    for candidates in matches.values_mut() {
        candidates.sort_unstable_by(|(a, _), (b, _)| (a.len(), a).cmp(&(b.len(), b)));
    }
    for (i, &(_, ty, id)) in sites.iter().enumerate() {
        let env = envs.get(id).ok_or("unknown environment")?;
        let (index, memory) = code_memories[i];
        let at = memory.index_type();
        write!(
            s,
            "(func {prefix}{i} (param {at} {at}) (result (ref {ty})) unreachable)"
        )?;
        let hints = matches[&(id, ty)].clone();
        // Preserve environment-local indices, including repeated names.
        let k = envs
            .keys()
            .position(|&name| name == id)
            .ok_or("missing environment")?;
        let indices = |kind: &str, count: usize| -> Res<Vec<u32>> {
            (0..count)
                .map(|j| {
                    bindings
                        .get(format!("{prefix}_{kind}_{k}_{j}").as_str())
                        .copied()
                        .ok_or_else(|| "missing binding".into())
                })
                .collect()
        };
        let mut calls = indices("func", env.funcs.len())?;
        calls.extend(hints.iter().map(|(_, target)| *target));
        if !env.types.is_empty() {
            // Like a static indirect call, a runtime target can name a
            // compatible table entry even without other static callers.
            for (index, &actual) in m.funcs.iter().enumerate().take(offset + m.imports.len()) {
                let mut at = Some(actual);
                while let Some(t) = at {
                    if bound_types[k].iter().any(|&wanted| {
                        m.canonical(*m.continuations.get(&wanted).unwrap_or(&wanted))
                            == m.canonical(t)
                    }) {
                        calls.push(index as u32);
                        break;
                    }
                    at = m.parents[t as usize];
                }
            }
        }
        let site_id = bodies[offset + i].0.index;
        let [ValType::Ref(r)] = m.sig(site_id).results() else {
            return Err("invalid dynamic function type".into());
        };
        let HeapType::Concrete(t) = r.heap_type() else {
            return Err("expected a concrete function type".into());
        };
        let t = t.as_module_index().ok_or("invalid environment type")?;
        if m.object[t as usize] || m.continuations.contains_key(&t) {
            return Err("func.new requires a function type".into());
        }
        let mut guards = BTreeMap::new();
        for (&j, (_, start, frozen)) in &env.guards {
            let clock = bindings
                .get(format!("{prefix}_clock").as_str())
                .ok_or("missing phase clock")?;
            guards.insert(j, (*clock, *start, *frozen));
        }
        let decl = Bindings {
            id: i,
            memory: index,
            ty: t,
            functions: calls[..env.funcs.len()].to_vec(),
            hints,
            globals: indices("global", env.globals.len())?,
            guards,
            memories: indices("memory", env.memories.len())?,
            types: bound_types[k].clone(),
            tables: indices("table", env.tables.len())?,
            tags: indices("tag", env.tags.len())?,
        };
        dynamic.insert(site_id, constructors::Constructor::dynamic(decl, calls));
    }
    s.push_str(&funcs);
    s.push(')');
    let (bytes, mut map) = freeze::encode(&s, globals)?;
    map.append(&mut dynamic);
    Ok((bytes, map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_must_resolve_inside_the_original_module() {
        let module = r#"(module
            (type $t (func))
            (memory 1)
            (global $g i32 (i32.const 42))
            (env $e (func $entry) (global $g))
            (func $entry i32.const 0 i32.const 0 func.new 0 0 $e drop))"#;
        let validate = |s: &str| encode(s, &mut Default::default()).is_ok();
        assert!(validate(module));
        for id in ["0", "0x0", "1", "$missing"] {
            let with_memory = module.replace("(env $e", &format!("(env $e (memory {id})"));
            assert_eq!(validate(&with_memory), matches!(id, "0" | "0x0"));
        }
        assert!(validate(&module.replace("(func $entry)", "(func 0x0)")));
        // Index one is the private site wrapper in the probe.
        for bad in ["$missing", "1", "0x1", "0xffff_ffff"] {
            assert!(!validate(
                &module.replace("(func $entry)", &format!("(func {bad})"))
            ));
        }
        assert!(!validate(&module.replace("(global $g)", "(global 1)")));
        assert!(validate(
            &module.replace("(memory 1)", "(memory 1 1 shared)")
        ));
    }

    #[test]
    fn identical_hints_share_one_specialization_and_bad_neighbors_are_skipped() {
        let text = r#"(module
            (type $t (func (result i32)))
            (memory 1) (memory 1) (env $e)
            (data $code_bad "\00\42\00\0b")
            (data $code_a "\00\41\2a\0b")
            (data $code_b "\00\41\2a\0b")
            (func i32.const 0 i32.const 4 func.new 0 $t $e drop
                  i32.const 4 i32.const 4 func.new 0 $t $e drop
                  i32.const 4 i32.const 4 func.new 1 $t $e drop))"#;
        let (bytes, map) = encode(text, &mut Default::default()).unwrap();
        assert_eq!(map.len(), 2);
        // One caller, two runtime sites and one shared candidate body.
        assert_eq!(parse(&bytes).unwrap().1.len(), 4);
    }

    #[test]
    fn bound_calls_and_exception_handlers_specialize_independently() {
        let text = include_str!("../tests/guests/environment_bindings.wat");
        let count = |source: &str| {
            let (mut bytes, _) = encode(source, &mut Default::default()).unwrap();
            half_lower::decode(&mut bytes).unwrap();
            parse(&bytes).unwrap().1.len()
        };
        let base = count(&text.replace("$code_", "$opaque_"));
        let valid = text.matches("$code_").count();
        assert_eq!(count(text), base + valid);
        let extra = text.replacen(
            "(memory 1)",
            r#"(memory 1)
            (data $code_bad_type "\00\20\00\41\00\11\02\00\0b")
            (data $code_bad_table "\00\fc\10\09\0b")
            (data $code_bad_tag "\00\20\00\08\09\0b")
            (data $code_bad_local "\01\01\63\09\41\00\0b")
            (data $code_bad_stack "\00\11\00\00\0b")"#,
            1,
        );
        assert_eq!(count(&extra), base + valid);
    }

    #[test]
    fn unused_environments_validate_without_emitting_helpers() {
        let text = r#"(module (type $t (func)) (func $f (type $t)) (env $e (type $t) (func $f)))"#;
        let (bytes, map) = encode(text, &mut Default::default()).unwrap();
        assert!(map.is_empty());
        assert_eq!(parse(&bytes).unwrap().1.len(), 1);
        for invalid in [
            text.replace("(type $t) (func $f)", "(type 9) (func $f)"),
            text.replace("(func $f)))", "(func 1)))"),
            "(module (env $e (type 0)))".to_string(),
            "(module (memory 1) (type $t (func)) (env $e (type 1))
             (func (type $t) i32.const 0 i32.const 0 func.new 0 $t $e drop))"
                .to_string(),
            "(module (memory 1) (type $t (func)) (env $e (type 9999))
             (func i32.const 0 i32.const 0 func.new 0 $t $e drop))"
                .to_string(),
        ] {
            assert!(
                encode(&invalid, &mut Default::default()).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn atomic_hints_check_the_phase_before_touching_storage() {
        let env = Env {
            globals: vec!["$old", "$new"],
            guards: BTreeMap::from([
                (0, ("$clock".into(), 2, false)),
                (1, ("$clock".into(), 3, true)),
            ]),
            ..Default::default()
        };
        let old = body(&[0, 0xfe, 0x51, 1, 0, 11], &env).unwrap();
        assert_eq!(
            old.trim(),
            "global.get $clock i32.const 2 i32.ne if unreachable end global.atomic.rmw.add acqrel $old"
        );
        let new = body(&[0, 0xfe, 0x4f, 0, 1, 11], &env).unwrap();
        assert_eq!(
            new.trim(),
            "global.get $clock i32.const 3 i32.lt_u if unreachable end global.atomic.get seqcst $new ref.as_non_null"
        );
        for op in 0x50..=0x57 {
            assert!(body(&[0, 0xfe, op, 0, 1, 11], &env).is_err());
        }
    }

    #[test]
    fn continuation_hints_relocate_all_bound_indices() {
        let text = include_str!("../tests/guests/environment_cont.wat");
        let count = |source: &str| {
            let (bytes, _) = encode(source, &mut Default::default()).unwrap();
            parse(&bytes).unwrap().1.len()
        };
        let base = count(&text.replace("$code_", "$opaque_"));
        assert_eq!(count(text), base + text.matches("$code_").count());
        let env = Env {
            types: vec!["$k"],
            tags: vec!["$tag"],
            ..Default::default()
        };
        for op in [
            &[224, 1][..],
            &[225, 0, 1],
            &[226, 1],
            &[227, 0, 1, 1, 1],
            &[228, 0, 1, 0],
            &[229, 1, 0],
            &[230, 0, 1],
        ] {
            let mut data = vec![0];
            data.extend(op);
            data.push(11);
            assert!(body(&data, &env).is_err(), "{op:?}");
        }
    }

    #[test]
    fn assigned_float_hints_rebind_memory_and_preserve_each_opcode() {
        let env = Env {
            memories: vec!["$scratch"],
            types: vec!["$array"],
            ..Default::default()
        };
        for op in (0x80..=0xbb).chain(0x120..=0x122).chain(0x130..=0x14f) {
            let mut code = vec![
                0,
                if op < 256 { 0xfc } else { 0xfd },
                op as u8 | 0x80,
                (op >> 7) as u8,
            ];
            if matches!(op, 0x121 | 0x122) {
                code.push(7);
            }
            code.push(11);
            let text = body(&code, &env).unwrap();
            let bytes = half_text::encode(&format!("(module (func {text}))")).unwrap();
            assert!(bytes.ends_with(&code), "{op:#x}: {text}");
        }
        for op in [0x30, 0x31] {
            let text = body(&[0, 0xfc, op, 1, 5, 11], &env).unwrap();
            assert!(text.contains("$scratch offset=5 align=2"), "{text}");
            let text = body(&[0, 0xfc, op, 0x20, 0, 9, 11], &env).unwrap();
            assert!(text.contains("(type $array) offset=9 align=1"), "{text}");
            for flags in [0x02, 0x10, 0x60] {
                assert!(body(&[0, 0xfc, op, flags, 0, 0, 11], &env).is_err());
            }
            assert!(body(&[0, 0xfc, op, 0x40, 1, 0, 11], &env).is_err());
        }
    }

    #[test]
    fn integer_mnemonics_round_trip_to_the_same_opcode() {
        let env = Env::default();
        for opcode in (0x45..=0x5a)
            .chain(0x67..=0x8a)
            .chain([0xa7, 0xac, 0xad])
            .chain(0xc0..=0xc4)
        {
            // Isolate spelling and opcode identity. Candidate validation
            // and execution with actual operands are covered separately.
            let code = [0, opcode, 0x0b];
            let text = body(&code, &env).unwrap();
            let bytes = wat::parse_str(format!("(module (func {text}))")).unwrap();
            assert!(bytes.ends_with(&code), "{opcode:#x}: {text}");
        }
    }

    #[test]
    fn float_instructions_round_trip_bit_for_bit() {
        let round_trip = |code: &[u8]| {
            let text = body(code, &Env::default()).unwrap();
            let bytes = wat::parse_str(format!("(module (func {text}))")).unwrap();
            assert!(bytes.ends_with(code), "{code:x?}: {text}");
        };
        for opcode in (0x5b..=0x66)
            .chain(0x8b..=0xa6)
            .chain(0xa8..=0xab)
            .chain(0xae..=0xbf)
        {
            round_trip(&[0, opcode, 0x0b]);
        }
        for sub in 0..=7 {
            round_trip(&[0, 0xfc, sub, 0x0b]);
        }
        // Exercise each exponent, including zero and all ones, with both
        // signs and several fractions (subnormal, quiet and signaling NaN).
        for (opcode, mantissa, exponent, width) in [(0x43, 23, 8, 4), (0x44, 52, 11, 8)] {
            for e in 0..1u64 << exponent {
                for f in [0, 1, 1u64 << (mantissa - 1), (1u64 << mantissa) - 1] {
                    for sign in [0u64, 1] {
                        let bits = ((sign << exponent | e) << mantissa) | f;
                        let mut code = vec![0, opcode];
                        code.extend_from_slice(&bits.to_le_bytes()[..width]);
                        code.push(0x0b);
                        round_trip(&code);
                    }
                }
            }
        }
    }

    #[test]
    fn memory_instructions_round_trip_with_nonzero_bindings() {
        let env = Env {
            memories: vec!["0", "1"],
            ..Default::default()
        };
        let round_trip = |code: &[u8]| {
            let text = body(code, &env).unwrap();
            let bytes = wat::parse_str(format!("(module (memory 1) (memory i64 1) (func {text}))"))
                .unwrap();
            assert!(bytes.ends_with(code), "{code:x?}: {text}");
        };
        for opcode in 0x28..=0x3e {
            round_trip(&[0, opcode, 0x40, 1, 0x80, 0x80, 0x80, 0x80, 0x10, 0x0b]);
            assert!(body(&[0, opcode, 0x44, 1, 0, 0x0b], &env).is_err());
            assert!(body(&[0, opcode, 0x40, 2, 0, 0x0b], &env).is_err());
        }
        for op in [0x3f, 0x40] {
            round_trip(&[0, op, 1, 0x0b]);
        }
        round_trip(&[0, 0xfc, 10, 1, 0, 0x0b]);
        round_trip(&[0, 0xfc, 11, 1, 0x0b]);
    }

    #[test]
    fn every_operator_has_an_explicit_environment_outcome() {
        use std::collections::BTreeSet;
        use wasm_encoder::Encode;
        macro_rules! catalog {
            ($( @$proposal:ident $name:ident $({ $($arg:ident: $ty:ty),* })? => $visit:ident ($($ann:tt)*))*) => {
                (BTreeSet::from([$(stringify!($name)),*]), |op: Operator<'_>| match op {
                    $(Operator::$name $({ $($arg: _),* })? => stringify!($name),)*
                    _ => panic!("unknown operator"),
                })
            }
        }
        let (mut missing, name) = wasmparser::for_each_operator!(catalog);
        let env = Env {
            funcs: vec!["0"],
            globals: vec!["0"],
            memories: vec!["0"],
            tables: vec!["0"],
            tags: vec!["0"],
            types: vec!["0"],
            ..Default::default()
        };
        // Enumerate wire codes independently of the published catalog.
        // The probe checks immediate encoding, not stack types. Use zero
        // operands except for structured delimiters and typed select.
        let mut inspect = |mut code: Vec<u8>, nested: bool| {
            code.extend_from_slice(&[0; 32]);
            let f = FunctionBody::new(BinaryReader::new(&code, 0));
            let mut r = f.get_operators_reader().unwrap();
            if nested {
                r.read().unwrap();
            }
            let Ok(op) = r.read() else {
                return;
            };
            let op = name(op);
            missing.remove(op);
            code.truncate(r.original_position() as usize);
            if matches!(
                op,
                "Block" | "Loop" | "If" | "Try" | "TryTable" | "Else" | "Catch" | "CatchAll"
            ) {
                code.push(11);
            }
            if op != "End" {
                code.push(11);
            }
            if matches!(
                op,
                "ArrayNewData"
                    | "ArrayNewElem"
                    | "ArrayInitData"
                    | "ArrayInitElem"
                    | "MemoryInit"
                    | "DataDrop"
                    | "TableInit"
                    | "ElemDrop"
                    | "TypedSelectMulti"
            ) {
                assert!(body(&code, &env).is_err(), "{op}");
                return;
            }
            let text = body(&code, &env).unwrap_or_else(|e| panic!("{op}: {e}"));
            let bytes = wat::parse_str(format!(
                "(module (type (func)) (memory 1 1 shared) (func {text}))"
            ))
            .unwrap_or_else(|e| panic!("{op}: {e}"));
            assert!(bytes.ends_with(&code), "{op}: {text} {code:x?}");
        };
        for op in 0..=0xfa {
            match op {
                5 => inspect(vec![0, 4, 64, op], true),
                7 | 24 | 25 => inspect(vec![0, 6, 64, op], true),
                _ => inspect(vec![0, op], false),
            }
        }
        inspect(vec![0, 28, 1, 127], false);
        for prefix in 0xfb..=0xfe {
            for sub in 0u32..=0x1ff {
                let mut code = vec![0, prefix];
                sub.encode(&mut code);
                inspect(code, false);
            }
        }
        assert!(missing.is_empty(), "unprobed operators: {missing:?}");
    }

    #[test]
    fn simd_and_threads_round_trip_every_opcode() {
        let env = Env {
            memories: vec!["0"],
            ..Default::default()
        };
        for (prefix, last, expected) in [(0xfd, 0x113u16, 256), (0xfe, 0x4e, 67)] {
            let mut count = 0;
            for sub in 0..=last {
                if prefix == 0xfe && sub == 4 {
                    // The separate pause proposal also uses the threads prefix.
                    assert_eq!(body(&[0, 0xfe, 4, 0x0b], &env).unwrap().trim(), "pause");
                    continue;
                }
                let mut code = vec![0, prefix];
                if sub >= 128 {
                    code.extend_from_slice(&[(sub as u8) | 128, (sub >> 7) as u8]);
                } else {
                    code.push(sub as u8);
                }
                // Decode one instruction with zero-filled immediates.
                // Leave reserved slots empty; count each supported one.
                code.extend_from_slice(&[0; 16]);
                let b = FunctionBody::new(BinaryReader::new(&code, 0));
                let mut reader = b.get_operators_reader().unwrap();
                if reader.read().is_err() {
                    continue;
                }
                let len = reader.original_position();
                code.truncate(len as usize);
                code.push(0x0b);
                let text = body(&code, &env).unwrap_or_else(|err| panic!("{code:x?}: {err}"));
                let bytes =
                    wat::parse_str(format!("(module (memory 1 1 shared) (func {text}))")).unwrap();
                assert!(bytes.ends_with(&code), "{code:x?}: {text}");
                count += 1;
            }
            assert_eq!(count, expected);
        }
        for code in [
            &[0, 0xfd, 0, 4, 0, 0x0b][..],
            &[0, 0xfd, 0x54, 0, 0, 1, 0x0b],
            &[0, 0xfe, 0x10, 2, 0, 0x0b],
            &[0, 0xfe, 0x1e, 2, 0, 0x0b],
        ] {
            assert!(body(code, &Env::default()).is_err());
        }
    }

    #[test]
    fn unbound_memory_never_defaults_to_the_code_memory() {
        let env = Env::default();
        for opcode in 0x28..=0x3e {
            assert!(body(&[0, opcode, 0, 0, 0x0b], &env).is_err());
        }
        for opcode in [0x3f, 0x40] {
            assert!(body(&[0, opcode, 0, 0x0b], &env).is_err());
        }
        for op in [&[0, 0xfc, 10, 0, 0, 0x0b][..], &[0, 0xfc, 11, 0, 0x0b]] {
            assert!(body(op, &env).is_err());
        }
    }

    #[test]
    fn candidate_boundaries_are_exact() {
        let env = Env::default();
        for body_bytes in [
            &[0, 2, 0x40, 0x0b][..], // Ends the block but not the function.
            &[0, 0x0b, 0x0b],
            &[0, 0x41, 0x80],
            &[0, 0x0e, 2, 0, 0x0b],
            &[0, 0x10, 0, 0x0b],
            &[0, 0x23, 0, 0x0b],
        ] {
            assert!(body(body_bytes, &env).is_err(), "{body_bytes:?}");
        }
        assert!(body(&[0, 2, 0x40, 0x0b, 0x0b], &env).is_ok());
    }
}
