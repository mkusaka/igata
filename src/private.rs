//! Post-MVP private value types from the type imports text draft.
//! The payload is immutable. A fresh recursion-group signature keeps it
//! nominal even when two private types have exactly the same fields.
use super::{Body, Module, Res, type_link};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use wasmparser::{types::CoreTypeId, *};

pub(super) const SECTION: &str = "igata.private.v1";

fn split<'a, 'b>(tokens: &'b [&'a str]) -> Res<(Option<&'a str>, &'b [&'a str])> {
    let ["(", "type", rest @ .., ")"] = tokens else {
        return Err("expected type declaration".into());
    };
    let (name, mut body) = match rest {
        [id, rest @ ..] if id.starts_with('$') => (Some(*id), rest),
        _ => (None, rest),
    };
    while let ["(", "export", _, ")", rest @ ..] = body {
        body = rest;
    }
    Ok((name, body))
}

fn identity(tokens: &[&str]) -> u32 {
    tokens
        .iter()
        .filter(|t| matches!(**t, "i32" | "i64"))
        .fold(0, |bits, t| bits << 1 | u32::from(*t == "i64"))
}
pub(super) fn payload(mut values: &[&str]) -> Res<String> {
    let mut fields = String::new();
    while let Some((&first, rest)) = values.split_first() {
        let n = if first == "(" {
            let mut depth = 1;
            2 + rest
                .iter()
                .position(|t| {
                    match *t {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })
                .ok_or("unclosed private field")?
        } else {
            1
        };
        if matches!(first, "i8" | "i16") || values.get(..2) == Some(&["(", "mut"]) {
            return Err("private fields must be immutable value types".into());
        }
        // The provider layout disappears at an opaque import boundary.
        // Check the value grammar here, before the WAT validator loses it.
        let ty = values[..n].join(" ");
        if !ty
            .strip_prefix("vec.")
            .is_some_and(|lane| super::flex::lanes::LANES.contains(&lane))
        {
            let transported = super::string_text::transport(&ty, false)?;
            let buf = wast::parser::ParseBuffer::new(&transported)?;
            wast::parser::parse::<wast::core::ValType>(&buf)?;
        }
        write!(fields, " (field {ty})")?;
        values = &values[n..];
    }
    Ok(fields)
}

pub(super) fn lower(text: &str) -> Res<String> {
    let groups = type_link::fields(text)?;
    let defs = type_link::declarations(&groups)?;
    let mut reserved = defs
        .iter()
        .map(|def| identity(def))
        .collect::<BTreeSet<_>>();
    let mut next = 0u32;
    let mut names = BTreeMap::new();
    let mut hidden = BTreeMap::new();
    let mut origins = BTreeMap::new();
    let mut indices = Vec::new();
    let mut out = String::from("(module ");
    let mut extras = 0u32;
    for group in groups {
        if let ["(", "export", _, "(", "type", ..] = group.tokens.as_slice() {
            // The provider reader consumes type exports independently.
            continue;
        }
        if !matches!(group.tokens.get(1), Some(&"type" | &"rec")) {
            out.push_str(&group.tokens.join(" "));
            out.push(' ');
            continue;
        }
        let rec = group.tokens[1] == "rec";
        let members = type_link::declarations(std::slice::from_ref(&group))?;
        let start = out.len();
        let mut fresh = false;
        for decl in &members {
            let index = u32::try_from(indices.len())?
                .checked_add(extras)
                .ok_or("type index overflow")?;
            indices.push(index);
            let (name, body) = split(decl)?;
            if let Some(name) = name
                && names.insert(name, index).is_some()
            {
                return Err("duplicate type name".into());
            }
            if let ["(", kind @ ("private" | "igata.opaque"), values @ .., ")"] = body {
                let opaque = *kind == "igata.opaque";
                hidden.insert(index, opaque);
                let fields = if opaque {
                    let [key] = values else {
                        return Err("expected opaque provider identity".into());
                    };
                    let key = key
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .filter(|s| {
                            !s.is_empty() && s.bytes().all(|c| c == b'_' || c.is_ascii_hexdigit())
                        })
                        .ok_or("invalid opaque provider identity")?;
                    origins.insert(index, key.to_owned());
                    String::new()
                } else {
                    payload(values)?
                };
                fresh = true;
                write!(
                    out,
                    "(type {} (struct {}))",
                    name.unwrap_or_default(),
                    fields
                )?;
            } else {
                if body.contains(&"private") || body.contains(&"igata.opaque") {
                    return Err("invalid private declaration".into());
                }
                write!(
                    out,
                    "(type {} {})",
                    name.unwrap_or_default(),
                    body.join(" ")
                )?;
            }
        }
        if fresh || rec {
            out.insert_str(start, "(rec ");
            if fresh {
                // Reserve an unused 32-bit signature. No source group can be
                // structurally equivalent to one with this trailing member.
                while !reserved.insert(next) {
                    next = next.checked_add(1).ok_or("too many private groups")?;
                }
                out.push_str("(type (func (param ");
                for bit in (0..32).rev() {
                    out.push_str(if next & (1 << bit) == 0 {
                        "i32 "
                    } else {
                        "i64 "
                    });
                }
                out.push_str(")))");
                extras += 1;
            }
            out.push(')');
        }
    }
    if hidden.is_empty() {
        return Err("private instruction without a private type".into());
    }
    out.push(')');
    let out = type_link::renumber(&out, indices, extras)?;
    let mut result = String::from("(module ");
    let mut meta = String::new();
    for id in hidden.keys() {
        if let Some(name) = origins.get(id) {
            write!(meta, "{id}:{name} ")?;
        } else {
            write!(meta, "{id} ")?;
        }
    }
    for group in type_link::fields(&out)? {
        for (i, &word) in group.tokens.iter().enumerate() {
            let mut token = word;
            if word.starts_with("struct.")
                || matches!(word, "private.new" | "private.get" | "ref.get_desc")
            {
                let off = if word.starts_with("struct.atomic.") {
                    2
                } else {
                    1
                };
                let target = *group.tokens.get(i + off).ok_or("missing type operand")?;
                let id = if target.starts_with('$') {
                    *names.get(target).ok_or("unknown type operand")?
                } else {
                    target.parse::<u32>()?
                };
                match (word, hidden.get(&id)) {
                    ("private.new", Some(false)) => token = "struct.new",
                    ("private.get", Some(false)) => token = "struct.get",
                    ("private.new" | "private.get", _) => {
                        return Err("expected a locally defined private type".into());
                    }
                    (_, Some(_)) => return Err("private type has no public fields".into()),
                    _ => {}
                }
            }
            result.push_str(token);
            result.push(' ');
        }
    }
    write!(result, "(@custom \"{SECTION}\" \"{meta}\"))")?;
    Ok(result)
}

// wasmparser validates the lowered immutable structure representation.
// Repeat only the body checks on this path to remove the representation's
// accidental eq and struct supertypes from the private value relation.
struct Resources<'a> {
    base: &'a ValidatorResources,
    private: &'a BTreeSet<CoreTypeId>,
}
macro_rules! forward{
    ($(fn $name:ident($($arg:ident:$ty:ty),*) -> $ret:ty; )*)=>{
        $(fn $name(&self,$($arg:$ty),*)->$ret {self.base.$name($($arg),*)})*
    }
}
impl WasmModuleResources for Resources<'_> {
    forward! {
        fn table_at(i:u32)->Option<TableType>;
        fn memory_at(i:u32)->Option<MemoryType>;
        fn tag_at(i:u32)->Option<&FuncType>;
        fn global_at(i:u32)->Option<GlobalType>;
        fn sub_type_at(i:u32)->Option<&SubType>;
        fn sub_type_at_id(i:CoreTypeId)->&SubType;
        fn type_id_of_function(i:u32)->Option<CoreTypeId>;
        fn type_index_of_function(i:u32)->Option<u32>;
        fn element_type_at(i:u32)->Option<RefType>;
        fn is_shared(t:RefType)->bool;
        fn check_heap_type(t:&mut HeapType,offset:u64)->wasmparser::Result<()>;
        fn top_type(t:&HeapType)->HeapType;
        fn element_count()->u32;
        fn data_count()->Option<u32>;
        fn is_function_referenced(i:u32)->bool;
        fn has_function_exact_type(i:u32)->bool;
    }
    fn is_subtype(&self, a: ValType, b: ValType) -> bool {
        if let (ValType::Ref(a), ValType::Ref(b)) = (a, b)
            && let HeapType::Abstract {
                ty: AbstractHeapType::Eq | AbstractHeapType::Struct,
                ..
            } = b.heap_type()
            && let HeapType::Concrete(UnpackedIndex::Id(id))
            | HeapType::Exact(UnpackedIndex::Id(id)) = a.heap_type()
            && self.private.contains(&id)
        {
            return false;
        }
        self.base.is_subtype(a, b)
    }
}

