//! JSON values preserve object order and distinguish JSON null from SQL NULL.
use super::*;
#[path = "googlesql_variant.rs"]
pub(super) mod variant;
use std::{fmt, fmt::Write, str::FromStr};

#[derive(Clone, Debug)]
pub struct Json(Node);
impl Eq for Json {}
impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl PartialOrd for Json {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Json {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.compare(&other.0)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Nil,
    Boolean(bool),
    Number(String),
    String(String),
    List(Vec<Node>),
    Object(Vec<(String, Node)>),
}
use Node::{Boolean, List, Nil, Number, Object, String as Str};

const LIMIT: usize = 64;
const ELEMENTS: usize = 1_000_000;

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c)
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
}

impl Node {
    // Keep insertion order for rendering but ignore member order when comparing.
    fn compare(&self, other: &Node) -> std::cmp::Ordering {
        match (self, other) {
            (Number(a), Number(b)) => {
                if let (Ok(x), Ok(y)) = (a.parse::<i128>(), b.parse::<i128>()) {
                    return x.cmp(&y);
                }
                let (negative, x, p) = normalized(a);
                let (other_negative, y, q) = normalized(b);
                if negative != other_negative {
                    return other_negative.cmp(&negative);
                }
                let result = (!x.is_empty())
                    .cmp(&(!y.is_empty()))
                    .then_with(|| (p + x.len() as i64).cmp(&(q + y.len() as i64)))
                    .then_with(|| x.cmp(&y));
                if negative { result.reverse() } else { result }
            }
            (Object(a), Object(b)) => {
                let mut left = a.iter().collect::<Vec<_>>();
                let mut right = b.iter().collect::<Vec<_>>();
                left.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                right.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                for ((k, x), (l, y)) in left.into_iter().zip(right) {
                    let cmp = k.cmp(l).then_with(|| x.compare(y));
                    if !cmp.is_eq() {
                        return cmp;
                    }
                }
                a.len().cmp(&b.len())
            }
            (List(a), List(b)) => {
                for (x, y) in a.iter().zip(b) {
                    let cmp = x.compare(y);
                    if !cmp.is_eq() {
                        return cmp;
                    }
                }
                a.len().cmp(&b.len())
            }
            _ => self.cmp(other),
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            Nil => "null",
            Boolean(_) => "boolean",
            Number(_) => "number",
            Str(_) => "string",
            List(_) => "array",
            Object(_) => "object",
        }
    }
    fn emit(&self, out: &mut String, pretty: bool, depth: usize) {
        let newline = |out: &mut String, d: usize| {
            if pretty {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', 2 * d))
            }
        };
        match self {
            Nil => out.push_str("null"),
            Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
            Number(n) => out.push_str(n),
            Str(s) => quote(s, out),
            List(_) | Object(_) => {
                let object = matches!(self, Object(_));
                out.push(if object { '{' } else { '[' });
                let mut any = false;
                let mut field = |k: Option<&str>, item: &Node| {
                    if any {
                        out.push(',')
                    }
                    any = true;
                    newline(out, depth + 1);
                    if let Some(k) = k {
                        quote(k, out);
                        out.push(':');
                        if pretty {
                            out.push(' ')
                        }
                    }
                    item.emit(out, pretty, depth + 1);
                };
                if let Object(fields) = self {
                    for (k, v) in fields {
                        field(Some(k), v)
                    }
                }
                if let List(items) = self {
                    for v in items {
                        field(None, v)
                    }
                }
                if any {
                    newline(out, depth)
                }
                out.push(if object { '}' } else { ']' });
            }
        }
    }
    fn render(&self, pretty: bool) -> String {
        let mut out = String::new();
        self.emit(&mut out, pretty, 0);
        out
    }
    fn size(&self, d: usize) -> ResultOf<usize> {
        if d > LIMIT {
            return Err("JSON depth limit exceeded".into());
        }
        let mut size = std::mem::size_of::<Self>();
        match self {
            Number(n) | Str(n) => size += n.len(),
            Object(fields) => {
                for (k, v) in fields {
                    size += k.len() + v.size(d + 1)?
                }
            }
            List(items) => {
                for v in items {
                    size += v.size(d + 1)?
                }
            }
            _ => {}
        }
        Ok(size)
    }
}

impl Json {
    pub(super) fn bytes(&self) -> ResultOf<usize> {
        self.0.size(0)
    }
    fn parse(s: &str, round: bool) -> ResultOf<Self> {
        let mut p = Parser {
            s,
            left: ELEMENTS,
            round,
        };
        let v = p.node(0)?;
        p.space();
        if !p.s.is_empty() {
            return Err("trailing JSON input".into());
        }
        Ok(Self(v))
    }
}
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.render(false))
    }
}
impl FromStr for Json {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        Self::parse(s, false)
    }
}

