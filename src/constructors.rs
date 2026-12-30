//! More array constructors currently specifies text operations without a binary
//! assignment. Encode private function signatures to let the normal validator
//! check stack types and element subtyping. Lower calls to slice operations.
use super::*;
use std::collections::BTreeMap;
use wast::lexer::{
    Lexer,
    TokenKind::{BlockComment, Id, Integer, LineComment, RParen, Whitespace},
};

pub type Map = BTreeMap<u32, Constructor>;
#[derive(Clone)]
pub struct Constructor {
    dst: usize,
    source: Source,
    shared: bool,
}
#[derive(Clone)]
enum Source {
    Dynamic(Box<function_env::Bindings>, Vec<u32>),
    Freeze(usize, usize),
    Vector(flex::Site),
    Text(string_text::Site),
    Array,
    CrossHeap,
    Memory(usize, usize),
    Table(usize, bool),
}

fn array(ty: ValType) -> Res<usize> {
    if let ValType::Ref(r) = ty
        && let HeapType::Concrete(i) = r.heap_type()
        && let Some(index) = i.as_module_index()
    {
        return Ok(index as usize);
    }
    Err("array type required".into())
}

pub fn encode(text: &str) -> Res<(Vec<u8>, Map)> {
    let lexer = Lexer::new(text);
    let mut ts = lexer.iter(0).filter_map(|t| match t {
        Ok(t) if matches!(t.kind, LineComment | BlockComment | Whitespace) => None,
        _ => Some(t),
    });
    let mut body = String::new();
    let mut last = 0;
    let mut end = None;
    let mut items = Vec::new();
    let mut prefix = "$__igata_ctor".to_owned();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    while let Some(t) = ts.next() {
        let token = t?;
        let op = token.src(text);
        end = Some(token);
        if !matches!(
            op,
            "array.new_memory" | "array.new_table" | "array.new_array"
        ) {
            continue;
        }
        let mut index = || -> Res<&str> {
            let t = ts.next().ok_or("missing array constructor index")??;
            if !matches!(t.kind, Id | Integer(_)) {
                return Err("expected an index".into());
            }
            last = t.offset + t.len as usize;
            Ok(t.src(text))
        };
        let dst = index()?;
        let src = index()?;
        let before = items.last().map_or(0, |&(_, _, _, p)| p);
        body.push_str(&text[before..token.offset]);
        write!(body, "call {prefix}{} ", items.len())?;
        items.push((op, dst, src, last));
    }
    let end = end
        .filter(|t| t.kind == RParen && t.offset >= last)
        .ok_or("expected a module")?;
    body.push_str(&text[last..end.offset]);
    let mut output = body.clone();
    for (i, &(op, dst, src, _)) in items.iter().enumerate() {
        let (params, probe) = match op {
            "array.new_array" => (format!("(ref null {src}) i32 i32"), String::new()),
            "array.new_memory" => ("i32 i32".into(), format!("memory.size {src} drop")),
            _ => ("i32 i32".into(), format!("table.size {src} drop")),
        };
        write!(
            output,
            "(func {prefix}{i} (param {params}) (result (ref {dst})) {probe} unreachable)"
        )?;
    }
    output.push_str(&text[end.offset..]);
    let mut bytes = super::half_text::encode(&output)?;
    super::half_lower::decode(&mut bytes)?;
    let (m, bodies) = parse(&bytes)?;
    let mut map = Map::new();
    let start = bodies
        .len()
        .checked_sub(items.len())
        .ok_or("invalid helper count")?;
    for ((f, b), (op, dst, src, _)) in bodies[start..].iter().zip(items) {
        let sig = m.sig(f.index);
        let d = array(sig.results()[0])?;
        let dt = *m.arrays.get(&d).ok_or("expected destination array")?;
        let width = m.fields[d][0].bytes;
        let shared = m.shared_types[d];
        let (source, params, probe) = match (op, b.get_operators_reader()?.read()?) {
            ("array.new_array", Operator::Unreachable) => {
                let s = array(sig.params()[0])?;
                let st = *m.arrays.get(&s).ok_or("expected source array")?;
                let kind = if shared == m.shared_types[s] {
                    Source::Array
                } else {
                    Source::CrossHeap
                };
                let check = match (st, dt) {
                    (StorageType::Val(_), StorageType::Val(_)) => format!(
                        "local.get 0 i32.const 0 array.get {src} array.new_fixed {dst} 1 drop"
                    ),
                    _ if st == dt => String::new(),
                    _ => return Err("incompatible array fields".into()),
                };
                (kind, format!("(ref null {src}) i32 i32"), check)
            }
            ("array.new_memory", Operator::MemorySize { mem }) if width > 0 => {
                let memory = m.memories.get(mem as usize).ok_or("unknown memory")?;
                (
                    Source::Memory(mem as usize, width),
                    format!("{} i32", memory.index_type()),
                    String::new(),
                )
            }
            ("array.new_table", Operator::TableSize { table }) if width == 0 => {
                let index = table as usize;
                let at = if *m.table64.get(index).ok_or("unknown table")? {
                    "i64"
                } else {
                    "i32"
                };
                (
                    Source::Table(index, m.shared_tables.contains(&index)),
                    format!("{at} i32"),
                    format!("local.get 0 table.get {src} array.new_fixed {dst} 1 drop"),
                )
            }
            _ => return Err("invalid source for array construction".into()),
        };
        write!(
            body,
            "(func {prefix}{} (param {params}) (result (ref {dst})) {probe} unreachable)",
            map.len()
        )?;
        map.insert(
            f.index,
            Constructor {
                dst: m.canonical(d as u32),
                source,
                shared,
            },
        );
    }
    body.push_str(&text[end.offset..]);
    Ok((super::half_text::encode(&body)?, map))
}