pub(super) fn validate(m: &Module, bodies: &[Body<'_>], bytes: &[u8]) -> Res<()> {
    if m.private.is_empty() {
        return Ok(());
    }
    for &i in &m.private {
        if m.object.get(i) != Some(&true)
            || m.arrays.contains_key(&i)
            || !m.private.contains(&m.canonical(i as u32))
        {
            return Err("invalid private type identity".into());
        }
    }
    declarations(m, bytes)?;
    let mut checker = BodyChecker::default();
    for body in bodies {
        checker.check(m, body)?;
    }
    Ok(())
}

// A batch of optional code hints shares one type graph. Compute nominal
// identities once and reuse validator storage across independent bodies.
#[derive(Default)]
pub(super) struct BodyChecker {
    ids: BTreeSet<CoreTypeId>,
    allocs: FuncValidatorAllocations,
}

impl BodyChecker {
    pub(super) fn check(&mut self, m: &Module, (f, b): &Body<'_>) -> Res<()> {
        if self.ids.is_empty() {
            for &i in &m.private {
                let mut heap = HeapType::Concrete(UnpackedIndex::Module(i as u32));
                f.resources.check_heap_type(&mut heap, 0)?;
                let HeapType::Concrete(UnpackedIndex::Id(id)) = heap else {
                    return Err("missing private identity".into());
                };
                self.ids.insert(id);
            }
        }
        let mut validator = FuncToValidate {
            resources: Resources {
                base: &f.resources,
                private: &self.ids,
            },
            index: f.index,
            ty: f.ty,
            features: f.features,
        }
        .into_validator(std::mem::take(&mut self.allocs));
        let result = validator.validate(b);
        self.allocs = validator.into_allocations();
        result?;
        Ok(())
    }
}

fn hidden(m: &Module, ty: ValType) -> bool {
    matches!(ty,ValType::Ref(r) if private_heap(m,r.heap_type()))
}
fn private_heap(m: &Module, ty: HeapType) -> bool {
    matches!(ty,HeapType::Concrete(UnpackedIndex::Module(i))|HeapType::Exact(UnpackedIndex::Module(i)) if m.private.contains(&(i as usize)))
}
fn compatible(private: bool, ty: ValType) -> Res<()> {
    if private
        && let ValType::Ref(r) = ty
        && matches!(
            r.heap_type(),
            HeapType::Abstract {
                ty: AbstractHeapType::Eq | AbstractHeapType::Struct,
                ..
            }
        )
    {
        return Err("private values do not implement eq or struct".into());
    }
    Ok(())
}

// Constant expressions run outside FuncValidator. Track the only extra
// property needed here, whether a value comes from a private declaration.
// The core validator has already checked all other operand constraints.
fn initializer(m: &Module, e: ConstExpr<'_>, expected: ValType) -> Res<()> {
    use Operator::*;
    let mut stack = Vec::new();
    let mut reader = e.get_operators_reader();
    let pop = |s: &mut Vec<bool>| s.pop().ok_or("missing private initializer operand");
    loop {
        let is_private = match reader.read()? {
            End => return compatible(pop(&mut stack)?, expected),
            RefNull { hty } => private_heap(m, hty),
            GlobalGet { global_index } => {
                hidden(m, m.global_types[global_index as usize].content_type)
            }
            StructNew {
                struct_type_index: t,
            }
            | StructNewDesc {
                struct_type_index: t,
            } => {
                let i = t as usize;
                if m.descriptors[i].is_some() {
                    pop(&mut stack)?;
                }
                for field in m.fields[i].iter().rev() {
                    compatible(pop(&mut stack)?, field.ty.element_type.unpack())?;
                }
                m.private.contains(&i)
            }
            StructNewDefaultDesc { .. }
            | ArrayNewDefault { .. }
            | RefI31
            | RefI31Shared
            | AnyConvertExtern
            | ExternConvertAny => {
                pop(&mut stack)?;
                false
            }
            ArrayNew {
                array_type_index: t,
            } => {
                pop(&mut stack)?;
                compatible(
                    pop(&mut stack)?,
                    m.fields[t as usize][0].ty.element_type.unpack(),
                )?;
                false
            }
            ArrayNewFixed {
                array_type_index: t,
                array_size: n,
            } => {
                for _ in 0..n {
                    compatible(
                        pop(&mut stack)?,
                        m.fields[t as usize][0].ty.element_type.unpack(),
                    )?;
                }
                false
            }
            I32Add | I32Sub | I32Mul | I64Add | I64Sub | I64Mul => {
                pop(&mut stack)?;
                pop(&mut stack)?;
                false
            }
            _ => false,
        };
        stack.push(is_private);
    }
}

fn declarations(m: &Module, bytes: &[u8]) -> Res<()> {
    for (child, &parent) in m.parents.iter().enumerate() {
        let Some(parent) = parent.map(|p| p as usize) else {
            continue;
        };
        let a = &m.types[child];
        let b = &m.types[parent];
        for (&x, &y) in a.params().iter().zip(b.params()) {
            compatible(hidden(m, y), x)?;
        }
        for (&x, &y) in a.results().iter().zip(b.results()) {
            compatible(hidden(m, x), y)?;
        }
        for (x, y) in m.fields[child].iter().zip(&m.fields[parent]) {
            compatible(
                hidden(m, x.ty.element_type.unpack()),
                y.ty.element_type.unpack(),
            )?;
        }
    }
    let mut parser = Parser::new(0);
    parser.set_features(super::core_features());
    for section in parser.parse_all(bytes) {
        match section? {
            Payload::GlobalSection(globals) => {
                for g in globals {
                    let g = g?;
                    initializer(m, g.init_expr, g.ty.content_type)?;
                }
            }
            Payload::TableSection(tables) => {
                for t in tables {
                    let t = t?;
                    if let TableInit::Expr(e) = t.init {
                        initializer(m, e, ValType::Ref(t.ty.element_type))?;
                    }
                }
            }
            Payload::ElementSection(elements) => {
                for e in elements {
                    let e = e?;
                    if let ElementItems::Expressions(ty, items) = e.items {
                        if let ElementKind::Active { table_index, .. } = e.kind {
                            compatible(
                                private_heap(m, ty.heap_type()),
                                ValType::Ref(m.table_refs[table_index.unwrap_or(0) as usize]),
                            )?;
                        }
                        for item in items {
                            initializer(m, item?, ValType::Ref(ty))?;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// The draft binary vocabulary can import an opaque type but cannot define
// it. Use an empty layout while relocating indices and restore the private
// declaration before the text pass validates any client access.
pub(super) fn transport(
    source: &str,
    ids: &mut BTreeMap<usize, String>,
    restore: bool,
) -> Res<String> {
    let mut out = String::from("(module ");
    let mut current = 0usize;
    for group in type_link::fields(source)? {
        if !matches!(group.tokens.get(1), Some(&"type" | &"rec")) {
            write!(out, "{} ", group.tokens.join(" "))?;
            continue;
        }
        let rec = group.tokens[1] == "rec";
        if rec {
            out.push_str("(rec ");
        }
        for decl in type_link::declarations(std::slice::from_ref(&group))? {
            let (id, body) = split(&decl)?;
            if restore && let Some(origin) = ids.get(&current) {
                write!(
                    out,
                    "(type {} (igata.opaque {origin}))",
                    id.unwrap_or_default()
                )?;
            } else if let ["(", "igata.opaque", origin, ")"] = body {
                ids.insert(current, origin.to_string());
                write!(out, "(type {} (struct))", id.unwrap_or_default())?;
            } else {
                write!(out, "{} ", decl.join(" "))?;
            }
            current += 1;
        }
        if rec {
            out.push(')');
        }
    }
    out.push(')');
    Ok(out)
}