struct Parser<'a> {
    s: &'a str,
    left: usize,
    round: bool,
}
impl Parser<'_> {
    fn space(&mut self) {
        self.s = self.s.trim_start_matches([' ', '\t', '\r', '\n'])
    }
    fn eat(&mut self, x: &str) -> bool {
        if let Some(t) = self.s.strip_prefix(x) {
            self.s = t;
            true
        } else {
            false
        }
    }
    fn ch(&mut self) -> ResultOf<char> {
        let c = self.s.chars().next().ok_or("unexpected end of JSON")?;
        self.s = &self.s[c.len_utf8()..];
        Ok(c)
    }
    fn unit(&mut self) -> ResultOf<u16> {
        let mut n = 0;
        for _ in 0..4 {
            n = n * 16 + self.ch()?.to_digit(16).ok_or("invalid Unicode escape")? as u16
        }
        Ok(n)
    }
    fn string(&mut self, delimiter: char) -> ResultOf<String> {
        if self.ch()? != delimiter {
            return Err("expected JSON string".into());
        }
        let mut s = String::new();
        loop {
            let c = self.ch()?;
            if c == delimiter {
                return Ok(s);
            }
            if c < ' ' {
                return Err("invalid control character".into());
            }
            if c != '\\' {
                s.push(c);
                continue;
            }
            s.push(match self.ch()? {
                c if c == delimiter => c,
                '/' => '/',
                '\\' => '\\',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'b' => '\u{8}',
                'f' => '\u{c}',
                'u' => {
                    let a = self.unit()?;
                    if (0xd800..=0xdbff).contains(&a) && self.eat("\\u") {
                        char::decode_utf16([a, self.unit()?])
                            .next()
                            .unwrap()
                            .map_err(|_| "invalid surrogate pair")?
                    } else {
                        char::from_u32(u32::from(a)).ok_or("invalid surrogate")?
                    }
                }
                _ => return Err("invalid JSON escape".into()),
            })
        }
    }
    fn digits(&mut self) -> ResultOf<()> {
        let n = self.s.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return Err("expected JSON number".into());
        }
        self.s = &self.s[n..];
        Ok(())
    }
    fn node(&mut self, d: usize) -> ResultOf<Node> {
        if d > LIMIT || self.left == 0 {
            return Err("JSON nesting or element limit exceeded".into());
        }
        self.left -= 1;
        self.space();
        if self.eat("null") {
            return Ok(Nil);
        }
        if self.eat("true") {
            return Ok(Boolean(true));
        }
        if self.eat("false") {
            return Ok(Boolean(false));
        }
        if self.s.starts_with('"') {
            return self.string('"').map(Str);
        }
        if self.eat("[") {
            let mut items = vec![];
            self.space();
            if !self.eat("]") {
                loop {
                    items.push(self.node(d + 1)?);
                    self.space();
                    if self.eat("]") {
                        break;
                    }
                    if !self.eat(",") {
                        return Err("invalid JSON array".into());
                    }
                }
            }
            return Ok(List(items));
        }
        if self.eat("{") {
            let mut fields = vec![];
            let mut seen = BTreeSet::new();
            self.space();
            if !self.eat("}") {
                loop {
                    self.space();
                    let name = self.string('"')?;
                    self.space();
                    if !self.eat(":") {
                        return Err("missing JSON colon".into());
                    }
                    let v = self.node(d + 1)?;
                    if seen.insert(name.clone()) {
                        fields.push((name, v))
                    }
                    self.space();
                    if self.eat("}") {
                        break;
                    }
                    if !self.eat(",") {
                        return Err("invalid JSON object".into());
                    }
                }
            }
            return Ok(Object(fields));
        }
        let start = self.s;
        self.eat("-");
        if !self.eat("0") {
            self.digits()?
        }
        if self.eat(".") {
            self.digits()?
        }
        if self.eat("e") || self.eat("E") {
            if !self.eat("+") {
                self.eat("-");
            }
            self.digits()?
        }
        let n = &start[..start.len() - self.s.len()];
        if n.parse::<i64>().is_ok() || n.parse::<u64>().is_ok() {
            return Ok(Number(if n == "-0" { "0" } else { n }.into()));
        }
        let f = n.parse::<f64>().map_err(|_| "invalid JSON number")?;
        if !f.is_finite() {
            return Err("number outside JSON range".into());
        }
        let rounded = f.to_string();
        if !self.round && normalized(n) != normalized(&rounded) {
            return Err("JSON number cannot be represented exactly".into());
        }
        Ok(Number(rounded))
    }
}
fn normalized(n: &str) -> (bool, String, i64) {
    let (mantissa, mut exponent) = n
        .split_once(['e', 'E'])
        .map_or((n, 0), |(m, e)| (m, e.parse().unwrap_or(i64::MIN)));
    if let Some((_, f)) = mantissa.split_once('.') {
        exponent = exponent.saturating_sub(f.len() as i64)
    }
    let digits = mantissa.replace(['-', '.'], "");
    let nonzero = digits.trim_start_matches('0');
    if nonzero.is_empty() {
        return (false, String::new(), 0);
    }
    let significant = nonzero.trim_end_matches('0');
    (
        n.starts_with('-'),
        significant.into(),
        exponent.saturating_add((nonzero.len() - significant.len()) as i64),
    )
}