impl Constructor {
    #[cfg(feature = "components")]
    pub(super) fn relocate(
        &mut self,
        id: u32,
        base: u32,
        mut item: impl FnMut(ExternalKind, u32) -> Res<u32>,
    ) -> Res<()> {
        match &mut self.source {
            Source::Dynamic(site, calls) => {
                site.relocate(id, base, &mut item)?;
                for i in calls {
                    *i = item(ExternalKind::Func, *i)?;
                }
            }
            Source::Freeze(src, dst) => {
                *src += base as usize;
                *dst += base as usize;
            }
            Source::Text(site) => site.relocate(item)?,
            Source::Vector(_) => {}
            source => {
                self.dst += base as usize;
                match source {
                    Source::Memory(i, _) => *i = item(ExternalKind::Memory, *i as u32)? as usize,
                    Source::Table(i, _) => *i = item(ExternalKind::Table, *i as u32)? as usize,
                    _ => {}
                }
            }
        }
        Ok(())
    }
    pub fn dynamic(site: function_env::Bindings, calls: Vec<u32>) -> Self {
        Self {
            dst: 0,
            source: Source::Dynamic(Box::new(site), calls),
            shared: false,
        }
    }
    pub(super) fn dynamic_mut(&mut self) -> Option<(&mut function_env::Bindings, &mut Vec<u32>)> {
        match &mut self.source {
            Source::Dynamic(site, calls) => Some((site, calls)),
            _ => None,
        }
    }
    pub(super) fn declare_dynamic(&self, m: &Module, out: &mut String) -> Res<()> {
        if let Source::Dynamic(site, _) = &self.source {
            site.declare(m, out)?;
        }
        Ok(())
    }
    pub fn bindings(&self) -> Option<&[u32]> {
        if let Source::Dynamic(_, calls) = &self.source {
            Some(calls)
        } else {
            None
        }
    }
    pub fn freeze(shared: bool, src: usize, dst: usize) -> Self {
        Self {
            dst: 0,
            source: Source::Freeze(src, dst),
            shared,
        }
    }
    pub fn vector(site: flex::Site) -> Self {
        Self {
            dst: 0,
            source: Source::Vector(site),
            shared: false,
        }
    }
    pub fn string(site: string_text::Site) -> Self {
        Self {
            dst: 0,
            source: Source::Text(site),
            shared: false,
        }
    }
    pub fn is_string(&self) -> bool {
        matches!(self.source, Source::Text(_))
    }
    pub fn emit(&self, m: &Module, h: usize, out: &mut String) -> Res<()> {
        if let Source::Dynamic(site, _) = &self.source {
            let site = site.name();
            writeln!(
                out,
                "x[{0}]=dynamic::create(rt,{site},x[{0}],x[{1}])?;",
                h - 2,
                h - 1
            )?;
            return Ok(());
        }
        if let Source::Freeze(src, dst) = &self.source {
            let rules = freeze::rules(m, *src, *dst)?;
            if self.shared {
                writeln!(
                    out,
                    "x[{0}]=rt.entities(true,|rt|rt.heap.freeze(x[{0}],{rules}))?;",
                    h - 1
                )?;
            } else {
                writeln!(out, "x[{0}]=rt.heap.freeze(x[{0}],{rules})?;", h - 1)?;
            }
            return Ok(());
        }
        if let Source::Vector(s) = &self.source {
            return s.emit(h, out);
        }
        if let Source::Text(s) = &self.source {
            return s.emit(h, out);
        }
        let a = h - 1;
        let b = h - 2;
        let d = self.dst;
        let (slot, expr) = match self.source {
            Source::Dynamic(..) | Source::Freeze(..) | Source::Text(_) | Source::Vector(_) => {
                unreachable!()
            }
            Source::CrossHeap => (
                h - 3,
                format!(
                    "rt.array_across_heaps({}, {d},x[{}],x[{b}],x[{a}])",
                    self.shared,
                    h - 3
                ),
            ),
            Source::Array => (
                h - 3,
                format!("rt.heap.array_new_array({d},x[{}],x[{b}],x[{a}])", h - 3),
            ),
            Source::Memory(i, w) => (b, format!("rt.array_new_memory({d},{i},x[{b}],x[{a}],{w})")),
            Source::Table(i, _) => (b, format!("rt.array_new_table({d},{i},x[{b}],x[{a}])")),
        };
        if !self.shared {
            writeln!(
                out,
                "if rt.heap.pressure(x[{a}]){{rt.collect(&x[..{h}])?;}}"
            )?;
        }
        if !matches!(self.source, Source::CrossHeap)
            && (self.shared || matches!(self.source, Source::Table(_, true)))
        {
            writeln!(out, "x[{slot}]=rt.entities({},|rt|{expr})?;", self.shared)?;
        } else {
            writeln!(out, "x[{slot}]={expr}?;")?;
        }
        Ok(())
    }
}