#[derive(Debug)]
enum Step {
    ObjectMembers,
    ArrayElements,
    Descendant,
    Key(String),
    Index(usize),
}
fn path(s: &str) -> ResultOf<Vec<Step>> {
    read_path(s, false)
}
fn read_path(s: &str, multi: bool) -> ResultOf<Vec<Step>> {
    let mut p = Parser {
        s,
        left: 0,
        round: false,
    };
    if !p.eat("$") {
        return Err("expected JSONPath root".into());
    }
    let mut steps = vec![];
    while !p.s.is_empty() {
        if steps.len() >= LIMIT {
            return Err("JSONPath depth limit exceeded".into());
        }
        if multi && p.eat("..") {
            if p.s.is_empty() {
                return Err("expected descendant selector".into());
            }
            steps.push(Step::Descendant);
            // Parse the selector following '..' in the next iteration.
            if !p.s.starts_with('[') {
                p.s = &s[s.len() - p.s.len() - 1..]
            }
        } else if multi && p.eat(".*") {
            steps.push(Step::ObjectMembers)
        } else if multi && p.eat("[*]") {
            steps.push(Step::ArrayElements)
        } else if p.eat(".") {
            let key = if p.s.starts_with('"') {
                p.string('"')?
            } else {
                let end = p.s.find(['.', '[']).unwrap_or(p.s.len());
                let k = &p.s[..end];
                if k.is_empty() || k.contains(['*', ']']) {
                    return Err("invalid JSONPath field".into());
                }
                p.s = &p.s[end..];
                k.to_owned()
            };
            steps.push(Step::Key(key))
        } else if p.eat("[") {
            let step = if p.s.starts_with('\'') {
                Step::Key(p.string('\'')?)
            } else {
                let s = p.s;
                p.digits()?;
                Step::Index(
                    s[..s.len() - p.s.len()]
                        .parse()
                        .map_err(|_| "invalid JSONPath index")?,
                )
            };
            if !p.eat("]") {
                return Err("invalid JSONPath index".into());
            }
            steps.push(step)
        } else {
            return Err("invalid JSONPath".into());
        }
    }
    Ok(steps)
}
fn get<'a>(mut node: &'a Node, steps: &[Step]) -> Option<&'a Node> {
    for step in steps {
        node = match (node, step) {
            (Object(fields), Step::Key(k)) => &fields.iter().find(|(name, _)| name == k)?.1,
            (List(a), Step::Index(i)) => a.get(*i)?,
            _ => return None,
        }
    }
    Some(node)
}

fn to_node(v: &Value, stringify: bool, as_string: bool) -> ResultOf<Node> {
    let child = |v| to_node(v, stringify, as_string);
    Ok(match v {
        Null => Nil,
        Value::Json(j) => j.0.clone(),
        Variant(v) => child(v)?,
        Bool(b) => Boolean(*b),
        Int(n) if as_string && n.unsigned_abs() > 1 << 53 => Str(n.to_string()),
        Int(n) => Number(n.to_string()),
        Int32(n) => Number(n.to_string()),
        Uint32(n) => Number(n.to_string()),
        Uint64(n) if as_string && *n > 1 << 53 => Str(n.to_string()),
        Uint64(n) => Number(n.to_string()),
        Float32(n) => {
            if let Some(label) = n.special() {
                Str(label.into())
            } else {
                Number((n.get() as f32).to_string())
            }
        }
        Double(f) => f
            .special()
            .map_or_else(|| Number(f.to_string()), |s| Str(s.to_string())),
        Value::Numeric(n) => {
            let s = n.to_string();
            match Json::parse(&s, false) {
                Ok(j) if !(as_string && s.contains('.')) => j.0,
                _ if stringify || as_string => Str(s),
                _ => return Err("decimal exceeds JSON precision".into()),
            }
        }
        Time(t) => Str(t.to_string()),
        Interval(v) => Str(v.to_string()),
        Range(r) => Object(vec![
            ("start".into(), child(r.start())?),
            ("end".into(), child(r.end())?),
        ]),
        Map(entries) => List(
            entries
                .iter()
                .map(|(k, v)| {
                    Ok(Object(vec![
                        ("key".into(), child(k)?),
                        ("value".into(), child(v)?),
                    ]))
                })
                .collect::<ResultOf<_>>()?,
        ),
        DateTime(dt) => Str(dt.to_string().replace(' ', "T")),
        Timestamp(t) => Str(t.to_string().replace(' ', "T").replace("+00", "Z")),
        Date(d) => Str(d.to_string()),
        Geography(name) | Enum { name, .. } | Text(name) => Str(name.clone()),
        Proto(inner) => child(inner)?,
        Uuid(id) => Str(id.to_string()),
        Bytes(b) | Message(b) => Str(base64(b)),
        Array(values) | Vector(values) => List(values.iter().map(child).collect::<ResultOf<_>>()?),
        Struct(fields) => {
            let mut seen = BTreeSet::new();
            Object(
                fields
                    .iter()
                    .filter(|(k, _)| as_string || seen.insert(k))
                    .map(|(k, v)| Ok((k.clone(), child(v)?)))
                    .collect::<ResultOf<_>>()?,
            )
        }
    })
}

fn scalar(n: &Node) -> Value {
    match n {
        Str(s) | Number(s) => Text(s.clone()),
        Boolean(b) => Text(b.to_string()),
        _ => Null,
    }
}
fn extract(name: &str, v: &Value, p: &str, db: &Execution<'_>) -> ResultOf<Value> {
    let steps = read_path(p, true)?;
    let parsed;
    let node = match v {
        Value::Json(j) => &j.0,
        Text(s) => {
            parsed = match Json::parse(s, true) {
                Ok(j) => j,
                Err(e) if e.contains("limit") => return Err(e),
                Err(_) => return Ok(Null),
            };
            &parsed.0
        }
        _ => return Ok(Null),
    };
    let list;
    let n = if multi_path(&steps) {
        let hits = select_nodes(node, &steps, None, db)?;
        if matches!(name, "json_extract_scalar" | "json_value") {
            return Ok(match hits.as_slice() {
                [value] => scalar(value),
                _ => Null,
            });
        }
        list = List(materialize(hits, db)?);
        &list
    } else if let Some(v) = get(node, &steps) {
        v
    } else {
        return Ok(Null);
    };
    let as_json = |x: &Node| {
        if matches!(v, Text(_)) {
            Text(x.render(false))
        } else {
            Value::Json(Json(x.clone()))
        }
    };
    Ok(match name {
        "json_value" | "json_extract_scalar" => scalar(n),
        "json_query" | "json_extract" => {
            if *n == Nil && matches!(v, Text(_)) {
                Null
            } else {
                as_json(n)
            }
        }
        "json_query_array" | "json_extract_array" => match n {
            List(a) => Array(a.iter().map(as_json).collect()),
            _ => Null,
        },
        "json_value_array" | "json_extract_string_array" => match n {
            List(a) if !a.iter().any(|x| matches!(x, List(_) | Object(_))) => {
                Array(a.iter().map(scalar).collect())
            }
            _ => Null,
        },
        _ => return Err("unsupported JSON selector".into()),
    })
}

fn convert(name: &str, n: &Node, exact: bool) -> ResultOf<Value> {
    let lax = name.starts_with("lax_");
    let bad = || {
        if lax {
            Ok(Null)
        } else {
            Err(format!("cannot convert JSON {} to {name}", n.kind()))
        }
    };
    match (name.strip_prefix("lax_").unwrap_or(name), n) {
        ("string", Str(s)) => Ok(Text(s.clone())),
        ("string", _) if lax => Ok(scalar(n)),
        ("bool", Boolean(b)) => Ok(Bool(*b)),
        ("bool", Number(n)) if lax => Ok(Bool(n.parse::<f64>().is_ok_and(|x| x != 0.0))),
        ("bool", Str(s)) if lax => Ok(s.to_ascii_lowercase().parse().map(Bool).unwrap_or(Null)),
        (width @ ("int32" | "uint32" | "uint64"), _) => {
            let ty = match width {
                "int32" => Type::Int32,
                "uint32" => Type::Uint32,
                _ => Type::Uint64,
            };
            let value = match n {
                Boolean(b) if lax => Bool(*b),
                Number(s) | Str(s) if lax || matches!(n, Number(_)) => {
                    if let Ok(i) = s.parse::<i128>() {
                        Text(i.to_string())
                    } else if let Ok(decimal) = Numeric::parse(s, true) {
                        if !lax && decimal.to_string().contains('.') {
                            return bad();
                        }
                        Value::Numeric(decimal)
                    } else {
                        return bad();
                    }
                }
                _ => return bad(),
            };
            widths::cast(value, ty).or_else(|_| bad())
        }
        ("float32", Number(s) | Str(s)) if lax || matches!(n, Number(_)) => {
            let Ok(x) = s.parse::<f32>() else {
                return bad();
            };
            if !x.is_finite() || exact && normalized(s) != normalized(&(x as f64).to_string()) {
                return bad();
            }
            Ok(widths::float(x))
        }
        ("int64", Boolean(b)) if lax => Ok(Int(i64::from(*b))),
        ("int64", Number(s) | Str(s)) if lax || matches!(n, Number(_)) => {
            if let Ok(i) = s.parse() {
                return Ok(Int(i));
            }
            if !lax && s.parse::<f64>().is_ok_and(|x| x.fract() != 0.0) {
                return bad();
            }
            Numeric::parse(s, true)
                .and_then(|n| n.int())
                .map(Int)
                .or_else(|_| bad())
        }
        ("float64", Number(s) | Str(s)) if lax || matches!(n, Number(_)) => {
            let Ok(x) = s.parse::<f64>() else {
                return bad();
            };
            if !x.is_finite() || exact && normalized(s) != normalized(&x.to_string()) {
                return bad();
            }
            number(x)
        }
        _ => bad(),
    }
}

fn collect_keys(node: &Node, mode: &str, prefix: &str, limit: i64, out: &mut BTreeSet<String>) {
    if limit == 0 {
        return;
    }
    match node {
        Object(fields) => {
            for (k, v) in fields {
                let mut name = prefix.to_owned();
                if !name.is_empty() {
                    name.push('.')
                }
                if k.is_empty() || k.contains(['.', '[', ']', '"']) {
                    quote(k, &mut name)
                } else {
                    name.push_str(k)
                }
                out.insert(name.clone());
                collect_keys(v, mode, &name, limit - 1, out)
            }
        }
        List(items) if mode != "strict" => {
            for v in items {
                if mode == "lax recursive" || !matches!(v, List(_)) {
                    collect_keys(v, mode, prefix, limit, out)
                }
            }
        }
        _ => {}
    }
}

pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "variant_type"
            | "variant_query"
            | "variant_query_string"
            | "schema_of_variant"
            | "is_variant_null"
            | "json_value"
            | "json_query"
            | "json_value_array"
            | "json_query_array"
            | "json_extract"
            | "json_extract_scalar"
            | "json_extract_array"
            | "json_extract_string_array"
            | "json_exists"
            | "json_exists_any"
            | "json_exists_all"
            | "safe_to_json"
            | "json_contains"
            | "json_flatten"
            | "string_array"
            | "bool_array"
            | "uint32_array"
            | "uint64_array"
            | "int32_array"
            | "float32_array"
            | "lax_uint32_array"
            | "lax_uint64_array"
            | "lax_int32_array"
            | "lax_float32_array"
            | "uint32"
            | "uint64"
            | "int32"
            | "float32"
            | "lax_uint32"
            | "lax_uint64"
            | "lax_int32"
            | "lax_float32"
            | "float64_array"
            | "int64_array"
            | "lax_string_array"
            | "lax_bool_array"
            | "lax_int64_array"
            | "lax_float64_array"
            | "json_keys"
            | "json_type"
            | "json_array"
            | "json_object"
            | "json_set"
            | "json_remove"
            | "json_strip_nulls"
            | "json_array_append"
            | "json_array_insert"
            | "parse_json"
            | "to_json"
            | "to_json_string"
            | "$subscript"
            | "int64"
            | "float64"
            | "string"
            | "bool"
            | "lax_int64"
            | "lax_float64"
            | "lax_string"
            | "lax_bool"
    )
}

pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let wrap = |n| Value::Json(Json(n));
    Ok(match (name, args) {
        (
            "variant_type" | "variant_query" | "variant_query_string" | "schema_of_variant",
            [Variant(v), tail @ ..],
        ) => variant::eval(name, v, tail, db)?,
        ("json_array", a) => wrap(List(
            a.iter()
                .map(|v| to_node(v, false, false))
                .collect::<ResultOf<_>>()?,
        )),
        ("json_object", a) => {
            let mut seen = BTreeSet::new();
            let mut result = vec![];
            let mut field = |k: &Value, v: &Value| -> ResultOf<()> {
                let Text(k) = k else {
                    return Err("expected non-null JSON key".into());
                };
                if seen.insert(k.clone()) {
                    result.push((k.clone(), to_node(v, false, false)?))
                }
                Ok(())
            };
            if let [Array(keys), Array(values)] = a {
                if keys.len() != values.len() {
                    return Err("JSON_OBJECT key count mismatch".into());
                }
                for (k, v) in keys.iter().zip(values) {
                    field(k, v)?
                }
            } else {
                for pair in a.as_chunks::<2>().0 {
                    field(&pair[0], &pair[1])?
                }
            }
            wrap(Object(result))
        }
        ("safe_to_json", [v]) => wrap(to_node(v, true, false)?),
        ("to_json", [v, Bool(stringify)]) => wrap(to_node(v, *stringify, false)?),
        ("to_json_string", [v]) => Text(to_node(v, true, true)?.render(false)),
        ("to_json_string", [v, Bool(pretty)]) => Text(to_node(v, true, true)?.render(*pretty)),
        (
            "json_set" | "json_remove" | "json_strip_nulls" | "json_array_append"
            | "json_array_insert",
            [Value::Json(j), rest @ ..],
        ) => wrap(mutate(j.0.clone(), name, rest, db)?),
        (_, a) if a.contains(&Null) => Null,
        ("parse_json", [Text(s), Text(mode)]) => {
            if !matches!(mode.as_str(), "exact" | "round") {
                return Err("invalid wide_number_mode".into());
            }
            Value::Json(Json::parse(s, mode == "round")?)
        }
        ("json_keys", [Value::Json(j), Int(depth), Text(mode)]) => {
            if *depth < 1 || !matches!(mode.as_str(), "strict" | "lax" | "lax recursive") {
                return Err("invalid JSON_KEYS options".into());
            }
            let mut out = BTreeSet::new();
            collect_keys(&j.0, mode, "", *depth, &mut out);
            Array(out.into_iter().map(Text).collect())
        }
        ("json_flatten", [Value::Json(j)]) => {
            let mut out = vec![];
            flatten(&j.0, &mut out);
            Array(out)
        }
        ("json_contains", [Value::Json(a), Value::Json(b)]) => Bool(contains_node(&a.0, &b.0, db)?),
        ("json_exists_any" | "json_exists_all", [Value::Json(j), Array(paths)]) => {
            let all = name == "json_exists_all";
            let mut result = Bool(all);
            for p in paths {
                db.work(1)?;
                let Text(path_str) = p else {
                    result = Null;
                    continue;
                };
                let found = exists(&j.0, path_str, db)?;
                if found != all {
                    return Ok(Bool(found));
                }
            }
            result
        }
        ("json_exists", [Value::Json(j), Text(path_str)]) => Bool(exists(&j.0, path_str, db)?),
        ("json_query", [Value::Json(j), Text(p)]) if p.starts_with("lax ") => {
            let recursive = p.starts_with("lax recursive ");
            let root = p.strip_prefix("lax recursive ").unwrap_or(&p[4..]);
            let hits = select_nodes(&j.0, &read_path(root, true)?, Some(recursive), db)?;
            wrap(List(materialize(hits, db)?))
        }
        (
            "uint32_array" | "uint64_array" | "int32_array" | "float32_array" | "lax_uint32_array"
            | "lax_uint64_array" | "lax_int32_array" | "lax_float32_array" | "string_array"
            | "bool_array" | "float64_array" | "int64_array" | "lax_string_array"
            | "lax_bool_array" | "lax_int64_array" | "lax_float64_array",
            [Value::Json(j), mode @ ..],
        ) => {
            let List(a) = &j.0 else {
                if name.starts_with("lax_") {
                    return Ok(Null);
                }
                return Err("expected JSON array".into());
            };
            let convert_name = name.trim_end_matches("_array");
            Array(
                a.iter()
                    .map(|v| convert(convert_name, v, matches!(mode,[Text(s)] if s=="exact")))
                    .collect::<ResultOf<_>>()?,
            )
        }
        ("json_type", [Value::Json(j)]) => Text(j.0.kind().into()),
        ("$subscript", [Value::Json(j), index]) => {
            let step = match index {
                Text(k) => Step::Key(k.clone()),
                Int(i) if *i >= 0 => Step::Index(*i as usize),
                _ => return Ok(Null),
            };
            get(&j.0, &[step]).cloned().map(wrap).unwrap_or(Null)
        }
        (
            "uint32" | "uint64" | "int32" | "float32" | "lax_uint32" | "lax_uint64" | "lax_int32"
            | "lax_float32" | "int64" | "float64" | "string" | "bool" | "lax_int64" | "lax_float64"
            | "lax_string" | "lax_bool",
            [Value::Json(j), mode @ ..],
        ) => convert(name, &j.0, matches!(mode,[Text(s)] if s=="exact"))?,
        (_, [v, Text(p)]) => extract(name, v, p, db)?,
        _ => return Err(format!("unsupported JSON call {name}")),
    })
}

fn grow(a: &mut Vec<Node>, len: usize, db: &Execution<'_>) -> ResultOf<()> {
    if len > ELEMENTS {
        return Err("JSON array limit exceeded".into());
    }
    if a.len() < len {
        db.bytes((len - a.len()).saturating_mul(std::mem::size_of::<Node>()))?;
        a.resize(len, Nil);
    }
    Ok(())
}
fn locate<'a>(
    mut n: &'a mut Node,
    steps: &[Step],
    create: bool,
    db: &Execution<'_>,
) -> ResultOf<Option<&'a mut Node>> {
    for s in steps {
        if *n == Nil && create {
            *n = if matches!(s, Step::Key(_)) {
                Object(vec![])
            } else {
                List(vec![])
            }
        }
        n = match (n, s) {
            (Object(fields), Step::Key(k)) => {
                let pos = match fields.iter().position(|(name, _)| name == k) {
                    Some(i) => i,
                    None if create => {
                        fields.push((k.clone(), Nil));
                        fields.len() - 1
                    }
                    _ => return Ok(None),
                };
                &mut fields[pos].1
            }
            (List(a), Step::Index(i)) => {
                if create {
                    grow(a, i.saturating_add(1), db)?
                }
                let Some(item) = a.get_mut(*i) else {
                    return Ok(None);
                };
                item
            }
            _ => return Ok(None),
        }
    }
    Ok(Some(n))
}
fn strip(n: &mut Node, include_arrays: bool, empty: bool) -> bool {
    match n {
        Object(fields) => {
            fields.retain_mut(|(_, v)| !strip(v, include_arrays, empty));
            empty && fields.is_empty()
        }
        List(a) => {
            a.retain_mut(|v| !strip(v, include_arrays, empty) || !include_arrays);
            include_arrays && empty && a.is_empty()
        }
        Nil => true,
        _ => false,
    }
}
fn mutate(mut root: Node, name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Node> {
    if name == "json_strip_nulls" {
        if let [Text(p), Bool(arrays), Bool(empty)] = args
            && let Some(v) = locate(&mut root, &path(p)?, false, db)?
            && strip(v, *arrays, *empty)
        {
            *v = Nil
        }
        return Ok(root);
    }
    if name == "json_remove" {
        for v in args {
            let Text(p) = v else { continue };
            let steps = path(p)?;
            let (last, parent) = steps.split_last().ok_or("cannot remove JSON root")?;
            match (locate(&mut root, parent, false, db)?, last) {
                (Some(Object(fields)), Step::Key(k)) => fields.retain(|(name, _)| name != k),
                (Some(List(a)), Step::Index(i)) if *i < a.len() => {
                    a.remove(*i);
                }
                _ => {}
            }
        }
        return Ok(root);
    }
    let Some((Bool(option), pairs)) = args.split_last() else {
        return Ok(root);
    };
    for pair in pairs.as_chunks::<2>().0 {
        let Text(p) = &pair[0] else { continue };
        let steps = path(p)?;
        if name == "json_set" {
            if let Some(slot) = locate(&mut root, &steps, *option, db)? {
                *slot = to_node(&pair[1], false, false)?
            }
            continue;
        }
        let (parent, pos) = if name == "json_array_insert" {
            let Some((Step::Index(i), parent)) = steps.split_last() else {
                return Err("expected insertion index".into());
            };
            (parent, Some(*i))
        } else {
            (steps.as_slice(), None)
        };
        let Some(slot) = locate(&mut root, parent, false, db)? else {
            continue;
        };
        if *slot == Nil {
            *slot = List(vec![])
        }
        let List(a) = slot else { continue };
        let i = pos.unwrap_or(a.len());
        let values = match &pair[1] {
            Array(x) if *option => x.as_slice(),
            v => std::slice::from_ref(v),
        };
        if i.max(a.len()).saturating_add(values.len()) > ELEMENTS {
            return Err("JSON array limit exceeded".into());
        }
        grow(a, i, db)?;
        db.work(a.len() - i)?;
        let nodes = values
            .iter()
            .map(|v| to_node(v, false, false))
            .collect::<ResultOf<Vec<_>>>()?;
        a.splice(i..i, nodes);
    }
    Ok(root)
}

#[test]
fn document_syntax_and_bounds() -> ResultOf<()> {
    let v: Json = r#"{"a": "a\uD83D\uDE00", "a": 2, "b": [true, null, 0.3]}"#.parse()?;
    assert_eq!(v.to_string(), r#"{"a":"a😀","b":[true,null,0.3]}"#);
    for bad in [
        "[1,]",
        "[01]",
        "null x",
        "true,",
        "{x:3}",
        "1.0e",
        "1e10000",
        r#""\uD800""#,
        "1234567890123456789012345",
    ] {
        assert!(bad.parse::<Json>().is_err(), "{bad}")
    }
    assert!(
        format!("{}0{}", "[".repeat(80), "]".repeat(80))
            .parse::<Json>()
            .is_err()
    );
    Ok(())
}

#[test]
fn document_guest_queries() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"WITH t AS(SELECT JSON '{"foo":[{"id":"42"},null],"a.b":true}' AS j) SELECT JSON_VALUE(j.foo[0].id),JSON_TYPE(j.foo[1]),j.missing IS NULL,JSON_VALUE(j,'$."a.b"'), LAX_INT64(j.foo[0].id),JSON_QUERY_ARRAY('[1,2]'),JSON_VALUE_ARRAY('[1,true,null]'),JSON_KEYS(j,mode=>'lax') FROM t"#)?;
    let text = |s: &str| Text(s.into());
    assert_eq!(
        r.rows,
        [vec![
            text("42"),
            text("null"),
            Bool(true),
            text("true"),
            Int(42),
            Array(vec![text("1"), text("2")]),
            Array(vec![text("1"), text("true"), Null]),
            Array(vec![text("\"a.b\""), text("foo"), text("foo.id")])
        ]]
    );
    Ok(())
}
#[test]
fn document_guest_conversions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT JSON_TYPE(TO_JSON(NULL)),TO_JSON_STRING(STRUCT(1 AS x,'λ' AS y)),JSON_OBJECT('x',JSON_ARRAY(1,NULL,true)),LAX_BOOL(JSON '0'),INT64(PARSE_JSON('42')),SAFE.PARSE_JSON('!'),SAFE.INT64(JSON '1.5')"#)?;
    assert_eq!(
        r.rows,
        [vec![
            Text("null".into()),
            Text(r#"{"x":1,"y":"λ"}"#.into()),
            Value::Json(r#"{"x":[1,null,true]}"#.parse()?),
            Bool(false),
            Int(42),
            Null,
            Null
        ]]
    );
    Ok(())
}
#[test]
fn document_guest_mutators() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script(r#"CREATE TABLE t(j JSON);INSERT t VALUES(JSON '{"a":[1,null],"b":2}'); UPDATE t SET j=JSON_SET(JSON_REMOVE(j,'$.b'),'$.x[1]',4) WHERE TRUE;SELECT JSON_STRIP_NULLS(JSON_ARRAY_INSERT(JSON_ARRAY_APPEND(j,'$.a',[2,3]),'$.a[0]',0)) FROM t;"#)?;
    assert_eq!(
        r.rows,
        [vec![Value::Json(r#"{"a":[0,1,2,3],"x":[4]}"#.parse()?)]]
    );
    Ok(())
}

impl Json {
    pub fn into_array(self) -> ResultOf<Vec<Json>> {
        let List(a) = self.0 else {
            return Err("expected JSON array".into());
        };
        Ok(a.into_iter().map(Json).collect())
    }
    pub(super) fn cast(v: &Value) -> ResultOf<Value> {
        to_node(v, false, false).map(|n| Value::Json(Self(n)))
    }
}

fn flatten(n: &Node, out: &mut Vec<Value>) {
    if let List(a) = n {
        for item in a {
            flatten(item, out)
        }
    } else {
        out.push(Value::Json(Json(n.clone())))
    }
}
fn contains_node(haystack: &Node, needle: &Node, db: &Execution<'_>) -> ResultOf<bool> {
    db.work(1)?;
    match (haystack, needle) {
        (Object(a), Object(b)) => {
            for (k, v) in b {
                db.work(a.len())?;
                let Some((_, x)) = a.iter().find(|(key, _)| key == k) else {
                    return Ok(false);
                };
                if !contains_node(x, v, db)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (List(a), other) => {
            let values = if let List(b) = other {
                b.as_slice()
            } else {
                std::slice::from_ref(other)
            };
            for v in values {
                let mut found = false;
                for x in a {
                    if contains_node(x, v, db)? {
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(haystack == needle),
    }
}
fn multi_path(steps: &[Step]) -> bool {
    steps.iter().any(|s| {
        matches!(
            s,
            Step::ObjectMembers | Step::ArrayElements | Step::Descendant
        )
    })
}
fn select_nodes<'a>(
    root: &'a Node,
    steps: &[Step],
    lax: Option<bool>,
    db: &Execution<'_>,
) -> ResultOf<Vec<&'a Node>> {
    let mut current = vec![root];
    let mut next = vec![];
    for step in steps {
        for n in current.drain(..) {
            db.work(1)?;
            let mut push = |node: &'a Node| -> ResultOf<()> {
                if next.len() >= ELEMENTS {
                    return Err("JSONPath result limit exceeded".into());
                }
                db.work(1)?;
                next.push(node);
                Ok(())
            };
            match (step, n) {
                (Step::ObjectMembers, Object(fields)) => {
                    for (_, v) in fields {
                        push(v)?
                    }
                }
                (Step::ArrayElements, List(items)) => {
                    for v in items {
                        push(v)?
                    }
                }
                (Step::Descendant, _) => {
                    let mut stack = vec![n];
                    while let Some(value) = stack.pop() {
                        push(value)?;
                        match value {
                            List(items) => stack.extend(items.iter().rev()),
                            Object(fields) => stack.extend(fields.iter().rev().map(|(_, v)| v)),
                            _ => {}
                        }
                    }
                }
                (Step::Key(_) | Step::ObjectMembers, List(items)) if lax.is_some() => {
                    let mut stack = items.iter().rev().collect::<Vec<_>>();
                    while let Some(child) = stack.pop() {
                        db.work(1)?;
                        if let List(children) = child
                            && lax == Some(true)
                        {
                            stack.extend(children.iter().rev())
                        } else if let (Step::ObjectMembers, Object(fields)) = (step, child) {
                            for (_, v) in fields {
                                push(v)?
                            }
                        } else if let Some(value) = get(child, std::slice::from_ref(step)) {
                            push(value)?
                        }
                    }
                }
                (Step::Index(0) | Step::ArrayElements, _)
                    if lax.is_some() && !matches!(n, List(_)) =>
                {
                    push(n)?
                }
                _ => {
                    if let Some(value) = get(n, std::slice::from_ref(step)) {
                        push(value)?
                    }
                }
            }
        }
        std::mem::swap(&mut current, &mut next);
        if current.is_empty() {
            break;
        }
    }
    Ok(current)
}
fn materialize(hits: Vec<&Node>, db: &Execution<'_>) -> ResultOf<Vec<Node>> {
    let mut out = Vec::with_capacity(hits.len());
    for hit in hits {
        db.bytes(hit.size(0)?)?;
        out.push(hit.clone());
    }
    Ok(out)
}
fn exists(node: &Node, text: &str, db: &Execution<'_>) -> ResultOf<bool> {
    let steps = read_path(text, true)?;
    if !multi_path(&steps) {
        return Ok(get(node, &steps).is_some());
    }
    Ok(!select_nodes(node, &steps, None, db)?.is_empty())
}
#[test]
fn document_wildcards_and_descendants() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT JSON_QUERY(j,'$.a[*].n'),JSON_VALUE_ARRAY(j,'$..n'),JSON_EXISTS(j,'$.a[*].n'),JSON_EXISTS(j,'$..missing'),JSON_QUERY(j,'$.b.*') FROM (SELECT JSON '{"a":[{"n":1},{"n":2}],"b":{"n":3,"x":4}}' AS j)"#)?;
    assert_eq!(
        r.rows,
        [vec![
            Value::Json("[1,2]".parse()?),
            Array(vec![Text("1".into()), Text("2".into()), Text("3".into())]),
            Bool(true),
            Bool(false),
            Value::Json("[3,4]".parse()?)
        ]]
    );
    Ok(())
}

#[test]
fn document_nested_queries_and_arrays() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.query(r#"SELECT JSON_QUERY(JSON '[{"a":1},[{"a":2}]]','lax recursive $.a'), JSON_EXISTS(JSON '{"a":null}','$.a'), JSON_CONTAINS(JSON '{"a":[1,2]}',JSON '{"a":[2]}'), LAX_INT64_ARRAY(JSON '[1,"2",null]'), JSON_FLATTEN(JSON '[1,[2]]')"#)?;
    assert_eq!(
        result.rows,
        [vec![
            Value::Json("[1,2]".parse()?),
            Bool(true),
            Bool(true),
            Array(vec![Int(1), Int(2), Null]),
            Array(vec![Value::Json("1".parse()?), Value::Json("2".parse()?)])
        ]]
    );
    Ok(())
}

#[test]
fn document_multi_path() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT JSON_EXISTS_ANY(JSON '{"n":null}', ['$.n','$.x']), JSON_EXISTS_ALL(JSON '{"n":null}', ['$.n','$.x']),SAFE_TO_JSON(12)"#)?;
    assert_eq!(
        r.rows,
        [vec![Bool(true), Bool(false), Value::Json("12".parse()?)]]
    );
    Ok(())
}

#[test]
fn json_typed_comparisons() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT JSON '10' > JSON '2',JSON '0.02' < JSON '0.1',JSON '-7' < JSON '-1.25',JSON '[2,10]' > JSON '[2,3]',JSON '{"a":1,"b":2}' = JSON '{"b":2,"a":1}',JSON '9007199254740993' != JSON '9007199254740992',JSON 'null' IS DISTINCT FROM CAST(NULL AS JSON)"#)?;
    assert_eq!(r.rows, [vec![Bool(true); 7]]);
    Ok(())
}
