//! Execute resolved plans without retaining guest memory or parsing SQL here.
use super::{ResultOf, Vm, encode, instance, invoke, take_field};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
#[path = "googlesql_plan.rs"]
mod plan;
use plan::Analyzer;
#[path = "googlesql_values.rs"]
mod values;
#[path = "googlesql_widths.rs"]
mod widths;
pub use values::{CivilDate, Float64};
use values::{arithmetic, ieee, like, nan, number, substring};

#[path = "googlesql_bytes.rs"]
mod binary;
#[path = "googlesql_protection.rs"]
mod protection;
#[path = "googlesql_proto.rs"]
mod proto;
#[cfg(feature = "opendp")]
pub use plan::privacy::OpenDpCount;
pub use plan::privacy::{Contribution, PrivacyCall, PrivacyMode, PrivacyProvider, PrivacyRequest};
pub use protection::{KeyInput, KeyProvider};
pub use proto::SqlUuid;
#[path = "googlesql_regex.rs"]
mod pattern;
#[path = "googlesql_strings.rs"]
mod strings;
pub use binary::{base64, from_base64};
#[path = "googlesql_decimal.rs"]
mod decimal;
pub use decimal::Numeric;
#[path = "googlesql_collation.rs"]
mod collation;
#[path = "googlesql_json.rs"]
mod document;
#[path = "googlesql_geography.rs"]
mod geography;
pub use document::Json;
#[path = "googlesql_temporal.rs"]
pub(crate) mod temporal;
pub use temporal::{CivilDateTime, SqlInterval, SqlRange, SqlTimestamp, TimeOfDay};
type Column = u64;
// An outer binding can hold the same large array for every UNNEST row.
// Share immutable cells across row copies, including join candidates.
#[derive(Clone, Default, Eq, PartialEq, Ord, PartialOrd)]
struct Row(BTreeMap<Column, Rc<Value>>);
impl Row {
    fn insert(&mut self, id: Column, v: Value) {
        self.0.insert(id, Rc::new(v));
    }
    fn null_extend(&mut self, ids: &[Column]) {
        for &id in ids {
            self.insert(id, Null)
        }
    }
}
impl std::ops::Index<&Column> for Row {
    type Output = Value;
    fn index(&self, key: &Column) -> &Value {
        &self.0[key]
    }
}

// Per-execution accounting is shared by subqueries and recursive steps.
// These logical limits guard expansion and do not measure allocator use.
struct Execution<'a> {
    tables: &'a [Table],
    rows: Cell<usize>,
    depth: Cell<usize>,
    expr_depth: Cell<usize>,
    work: Cell<usize>,
    relations: std::cell::RefCell<Vec<BTreeMap<usize, Relation>>>,
    pipe_results: std::cell::RefCell<Vec<ResultSet>>,
    group_inputs: std::cell::RefCell<Vec<Rc<Vec<Row>>>>,
    pipe_sources: std::cell::RefCell<Vec<Vec<Row>>>,
    now: std::cell::OnceCell<SqlTimestamp>,
    bytes: Cell<usize>,
}
impl<'a> Execution<'a> {
    fn new(tables: &'a [Table]) -> Self {
        Self {
            tables,
            relations: Default::default(),
            pipe_results: Default::default(),
            group_inputs: Default::default(),
            pipe_sources: Default::default(),
            now: Default::default(),
            rows: Cell::new(1_000_000),
            depth: Cell::new(0),
            expr_depth: Cell::new(0),
            work: Cell::new(20_000_000),
            bytes: Cell::new(256 << 20),
        }
    }
    fn charge(counter: &Cell<usize>, n: usize) -> ResultOf<()> {
        counter.set(
            counter
                .get()
                .checked_sub(n)
                .ok_or("native query limit exceeded")?,
        );
        Ok(())
    }
    fn rows(&self, n: usize) -> ResultOf<()> {
        Self::charge(&self.rows, n)
    }
    fn work(&self, n: usize) -> ResultOf<()> {
        Self::charge(&self.work, n)
    }
    fn bytes(&self, n: usize) -> ResultOf<()> {
        Self::charge(&self.bytes, n)
    }
    fn payload(&self, v: &Value) -> ResultOf<()> {
        match v {
            Geography(wkt) => self.bytes(wkt.len()),
            Value::Json(j) => self.bytes(j.bytes()?),
            Proto(v) | Variant(v) => self.payload(v),
            Bytes(b) | Message(b) => self.bytes(b.len()),
            Text(s) | Enum { name: s, .. } => self.bytes(s.len()),
            Array(a) | Vector(a) => {
                self.bytes(std::mem::size_of_val(a.as_slice()))?;
                a.iter().try_for_each(|v| self.payload(v))
            }
            Range(_) => self.bytes(std::mem::size_of::<SqlRange>()),
            Map(m) => {
                self.bytes(
                    m.len()
                        .saturating_mul(std::mem::size_of::<(Value, Value)>()),
                )?;
                for (k, v) in m {
                    self.payload(k)?;
                    self.payload(v)?;
                }
                Ok(())
            }
            Struct(fields) => {
                self.bytes(std::mem::size_of_val(fields.as_slice()))?;
                for (name, v) in fields {
                    self.bytes(name.len())?;
                    self.payload(v)?
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
type Handle = Vec<u8>;

/// Supported catalog column types. Every column accepts NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    Int32,
    Uint32,
    Uint64,
    Float32,
    Uuid,
    Int64,
    Array(&'static Type),
    Struct(&'static [(&'static str, Type)]),
    Double,
    Date,
    Timestamp,
    Interval,
    Range(&'static Type),
    Map(&'static Type, &'static Type),
    DateTime,
    Time,
    Bool,
    Geography,
    Json,
    Vector,
    Variant,
    Message(&'static str),
    Enum(&'static str),
    Numeric,
    BigNumeric,
    Bytes,
    String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Int32(i32),
    Uint32(u32),
    Uint64(u64),
    Float32(Float64),
    Enum { number: i64, name: String },
    Uuid(SqlUuid),
    Proto(Box<Value>),
    Message(Vec<u8>),
    Array(Vec<Value>),
    Struct(Vec<(String, Value)>),
    Double(Float64),
    Timestamp(SqlTimestamp),
    Interval(SqlInterval),
    Range(Box<SqlRange>),
    Map(BTreeMap<Value, Value>),
    Time(TimeOfDay),
    DateTime(CivilDateTime),
    Date(CivilDate),
    Geography(String),
    Json(Json),
    Vector(Vec<Value>),
    Variant(Box<Value>),
    Numeric(Numeric),
    Bytes(Vec<u8>),
    Text(String),
}
use Value::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<(String, Type)>,
    pub rows: Vec<Vec<Value>>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ResultSet {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Type {
    fn validate(self, depth: u8) -> ResultOf<()> {
        if depth > 32 {
            return Err("schema nesting exceeds 32 levels".into());
        }
        match self {
            Type::Range(t) if !matches!(t, Type::Date | Type::DateTime | Type::Timestamp) => {
                Err("invalid temporal range type".into())
            }
            Type::Map(k, v) => {
                k.validate(depth + 1)?;
                v.validate(depth + 1)
            }
            Type::Array(element) => element.validate(depth + 1),
            Type::Struct(fields) => fields.iter().try_for_each(|(_, ty)| ty.validate(depth + 1)),
            _ => Ok(()),
        }
    }
    fn accepts(self, v: &Value) -> bool {
        if let (Self::Vector, Vector(items)) = (self, v) {
            return !items.is_empty()
                && items
                    .iter()
                    .all(|x| matches!(x,Float32(n) if n.get().is_finite()));
        }
        if let (Self::Range(t), Range(r)) = (self, v) {
            return t.accepts(r.start()) && t.accepts(r.end());
        }
        if let (Self::Map(k, v), Map(m)) = (self, v) {
            return m.iter().all(|(x, y)| k.accepts(x) && v.accepts(y));
        }
        if let (Self::Struct(fields), Struct(values)) = (self, v) {
            return fields.len() == values.len()
                && fields
                    .iter()
                    .zip(values)
                    .all(|((name, ty), (n, v))| *name == n && ty.accepts(v));
        }
        if let Value::Numeric(n) = v {
            return if n.big() {
                self == Self::BigNumeric
            } else {
                self == Self::Numeric
            };
        }
        if let (Self::Array(ty), Array(values)) = (self, v) {
            return !matches!(ty, Self::Array(_)) && values.iter().all(|item| ty.accepts(item));
        }
        matches!(
            (self, v),
            (_, Null)
                | (Type::Int32, Int32(_))
                | (Type::Uint32, Uint32(_))
                | (Type::Uint64, Uint64(_))
                | (Type::Float32, Float32(_))
                | (Type::Int64, Int(_))
                | (Type::Bool, Bool(_))
                | (Type::Double, Double(_))
                | (Type::Time, Time(_))
                | (Type::DateTime, DateTime(_))
                | (Type::Timestamp, Timestamp(_))
                | (Type::Interval, Interval(_))
                | (Type::Date, Date(_))
                | (Type::Geography, Geography(_))
                | (Type::Json, Value::Json(_))
                | (Type::Variant, Variant(_))
                | (Type::Message(_), Message(_))
                | (Type::Enum(_), Enum { .. })
                | (Type::Uuid, Uuid(_))
                | (Type::Bytes, Bytes(_))
                | (Type::String, Text(_))
        )
    }
    fn kind(self) -> u8 {
        match self {
            Type::Array(_) => 17,
            Type::Struct(_) => 18,
            Type::Int32 => 2,
            Type::Int64 => 3,
            Type::Uint32 => 4,
            Type::Uint64 => 5,
            Type::Float32 => 7,
            Type::Bool => 6,
            Type::Double => 8,
            Type::Geography => 23,
            Type::Json => 27,
            Type::Vector => 38,
            Type::Variant => 40,
            Type::Numeric => 24,
            Type::BigNumeric => 25,
            Type::Message(_) => 19,
            Type::Enum(_) => 16,
            Type::Uuid => 33,
            Type::Bytes => 10,
            Type::String => 9,
            Type::Timestamp => 20,
            Type::Interval => 28,
            Type::Range(_) => 30,
            Type::Map(..) => 32,
            Type::Time => 21,
            Type::DateTime => 22,
            Type::Date => 11,
        }
    }
}

/// Typed bindings never enter the SQL text. Use either all named or all
/// positional parameters. The declared type also applies to NULL values.
#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: Option<String>,
    pub ty: Type,
    pub value: Value,
}
impl Parameter {
    pub fn named(name: impl Into<String>, ty: Type, value: Value) -> Self {
        Self {
            name: Some(name.into()),
            ty,
            value,
        }
    }
    pub fn positional(ty: Type, value: Value) -> Self {
        Self {
            name: None,
            ty,
            value,
        }
    }
}

// ResolvedColumn IDs are 32-bit. Parameter slots cannot alias a column.
fn slot(index: usize) -> Column {
    u64::MAX - index as u64
}

fn validate(tables: &[Table]) -> ResultOf<()> {
    let mut names = BTreeSet::new();
    for table in tables {
        if table.name.is_empty()
            || !names.insert(table.name.to_ascii_lowercase())
            || table.columns.is_empty()
        {
            return Err(format!("invalid or duplicate table {}", table.name));
        }
        let mut cols = BTreeSet::new();
        for (name, ty) in &table.columns {
            ty.validate(0)?;
            if name.is_empty() || !cols.insert(name.to_ascii_lowercase()) {
                return Err(format!("invalid or duplicate column {name}"));
            }
        }
        for (i, row) in table.rows.iter().enumerate() {
            if row.len() != table.columns.len() {
                return Err(format!("{} row {i} has wrong width", table.name));
            }
            for ((name, ty), v) in table.columns.iter().zip(row) {
                if !ty.accepts(v) {
                    return Err(format!("{} row {i}, {name}: expected {ty:?}", table.name));
                }
            }
        }
    }
    Ok(())
}

// Constraint metadata follows catalog and column order. Keep it separate
// from public Table so callers can still supply simple row batches.
#[derive(Clone, Default)]
struct ColumnRule {
    bounds: Option<ColumnBounds>,
    id: Option<Column>,
    generated: Option<Rc<Formula>>,
    identity: Option<Box<Identity>>,
    by_default: bool,
    volatile: bool,
    required: bool,
    default: Option<Rc<Value>>,
}

// Each statement works on a cloned catalog, including its sequence cursors.
#[derive(Clone)]
struct Identity {
    start: i128,
    next: Cell<Option<i128>>,
    step: i128,
    min: i128,
    max: i128,
    cycle: bool,
    ty: Type,
}
impl Identity {
    fn issue(&self) -> ResultOf<Value> {
        let v = self.next.get().ok_or("identity sequence exhausted")?;
        let next = v + self.step;
        self.next.set(if (self.min..=self.max).contains(&next) {
            Some(next)
        } else if self.cycle {
            Some(if self.step > 0 { self.min } else { self.max })
        } else {
            None
        });
        Ok(match self.ty {
            Type::Int64 => Int(v.try_into().map_err(|_| "identity INT64 overflow")?),
            Type::Int32 => Int32(v.try_into().map_err(|_| "identity INT32 overflow")?),
            Type::Uint64 => Uint64(v.try_into().map_err(|_| "identity UINT64 overflow")?),
            Type::Uint32 => Uint32(v.try_into().map_err(|_| "identity UINT32 overflow")?),
            _ => return Err("identity requires an integer".into()),
        })
    }
}
impl ColumnRule {
    fn writable(&self) -> bool {
        self.by_default || (self.generated.is_none() && self.identity.is_none())
    }
}

#[derive(Clone, Copy)]
enum ColumnBounds {
    Length(usize),
    Decimal(usize, usize),
}
struct Formula {
    expr: Expr,
    inputs: BTreeSet<Column>,
}

#[derive(Clone)]
struct Constraint {
    name: String,
    enforced: bool,
    kind: ConstraintKind,
}
#[derive(Clone)]
enum ConstraintKind {
    Primary(Vec<String>),
    Foreign {
        local: Vec<String>,
        target: String,
        remote: Vec<String>,
        full: bool,
    },
    Check(Rc<Formula>),
}

#[derive(Clone, Default)]
struct TableRules {
    layout: Vec<Rc<Formula>>,
    value_table: bool,
    columns: Vec<ColumnRule>,
    constraints: Vec<Constraint>,
    order: Vec<usize>,
    constrained: Vec<usize>,
}

/// A translated analyzer and its registered in-memory tables.
pub struct Database {
    analyzer: Analyzer,
    routines: Routines,
    rules: Vec<TableRules>,
    tables: Vec<Table>,
}

#[derive(Clone)]
struct Procedure {
    parameters: Vec<(String, Type, u64)>,
    body: Rc<str>,
}
#[derive(Clone, Copy, Eq, PartialEq)]
enum DefinitionKind {
    Graph,
    Function,
    TableFunction,
    View,
}
#[derive(Clone, Default)]
struct Routines {
    files: Vec<Rc<[u8]>>,
    session: Rc<Session>,
    definitions: Vec<(String, Rc<str>, DefinitionKind)>,
    procedures: BTreeMap<String, Rc<Procedure>>,
}
#[derive(Clone, Default)]
struct Session {
    provider: Option<Rc<dyn KeyProvider>>,
    privacy: Option<Rc<dyn PrivacyProvider>>,
    user: String,
    attributes: BTreeMap<String, String>,
}
impl Database {
    /// Set SQL-visible caller attributes without consulting the host environment.
    pub fn with_context(
        tables: Vec<Table>,
        user: String,
        attributes: BTreeMap<String, String>,
    ) -> ResultOf<Self> {
        let mut db = Self::new(tables)?;
        db.routines.session = Rc::new(Session {
            user,
            attributes,
            provider: None,
            privacy: None,
        });
        db.analyzer.session = db.routines.session.clone();
        Ok(db)
    }
    pub fn new(tables: Vec<Table>) -> ResultOf<Self> {
        let rules = tables
            .iter()
            .map(|t| TableRules {
                columns: vec![ColumnRule::default(); t.columns.len()],
                ..Default::default()
            })
            .collect();
        Self::from_catalog(tables, rules, Routines::default())
    }
    fn from_catalog(
        tables: Vec<Table>,
        rules: Vec<TableRules>,
        routines: Routines,
    ) -> ResultOf<Self> {
        validate(&tables)?;
        Ok(Self {
            analyzer: Analyzer::with_routines(&tables, &rules, &routines)?,
            routines,
            rules,
            tables,
        })
    }
    /// Analyze SQL once. The plan is independent of the guest's lifetime.
    pub fn prepare(&mut self, sql: &str) -> ResultOf<Query> {
        self.prepare_with(sql, &[])
    }
    pub fn prepare_with(&mut self, sql: &str, parameters: &[Parameter]) -> ResultOf<Query> {
        self.analyzer.prepare(sql, &self.tables, parameters)
    }
    /// Run pipes including LOG and FORK without writing row data to stdout.
    pub fn query_results(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
    ) -> ResultOf<Vec<ResultSet>> {
        self.prepare_with(sql, parameters)?
            .execute_results(&self.tables)
    }
    pub fn query_with(&mut self, sql: &str, parameters: &[Parameter]) -> ResultOf<ResultSet> {
        self.prepare_with(sql, parameters)?.run(&self.tables, None)
    }
    /// Analyze a standalone scalar expression using AnalyzeExpression.
    pub fn evaluate(&mut self, expr: &str, parameters: &[Parameter]) -> ResultOf<Value> {
        let tree = self.analyzer.expression(expr, parameters)?;
        let mut bindings = Row::default();
        for (i, p) in parameters.iter().enumerate() {
            bindings.insert(slot(i), p.value.clone());
        }
        tree.eval(&bindings, &Execution::new(&self.tables))
    }
    /// Analyze and execute against the tables supplied to new.
    pub fn query(&mut self, sql: &str) -> ResultOf<ResultSet> {
        self.query_with(sql, &[])
    }
}

/// A resolved, reusable plan scoped to an ordered schema.
pub struct Query {
    parameters: Vec<Parameter>,
    schema: Vec<(String, Vec<(String, Type)>)>,
    output: Vec<(String, Column)>,
    input: Scan,
}

impl Query {
    /// Reuse this plan on a new batch of rows with the same schema.
    pub fn execute(&self, tables: &[Table]) -> ResultOf<ResultSet> {
        self.validate_schema(tables)?;
        self.run(tables, None)
    }
    /// Override all parameter values in declaration order.
    pub fn execute_with(&self, tables: &[Table], values: &[Value]) -> ResultOf<ResultSet> {
        self.validate_schema(tables)?;
        self.run(tables, Some(values))
    }
    fn validate_schema(&self, tables: &[Table]) -> ResultOf<()> {
        validate(tables)?;
        if !tables
            .iter()
            .map(|t| (&t.name, &t.columns))
            .eq(self.schema.iter().map(|(n, c)| (n, c)))
        {
            return Err("table schema does not match the plan".into());
        }
        Ok(())
    }
    /// Return diagnostic and fork outputs in execution order followed by
    /// the primary result. FINISH emits no result set.
    pub fn execute_results(&self, tables: &[Table]) -> ResultOf<Vec<ResultSet>> {
        self.validate_schema(tables)?;
        let (primary, mut results) = self.run_all(tables, None)?;
        if !primary.columns.is_empty() {
            results.push(primary)
        }
        Ok(results)
    }
    fn run(&self, tables: &[Table], values: Option<&[Value]>) -> ResultOf<ResultSet> {
        self.run_all(tables, values).map(|(result, _)| result)
    }
    fn run_all(
        &self,
        tables: &[Table],
        values: Option<&[Value]>,
    ) -> ResultOf<(ResultSet, Vec<ResultSet>)> {
        if values.is_some_and(|v| v.len() != self.parameters.len()) {
            return Err("parameter count mismatch".into());
        }
        let mut bindings = Row::default();
        let execution = Execution::new(tables);
        for (i, p) in self.parameters.iter().enumerate() {
            let v = values.map_or(&p.value, |v| &v[i]);
            if !p.ty.accepts(v) {
                return Err(format!("parameter {} type mismatch", i + 1));
            }
            bindings.insert(slot(i), v.clone());
        }
        let rows = self
            .input
            .rows(&execution, &bindings)?
            .iter()
            .map(|row| {
                self.output
                    .iter()
                    .map(|(_, id)| {
                        let value = lookup(row, *id)?;
                        execution.bytes(std::mem::size_of::<Value>())?;
                        execution.payload(&value)?;
                        Ok(value)
                    })
                    .collect()
            })
            .collect::<ResultOf<_>>()?;
        Ok((
            ResultSet {
                columns: self.output.iter().map(|(s, _)| s.clone()).collect(),
                rows,
            },
            execution.pipe_results.into_inner(),
        ))
    }
}

fn lookup(row: &Row, id: Column) -> ResultOf<Value> {
    row.0
        .get(&id)
        .map(|v| (**v).clone())
        .ok_or_else(|| format!("unbound resolved column {id}"))
}

#[path = "googlesql_arrays.rs"]
mod arrays;
#[path = "googlesql_cast.rs"]
mod conversion;
#[path = "googlesql_scalars.rs"]
mod scalars;
enum Expr {
    Let(Vec<(Column, Expr)>, Box<Expr>),
    Flatten(Box<Expr>, Vec<(Expr, bool)>),
    Collection(Box<arrays::Call>),
    Safe(String, Vec<Expr>),
    User(Rc<Expr>, Vec<Expr>, bool),
    Literal(Value),
    Struct(Vec<(String, Expr)>),
    Field(Box<Expr>, usize),
    ProtoField(Box<Expr>, String, bool),
    Dynamic(Box<plan::dynamic::Action>),
    Context(Rc<Session>, Box<Expr>),
    Protect(Rc<Session>, String, Vec<Expr>, bool),
    Ref(Column),
    CiKey(Box<Expr>),
    Ci(String, Vec<Expr>),
    Function(String, Vec<Expr>),
    Subquery(u64, Box<Scan>, Option<Box<Expr>>),
    Cast(Box<Expr>, Type, bool),
    EnumCast(Box<Expr>, Vec<(i64, String)>, bool),
    FormattedCast(Box<Expr>, Type, Option<Box<Expr>>, Option<Box<Expr>>, bool),
}

fn cast(v: Value, ty: Type) -> ResultOf<Value> {
    match (v, ty) {
        (Null, _) => Ok(Null),
        (v @ Variant(_), Type::Variant) => Ok(v),
        (v, Type::Variant) => document::variant::wrap(v),
        (Variant(v), ty) => cast(*v, ty),
        (v @ Vector(_), Type::Vector) => Ok(v),
        (Array(xs), Type::Array(t)) => xs
            .into_iter()
            .map(|v| cast(v, *t))
            .collect::<ResultOf<_>>()
            .map(Array),
        (Struct(xs), Type::Struct(fields)) if xs.len() == fields.len() => xs
            .into_iter()
            .zip(fields)
            .map(|((_, v), &(name, t))| Ok((name.into(), cast(v, t)?)))
            .collect::<ResultOf<_>>()
            .map(Struct),
        (Map(xs), Type::Map(kt, vt)) => {
            let mut out = BTreeMap::new();
            for (k, v) in xs {
                if out.insert(cast(k, *kt)?, cast(v, *vt)?).is_some() {
                    return Err("duplicate map key after conversion".into());
                }
            }
            Ok(Map(out))
        }
        (v, Type::Int32 | Type::Uint32 | Type::Uint64 | Type::Float32)
        | (v @ (Int32(_) | Uint32(_) | Uint64(_) | Float32(_)), _) => widths::cast(v, ty),
        (m @ Message(_), Type::Message(_)) => Ok(m),
        (e @ Enum { .. }, Type::Enum(_)) => Ok(e),
        (Message(bytes), Type::Bytes) => Ok(Bytes(bytes)),
        (Proto(v), Type::Bytes) => proto::wire(&v).map(Bytes),
        (Uuid(id), Type::String) => Ok(Text(id.to_string())),
        (Uuid(id), Type::Bytes) => Ok(Bytes(id.0.to_vec())),
        (Bytes(b), Type::Uuid) => Ok(Uuid(SqlUuid(
            b.try_into().map_err(|_| "UUID requires 16 bytes")?,
        ))),
        (Text(t), Type::Uuid) => t.parse().map(Uuid),
        (x @ Uuid(_), Type::Uuid) => Ok(x),
        (Range(v), Type::String) => Ok(Text(v.to_string())),
        (Text(v), Type::Range(t)) => SqlRange::parse(&v, *t).map(|r| Range(Box::new(r))),
        (v @ Range(_), Type::Range(_)) => Ok(v),
        (Interval(v), Type::String) => Ok(Text(v.to_string())),
        (Text(v), Type::Interval) => v.parse().map(Interval),
        (v @ Interval(_), Type::Interval) => Ok(v),
        (Text(s), Type::Geography) => geography::from_text(&s),
        (v @ Geography(_), Type::Geography) => Ok(v),
        (v @ Geography(_), Type::String) => geography::eval("st_astext", &[v]),
        (v, Type::Json) => Json::cast(&v),
        (v, Type::Time | Type::Timestamp | Type::DateTime)
        | (v @ (Time(_) | Timestamp(_) | DateTime(_)), _) => temporal::cast(&v, ty),
        (Value::Numeric(n), Type::String) => Ok(Text(n.to_string())),
        (Value::Numeric(n), Type::Int64) => n.int().map(Int),
        (Value::Numeric(n), Type::Double) => n.to_string().parse().map(Double),
        (v, Type::Numeric | Type::BigNumeric) => {
            let text = match v {
                Text(s) => s,
                Int(i) => i.to_string(),
                Double(f) => f.to_string(),
                Value::Numeric(n) => n.to_string(),
                _ => return Err("unsupported decimal cast".into()),
            };
            Numeric::parse(&text, ty == Type::BigNumeric).map(Value::Numeric)
        }
        (Bytes(b), Type::String) => String::from_utf8(b)
            .map(Text)
            .map_err(|_| "invalid UTF-8".into()),
        (Text(s), Type::Bytes) => Ok(Bytes(s.into_bytes())),
        (v @ Bytes(_), Type::Bytes) => Ok(v),
        (Enum { name, .. }, Type::String) => Ok(Text(name)),
        (Enum { number, .. }, Type::Int64) => Ok(Int(number)),
        (Double(n), Type::String) => Ok(Text(widths::double_string(n.get()))),
        (Date(d), Type::String) => Ok(Text(d.to_string())),
        (Text(s), Type::Date) => s.parse().map(Date),
        (Text(s), Type::Double) => s.parse().map(Double),
        (Int(n), Type::Double) => number(n as f64),
        (Double(n), Type::Int64) => {
            let n = n.get().round();
            if !(i64::MIN as f64..-(i64::MIN as f64)).contains(&n) {
                return Err("INT64 overflow".into());
            }
            Ok(Int(n as i64))
        }
        (Int(n), Type::String) => Ok(Text(n.to_string())),
        (Bool(b), Type::String) => Ok(Text(b.to_string())),
        (Int(n), Type::Bool) => Ok(Bool(n != 0)),
        (Bool(b), Type::Int64) => Ok(Int(i64::from(b))),
        (Text(s), Type::Int64) => {
            let digits = s.strip_prefix(['-', '+']).unwrap_or(&s);
            if let Some(hex) = digits
                .strip_prefix("0x")
                .or_else(|| digits.strip_prefix("0X"))
            {
                if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("invalid INT64".into());
                }
                let n = i128::from_str_radix(hex, 16).map_err(|_| "invalid INT64")?;
                i64::try_from(if s.starts_with('-') { -n } else { n })
                    .map(Int)
                    .map_err(|_| "INT64 overflow".into())
            } else {
                s.parse().map(Int).map_err(|_| "invalid INT64".into())
            }
        }
        (Text(s), Type::Bool) => s
            .to_ascii_lowercase()
            .parse()
            .map(Bool)
            .map_err(|_| "invalid BOOL".into()),
        (v @ Int(_), Type::Int64)
        | (v @ Bool(_), Type::Bool)
        | (v @ Date(_), Type::Date)
        | (v @ Double(_), Type::Double)
        | (v @ Text(_), Type::String) => Ok(v),
        _ => Err("unsupported cast".into()),
    }
}

// Struct equality compares fields positionally. A mismatch takes
// precedence over an unknown comparison from a NULL field.
fn equal(a: &Value, b: &Value) -> Value {
    match (a, b) {
        (Double(x), Double(y)) | (Float32(x), Float32(y)) => Bool(x.get() == y.get()),
        (Null, _) | (_, Null) => Null,
        (Array(xs), Array(ys)) if xs.len() == ys.len() => {
            let mut result = Bool(true);
            for (x, y) in xs.iter().zip(ys) {
                match equal(x, y) {
                    Bool(false) => return Bool(false),
                    Null => result = Null,
                    _ => {}
                }
            }
            result
        }
        (Struct(xs), Struct(ys)) if xs.len() == ys.len() => {
            let mut result = Bool(true);
            for ((_, x), (_, y)) in xs.iter().zip(ys) {
                match equal(x, y) {
                    Bool(false) => return Bool(false),
                    Null => result = Null,
                    _ => {}
                }
            }
            result
        }
        _ => Bool(a == b),
    }
}

fn contains(value: &Value, mut list: impl Iterator<Item = Value>) -> Value {
    let mut result = Bool(false);
    for item in &mut list {
        match equal(value, &item) {
            Bool(true) => return Bool(true),
            Null => result = Null,
            _ => {}
        }
    }
    result
}

impl Expr {
    fn eval(&self, row: &Row, tables: &Execution<'_>) -> ResultOf<Value> {
        let depth = tables.expr_depth.get();
        if depth >= 48 {
            return Err("expression call depth exceeded".into());
        }
        tables.expr_depth.set(depth + 1);
        let result = self.eval_inner(row, tables);
        tables.expr_depth.set(depth);
        let value = result?;
        tables.payload(&value)?;
        Ok(value)
    }
    fn eval_inner(&self, row: &Row, tables: &Execution<'_>) -> ResultOf<Value> {
        let (name, children) = match self {
            Self::Let(bindings, body) => {
                let mut scope = row.clone();
                for (id, expr) in bindings {
                    let value = expr.eval(&scope, tables)?;
                    scope.insert(*id, value)
                }
                return body.eval(&scope, tables);
            }
            Self::Flatten(source, steps) => {
                let value = source.eval(row, tables)?;
                if value == Null {
                    return Ok(Null);
                }
                let Array(mut items) = value else {
                    return Err("expected FLATTEN array".into());
                };
                let mut scope = row.clone();
                for (expr, repeated) in steps {
                    tables.work(items.len())?;
                    let mut next = Vec::with_capacity(items.len());
                    for item in items {
                        // Move direct struct fields instead of cloning the input
                        // struct for each element in a repeated projection.
                        let value = if let Self::Field(parent, i) = expr
                            && matches!(parent.as_ref(), Self::Ref(0))
                        {
                            match item {
                                Null => Null,
                                Struct(mut fields) if *i < fields.len() => fields.swap_remove(*i).1,
                                _ => return Err("invalid FLATTEN field".into()),
                            }
                        } else {
                            scope.insert(0, item);
                            expr.eval(&scope, tables)?
                        };
                        if *repeated {
                            match value {
                                Null => {}
                                Array(children) => next.extend(children),
                                _ => return Err("invalid repeated FLATTEN field".into()),
                            }
                        } else {
                            next.push(value)
                        }
                    }
                    items = next;
                }
                return Ok(Array(items));
            }
            Self::Collection(call) => return call.eval(row, tables),
            Self::Struct(fields) => {
                return Ok(Struct(
                    fields
                        .iter()
                        .map(|(n, e)| Ok((n.clone(), e.eval(row, tables)?)))
                        .collect::<ResultOf<_>>()?,
                ));
            }
            Self::Protect(session, name, args, safe) => {
                let values = args
                    .iter()
                    .map(|e| e.eval(row, tables))
                    .collect::<ResultOf<Vec<_>>>()?;
                return Self::call_result(protection::eval(session, name, &values, tables), *safe);
            }
            Self::Context(session, key) => {
                return match key.eval(row, tables)? {
                    Text(k) => Ok(session.attributes.get(&k).cloned().map_or(Null, Text)),
                    Null => Ok(Null),
                    _ => Err("expected context key".into()),
                };
            }
            Self::Dynamic(action) => return action.eval(row, tables),
            Self::ProtoField(expr, name, has) => {
                return proto::field(expr.eval(row, tables)?, name, *has);
            }
            Self::Field(expr, index) => {
                return match expr.eval(row, tables)? {
                    Null => Ok(Null),
                    Struct(fields) => fields
                        .into_iter()
                        .nth(*index)
                        .map(|(_, v)| v)
                        .ok_or_else(|| "field index out of range".into()),
                    _ => Err("expected STRUCT".into()),
                };
            }
            Self::User(body, args, safe) => {
                let mut local = Row::default();
                for (i, arg) in args.iter().enumerate() {
                    local.insert(slot(i), arg.eval(row, tables)?)
                }
                tables.work(1)?;
                return Self::call_result(body.eval(&local, tables), *safe);
            }
            Self::Literal(v) => return Ok(v.clone()),
            Self::Ref(id) => return lookup(row, *id),
            Self::EnumCast(expr, labels, safe) => {
                let v = expr.eval(row, tables)?;
                if matches!(v, Null | Enum { .. }) {
                    return Ok(v);
                }
                return match labels.iter().find(|(n, label)| match &v {
                    Text(s) => s == label,
                    Int(i) => n == i,
                    Int32(i) => *n == i64::from(*i),
                    Uint32(i) => *n == i64::from(*i),
                    Uint64(i) => u64::try_from(*n).ok() == Some(*i),
                    _ => false,
                }) {
                    Some((number, name)) => Ok(Enum {
                        number: *number,
                        name: name.clone(),
                    }),
                    None if *safe => Ok(Null),
                    None => Err("invalid enum value".into()),
                };
            }
            Self::FormattedCast(expr, ty, fmt, zone, safe) => {
                let value = expr.eval(row, tables)?;
                let format = fmt.as_ref().map(|e| e.eval(row, tables)).transpose()?;
                let zone = zone.as_ref().map(|e| e.eval(row, tables)).transpose()?;
                let result = conversion::convert(value, *ty, format, zone, tables);
                return if *safe {
                    Ok(result.unwrap_or(Null))
                } else {
                    result
                };
            }
            Self::Cast(expr, ty, safe) => {
                let result = cast(expr.eval(row, tables)?, *ty);
                return if *safe {
                    Ok(result.unwrap_or(Null))
                } else {
                    result
                };
            }
            Self::Subquery(mode, scan, expr) => {
                let rows = scan.rows(tables, row)?;
                if *mode == 3 {
                    return Ok(Bool(!rows.is_empty()));
                }
                let [col] = scan.ids.as_slice() else {
                    return Err("expected one subquery column".into());
                };
                return match (*mode, expr) {
                    (1, None) => match rows.as_slice() {
                        [] => Ok(Null),
                        [r] => lookup(r, *col),
                        _ => Err("scalar subquery returned multiple rows".into()),
                    },
                    (2, None) => Ok(Array(
                        rows.iter()
                            .map(|r| {
                                let v = lookup(r, *col)?;
                                tables.payload(&v)?;
                                Ok(v)
                            })
                            .collect::<ResultOf<_>>()?,
                    )),
                    (4, Some(expr)) => Ok(contains(
                        &expr.eval(row, tables)?,
                        rows.iter().map(|r| r[col].clone()),
                    )),
                    _ => Err("unsupported subquery".into()),
                };
            }
            Self::CiKey(child) => return child.eval(row, tables),
            Self::Ci(name, args) | Self::Function(name, args) | Self::Safe(name, args) => {
                (name.as_str(), args)
            }
        };
        let eval = |e: &Expr| e.eval(row, tables);
        // Conditional functions must only evaluate selected branches.
        match (name, children.as_slice()) {
            ("iferror" | "iserror" | "nulliferror", [input, rest @ ..]) => {
                return match eval(input) {
                    Ok(v) => Ok(if name == "iserror" { Bool(false) } else { v }),
                    Err(message)
                        if message.contains("limit") || message.starts_with("unsupported") =>
                    {
                        Err(message)
                    }
                    Err(_) => match (name, rest) {
                        ("iserror", []) => Ok(Bool(true)),
                        ("nulliferror", []) => Ok(Null),
                        ("iferror", [fallback]) => eval(fallback),
                        _ => Err("invalid error handler".into()),
                    },
                };
            }
            ("if", [cond, a, b]) => return eval(if eval(cond)? == Bool(true) { a } else { b }),
            ("coalesce" | "ifnull", args) => {
                for e in args {
                    let v = eval(e)?;
                    if v != Null {
                        return Ok(v);
                    }
                }
                return Ok(Null);
            }
            ("$case_with_value", [input, args @ ..]) if args.len() % 2 == 1 => {
                let key = eval(input)?;
                for pair in args.as_chunks::<2>().0 {
                    let candidate = eval(&pair[0])?;
                    if if matches!(self, Self::Ci(..)) {
                        key != Null && collation::compare(&key, &candidate, true).is_eq()
                    } else {
                        equal(&key, &candidate) == Bool(true)
                    } {
                        return eval(&pair[1]);
                    }
                }
                return eval(args.last().unwrap());
            }
            ("$case_no_value", args) if args.len() % 2 == 1 => {
                for pair in args.as_chunks::<2>().0 {
                    if eval(&pair[0])? == Bool(true) {
                        return eval(&pair[1]);
                    }
                }
                return eval(args.last().unwrap());
            }
            _ => {}
        }
        let args = children.iter().map(eval).collect::<ResultOf<Vec<_>>>()?;
        if matches!(self, Self::Ci(..)) {
            return collation::scalar(name, args, tables);
        }
        // SAFE applies to the call itself. Argument evaluation failures and
        // host resource limits are never converted to SQL NULL.
        Self::call_result(
            Self::scalar(name, args, tables),
            matches!(self, Self::Safe(..)),
        )
    }
    fn call_result(result: ResultOf<Value>, safe: bool) -> ResultOf<Value> {
        match result {
            Err(message)
                if safe && !message.contains("limit") && !message.starts_with("unsupported") =>
            {
                Ok(Null)
            }
            other => other,
        }
    }
    fn scalar(name: &str, args: Vec<Value>, tables: &Execution<'_>) -> ResultOf<Value> {
        if matches!(args.first(), Some(Float32(_)))
            && matches!(
                name,
                "abs"
                    | "sign"
                    | "safe_negate"
                    | "$unary_minus"
                    | "round"
                    | "ceil"
                    | "floor"
                    | "trunc"
                    | "ieee_divide"
            )
        {
            let promoted = args
                .into_iter()
                .map(|v| if let Float32(f) = v { Double(f) } else { v })
                .collect();
            let result = Self::scalar(name, promoted, tables)?;
            return if result == Null {
                Ok(Null)
            } else {
                widths::cast(result, Type::Float32)
            };
        }
        if args
            .iter()
            .take(3)
            .any(|v| matches!(v, Int32(_) | Uint32(_) | Uint64(_)))
            && let Some(result) = widths::operation(name, &args)
        {
            return result;
        }
        let checked = |v: Option<i64>| v.map(Int).ok_or("INT64 arithmetic error");
        Ok(match (name, args.as_slice()) {
            ("$is_not_distinct_from", [a, b]) => Bool(a == b),
            ("$is_distinct_from", [a, b]) => Bool(a != b),
            ("$with_side_effects", [v, Null]) => v.clone(),
            ("$with_side_effects", [_, Bytes(message)]) => {
                return Err(String::from_utf8_lossy(message).into_owned());
            }
            ("$is_null", [v]) => Bool(*v == Null),
            ("$is_true", [v]) => Bool(*v == Bool(true)),
            ("$is_false", [v]) => Bool(*v == Bool(false)),
            ("$make_map", _) => arrays::make_map(&args)?,
            ("$subscript", [Variant(inner), key]) => document::variant::field(inner, key)?,
            ("is_variant_null", [v]) => Bool(matches!(v,Variant(inner) if **inner==Null)),
            ("$subscript", [Map(m), key]) => m.get(key).ok_or("missing map key")?.clone(),
            _ if name.starts_with("st_") || name.starts_with("s2_") => {
                return geography::eval(name, &args);
            }
            ("format", _) => return printer::eval(&args, tables),
            ("$make_array", _) => Array(args),
            ("$in_array", [v, Array(items)]) => contains(v, items.iter().cloned()),
            ("$in", [v, items @ ..]) => contains(v, items.iter().cloned()),
            ("nullif", [a, b]) => {
                if equal(a, b) == Bool(true) {
                    Null
                } else {
                    a.clone()
                }
            }
            ("$and", a) if a.contains(&Bool(false)) => Bool(false),
            ("$or", a) if a.contains(&Bool(true)) => Bool(true),
            // BETWEEN is two comparisons joined by AND. A definite false
            // comparison still dominates an unknown bound.
            ("$between", [x, lo, hi])
                if *x != Null
                    && ((*lo != Null && (nan(x) || nan(lo) || x < lo))
                        || (*hi != Null && (nan(x) || nan(hi) || x > hi))) =>
            {
                Bool(false)
            }
            ("string", [Date(d)]) => Text(d.to_string()),
            ("string", [DateTime(d)]) => Text(d.to_string()),
            ("string", [Time(t)]) => Text(t.to_string()),
            (_, a) if name == "range" || temporal::handles(name, a) && !a.contains(&Null) => {
                return temporal::eval(name, a, tables);
            }
            (_, a) if document::supported(name) => return document::eval(name, a, tables),
            (_, a) if a.contains(&Null) => Null,
            ("to_proto" | "from_proto" | "enum_value_descriptor_proto", [v]) => {
                return proto::convert(name, v);
            }
            ("new_uuid", []) => {
                let mut b = [0; 16];
                getrandom::fill(&mut b).map_err(|_| "entropy source unavailable")?;
                b[6] = b[6] & 15 | 64;
                b[8] = b[8] & 63 | 128;
                Uuid(SqlUuid(b))
            }
            (_, a) if pattern::supported(name) => return pattern::eval(name, a, tables),
            (_, a) if strings::supported(name) => return strings::eval(name, a, tables),
            (_, a)
                if binary::supported(name)
                    || (a.iter().any(|v| matches!(v, Bytes(_)))
                        && !matches!(
                            name,
                            "$equal"
                                | "$not_equal"
                                | "$less"
                                | "$less_or_equal"
                                | "$greater"
                                | "$greater_or_equal"
                                | "$between"
                                | "least"
                                | "greatest"
                                | "$array_at_offset"
                                | "$array_at_ordinal"
                        )) =>
            {
                return binary::eval(name, a, tables);
            }
            ("parse_numeric" | "parse_bignumeric", _) => return decimal::eval(name, &args),
            (
                "$add" | "$subtract" | "$multiply" | "$divide" | "$unary_minus" | "safe_add"
                | "safe_negate" | "safe_subtract" | "safe_multiply" | "safe_divide" | "floor"
                | "ceil" | "round" | "trunc" | "div" | "mod" | "abs" | "sign" | "sqrt" | "cbrt",
                a,
            ) if a.iter().any(|v| matches!(v, Value::Numeric(_))) => return decimal::eval(name, a),
            ("$and", _) => Bool(true),
            ("$or", _) => Bool(false),
            ("$not", [Bool(b)]) => Bool(!b),
            ("array_length", [Array(a)]) => Int(a.len() as i64),
            ("array_reverse", [Array(a)]) => Array(a.iter().rev().cloned().collect()),
            ("array_concat", items) => {
                let mut v = vec![];
                for item in items {
                    let Array(a) = item else {
                        return Err("expected array".into());
                    };
                    v.extend_from_slice(a);
                }
                Array(v)
            }
            ("array_to_string", [Array(values), Text(delimiter), rest @ ..]) => {
                let mut pieces = vec![];
                for value in values {
                    match value {
                        Text(s) => pieces.push(s.as_str()),
                        Null => {
                            if let [Text(s)] = rest {
                                pieces.push(s.as_str())
                            }
                        }
                        _ => return Err("expected ARRAY<STRING>".into()),
                    }
                }
                tables.bytes(
                    delimiter
                        .len()
                        .saturating_mul(pieces.len().saturating_sub(1)),
                )?;
                for piece in &pieces {
                    tables.bytes(piece.len())?;
                }
                Text(pieces.join(delimiter))
            }
            (
                "$array_at_offset"
                | "$safe_array_at_offset"
                | "$array_at_ordinal"
                | "$safe_array_at_ordinal",
                [Array(items), Int(n)],
            ) => {
                let index = n
                    .checked_sub(i64::from(name.ends_with("ordinal")))
                    .and_then(|i| usize::try_from(i).ok());
                match index.and_then(|i| items.get(i)) {
                    Some(v) => v.clone(),
                    None if name.starts_with("$safe") => Null,
                    _ => return Err("array index out of range".into()),
                }
            }
            ("split", [Text(s), rest @ ..]) => {
                let delimiter = match rest {
                    [] => ",",
                    [Text(sep)] => sep,
                    _ => return Err("expected string delimiter".into()),
                };
                let count = if delimiter.is_empty() {
                    s.chars().count()
                } else {
                    s.split(delimiter).count()
                };
                if count > 1_000_000 {
                    return Err("SPLIT exceeds the element limit".into());
                }
                Array(if delimiter.is_empty() {
                    s.chars().map(|c| Text(c.to_string())).collect()
                } else {
                    s.split(delimiter).map(|part| Text(part.into())).collect()
                })
            }
            ("generate_array", [Int(first), Int(last), rest @ ..]) => {
                let step = match rest {
                    [] => 1,
                    [Int(n)] if *n != 0 => *n,
                    _ => return Err("expected nonzero integer step".into()),
                };
                let distance = i128::from(*last) - i128::from(*first);
                let step = i128::from(step);
                let len = if distance != 0 && distance.signum() != step.signum() {
                    0
                } else {
                    distance / step + 1
                };
                if len > 1_000_000 {
                    return Err("GENERATE_ARRAY exceeds the element limit".into());
                }
                Array(
                    (0..len)
                        .map(|i| Int((i128::from(*first) + i * step) as i64))
                        .collect(),
                )
            }
            ("generate_array", values) => return arrays::generate(values, tables),
            ("$add", [Double(a), Double(b)]) => arithmetic(a.get() + b.get(), &args)?,
            ("$subtract", [Double(a), Double(b)]) => arithmetic(a.get() - b.get(), &args)?,
            ("$multiply", [Double(a), Double(b)]) => arithmetic(a.get() * b.get(), &args)?,
            ("$divide", [Double(_), Double(b)]) if b.get() == 0.0 => {
                return Err("division by zero".into());
            }
            ("$divide", [Double(a), Double(b)]) => arithmetic(a.get() / b.get(), &args)?,
            ("$unary_minus", [Double(a)]) => arithmetic(-a.get(), &args)?,
            ("sqrt", [Double(a)]) => arithmetic(a.get().sqrt(), &args)?,
            ("pow", [Double(a), Double(b)]) => arithmetic(a.get().powf(b.get()), &args)?,
            ("round", [Double(a)]) => arithmetic(a.get().round(), &args)?,
            ("floor", [Double(a)]) => arithmetic(a.get().floor(), &args)?,
            ("ceil", [Double(a)]) => arithmetic(a.get().ceil(), &args)?,
            ("abs", [Double(a)]) => arithmetic(a.get().abs(), &args)?,
            ("$extract", [Date(d), Enum { number: part, .. }]) => d.extract(*part)?,
            ("date_from_unix_date", [Int(n)]) => Date(CivilDate::from_days(*n)?),
            ("unix_date", [Date(d)]) => Int(d.days().into()),
            ("$add", [Int(a), Int(b)]) => checked(a.checked_add(*b))?,
            ("$subtract", [Int(a), Int(b)]) => checked(a.checked_sub(*b))?,
            ("$multiply", [Int(a), Int(b)]) => checked(a.checked_mul(*b))?,
            ("$unary_minus", [Int(a)]) => checked(a.checked_neg())?,
            ("div", [Int(a), Int(b)]) => checked(a.checked_div(*b))?,
            ("mod", [Int(i64::MIN), Int(-1)]) => Int(0),
            ("mod", [Int(a), Int(b)]) => checked(a.checked_rem(*b))?,
            ("abs", [Int(a)]) => checked(a.checked_abs())?,
            ("length" | "char_length", [Text(s)]) => Int(s.chars().count() as i64),
            ("$like", [Text(s), Text(pattern)]) => {
                // The wildcard matcher can retry the same suffix at every input position.
                let retries = if pattern.contains('%') {
                    pattern.len().max(1)
                } else {
                    1
                };
                tables.work(s.len().saturating_mul(retries))?;
                Bool(like(s, pattern)?)
            }
            ("starts_with", [Text(s), Text(p)]) => Bool(s.starts_with(p)),
            ("ends_with", [Text(s), Text(p)]) => Bool(s.ends_with(p)),
            ("trim", [Text(s)]) => Text(s.trim().into()),
            ("ltrim", [Text(s)]) => Text(s.trim_start().into()),
            ("rtrim", [Text(s)]) => Text(s.trim_end().into()),
            ("reverse", [Text(s)]) => Text(s.chars().rev().collect()),
            ("replace", [Text(s), Text(from), Text(to)]) => Text(if from.is_empty() {
                s.clone()
            } else {
                tables.bytes(s.matches(from).count().saturating_mul(to.len()))?;
                s.replace(from, to)
            }),
            ("substr", [Text(s), Int(start)]) => substring(s, *start, None)?,
            ("substr", [Text(s), Int(start), Int(len)]) => substring(s, *start, Some(*len))?,
            ("upper", [Text(s)]) => Text(s.to_uppercase()),
            ("lower", [Text(s)]) => Text(s.to_lowercase()),
            ("concat", items) => Text(
                items
                    .iter()
                    .map(|v| match v {
                        Text(s) => Ok(s.as_str()),
                        _ => Err("expected text"),
                    })
                    .collect::<Result<String, _>>()?,
            ),
            ("$equal", [a, b]) => equal(a, b),
            ("$not_equal", [a, b]) => match equal(a, b) {
                Bool(v) => Bool(!v),
                _ => Null,
            },
            ("$less" | "$less_or_equal" | "$greater" | "$greater_or_equal", [a, b])
                if nan(a) || nan(b) =>
            {
                Bool(false)
            }
            ("$less", [a, b]) => Bool(a < b),
            ("$less_or_equal", [a, b]) => Bool(a <= b),
            ("$greater", [a, b]) => Bool(a > b),
            ("$greater_or_equal", [a, b]) => Bool(a >= b),
            ("$between", [a, b, c]) => Bool(b <= a && a <= c),
            _ => return scalars::eval(name, &args, tables),
        })
    }
}

struct GroupLevel {
    keys: Vec<(Column, Expr)>,
    inner: Vec<(Column, Aggregate)>,
}
struct UserAggregate {
    constants: Vec<usize>,
    expression: Expr,
    inner: Vec<(Column, Aggregate)>,
    depth: usize,
}
struct Aggregate {
    deferred: Option<Column>,
    collated: bool,
    group_rows: Option<Box<Expr>>,
    safe: bool,
    user: Option<Rc<UserAggregate>>,
    level: Option<Box<GroupLevel>>,
    filter: Option<Box<Expr>>,
    pivot: Option<(Rc<Expr>, Rc<Expr>)>,
    name: String,
    args: Vec<Expr>,
    distinct: bool,
    order: Vec<Order>,
    limit: Option<Expr>,
    having: Option<(bool, Expr)>,
    ignore_nulls: bool,
}

// One accumulator per aggregate and partition. Prefix windows consume
// each row once, including peers sharing the same RANGE result.
#[path = "googlesql_distribution.rs"]
mod distribution;
#[path = "googlesql_printer.rs"]
mod printer;
#[path = "googlesql_statistics.rs"]
mod statistics;
// The public SQL API currently carries errors as strings. Only these exact
// value failures can become a deferred aggregate token. Unknown failures,
// host resource limits and unsupported operations are never deferred.
fn deferred_value_error(message: &str) -> bool {
    matches!(
        message,
        "division by zero"
            | "INT64 arithmetic error"
            | "INT64 overflow"
            | "UINT64 overflow"
            | "interval out of range"
            | "decimal out of range"
            | "non-finite DOUBLE"
    )
}
struct Accumulator {
    deferred_error: Option<Box<str>>,
    inner: Vec<Accumulator>,
    groups: Option<BTreeMap<Row, Vec<Accumulator>>>,
    best: Option<Box<Value>>,
    decimal: Option<Box<decimal::Total>>,
    distribution: Option<Box<distribution::State>>,
    interval: Option<Box<temporal::IntervalTotal>>,
    moments: Option<Box<statistics::Moments>>,
    pending: Vec<Row>,
    seen: BTreeSet<collation::Term>,
    count: i64,
    integer: i128,
    floating: Option<f64>,
    special: bool,
    value: Value,
}
impl Accumulator {
    fn new() -> Self {
        Self {
            deferred_error: None,
            inner: vec![],
            groups: None,
            best: None,
            decimal: None,
            distribution: None,
            interval: None,
            moments: None,
            pending: vec![],
            seen: BTreeSet::new(),
            count: 0,
            integer: 0,
            floating: None,
            special: false,
            value: Null,
        }
    }
    // Ordered aggregates and GROUP ROWS buffer input. Other aggregates keep
    // the streaming path, counting rows after DISTINCT and NULL handling.
    fn push_group(
        &mut self,
        func: &Aggregate,
        row: &Row,
        tables: &Execution<'_>,
        limit: usize,
    ) -> ResultOf<()> {
        if self.deferred_error.is_some() {
            return Ok(());
        }
        match self.push_active(func, row, tables, limit) {
            Err(message) if func.deferred.is_some() && deferred_value_error(&message) => {
                tables.bytes(message.len())?;
                self.deferred_error = Some(message.into_boxed_str());
                Ok(())
            }
            other => other,
        }
    }
    fn push_active(
        &mut self,
        func: &Aggregate,
        row: &Row,
        tables: &Execution<'_>,
        limit: usize,
    ) -> ResultOf<()> {
        if let Some((selector, value)) = &func.pivot {
            tables.work(1)?;
            if selector.eval(row, tables)? != value.eval(row, tables)? {
                return Ok(());
            }
        }
        if let Some(filter) = &func.filter
            && filter.eval(row, tables)? != Bool(true)
        {
            return Ok(());
        }
        if func.group_rows.is_some() {
            return self.buffer(row, tables);
        }
        if let Some(level) = &func.level {
            tables.work(level.inner.len().max(1))?;
            let mut key = Row(row
                .0
                .range((u32::MAX as u64 + 1)..)
                .map(|(&k, v)| (k, v.clone()))
                .collect());
            for (id, expr) in &level.keys {
                key.insert(*id, expr.eval(row, tables)?)
            }
            let groups = self.groups.get_or_insert_with(Default::default);
            let states = match groups.entry(key) {
                std::collections::btree_map::Entry::Occupied(v) => v.into_mut(),
                std::collections::btree_map::Entry::Vacant(v) => {
                    tables.rows(1)?;
                    tables.bytes(
                        level
                            .inner
                            .len()
                            .saturating_mul(std::mem::size_of::<Accumulator>()),
                    )?;
                    let states = level
                        .inner
                        .iter()
                        .map(|(_, agg)| agg.accumulator(v.key(), tables))
                        .collect::<ResultOf<_>>()?;
                    v.insert(states)
                }
            };
            for ((_, agg), state) in level.inner.iter().zip(states) {
                state.push_group(agg, row, tables, agg.limit(row, tables)?)?;
            }
            return Ok(());
        }
        self.push_selected(func, row, tables, limit)
    }
    fn push_selected(
        &mut self,
        func: &Aggregate,
        row: &Row,
        tables: &Execution<'_>,
        limit: usize,
    ) -> ResultOf<()> {
        // A better HAVING value invalidates even a previously full LIMIT.
        // Apply DISTINCT, ORDER BY and LIMIT only among the winning ties.
        if let Some((max, expr)) = &func.having {
            let value = expr.eval(row, tables)?;
            if value == Null {
                return Ok(());
            }
            // Either extremum becomes NaN, which matches no row under SQL equality.
            if self.best.as_deref().is_some_and(nan) {
                return Ok(());
            }
            if nan(&value) {
                *self = Self::new();
                self.best = Some(Box::new(value));
                return Ok(());
            }
            if let Some(best) = self.best.as_deref() {
                if (*max && value < *best) || (!*max && value > *best) {
                    return Ok(());
                }
                if value != *best {
                    *self = Self::new()
                }
            }
            if self.best.is_none() {
                self.best = Some(Box::new(value))
            }
        }
        if self.count as usize >= limit {
            return Ok(());
        }
        if func.order.is_empty() {
            return self.consume(func, row, tables);
        }
        self.buffer(row, tables)
    }
    fn buffer(&mut self, row: &Row, tables: &Execution<'_>) -> ResultOf<()> {
        tables.bytes(
            std::mem::size_of::<Row>() + row.0.len() * std::mem::size_of::<(Column, Rc<Value>)>(),
        )?;
        self.pending.push(row.clone());
        Ok(())
    }
    // Deferred aggregates materialize an error token beside the value.
    // Only evaluation of its selected branch observes the error.
    fn finish_into(
        mut self,
        id: Column,
        func: &Aggregate,
        tables: &Execution<'_>,
        limit: usize,
        scope: &mut Row,
    ) -> ResultOf<()> {
        let already_charged = self.deferred_error.is_some();
        let result = match self.deferred_error.take() {
            Some(message) => Err(message.into_string()),
            None => self.finish_group(func, tables, limit, scope),
        };
        if let Some(column) = func.deferred {
            match result {
                Ok(v) => {
                    scope.insert(id, v);
                    scope.insert(column, Null)
                }
                Err(message) if deferred_value_error(&message) => {
                    if !already_charged {
                        tables.bytes(message.len())?;
                    }
                    scope.insert(id, Null);
                    scope.insert(column, Bytes(message.into_bytes()))
                }
                Err(message) => return Err(message),
            }
        } else {
            scope.insert(id, result?)
        }
        Ok(())
    }
    fn finish_group(
        mut self,
        func: &Aggregate,
        tables: &Execution<'_>,
        limit: usize,
        outer: &Row,
    ) -> ResultOf<Value> {
        if let Some(query) = &func.group_rows {
            tables.group_inputs.borrow_mut().push(Rc::new(self.pending));
            let result = query.eval(outer, tables);
            tables.group_inputs.borrow_mut().pop();
            return result;
        }
        if let Some(groups) = self.groups.take() {
            let level = func.level.as_ref().ok_or("missing grouping level")?;
            for (mut key, states) in groups {
                for ((id, agg), state) in level.inner.iter().zip(states) {
                    state.finish_into(*id, agg, tables, agg.limit(&key, tables)?, &mut key)?;
                }
                self.push_selected(func, &key, tables, limit)?;
            }
        }
        if !self.pending.is_empty() {
            let mut rows = std::mem::take(&mut self.pending);
            rows.sort_by(|a, b| compare(&func.order, a, b));
            for row in rows {
                if self.count as usize >= limit {
                    break;
                }
                self.consume(func, &row, tables)?;
            }
        }
        if let Some(user) = &func.user {
            let mut scope = Row::default();
            for &i in &user.constants {
                let arg = func.args.get(i).ok_or("missing constant argument")?;
                scope.insert(slot(i), arg.eval(outer, tables)?);
            }
            tables.work(user.inner.len().max(1))?;
            let mut states = self.inner.into_iter();
            for (id, agg) in &user.inner {
                let state = match states.next() {
                    Some(state) => state,
                    None => agg.accumulator(&scope, tables)?,
                };
                state.finish_into(*id, agg, tables, agg.limit(&scope, tables)?, &mut scope)?;
            }
            return user.expression.eval(&scope, tables);
        }
        self.finish(func)
    }
    fn push(&mut self, func: &Aggregate, row: &Row, tables: &Execution<'_>) -> ResultOf<()> {
        if let Some(filter) = &func.filter
            && filter.eval(row, tables)? != Bool(true)
        {
            return Ok(());
        }
        self.consume(func, row, tables)
    }
    fn consume(&mut self, func: &Aggregate, row: &Row, tables: &Execution<'_>) -> ResultOf<()> {
        if let Some(user) = &func.user {
            tables.work(user.inner.len().max(1))?;
            let mut scope = Row::default();
            for (i, arg) in func.args.iter().enumerate() {
                scope.insert(slot(i), arg.eval(row, tables)?);
            }
            if func.distinct {
                let tuple = Array(
                    (0..func.args.len())
                        .map(|i| scope[&slot(i)].clone())
                        .collect(),
                );
                if !self.seen.insert(collation::Term(tuple, false)) {
                    return Ok(());
                }
            }
            if self.inner.is_empty() {
                tables.bytes(
                    user.inner
                        .len()
                        .saturating_mul(std::mem::size_of::<Accumulator>()),
                )?;
                self.inner = user
                    .inner
                    .iter()
                    .map(|(_, agg)| agg.accumulator(&scope, tables))
                    .collect::<ResultOf<_>>()?;
            }
            for (state, (_, agg)) in self.inner.iter_mut().zip(&user.inner) {
                state.push_group(agg, &scope, tables, agg.limit(&scope, tables)?)?;
            }
            self.count += 1;
            return Ok(());
        }
        if func.name == "$count_star" {
            self.count += 1;
            return Ok(());
        }
        let Some(expr) = func.args.first() else {
            return Err(format!("missing argument for {}", func.name));
        };
        let v = expr.eval(row, tables)?;
        if func.name == "st_nearest_neighbors" {
            let [_, left, right, k] = func.args.as_slice() else {
                return Err("invalid nearest neighbor arguments".into());
            };
            return geography::neighbor(
                &mut self.value,
                v,
                left.eval(row, tables)?,
                right.eval(row, tables)?,
                k.eval(row, tables)?,
                tables,
            );
        }
        if distribution::supports(&func.name) {
            if v == Null && (func.ignore_nulls || func.name.starts_with("elementwise_"))
                || func.distinct && !self.seen.insert(collation::Term(v.clone(), func.collated))
            {
                return Ok(());
            }
            return self
                .distribution
                .get_or_insert_with(Default::default)
                .push(func, v, row, tables);
        }
        if (v == Null && (func.name != "array_agg" || func.ignore_nulls))
            || (func.distinct && !self.seen.insert(collation::Term(v.clone(), func.collated)))
        {
            return Ok(());
        }
        match (func.name.as_str(), &v) {
            ("schema_of_variant_agg", Variant(inner)) => {
                let item = document::variant::schema(inner);
                self.value = match &self.value {
                    Null => Text(item),
                    Text(prev) if *prev == item => Text(item),
                    _ => Text("VARIANT".into()),
                }
            }
            ("count", _) | ("countif", Bool(true)) => {}
            ("countif", Bool(false)) => return Ok(()),
            ("sum" | "avg", Interval(i)) => {
                self.interval.get_or_insert_with(Default::default).push(*i)
            }
            ("sum" | "avg", Value::Numeric(_)) => {
                self.decimal.get_or_insert_with(Default::default).push(&v)?
            }
            ("sum" | "avg", Int(n)) => self.integer += i128::from(*n),
            ("sum" | "avg", Int32(n)) => self.integer += i128::from(*n),
            ("sum" | "avg", Uint32(_) | Uint64(_)) => {
                self.integer += widths::integer(&v).ok_or("expected unsigned integer")?;
                self.value = Uint64(0);
            }
            ("sum" | "avg", Double(n) | Float32(n)) => {
                self.special |= !n.get().is_finite();
                *self.floating.get_or_insert(0.0) += n.get()
            }
            ("min" | "max", _) if nan(&v) => self.value = v,
            ("min" | "logical_and", _) => {
                if self.value == Null || collation::compare(&v, &self.value, func.collated).is_lt()
                {
                    self.value = v
                }
            }
            ("max" | "logical_or", _) => {
                if self.value == Null
                    || (!nan(&self.value)
                        && collation::compare(&v, &self.value, func.collated).is_gt())
                {
                    self.value = v
                }
            }
            ("bit_and" | "bit_or" | "bit_xor", _) => {
                let pad = if let Some(mode) = func.args.get(1) {
                    match mode.eval(row, tables)? {
                        Enum { number: 1, .. } => false,
                        Enum { number: 2, .. } => true,
                        _ => return Err("invalid bitwise aggregate mode".into()),
                    }
                } else {
                    false
                };
                self.value = widths::bit_aggregate(&func.name, &self.value, &v, pad)?;
            }
            ("any_value", _) => {
                if self.count == 0 {
                    self.value = v
                }
            }
            ("array_concat_agg", Array(_)) => {
                let Array(mut values) = v else { unreachable!() };
                if let Array(items) = &mut self.value {
                    items.append(&mut values)
                } else {
                    self.value = Array(values)
                }
            }
            (
                "var_pop" | "var_samp" | "stddev_pop" | "stddev_samp" | "covar_pop" | "covar_samp"
                | "corr",
                _,
            ) => {
                let y = match func.args.get(1) {
                    None => None,
                    Some(expr) => match expr.eval(row, tables)? {
                        Null => return Ok(()),
                        v => Some(v),
                    },
                };
                self.moments.get_or_insert_with(Default::default).push(
                    &v,
                    y.as_ref(),
                    self.count + 1,
                )?;
            }
            ("array_agg" | "st_centroid_agg" | "st_union_agg" | "st_extent", _) => {
                if let Array(items) = &mut self.value {
                    items.push(v)
                } else {
                    self.value = Array(vec![v])
                }
            }
            ("string_agg", Bytes(next)) => {
                if let Bytes(current) = &mut self.value {
                    if let Some(delim) = func.args.get(1) {
                        let Bytes(sep) = delim.eval(row, tables)? else {
                            return Err("expected byte delimiter".into());
                        };
                        current.extend_from_slice(&sep)
                    } else {
                        current.push(b',')
                    }
                    current.extend_from_slice(next)
                } else {
                    self.value = v;
                }
            }
            ("string_agg", Text(next)) => {
                if let Text(current) = &mut self.value {
                    if let Some(delim) = func.args.get(1) {
                        let Text(sep) = delim.eval(row, tables)? else {
                            return Err("expected string delimiter".into());
                        };
                        current.push_str(&sep)
                    } else {
                        current.push(',')
                    }
                    current.push_str(next);
                } else {
                    self.value = v;
                }
            }
            _ => return Err(format!("unsupported aggregate {}", func.name)),
        }
        self.count += 1;
        Ok(())
    }

    fn finish(&self, func: &Aggregate) -> ResultOf<Value> {
        // SAFE applies only to errors raised by the function itself. Inputs,
        // frame bounds, budgets and unsupported operations still propagate.
        match self.final_value(func) {
            Err(e)
                if func.safe
                    && matches!(
                        e.as_str(),
                        "INT64 overflow"
                            | "interval out of range"
                            | "decimal out of range"
                            | "non-finite DOUBLE"
                    ) =>
            {
                Ok(Null)
            }
            result => result,
        }
    }
    fn final_value(&self, func: &Aggregate) -> ResultOf<Value> {
        match func.name.as_str() {
            name if distribution::supports(name) => self
                .distribution
                .as_ref()
                .map_or(Ok(Null), |s| s.finish(name)),
            "st_centroid_agg" | "st_union_agg" | "st_extent" => {
                geography::aggregate(&func.name, &self.value)
            }
            "$count_star" | "count" | "countif" => Ok(Int(self.count)),
            "sum" | "avg" if self.count == 0 => Ok(Null),
            "sum" | "avg" if self.interval.is_some() => self
                .interval
                .as_ref()
                .unwrap()
                .divide(if func.name == "sum" { 1 } else { self.count }),
            "sum" | "avg" if self.decimal.is_some() => {
                self.decimal.as_ref().unwrap().finish(&func.name)
            }
            "avg" | "sum" if self.special => {
                let f = self.floating.ok_or("missing DOUBLE sum")?;
                Ok(ieee(if func.name == "avg" {
                    f / self.count as f64
                } else {
                    f
                }))
            }
            "avg" => number(self.floating.unwrap_or(self.integer as f64) / self.count as f64),
            "sum" if matches!(self.value, Uint64(_)) => self
                .integer
                .try_into()
                .map(Uint64)
                .map_err(|_| "UINT64 overflow".into()),
            "sum" => match self.floating {
                Some(n) => number(n),
                None => Ok(Int(self
                    .integer
                    .try_into()
                    .map_err(|_| "INT64 overflow")?)),
            },
            "var_pop" | "var_samp" | "stddev_pop" | "stddev_samp" | "covar_pop" | "covar_samp"
            | "corr" => match self.moments.as_ref() {
                Some(moments) => moments.finish(&func.name, self.count),
                None => Ok(Null),
            },
            "st_nearest_neighbors"
            | "schema_of_variant_agg"
            | "any_value"
            | "array_concat_agg"
            | "min"
            | "max"
            | "bit_and"
            | "bit_or"
            | "bit_xor"
            | "logical_and"
            | "logical_or"
            | "string_agg"
            | "array_agg" => Ok(self.value.clone()),
            _ => Err(format!("unsupported aggregate {}", func.name)),
        }
    }
}

impl Aggregate {
    // A separator is a non-aggregate argument. Validate it when a group
    // or partition is created, even if no two values are ever joined.
    fn accumulator(&self, scope: &Row, tables: &Execution<'_>) -> ResultOf<Accumulator> {
        if self.name == "string_agg"
            && self.user.is_none()
            && let Some(separator) = self.args.get(1)
            && separator.eval(scope, tables)? == Null
        {
            return Err("Illegal NULL separator in STRING_AGG".into());
        }
        Ok(Accumulator::new())
    }
    fn limit(&self, row: &Row, tables: &Execution<'_>) -> ResultOf<usize> {
        match &self.limit {
            None => Ok(usize::MAX),
            Some(expr) => nonnegative(expr.eval(row, tables)?)
                .map_err(|_| "expected nonnegative aggregate LIMIT".to_string()),
        }
    }
    fn eval(&self, rows: &[Row], tables: &Execution<'_>) -> ResultOf<Value> {
        tables.work(rows.len())?;
        if matches!(self.name.as_str(), "percentile_cont" | "percentile_disc") {
            return statistics::percentile(self, rows, tables);
        }
        let mut state = Accumulator::new();
        for r in rows {
            state.push(self, r, tables)?;
        }
        state.finish(self)
    }
}

struct Order {
    collated: bool,
    id: Column,
    descending: bool,
    nulls_first: bool,
}

fn compare(keys: &[Order], a: &Row, b: &Row) -> std::cmp::Ordering {
    for key in keys {
        let (a, b) = (&a[&key.id], &b[&key.id]);
        let reverse = if a == &Null || b == &Null {
            !key.nulls_first
        } else {
            key.descending
        };
        let order = collation::compare(a, b, key.collated);
        let order = if reverse { order.reverse() } else { order };
        if !order.is_eq() {
            return order;
        }
    }
    std::cmp::Ordering::Equal
}

enum Boundary {
    Unbounded,
    Current,
    Offset { amount: Expr, following: bool },
}

struct Position<'a> {
    rows: &'a [Row],
    order: &'a [Order],
    tables: &'a Execution<'a>,
    i: usize,
    first: usize,
    limit: usize,
}

fn nonnegative(v: Value) -> ResultOf<usize> {
    match v {
        Int(n) if n >= 0 => Ok(usize::try_from(n).unwrap_or(usize::MAX)),
        _ => Err("expected nonnegative INT64 offset".into()),
    }
}

impl Position<'_> {
    fn index(&self, bound: &Boundary, range: bool, end: bool) -> ResultOf<usize> {
        let row = &self.rows[self.i];
        let current = if range {
            if end { self.limit } else { self.first }
        } else {
            self.i + usize::from(end)
        };
        let (offset, following) = match bound {
            Boundary::Unbounded => return Ok(if end { self.rows.len() } else { 0 }),
            Boundary::Current => return Ok(current),
            Boundary::Offset { amount, following } => (amount.eval(row, self.tables)?, *following),
        };
        if !range {
            let n = nonnegative(offset)?;
            return Ok(if following {
                current.saturating_add(n).min(self.rows.len())
            } else {
                current.saturating_sub(n)
            });
        }
        let [key] = self.order else {
            return Err("RANGE offsets require one numeric key".into());
        };
        let positive = following != key.descending;
        enum Target {
            Integer(i128),
            Float(Float64),
            Decimal(Option<Numeric>, bool),
        }
        let target = match (&row[&key.id], offset) {
            (Null, ref v) if widths::integer(v).is_some_and(|n| n >= 0) => return Ok(current),
            (Null, Double(n) | Float32(n)) if n.get() >= 0.0 => return Ok(current),
            (Null, Value::Numeric(n)) if !n.negative() => return Ok(current),
            (v, ref off)
                if widths::integer(v).is_some() && widths::integer(off).is_some_and(|n| n >= 0) =>
            {
                let delta = widths::integer(off).unwrap();
                Target::Integer(widths::integer(v).unwrap() + if positive { delta } else { -delta })
            }
            (v @ Value::Numeric(_), off @ Value::Numeric(_)) => {
                if let Value::Numeric(d) = &off
                    && d.negative()
                {
                    return Err("negative RANGE offset".into());
                }
                let sum = decimal::eval(
                    if positive {
                        "safe_add"
                    } else {
                        "safe_subtract"
                    },
                    &[v.clone(), off],
                )?;
                Target::Decimal(
                    if let Value::Numeric(n) = sum {
                        Some(n)
                    } else {
                        None
                    },
                    positive,
                )
            }
            (Double(n) | Float32(n), off) => {
                let d = match off {
                    Double(f) | Float32(f) => f.get(),
                    v => widths::integer(&v).ok_or("invalid RANGE offset")? as f64,
                };
                if d < 0.0 || d.is_nan() {
                    return Err("invalid RANGE offset".into());
                }
                if n.get().is_nan() {
                    return Ok(current);
                }
                let target = n.get() + if positive { d } else { -d };
                Target::Float(Float64::new(if target.is_nan() {
                    n.get()
                } else {
                    target
                })?)
            }
            _ => return Err("invalid RANGE offset".into()),
        };
        // Binary search the sorted numeric region. NULLs are peers only
        // with NULLs, even when explicitly sorted last.
        let (mut lo, mut hi) = (0, self.rows.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let before = match (&self.rows[mid][&key.id], &target) {
                (Null, _) => key.nulls_first,
                (v, t) => {
                    let cmp = match (v, t) {
                        (v, Target::Integer(bound)) => widths::integer(v)
                            .ok_or("non-integer RANGE key")?
                            .cmp(bound),
                        (Double(n) | Float32(n), Target::Float(bound)) => n.cmp(bound),
                        (Value::Numeric(n), Target::Decimal(Some(bound), _)) => n.cmp(bound),
                        (Value::Numeric(_), Target::Decimal(None, positive)) => {
                            if *positive {
                                std::cmp::Ordering::Less
                            } else {
                                std::cmp::Ordering::Greater
                            }
                        }
                        _ => return Err("inconsistent RANGE key types".into()),
                    };
                    (if key.descending { cmp.reverse() } else { cmp }).is_lt()
                        || (end && cmp.is_eq())
                }
            };
            if before { lo = mid + 1 } else { hi = mid }
        }
        Ok(lo)
    }

    fn offset(&self, func: &Aggregate, index: usize) -> ResultOf<Option<usize>> {
        let expr = func.args.get(index).ok_or("missing analytic argument")?;
        let value = expr.eval(&self.rows[self.i], self.tables)?;
        match nonnegative(value) {
            Ok(n) => Ok(Some(n)),
            Err(_) if func.safe => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn ranked(&self, func: &Aggregate, dense: usize) -> ResultOf<Value> {
        let n = self.rows.len();
        Ok(match func.name.as_str() {
            "row_number" => Int((self.i + 1) as i64),
            "rank" => Int((self.first + 1) as i64),
            "dense_rank" => Int(dense as i64),
            "percent_rank" => number(self.first as f64 / (n - 1).max(1) as f64)?,
            "cume_dist" => number(self.limit as f64 / n as f64)?,
            "ntile" => {
                let Some(buckets) = self.offset(func, 0)? else {
                    return Ok(Null);
                };
                let buckets = buckets.min(n);
                if buckets == 0 && func.safe {
                    return Ok(Null);
                }
                if buckets == 0 {
                    return Err("NTILE requires a positive bucket count".into());
                }
                let base = n / buckets;
                let extra = n % buckets;
                let wide = extra * (base + 1);
                let bucket = if self.i < wide {
                    self.i / (base + 1)
                } else {
                    extra + (self.i - wide) / base
                };
                Int((bucket + 1) as i64)
            }
            "is_first" | "is_last" => {
                let Some(limit) = self.offset(func, 0)? else {
                    return Ok(Null);
                };
                Bool(if func.name == "is_first" {
                    self.i < limit
                } else {
                    n - self.i <= limit
                })
            }
            "lead" | "lag" | "prev" | "next" => {
                let d = if func.args.len() > 1 {
                    let Some(offset) = self.offset(func, 1)? else {
                        return Ok(Null);
                    };
                    offset
                } else {
                    1
                };
                let target = if matches!(func.name.as_str(), "lag" | "prev") {
                    self.i.checked_sub(d)
                } else {
                    self.i.checked_add(d)
                };
                match target.and_then(|i| self.rows.get(i)) {
                    Some(row) => func.args[0].eval(row, self.tables)?,
                    None => {
                        if let Some(expr) = func.args.get(2) {
                            expr.eval(&self.rows[self.i], self.tables)?
                        } else {
                            Null
                        }
                    }
                }
            }
            name => return Err(format!("unsupported ranking function {name}")),
        })
    }
    fn bounded(
        &self,
        func: &Aggregate,
        start: &Boundary,
        end: &Boundary,
        range: bool,
        reduction: (&[Totals], &mut Sliding),
        non_null: Option<&[usize]>,
    ) -> ResultOf<Value> {
        let a = self.index(start, range, false)?;
        let b = self.index(end, range, true)?;
        let a = a.min(b);
        let (prefix, sliding) = reduction;
        if let Some(value) = sliding.reduce(func, self.rows, self.tables, a, b)? {
            return Ok(value);
        }
        if !prefix.is_empty() {
            let mut result = Accumulator::new();
            result.count = prefix[b].count - prefix[a].count;
            result.integer = prefix[b].sum - prefix[a].sum;
            if prefix[b].unsigned {
                result.value = Uint64(0)
            }
            if let Some(total) = &prefix[b].decimal {
                result.decimal = Some(Box::new(total.since(prefix[a].decimal.as_deref())))
            }
            if let Some(total) = &prefix[b].interval {
                result.interval = Some(Box::new(total.since(prefix[a].interval.as_deref())))
            }
            return result.finish(func);
        }
        let rows = &self.rows[a..b];
        let offset = match func.name.as_str() {
            "first_value" | "last_value" => 0,
            "nth_value" => match self.offset(func, 1)?.and_then(|n| n.checked_sub(1)) {
                Some(n) => n,
                None if func.safe => return Ok(Null),
                None => return Err("NTH_VALUE requires a positive index".into()),
            },
            _ => return func.eval(rows, self.tables),
        };
        let last = func.name == "last_value";
        let selected = if let Some(indices) = non_null {
            // Apply the physical or peer-based frame before skipping NULLs.
            let lo = indices.partition_point(|&i| i < a);
            let hi = indices.partition_point(|&i| i < b);
            let within = &indices[lo..hi];
            let index = if last {
                within.last()
            } else {
                within.get(offset)
            };
            index.map(|&i| &self.rows[i])
        } else if last {
            rows.last()
        } else {
            rows.get(offset)
        };
        selected.map_or(Ok(Null), |r| func.args[0].eval(r, self.tables))
    }
}

// Build one index per ordered partition and navigation call. Even an
// all-NULL partition has an index, with no eligible positions.
fn non_null_positions(
    func: &Aggregate,
    rows: &[Row],
    tables: &Execution<'_>,
) -> ResultOf<Option<Vec<usize>>> {
    if !func.ignore_nulls
        || !matches!(
            func.name.as_str(),
            "first_value" | "last_value" | "nth_value"
        )
    {
        return Ok(None);
    }
    tables.work(rows.len())?;
    tables.bytes(rows.len().saturating_mul(std::mem::size_of::<usize>()))?;
    let mut indices = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if func.args[0].eval(row, tables)? != Null {
            indices.push(i);
        }
    }
    Ok(Some(indices))
}

// Prefix differences answer arbitrary integer SUM, AVG and count frames
// without rescanning their rows. Floating-point sums keep their original
// order because subtracting prefixes can lose significant digits.
#[derive(Default)]
struct Totals {
    count: i64,
    sum: i128,
    unsigned: bool,
    decimal: Option<Box<decimal::Total>>,
    interval: Option<Box<temporal::IntervalTotal>>,
}

fn prefix_totals(
    func: &Aggregate,
    frame: &Frame,
    rows: &[Row],
    tables: &Execution<'_>,
) -> ResultOf<Vec<Totals>> {
    if func.distinct
        || !matches!(frame, Frame::Bounded { .. })
        || !matches!(
            func.name.as_str(),
            "sum" | "avg" | "$count_star" | "count" | "countif"
        )
    {
        return Ok(vec![]);
    }
    tables.bytes((rows.len() + 1).saturating_mul(std::mem::size_of::<Totals>()))?;
    let mut prefix = Vec::with_capacity(rows.len() + 1);
    prefix.push(Totals::default());
    let mut state = Accumulator::new();
    for r in rows {
        state.push(func, r, tables)?;
        if state.floating.is_some() {
            return Ok(vec![]);
        }
        if let Some(d) = &state.decimal {
            tables.bytes(d.bytes())?
        }
        if state.interval.is_some() {
            tables.bytes(std::mem::size_of::<temporal::IntervalTotal>())?
        }
        prefix.push(Totals {
            count: state.count,
            sum: state.integer,
            unsigned: matches!(state.value, Uint64(_)),
            decimal: state.decimal.clone(),
            interval: state.interval.clone(),
        });
    }
    Ok(prefix)
}

// A sliding frame is a FIFO of associative reductions. A back entry
// contains its input and the aggregate since the last transfer. Front
// entries contain suffix reductions, so dropping the oldest is O(1).
// Over a partition each input moves to the front at most once.
#[derive(Default)]
struct Sliding {
    start: usize,
    end: usize,
    front: Vec<Value>,
    back: Vec<(Value, Value)>,
}

impl Sliding {
    fn combine(name: &str, a: &Value, b: &Value) -> ResultOf<Value> {
        Ok(match (a, b) {
            (Null, _) => b.clone(),
            (_, Null) => a.clone(),
            _ if name.starts_with("bit_") => return widths::bit_aggregate(name, a, b, false),
            _ if nan(a) => a.clone(),
            _ if nan(b) => b.clone(),
            _ if matches!(name, "min" | "logical_and") => a.min(b).clone(),
            _ => a.max(b).clone(),
        })
    }

    fn reduce(
        &mut self,
        func: &Aggregate,
        rows: &[Row],
        tables: &Execution<'_>,
        a: usize,
        b: usize,
    ) -> ResultOf<Option<Value>> {
        let name = func.name.as_str();
        if !matches!(
            name,
            "min" | "max" | "bit_and" | "bit_xor" | "bit_or" | "logical_and" | "logical_or"
        ) || func.distinct
            || func.collated
            || func.user.is_some()
            || func.filter.is_some()
            || !matches!(func.args.as_slice(), [Expr::Literal(_) | Expr::Ref(_)])
        {
            return Ok(None);
        }
        if a < self.start || b < self.end || a >= self.end {
            self.front.clear();
            self.back.clear();
            self.start = a;
            self.end = a;
        }
        while self.start < a {
            if self.front.is_empty() {
                for (v, _) in self.back.drain(..).rev() {
                    let next = Self::combine(name, &v, self.front.last().unwrap_or(&Null))?;
                    tables.payload(&next)?;
                    self.front.push(next);
                }
            }
            self.front.pop();
            self.start += 1;
        }
        tables.work(b - self.end)?;
        tables.bytes((b - self.end).saturating_mul(3 * std::mem::size_of::<Value>()))?;
        for row in &rows[self.end..b] {
            let v = func.args[0].eval(row, tables)?;
            let total = Self::combine(name, self.back.last().map_or(&Null, |p| &p.1), &v)?;
            tables.payload(&v)?;
            tables.payload(&total)?;
            self.back.push((v, total));
        }
        self.end = b;
        Ok(Some(Self::combine(
            name,
            self.front.last().unwrap_or(&Null),
            self.back.last().map_or(&Null, |p| &p.1),
        )?))
    }
}

#[test]
fn float32_nan_uses_ieee_predicates_and_groups_as_one_key() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "float_predicates".into(),
        columns: vec![("id".into(), Type::Int64), ("f".into(), Type::Float32)],
        rows: vec![
            vec![Int(0), widths::float(f32::NAN)],
            vec![Int(1), widths::float(2.0)],
            vec![Int(2), Null],
            vec![Int(3), widths::float(f32::NAN)],
        ],
    }])?;
    let predicates = db.query(
        "SELECT f = f, f != f, f < f, f <= f, f BETWEEN f AND f,
                CASE f WHEN f THEN 1 ELSE 0 END,
                f IN (SELECT f FROM float_predicates WHERE id < 2)
         FROM float_predicates WHERE id < 3 ORDER BY id",
    )?;
    assert_eq!(
        predicates.rows,
        [
            vec![
                Bool(false),
                Bool(true),
                Bool(false),
                Bool(false),
                Bool(false),
                Int(0),
                Bool(false),
            ],
            vec![
                Bool(true),
                Bool(false),
                Bool(false),
                Bool(true),
                Bool(true),
                Int(1),
                Bool(true),
            ],
            vec![Null, Null, Null, Null, Null, Int(0), Null],
        ],
    );
    let groups =
        db.query("SELECT f, COUNT(*) FROM float_predicates GROUP BY f ORDER BY MIN(id)")?;
    assert_eq!(
        groups.rows,
        [
            vec![widths::float(f32::NAN), Int(2)],
            vec![widths::float(2.0), Int(1)],
            vec![Null, Int(1)],
        ],
    );
    Ok(())
}

#[test]
fn having_extrema_with_nan_select_no_rows() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "float_scores".into(),
        columns: vec![
            ("g".into(), Type::Int64),
            ("n".into(), Type::Int64),
            ("f".into(), Type::Float32),
            ("d".into(), Type::Double),
        ],
        rows: [
            (0, 9, Some(2.0)),
            (0, 8, Some(f32::NAN)),
            (0, 7, Some(3.0)),
            (1, 8, Some(f32::NAN)),
            (1, 9, Some(2.0)),
            (2, 7, Some(2.0)),
            (2, 9, Some(2.0)),
            (2, 9, Some(2.0)),
            (2, 1, Some(1.0)),
            (2, 0, None),
            (3, 0, None),
        ]
        .into_iter()
        .map(|(g, n, score)| {
            vec![
                Int(g),
                Int(n),
                score.map_or(Null, widths::float),
                score.map_or(Null, |f| values::ieee(f64::from(f))),
            ]
        })
        .collect(),
    }])?;
    assert_eq!(
        db.query(
            "SELECT MIN(n HAVING MAX f), MIN(n HAVING MIN d),
                    ARRAY_AGG(DISTINCT n HAVING MAX d ORDER BY n DESC LIMIT 2),
                    ARRAY_AGG(DISTINCT n HAVING MIN f ORDER BY n LIMIT 2)
             FROM float_scores GROUP BY g ORDER BY g",
        )?
        .rows,
        [
            vec![Null; 4],
            vec![Null; 4],
            vec![
                Int(7),
                Int(1),
                Array(vec![Int(9), Int(7)]),
                Array(vec![Int(1)]),
            ],
            vec![Null; 4],
        ],
    );
    Ok(())
}

#[test]
fn grouped_and_window_extrema_preserve_float_width_with_nan() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "float_extrema".into(),
        columns: vec![
            ("id".into(), Type::Int64),
            ("g".into(), Type::Int64),
            ("f".into(), Type::Float32),
            ("d".into(), Type::Double),
        ],
        rows: [1.0, f32::NAN, -2.0, 3.0]
            .into_iter()
            .enumerate()
            .map(|(i, n)| {
                vec![
                    Int(i as i64),
                    Int(0),
                    widths::float(n),
                    values::ieee(f64::from(n)),
                ]
            })
            .chain(std::iter::once(vec![Int(4), Int(1), Null, Null]))
            .collect(),
    }])?;
    let extrema = |lo: f32, hi: f32| {
        vec![
            widths::float(lo),
            widths::float(hi),
            values::ieee(f64::from(lo)),
            values::ieee(f64::from(hi)),
        ]
    };
    let nan = extrema(f32::NAN, f32::NAN);
    assert_eq!(
        db.query("SELECT MIN(f), MAX(f), MIN(d), MAX(d) FROM float_extrema GROUP BY g ORDER BY g")?
            .rows,
        [nan.clone(), vec![Null; 4]]
    );
    for (frame, last) in [
        ("UNBOUNDED PRECEDING", nan.clone()),
        ("BETWEEN 1 PRECEDING AND CURRENT ROW", extrema(-2.0, 3.0)),
    ] {
        let r = db.query(&format!(
            "SELECT MIN(f) OVER w, MAX(f) OVER w, MIN(d) OVER w, MAX(d) OVER w
             FROM float_extrema WHERE g=0 WINDOW w AS (ORDER BY id ROWS {frame}) ORDER BY id"
        ))?;
        assert_eq!(r.rows, [extrema(1.0, 1.0), nan.clone(), nan.clone(), last]);
    }
    Ok(())
}

#[test]
fn moving_reductions_match_scalar_windows() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let output = db.query(
        "SELECT i, MIN(i) OVER w, MAX(i) OVER w, BIT_XOR(i) OVER w,
                BIT_AND(i) OVER w, BIT_OR(i) OVER w
         FROM UNNEST(GENERATE_ARRAY(1,10000)) i
         WINDOW w AS (ORDER BY i ROWS BETWEEN 2010 PRECEDING AND 2010 FOLLOWING)
         ORDER BY i",
    )?;
    assert_eq!(output.rows.len(), 10000);
    for i in [1_i64, 2, 2011, 2012, 4022, 6000, 7990, 9999, 10000] {
        let lo = (i - 2010).max(1);
        let hi = (i + 2010).min(10000);
        assert_eq!(
            output.rows[i as usize - 1],
            vec![
                Int(i),
                Int(lo),
                Int(hi),
                Int((lo..=hi).fold(0, |a, b| a ^ b)),
                Int((lo..=hi).fold(-1, |a, b| a & b)),
                Int((lo..=hi).fold(0, |a, b| a | b)),
            ]
        );
    }
    let flags = db.query(
        "SELECT LOGICAL_AND(v) OVER w, LOGICAL_OR(v) OVER w
         FROM UNNEST([TRUE,NULL,FALSE,TRUE]) v WITH OFFSET i
         WINDOW w AS (ORDER BY i ROWS BETWEEN 2 PRECEDING AND 1 PRECEDING)
         ORDER BY i",
    )?;
    assert_eq!(
        flags.rows,
        [
            vec![Null, Null],
            vec![Bool(true), Bool(true)],
            vec![Bool(true), Bool(true)],
            vec![Bool(false), Bool(false)],
        ]
    );
    Ok(())
}

enum Frame {
    Bounded {
        start: Boundary,
        end: Boundary,
        range: bool,
    },
    All,
    Rows,
    Range,
    Ranking,
}

struct Window {
    partition: Vec<(Column, bool)>,
    order: Vec<Order>,
    calls: Vec<(Column, Aggregate, Frame)>,
}

impl Window {
    fn evaluate(&self, input: Vec<Row>, tables: &Execution<'_>) -> ResultOf<Vec<Row>> {
        let mut partitions = BTreeMap::<Vec<collation::Term>, Vec<Row>>::new();
        for row in input {
            let key = self
                .partition
                .iter()
                .map(|&(i, ci)| lookup(&row, i).map(|v| collation::Term(v, ci)))
                .collect::<ResultOf<_>>()?;
            partitions.entry(key).or_default().push(row);
        }
        let mut output = vec![];
        for mut rows in partitions.into_values() {
            rows.sort_by(|a, b| compare(&self.order, a, b));
            let mut start = 0;
            let mut dense = 0;
            let mut states = self
                .calls
                .iter()
                .map(|(_, func, frame)| {
                    Ok((
                        func.accumulator(&rows[0], tables)?,
                        prefix_totals(func, frame, &rows, tables)?,
                        Sliding::default(),
                        non_null_positions(func, &rows, tables)?,
                    ))
                })
                .collect::<ResultOf<Vec<_>>>()?;
            while start < rows.len() {
                dense += 1;
                let mut end = start + 1;
                while end < rows.len() && compare(&self.order, &rows[start], &rows[end]).is_eq() {
                    end += 1
                }
                // RANGE ends at the last peer. ROWS ends at the physical row.
                for ((col, func, frame), (state, prefix, sliding, non_null)) in
                    self.calls.iter().zip(&mut states)
                {
                    if func.name == "st_clusterdbscan" {
                        if start == 0 {
                            let labels = geography::clusters(func, &rows, tables)?;
                            for (row, label) in rows.iter_mut().zip(labels) {
                                row.insert(*col, label)
                            }
                        }
                        continue;
                    }
                    match frame {
                        Frame::All => {
                            if start == 0 {
                                let v = func.eval(&rows, tables)?;
                                for row in &mut rows {
                                    tables.payload(&v)?;
                                    row.insert(*col, v.clone());
                                }
                            }
                        }
                        Frame::Range => {
                            for row in &rows[start..end] {
                                state.push(func, row, tables)?;
                            }
                            let v = state.finish(func)?;
                            for row in &mut rows[start..end] {
                                tables.payload(&v)?;
                                row.insert(*col, v.clone());
                            }
                        }
                        Frame::Rows => {
                            for row in &mut rows[start..end] {
                                state.push(func, row, tables)?;
                                let value = state.finish(func)?;
                                tables.payload(&value)?;
                                row.insert(*col, value);
                            }
                        }
                        Frame::Ranking | Frame::Bounded { .. } => {
                            for i in start..end {
                                let pos = Position {
                                    rows: &rows,
                                    order: &self.order,
                                    tables,
                                    i,
                                    first: start,
                                    limit: end,
                                };
                                let value = if let Frame::Bounded { start, end, range } = frame {
                                    pos.bounded(
                                        func,
                                        start,
                                        end,
                                        *range,
                                        (prefix, sliding),
                                        non_null.as_deref(),
                                    )?
                                } else {
                                    pos.ranked(func, dense)?
                                };
                                tables.payload(&value)?;
                                rows[i].insert(*col, value);
                            }
                        }
                    }
                }
                start = end;
            }
            output.extend(rows);
        }
        Ok(output)
    }
}

struct Scan {
    ids: Vec<Column>,
    op: Op,
}

struct GroupingSet {
    missing: Vec<Column>,
    indicators: Vec<(Column, i64)>,
}

struct RecursionDepth {
    column: Column,
    lower: Option<Expr>,
    upper: Option<Expr>,
}
struct Relation {
    ids: Vec<Column>,
    rows: Vec<Row>,
}
enum Argument {
    Scalar(Expr),
    Table(Box<Scan>, Vec<Column>),
}
struct TableFunction {
    input: Scan,
    columns: Vec<Column>,
}
enum Op {
    Pipeline(Box<plan::pipeline::Operator>),
    Private(Box<plan::privacy::PrivateScan>),
    Sample(Box<plan::sample::Sample>),
    Relation(usize),
    Clusters(Box<Scan>, Column, Expr, Vec<usize>),
    Call(Rc<TableFunction>, Vec<Argument>, Vec<Column>),
    Recursive {
        seed: (Box<Scan>, Vec<Column>),
        step: (Box<Scan>, Vec<Column>),
        depth: Option<Box<RecursionDepth>>,
        distinct: bool,
    },
    GroupRows(Vec<(Column, Expr)>),
    RecursiveRef,
    Single,
    Table(usize, Vec<usize>),
    Lateral(Box<Scan>, Box<Scan>, Expr, bool),
    Join(Box<Scan>, Box<Scan>, Expr, u64),
    Unnest {
        input: Box<Scan>,
        arrays: Vec<(Column, Expr)>,
        mode: Expr,
        offset: Option<Column>,
        predicate: Option<Expr>,
        left: bool,
    },
    Filter(Box<Scan>, Expr),
    Unpivot {
        input: Box<Scan>,
        columns: Vec<Column>,
        label: Column,
        keep_null: bool,
        fields: Vec<(Column, Expr)>,
        groups: Vec<(Expr, Vec<Column>)>,
    },
    Project(Box<Scan>, Vec<(Column, Expr)>),
    Group {
        threshold: Option<Box<plan::threshold::Threshold>>,
        input: Box<Scan>,
        keys: Vec<(Column, Expr)>,
        aggregates: Vec<(Column, Aggregate)>,
        sets: Vec<GroupingSet>,
    },
    OrderBy(Box<Scan>, Vec<Order>),
    Limit(Box<Scan>, Expr, Expr),
    Remap(Rc<Scan>),
    Set(Vec<(Scan, Vec<Column>)>, u64),
    Match(Box<Scan>, Box<plan::recognize::Match>),
    Window(Box<Scan>, Vec<Window>),
}

fn join_index_keys(on: &Expr, left: &Scan, right: &Scan) -> Option<(Column, Column, bool)> {
    if let Expr::Function(name, args) = on
        && name == "$and"
    {
        return args
            .iter()
            .find_map(|test| join_index_keys(test, left, right))
            .map(|(l, r, _)| (l, r, false));
    }
    equality_keys(on, left, right).map(|(l, r)| (l, r, true))
}
fn equality_keys(on: &Expr, left: &Scan, right: &Scan) -> Option<(Column, Column)> {
    let Expr::Function(name, args) = on else {
        return None;
    };
    if name != "$equal" {
        return None;
    }
    let [Expr::Ref(a), Expr::Ref(b)] = args.as_slice() else {
        return None;
    };
    [(*a, *b), (*b, *a)]
        .into_iter()
        .find(|(l, r)| left.ids.contains(l) && right.ids.contains(r))
}

impl Scan {
    fn rows(&self, tables: &Execution<'_>, outer: &Row) -> ResultOf<Vec<Row>> {
        self.rows_with(tables, outer, None)
    }

    fn rows_with(
        &self,
        tables: &Execution<'_>,
        outer: &Row,
        recursive: Option<(&[Column], &[Row])>,
    ) -> ResultOf<Vec<Row>> {
        let depth = tables.depth.get();
        if depth >= 32 {
            return Err("scan nesting limit exceeded".into());
        }
        tables.depth.set(depth + 1);
        let result = self.rows_inner(tables, outer, recursive);
        tables.depth.set(depth);
        result
    }
    fn rows_inner(
        &self,
        tables: &Execution<'_>,
        outer: &Row,
        recursive: Option<(&[Column], &[Row])>,
    ) -> ResultOf<Vec<Row>> {
        // WITH DEPTH appends a presentation column that is not visible in
        // the recursive term or part of duplicate elimination.
        let data_ids = if matches!(self.op, Op::Recursive { depth: Some(_), .. }) {
            &self.ids[..self.ids.len() - 1]
        } else {
            self.ids.as_slice()
        };
        let remap = |row: &Row, ids: &[Column]| -> ResultOf<Row> {
            if ids.len() != data_ids.len() {
                return Err("column count mismatch".into());
            }
            let mut out = outer.clone();
            for (&src, &dest) in ids.iter().zip(data_ids) {
                out.0.insert(
                    dest,
                    row.0.get(&src).ok_or("missing source column")?.clone(),
                );
            }
            Ok(out)
        };
        Ok(match &self.op {
            Op::Private(s) => s.run(tables, outer, recursive)?,
            Op::Sample(s) => s.run(tables, outer, recursive)?,
            Op::Single => vec![outer.clone()],
            Op::Relation(i) => {
                let scopes = tables.relations.borrow();
                let relation = scopes
                    .last()
                    .and_then(|scope| scope.get(i))
                    .ok_or("unbound relation parameter")?;
                tables.rows(relation.rows.len())?;
                relation
                    .rows
                    .iter()
                    .map(|row| remap(row, &relation.ids))
                    .collect::<ResultOf<_>>()?
            }
            Op::Clusters(scan, id, k, indices) => {
                let rows = scan.rows_with(tables, outer, recursive)?;
                plan::cluster::rows(
                    rows,
                    *id,
                    k.eval(outer, tables)?,
                    indices,
                    data_ids,
                    outer,
                    tables,
                )?
            }
            Op::Call(body, args, columns) => {
                let mut inputs = Row::default();
                let mut relations = BTreeMap::new();
                for (i, arg) in args.iter().enumerate() {
                    match arg {
                        Argument::Scalar(expr) => inputs.insert(slot(i), expr.eval(outer, tables)?),
                        Argument::Table(scan, ids) => {
                            let rows = scan.rows_with(tables, outer, recursive)?;
                            relations.insert(
                                i,
                                Relation {
                                    ids: ids.clone(),
                                    rows,
                                },
                            );
                        }
                    }
                }
                tables.relations.borrow_mut().push(relations);
                let rows = body.input.rows(tables, &inputs);
                tables.relations.borrow_mut().pop();
                rows?
                    .iter()
                    .map(|row| remap(row, columns))
                    .collect::<ResultOf<_>>()?
            }
            Op::Table(i, cols) => {
                tables.rows(tables.tables[*i].rows.len())?;
                tables.tables[*i]
                    .rows
                    .iter()
                    .map(|source| {
                        let mut row = outer.clone();
                        for (&id, &index) in self.ids.iter().zip(cols) {
                            tables.payload(&source[index])?;
                            row.insert(id, source[index].clone());
                        }
                        Ok(row)
                    })
                    .collect::<ResultOf<_>>()?
            }
            Op::Pipeline(pipe) => pipe.run(tables, outer, recursive)?,
            Op::GroupRows(columns) => {
                let rows = tables
                    .group_inputs
                    .borrow()
                    .last()
                    .cloned()
                    .ok_or("missing GROUP ROWS input")?;
                tables.rows(rows.len())?;
                tables.work(rows.len().saturating_mul(columns.len().max(1)))?;
                let mut out = Vec::with_capacity(rows.len());
                for source in rows.iter() {
                    let mut row = outer.clone();
                    for (id, expr) in columns {
                        row.insert(*id, expr.eval(source, tables)?);
                    }
                    out.push(row)
                }
                out
            }
            Op::RecursiveRef => {
                let (ids, rows) = recursive.ok_or("missing recursive input")?;
                rows.iter()
                    .map(|r| remap(r, ids))
                    .collect::<ResultOf<_>>()?
            }
            Op::Recursive {
                seed,
                step,
                distinct,
                depth,
            } => {
                let bound = |value: Option<&Expr>, default| -> ResultOf<usize> {
                    match value {
                        Some(expr) => nonnegative(expr.eval(outer, tables)?),
                        None => Ok(default),
                    }
                };
                let lower = bound(depth.as_ref().and_then(|d| d.lower.as_ref()), 0)?;
                let upper = bound(depth.as_ref().and_then(|d| d.upper.as_ref()), usize::MAX)?;
                if lower > upper {
                    return Err("invalid recursion depth bounds".into());
                }
                let mut seen = BTreeSet::new();
                let mut project = |rows: Vec<Row>, ids: &[Column]| -> ResultOf<Vec<Row>> {
                    let mut out = Vec::new();
                    for r in rows {
                        let row = remap(&r, ids)?;
                        if !distinct || seen.insert(row.clone()) {
                            out.push(row)
                        }
                    }
                    Ok(out)
                };
                let mut frontier = project(seed.0.rows_with(tables, outer, recursive)?, &seed.1)?;
                let mut result = Vec::new();
                let mut rounds = 0;
                while !frontier.is_empty() {
                    if rounds >= 500 || result.len().saturating_add(frontier.len()) > 1_000_000 {
                        return Err("recursive CTE limit exceeded".into());
                    }
                    let next = if rounds == upper {
                        vec![]
                    } else {
                        step.0
                            .rows_with(tables, outer, Some((data_ids, &frontier)))?
                    };
                    if rounds >= lower {
                        if let Some(depth) = depth {
                            for row in &mut frontier {
                                row.insert(depth.column, Int(rounds as i64))
                            }
                        }
                        result.append(&mut frontier);
                    }
                    rounds += 1;
                    frontier = project(next, &step.1)?;
                }
                result
            }
            Op::Unnest {
                input,
                arrays,
                mode,
                offset,
                predicate,
                left,
            } => {
                let mut result = vec![];
                for mut row in input.rows_with(tables, outer, recursive)? {
                    let mut lists = Vec::with_capacity(arrays.len());
                    for (column, expr) in arrays {
                        let list = match expr.eval(&row, tables)? {
                            Array(a) => a,
                            Null => vec![],
                            _ => return Err("UNNEST requires an array".into()),
                        };
                        lists.push((*column, list.into_iter()));
                    }
                    let lengths = lists.iter().map(|(_, list)| list.len());
                    let mode = mode
                        .eval(&row, tables)
                        .map_err(|err| format!("UNNEST ARRAY_ZIP_MODE: {err}"))?;
                    let count = match mode {
                        Int(1) | Enum { number: 1, .. } => lengths.max().unwrap_or(0),
                        Enum { number: 2, .. } => lengths.min().unwrap_or(0),
                        Enum { number: 3, .. } => {
                            let n = lists[0].1.len();
                            if !lengths.into_iter().all(|m| m == n) {
                                return Err("STRICT requires equal array lengths".into());
                            }
                            n
                        }
                        Null => return Err("UNNEST mode cannot be NULL".into()),
                        _ => return Err("invalid ARRAY_ZIP_MODE".into()),
                    };
                    tables.work(count)?;
                    if predicate.is_none() && count > tables.rows.get() {
                        return Err("native query limit exceeded".into());
                    }
                    let mut matched = false;
                    for i in 0..count {
                        for (column, list) in &mut lists {
                            row.insert(*column, list.next().unwrap_or(Null));
                        }
                        if let Some(col) = offset {
                            row.insert(*col, Int(i as i64));
                        }
                        if let Some(test) = predicate
                            && test.eval(&row, tables)? != Bool(true)
                        {
                            continue;
                        }
                        matched = true;
                        tables.rows(1)?;
                        result.push(row.clone());
                    }
                    if *left && !matched {
                        for (column, _) in arrays {
                            row.insert(*column, Null);
                        }
                        if let Some(col) = offset {
                            row.insert(*col, Null);
                        }
                        tables.rows(1)?;
                        result.push(row);
                    }
                }
                result
            }
            Op::Lateral(left, right, on, keep_left) => {
                let mut result = vec![];
                for mut row in left.rows_with(tables, outer, recursive)? {
                    let before = result.len();
                    for joined in right.rows_with(tables, &row, recursive)? {
                        tables.work(1)?;
                        if on.eval(&joined, tables)? == Bool(true) {
                            tables.rows(1)?;
                            result.push(joined)
                        }
                    }
                    if *keep_left && result.len() == before {
                        tables.rows(1)?;
                        row.null_extend(&right.ids);
                        result.push(row)
                    }
                }
                result
            }
            Op::Join(left, right, on, kind) => {
                let rhs = right.rows_with(tables, outer, recursive)?;
                // Preserve input order and duplicate matches. NULL keys
                // never compare equal, including NULL on both sides.
                let keys = join_index_keys(on, left, right).filter(|(_, key, _)| {
                    !rhs.iter().any(|r| matches!(r[key], Struct(_) | Array(_)))
                });
                let mut index = BTreeMap::<&Value, Vec<usize>>::new();
                let mut all = vec![];
                if let Some((_, key, _)) = keys {
                    for (i, row) in rhs.iter().enumerate() {
                        if row[&key] != Null && !nan(&row[&key]) {
                            index.entry(&row[&key]).or_default().push(i);
                        }
                    }
                } else {
                    all.extend(0..rhs.len());
                }
                let mut matched = vec![false; rhs.len()];
                let mut out = vec![];
                let lhs = left.rows_with(tables, outer, recursive)?;
                if matches!(on, Expr::Literal(Bool(true)))
                    && lhs.len().saturating_mul(rhs.len()) > tables.rows.get()
                {
                    return Err("native query limit exceeded".into());
                }
                for l in lhs {
                    let mut found = false;
                    let candidates = if let Some((key, _, _)) = keys {
                        index.get(&l[&key]).map_or(&[][..], Vec::as_slice)
                    } else {
                        &all
                    };
                    tables.work(candidates.len())?;
                    for &i in candidates {
                        let mut row = l.clone();
                        row.0.extend(rhs[i].0.clone());
                        if keys.is_some_and(|(_, _, exact)| exact)
                            || on.eval(&row, tables)? == Bool(true)
                        {
                            matched[i] = true;
                            found = true;
                            tables.rows(1)?;
                            out.push(row);
                        }
                    }
                    if !found && matches!(kind, 2 | 4) {
                        let mut row = l;
                        tables.rows(1)?;
                        row.null_extend(&right.ids);
                        out.push(row);
                    }
                }
                if matches!(kind, 3 | 4) {
                    for (mut r, hit) in rhs.into_iter().zip(matched) {
                        if !hit {
                            tables.rows(1)?;
                            r.null_extend(&left.ids);
                            out.push(r)
                        }
                    }
                }
                out
            }
            Op::Filter(input, expr) => {
                let mut out = vec![];
                for r in input.rows_with(tables, outer, recursive)? {
                    if expr.eval(&r, tables)? == Bool(true) {
                        out.push(r)
                    }
                }
                out
            }
            Op::Unpivot {
                input,
                columns,
                label,
                keep_null,
                fields,
                groups,
            } => {
                let mut result = vec![];
                for row in input.rows_with(tables, outer, recursive)? {
                    let mut base = outer.clone();
                    for (id, expr) in fields {
                        base.insert(*id, expr.eval(&row, tables)?)
                    }
                    tables.work(groups.len().saturating_mul(columns.len()))?;
                    for (value, ids) in groups {
                        if !keep_null && ids.iter().all(|id| row[id] == Null) {
                            continue;
                        }
                        tables.rows(1)?;
                        let mut expanded = base.clone();
                        expanded.insert(*label, value.eval(&row, tables)?);
                        for (&id, &src) in columns.iter().zip(ids) {
                            expanded.0.insert(
                                id,
                                row.0.get(&src).ok_or("missing UNPIVOT input")?.clone(),
                            );
                        }
                        result.push(expanded);
                    }
                }
                result
            }
            Op::Project(input, cols) => {
                let mut rows = input.rows_with(tables, outer, recursive)?;
                for row in &mut rows {
                    for (id, expr) in cols {
                        row.insert(*id, expr.eval(row, tables)?);
                    }
                }
                rows
            }
            Op::Group {
                threshold,
                input,
                keys,
                aggregates,
                sets,
            } => {
                let limits = aggregates
                    .iter()
                    .map(|(_, agg)| agg.limit(outer, tables))
                    .collect::<ResultOf<Vec<_>>>()?;
                let track_groups = sets.len() > 1
                    || aggregates
                        .iter()
                        .any(|(_, a)| a.pivot.is_some() || a.level.is_some());
                let allocate = || -> ResultOf<_> {
                    if track_groups {
                        tables.rows(1)?;
                        tables.bytes(
                            aggregates
                                .len()
                                .saturating_mul(std::mem::size_of::<Accumulator>()),
                        )?;
                    }
                    aggregates
                        .iter()
                        .map(|(_, agg)| agg.accumulator(outer, tables))
                        .collect::<ResultOf<Vec<_>>>()
                };
                // Keep one map per occurrence, even when two grouping sets
                // have identical columns or all the key values are NULL.
                let collated = keys
                    .iter()
                    .filter_map(|(id, expr)| matches!(expr, Expr::CiKey(_)).then_some(*id))
                    .collect::<Vec<_>>();
                let mut groups = Vec::with_capacity(sets.len());
                for set in sets {
                    let mut map = BTreeMap::new();
                    if set.missing.len() == keys.len() {
                        map.insert(collation::Group(outer.clone(), &collated), allocate()?);
                    }
                    groups.push(map);
                }
                let mut source = input.rows_with(tables, outer, recursive)?;
                if let Some(policy) = threshold {
                    source = policy.apply(source, keys, &collated, outer, tables)?;
                    if source.is_empty() {
                        return Ok(vec![]);
                    }
                }
                for row in source {
                    let mut key = outer.clone();
                    if threshold.is_some() {
                        for (id, _) in keys {
                            key.0.insert(*id, row.0[id].clone());
                        }
                    } else {
                        for (id, expr) in keys {
                            key.insert(*id, expr.eval(&row, tables)?);
                        }
                    }
                    if sets.len() == 1 {
                        for id in &sets[0].missing {
                            key.0.remove(id);
                        }
                        let states = match groups[0].entry(collation::Group(key, &collated)) {
                            std::collections::btree_map::Entry::Occupied(v) => v.into_mut(),
                            std::collections::btree_map::Entry::Vacant(v) => v.insert(allocate()?),
                        };
                        for (((_, agg), state), &limit) in
                            aggregates.iter().zip(states).zip(&limits)
                        {
                            state.push_group(agg, &row, tables, limit)?;
                        }
                        continue;
                    }
                    tables.work(
                        sets.len()
                            .saturating_mul(keys.len().saturating_add(aggregates.len()).max(1)),
                    )?;
                    for (set, map) in sets.iter().zip(&mut groups) {
                        let mut part = key.clone();
                        for id in &set.missing {
                            part.0.remove(id);
                        }
                        let states = match map.entry(collation::Group(part, &collated)) {
                            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::btree_map::Entry::Vacant(e) => e.insert(allocate()?),
                        };
                        for (((_, agg), state), &limit) in
                            aggregates.iter().zip(states).zip(&limits)
                        {
                            state.push_group(agg, &row, tables, limit)?;
                        }
                    }
                }
                let mut out = vec![];
                for (set, map) in sets.iter().zip(groups) {
                    for (collation::Group(mut key, _), states) in map {
                        key.null_extend(&set.missing);
                        for (id, value) in &set.indicators {
                            key.insert(*id, Int(*value));
                        }
                        for (((id, agg), state), &limit) in
                            aggregates.iter().zip(states).zip(&limits)
                        {
                            state.finish_into(*id, agg, tables, limit, &mut key)?;
                        }
                        out.push(key);
                    }
                }
                out
            }
            Op::OrderBy(input, keys) => {
                let mut rows = input.rows_with(tables, outer, recursive)?;
                rows.sort_by(|a, b| compare(keys, a, b));
                rows
            }
            Op::Limit(input, skip, take) => {
                let bound = |expr: &Expr| -> ResultOf<usize> {
                    let Int(n) = expr.eval(outer, tables)? else {
                        return Err("integer limit or offset required".into());
                    };
                    n.try_into().map_err(|_| "invalid limit or offset".into())
                };
                let (skip, take) = (bound(skip)?, bound(take)?);
                input
                    .rows_with(tables, outer, recursive)?
                    .into_iter()
                    .skip(skip)
                    .take(take)
                    .collect()
            }
            Op::Remap(src) => src
                .rows_with(tables, outer, recursive)?
                .iter()
                .map(|r| remap(r, &src.ids))
                .collect::<ResultOf<_>>()?,
            Op::Match(input, pattern) => {
                pattern.run(input.rows_with(tables, outer, recursive)?, outer, tables)?
            }
            Op::Window(input, windows) => {
                let mut rows = input.rows_with(tables, outer, recursive)?;
                for window in windows {
                    rows = window.evaluate(rows, tables)?;
                }
                rows
            }
            Op::Set(inputs, kind) => {
                let mut out = vec![];
                let mut counts = BTreeMap::<Row, usize>::new();
                for (i, (src, cols)) in inputs.iter().enumerate() {
                    let mut next = BTreeMap::<Row, usize>::new();
                    for r in src.rows_with(tables, outer, recursive)? {
                        tables.rows(1)?;
                        let row = remap(&r, cols)?;
                        if *kind == 1 {
                            out.push(row)
                        } else {
                            *next.entry(row).or_default() += 1
                        }
                    }
                    if i == 0 {
                        counts = next;
                    } else if *kind == 2 {
                        counts.extend(next);
                    } else {
                        counts.retain(|row, n| {
                            let right = next.get(row).copied().unwrap_or(0);
                            *n = match *kind {
                                3 | 4 => (*n).min(right),
                                5 => n.saturating_sub(right),
                                _ => usize::from(right == 0),
                            };
                            *n != 0
                        });
                    }
                }
                for (row, n) in counts {
                    out.extend(std::iter::repeat_n(row, if kind % 2 == 0 { 1 } else { n }));
                }
                out
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(s: &str) -> Value {
        Text(s.into())
    }
    #[test]
    fn run_resolved_queries() -> ResultOf<()> {
        let a = text("apple");
        let b = text("bread");
        let c = text("coffee");
        let mut sales = Table {
            name: "sales".into(),
            columns: vec![
                ("item".into(), Type::String),
                ("qty".into(), Type::Int64),
                ("price".into(), Type::Int64),
            ],
            rows: vec![
                vec![a.clone(), Int(3), Int(2)],
                vec![b.clone(), Int(2), Int(5)],
                vec![a.clone(), Int(1), Int(3)],
                vec![c.clone(), Null, Int(4)],
                vec![a.clone(), Int(3), Int(2)],
            ],
        };
        let offers = Table {
            name: "offers".into(),
            columns: vec![("item".into(), Type::String), ("active".into(), Type::Bool)],
            rows: vec![
                vec![b.clone(), Bool(true)],
                vec![a.clone(), Bool(false)],
                vec![text("tea"), Bool(true)],
            ],
        };
        let mut db = Database::new(vec![sales.clone(), offers.clone()])?;
        macro_rules! check {
            ($sql:expr,$expected:expr) => {{
                let q = db.query($sql).map_err(|e| format!("{}: {e}", $sql))?;
                assert_eq!(q.rows, $expected, "{}", $sql);
            }};
        }
        check!(
            "SELECT 1 + 2 * 3, 5 - 8, 3 < 4",
            [vec![Int(7), Int(-3), Bool(true)]]
        );
        let totals = db.prepare(
            "SELECT item, qty * price AS total FROM sales WHERE qty >= 2 ORDER BY total DESC, item",
        )?;
        let result = totals.execute(&[sales.clone(), offers.clone()])?;
        assert_eq!(result.columns, ["item", "total"]);
        assert_eq!(
            result.rows,
            [
                vec![b.clone(), Int(10)],
                vec![a.clone(), Int(6)],
                vec![a.clone(), Int(6)]
            ]
        );
        check!(
            "SELECT item, SUM(qty * price) AS n, COUNT(*) FROM sales GROUP BY item HAVING COUNT(*) >= 2 ORDER BY n",
            [vec![a.clone(), Int(15), Int(3)]]
        );
        let stats=db.prepare("SELECT COUNT(*),COUNT(qty),COUNT(DISTINCT qty),SUM(qty),MIN(price),MAX(price) FROM sales")?;
        assert_eq!(
            stats.execute(&[sales.clone(), offers.clone()])?.rows,
            [vec![Int(5), Int(4), Int(3), Int(9), Int(2), Int(5)]]
        );
        check!(
            "SELECT item,qty+1 FROM sales WHERE qty IS NULL OR (item='bread' AND price>2) ORDER BY qty",
            [vec![c.clone(), Null], vec![b.clone(), Int(3)]]
        );
        check!(
            "SELECT item FROM sales ORDER BY qty DESC, price LIMIT 2 OFFSET 1",
            [vec![a.clone()], vec![b.clone()]]
        );
        check!(
            "SELECT l.item,r.item FROM sales l JOIN sales r ON l.price + 1 = r.price WHERE l.item != r.item ORDER BY l.item",
            [vec![a.clone(), c.clone()], vec![c.clone(), b.clone()]]
        );
        check!(
            "SELECT s.item,o.active FROM sales s LEFT JOIN offers o ON s.item=o.item WHERE s.qty IS NULL",
            [vec![c.clone(), Null]]
        );
        check!(
            "SELECT DISTINCT s.item, o.item FROM sales s RIGHT JOIN offers o ON s.item=o.item ORDER BY o.item",
            [
                vec![a.clone(), a.clone()],
                vec![b.clone(), b.clone()],
                vec![Null, text("tea")]
            ]
        );
        check!(
            "SELECT COUNT(*) FROM sales s FULL JOIN offers o ON s.item=o.item",
            [vec![Int(6)]]
        );
        check!(
            "WITH t AS (SELECT item, SUM(qty) AS n FROM sales GROUP BY item), pairs AS (SELECT t.item, t.n FROM t WHERE t.n > 1) SELECT item, n FROM pairs ORDER BY n",
            [vec![b.clone(), Int(2)], vec![a.clone(), Int(7)]]
        );
        check!(
            "SELECT item FROM sales WHERE item IN (SELECT item FROM offers WHERE active)",
            [vec![b.clone()]]
        );
        check!(
            "SELECT o.item FROM offers o WHERE NOT EXISTS (SELECT 1 FROM sales s WHERE s.item=o.item)",
            [vec![text("tea")]]
        );
        check!(
            "SELECT item FROM sales WHERE price = (SELECT MAX(price) FROM sales)",
            [vec![b.clone()]]
        );
        check!(
            "SELECT item FROM offers UNION DISTINCT SELECT item FROM sales ORDER BY item",
            [
                vec![a.clone()],
                vec![b.clone()],
                vec![c.clone()],
                vec![text("tea")]
            ]
        );
        check!(
            "SELECT COUNTIF(qty >= 2),SUM(IFNULL(qty,0)), LOGICAL_OR(qty=1) FROM sales",
            [vec![Int(3), Int(9), Bool(true)]]
        );
        check!(
            "SELECT CASE WHEN qty IS NULL THEN UPPER(item) ELSE 'x' END, COALESCE(qty,1) FROM sales WHERE price=4",
            [vec![text("COFFEE"), Int(1)]]
        );
        check!(
            "SELECT CONCAT(item,'!'), CAST(qty AS STRING), MOD(qty,2) FROM sales WHERE price=5",
            [vec![text("bread!"), text("2"), Int(0)]]
        );
        check!(
            "SELECT item FROM offers INTERSECT DISTINCT SELECT item FROM sales ORDER BY item",
            [vec![a.clone()], vec![b.clone()]]
        );
        check!(
            "SELECT item FROM offers EXCEPT DISTINCT SELECT item FROM sales",
            [vec![text("tea")]]
        );
        check!(
            "SELECT qty,ROW_NUMBER() OVER(ORDER BY qty),RANK() OVER(ORDER BY qty),DENSE_RANK() OVER(ORDER BY qty) FROM sales ORDER BY 2",
            [
                vec![Null, Int(1), Int(1), Int(1)],
                vec![Int(1), Int(2), Int(2), Int(2)],
                vec![Int(2), Int(3), Int(3), Int(3)],
                vec![Int(3), Int(4), Int(4), Int(4)],
                vec![Int(3), Int(5), Int(4), Int(4)]
            ]
        );
        check!(
            "SELECT qty, SUM(qty) OVER(PARTITION BY item ORDER BY qty),SUM(qty) OVER(ORDER BY qty ROWS UNBOUNDED PRECEDING),COUNT(*) OVER() FROM sales ORDER BY 3",
            [
                vec![Null, Null, Null, Int(5)],
                vec![Int(1), Int(1), Int(1), Int(5)],
                vec![Int(2), Int(2), Int(3), Int(5)],
                vec![Int(3), Int(7), Int(6), Int(5)],
                vec![Int(3), Int(7), Int(9), Int(5)]
            ]
        );
        assert!(db.query("SELECT missing FROM sales").is_err());
        assert!(db.query("SELECT SQRT(-1)").is_err());
        assert_eq!(db.query("SELECT SIN(0.0)")?.rows, [vec![number(0.)?]]);
        assert!(matches!(
            db.query("SELECT CURRENT_TIMESTAMP()")?.rows[0][0],
            Timestamp(_)
        ));
        assert!(db.query("SELECT no_such_function()").is_err());
        check!(
            "SELECT AVG(qty),SUM(1.0+qty),COUNT(*) FROM sales",
            [vec![number(2.25)?, number(13.0)?, Int(5)]]
        );
        check!(
            "SELECT SQRT(4),1/2,ROUND(2.4),POW(2,3),ABS(-2.5),CEIL(2.9)",
            [vec![
                number(2.0)?,
                number(0.5)?,
                number(2.0)?,
                number(8.0)?,
                number(2.5)?,
                number(3.0)?
            ]]
        );
        check!(
            "SELECT EXTRACT(YEAR FROM DATE '2024-02-29'),EXTRACT(DAYOFYEAR FROM DATE '2024-02-29'),UNIX_DATE(DATE '2024-02-29'),DATE_FROM_UNIX_DATE(-1)",
            [vec![
                Int(2024),
                Int(60),
                Int(19782),
                Date("1969-12-31".parse()?)
            ]]
        );
        check!(
            "SELECT STRING_AGG(DISTINCT item, ':') FROM sales WHERE price=2",
            [vec![a.clone()]]
        );
        check!(
            "SELECT BIT_XOR(qty),BIT_AND(price),BIT_OR(price) FROM sales",
            [vec![Int(3), Int(0), Int(7)]]
        );
        check!(
            "SELECT item LIKE 'br%_',SUBSTR(item,-2,2),TRIM(' x '),REPLACE(item,'ea','oo'),REVERSE(item) FROM sales WHERE price=5",
            [vec![
                Bool(true),
                text("ad"),
                text("x"),
                text("brood"),
                text("daerb")
            ]]
        );
        check!(
            "SELECT CASE item WHEN 'bread' THEN 1 ELSE 0 END, SAFE_CAST(item AS INT64) FROM sales WHERE price=5",
            [vec![Int(1), Null]]
        );
        assert!(db.query("SELECT (SELECT qty FROM sales)").is_err());
        check!("SELECT 42", [vec![Int(42)]]);
        drop(db);
        sales.rows = vec![vec![c.clone(), Int(4), Int(8)]];
        assert_eq!(
            totals.execute(&[sales.clone(), offers.clone()])?.rows,
            [vec![c, Int(32)]]
        );
        sales.rows.clear();
        assert_eq!(
            stats.execute(&[sales, offers])?.rows,
            [vec![Int(0), Int(0), Int(0), Null, Null, Null]]
        );
        assert!(totals.execute(&[]).is_err());
        Ok(())
    }
}

#[test]
fn sqlite_differential() -> ResultOf<()> {
    let table = Table {
        name: "sample".into(),
        columns: ["id", "g", "v"]
            .into_iter()
            .map(|name| (name.into(), Type::Int64))
            .collect(),
        rows: (0..24)
            .map(|i| {
                vec![
                    Int(i),
                    Int(i % 4),
                    if i % 5 == 0 {
                        Null
                    } else {
                        Int((i * 13 % 17) - 8)
                    },
                ]
            })
            .collect(),
    };
    let mut db = Database::new(vec![table])?;
    let mut count = 0;
    for line in include_str!("oracle.tsv").lines() {
        let (sql, expected) = line.split_once('\t').unwrap();
        let rows = db.query(sql).map_err(|e| format!("{sql}: {e}"))?.rows;
        let result = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        Int(i) => i.to_string(),
                        Null => "N".into(),
                        other => panic!("unexpected {other:?}"),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
            .join(";");
        assert_eq!(result, expected, "{sql}");
        count += 1;
    }
    assert_eq!(count, 136);
    Ok(())
}

#[test]
fn parameterized_ctes_aliases_and_scalar_expressions() -> ResultOf<()> {
    let tables = [Table {
        name: "items".into(),
        columns: vec![("k".into(), Type::Int64), ("label".into(), Type::String)],
        rows: vec![
            vec![Int(1), Text("c".into())],
            vec![Int(2), Text("a".into())],
            vec![Int(3), Text("b".into())],
            vec![Int(4), Null],
        ],
    }];
    let mut db = Database::new(tables.to_vec())?;
    let sql = "WITH pairs AS (SELECT k, label AS tag FROM items WHERE k >= @floor)
             SELECT a.tag AS source,b.tag AS destination, a.k AS position
             FROM pairs a LEFT JOIN pairs b ON a.k+1=b.k ORDER BY position DESC LIMIT @n";
    let bindings = [
        Parameter::named("Floor", Type::Int64, Int(1)),
        Parameter::named("n", Type::Int64, Int(3)),
    ];
    let plan = db.prepare_with(sql, &bindings)?;
    let result = plan.execute(&tables)?;
    assert_eq!(result.columns, ["source", "destination", "position"]);
    assert_eq!(
        result.rows,
        [
            vec![Null, Null, Int(4)],
            vec![Text("b".into()), Null, Int(3)],
            vec![Text("a".into()), Text("b".into()), Int(2)]
        ]
    );
    assert_eq!(
        plan.execute_with(&tables, &[Int(3), Int(1)])?.rows,
        [vec![Null, Null, Int(4)]]
    );
    assert!(plan.execute_with(&tables, &[Int(1), Int(-1)]).is_err());
    assert!(plan.execute_with(&tables, &[Int(1)]).is_err());
    assert!(
        plan.execute_with(&tables, &[Int(1), Text("bad".into())])
            .is_err()
    );
    let p = |i| Parameter::positional(Type::Int64, Int(i));
    assert_eq!(
        db.query_with(
            "SELECT k AS x FROM items WHERE k>? ORDER BY x DESC LIMIT ? OFFSET ?",
            &[p(1), p(2), p(1)]
        )?
        .rows,
        [vec![Int(3)], vec![Int(2)]]
    );
    assert_eq!(
        db.evaluate("IF(@n > 0, @n + 2, DIV(1,0))", &bindings)?,
        Int(5)
    );
    assert_eq!(db.evaluate("? - ? * ?", &[p(11), p(2), p(3)])?, Int(5));
    assert_eq!(
        db.evaluate("2 BETWEEN 3 AND CAST(NULL AS INT64)", &[])?,
        Bool(false)
    );
    assert_eq!(
        db.evaluate("2 BETWEEN 1 AND CAST(NULL AS INT64)", &[])?,
        Null
    );
    assert_eq!(db.evaluate("MOD(-9223372036854775808, -1)", &[])?, Int(0));
    let quoted = Text("x' OR 1=1 --".into());
    assert_eq!(
        db.evaluate("@s", &[Parameter::named("s", Type::String, quoted.clone())])?,
        quoted
    );
    assert_eq!(
        db.evaluate(
            "COALESCE(@s, 'empty')",
            &[Parameter::named("s", Type::String, Null)]
        )?,
        Text("empty".into())
    );
    assert!(db.evaluate("@s", &[]).is_err());
    assert!(db.evaluate("@n", &[p(1), bindings[1].clone()]).is_err());
    assert!(
        db.evaluate("@n", &[bindings[1].clone(), bindings[1].clone()])
            .is_err()
    );
    assert!(
        db.query("SELECT a.k FROM items a JOIN items b ON a.k=b.k ORDER BY label")
            .is_err()
    );
    assert_eq!(
        db.query("SELECT k AS label FROM items ORDER BY label DESC")?
            .rows,
        [vec![Int(4)], vec![Int(3)], vec![Int(2)], vec![Int(1)]]
    );
    assert_eq!(
        db.query("SELECT label, k AS x FROM items ORDER BY 1 DESC, x")?
            .rows,
        [
            vec![Text("c".into()), Int(1)],
            vec![Text("b".into()), Int(3)],
            vec![Text("a".into()), Int(2)],
            vec![Null, Int(4)]
        ]
    );
    assert_eq!(db.query("WITH a AS (SELECT k,label FROM items), b AS (SELECT k FROM a WHERE k<3) SELECT a.k FROM a JOIN b USING(k) ORDER BY 1")?.rows,[vec![Int(1)],vec![Int(2)]]);
    assert_eq!(
        db.query("SELECT k AS n,k+1 AS n FROM items WHERE k=1")?
            .columns,
        ["n", "n"]
    );
    Ok(())
}

#[test]
fn indexed_join_preserves_duplicate_keys_and_outer_nulls() -> ResultOf<()> {
    let table = Table {
        name: "items".into(),
        columns: vec![("k".into(), Type::Int64)],
        rows: vec![vec![Null], vec![Int(7)], vec![Int(7)], vec![Int(8)]],
    };
    let mut db = Database::new(vec![table])?;
    // Four matches on 7, one on 8, two unmatched NULL rows.
    let result =
        db.query("SELECT l.k, r.k FROM items l FULL JOIN items r ON r.k=l.k ORDER BY 1,2")?;
    assert_eq!(
        result.rows,
        [
            vec![Null, Null],
            vec![Null, Null],
            vec![Int(7), Int(7)],
            vec![Int(7), Int(7)],
            vec![Int(7), Int(7)],
            vec![Int(7), Int(7)],
            vec![Int(8), Int(8)]
        ]
    );
    assert_eq!(
        db.query(
            "SELECT k, SUM(k) OVER (ORDER BY k), COUNT(k) OVER (ORDER BY k) FROM items ORDER BY 1"
        )?
        .rows,
        [
            vec![Null, Null, Int(0)],
            vec![Int(7), Int(14), Int(2)],
            vec![Int(7), Int(14), Int(2)],
            vec![Int(8), Int(22), Int(3)]
        ]
    );
    Ok(())
}

#[test]
#[ignore = "reports native execution times only, excluding analysis"]
fn time_prepared_plans() -> ResultOf<()> {
    let t = Table {
        name: "items".into(),
        columns: vec![("k".into(), Type::Int64)],
        rows: (0..800).map(|i| vec![Int(i)]).collect(),
    };
    let mut db = Database::new(vec![t.clone()])?;
    let running_sums = (0_i64..800)
        .map(|k| vec![Int(k * (k + 1) / 2)])
        .collect::<Vec<_>>();
    for (sql, expected, ordered) in [
        (
            "SELECT l.k FROM items l LEFT JOIN items r ON r.k=l.k",
            &t.rows,
            false,
        ),
        (
            "SELECT SUM(k) OVER (ORDER BY k ROWS UNBOUNDED PRECEDING) FROM items ORDER BY k",
            &running_sums,
            true,
        ),
    ] {
        let q = db.prepare(sql)?;
        let mut results = Vec::with_capacity(3);
        let start = std::time::Instant::now();
        for _ in 0..3 {
            results.push(q.execute(std::slice::from_ref(&t))?);
        }
        let elapsed = start.elapsed();
        for mut result in results {
            if !ordered {
                result.rows.sort_unstable();
            }
            assert_eq!(&result.rows, expected, "{sql}");
        }
        println!("{} us {}", elapsed.as_micros(), sql);
    }
    Ok(())
}

#[test]
fn arrays_and_correlated_unnest() -> ResultOf<()> {
    let table = Table {
        name: "lists".into(),
        columns: vec![
            ("id".into(), Type::Int64),
            ("vals".into(), Type::Array(&Type::Int64)),
        ],
        rows: vec![
            vec![Int(1), Array(vec![Int(9), Null, Int(8)])],
            vec![Int(2), Null],
            vec![Int(3), Array(vec![])],
        ],
    };
    let mut db = Database::new(vec![table])?;
    assert_eq!(
        db.query(
            "SELECT id,x,i FROM lists LEFT JOIN UNNEST(vals) x WITH OFFSET i ON x>=8 ORDER BY id,i"
        )?
        .rows,
        [
            vec![Int(1), Int(9), Int(0)],
            vec![Int(1), Int(8), Int(2)],
            vec![Int(2), Null, Null],
            vec![Int(3), Null, Null]
        ]
    );
    assert_eq!(
        db.query("SELECT x,i FROM UNNEST([1,NULL,3]) x WITH OFFSET i ORDER BY i")?
            .rows,
        [
            vec![Int(1), Int(0)],
            vec![Null, Int(1)],
            vec![Int(3), Int(2)]
        ]
    );
    assert_eq!(
        db.query("SELECT ARRAY_AGG(x) FROM UNNEST(GENERATE_ARRAY(4,1,-1)) x")?
            .rows,
        [vec![Array(vec![Int(4), Int(3), Int(2), Int(1)])]]
    );
    assert_eq!(
        db.query("SELECT ARRAY(SELECT id FROM lists ORDER BY id)")?
            .rows,
        [vec![Array(vec![Int(1), Int(2), Int(3)])]]
    );
    assert_eq!(
        db.query("SELECT ARRAY_LENGTH([1,2]),[3,4][OFFSET(1)],[5][SAFE_ORDINAL(3)]")?
            .rows,
        [vec![Int(2), Int(4), Null]]
    );
    assert_eq!(
        db.evaluate("ARRAY_TO_STRING(ARRAY_REVERSE(SPLIT('a:b',':')),',')", &[])?,
        Text("b,a".into())
    );
    assert_eq!(
        db.query_with(
            "SELECT id FROM lists WHERE id IN UNNEST(@ids) ORDER BY id",
            &[Parameter::named(
                "ids",
                Type::Array(&Type::Int64),
                Array(vec![Int(2), Int(3)])
            )]
        )?
        .rows,
        [vec![Int(2)], vec![Int(3)]]
    );
    assert!(db.evaluate("[1][OFFSET(1)]", &[]).is_err());
    assert!(db.evaluate("GENERATE_ARRAY(1,10,0)", &[]).is_err());
    Ok(())
}

#[test]
fn struct_fields_literals_and_catalog() -> ResultOf<()> {
    static CYCLE: Type = Type::Struct(&[("field", CYCLE_REF)]);
    static CYCLE_REF: Type = Type::Array(&CYCLE);
    assert!(CYCLE.validate(0).is_err());
    let sample = Struct(vec![
        ("n".into(), Int(3)),
        ("label".into(), Text("a".into())),
    ]);
    let table = Table {
        name: "records".into(),
        columns: vec![(
            "data".into(),
            Type::Struct(&[("n", Type::Int64), ("label", Type::String)]),
        )],
        rows: vec![vec![sample.clone()], vec![Null]],
    };
    let mut db = Database::new(vec![table])?;
    assert_eq!(
        db.query("SELECT STRUCT(3 AS n,'a' AS label)")?.rows,
        [vec![sample.clone()]]
    );
    assert_eq!(
        db.query("SELECT AS STRUCT data.n AS n,data.label FROM records WHERE data IS NOT NULL")?
            .rows,
        [vec![sample]]
    );
    assert_eq!(
        db.query("SELECT STRUCT(data AS nested).nested.n FROM records ORDER BY 1")?
            .rows,
        [vec![Null], vec![Int(3)]]
    );
    assert_eq!(
        db.query("SELECT s.n FROM UNNEST([STRUCT(7 AS n), STRUCT(6 AS n)]) s ORDER BY s.n")?
            .rows,
        [vec![Int(6)], vec![Int(7)]]
    );
    assert_eq!(
        db.query(
            "SELECT (1, NULL)=(1, NULL), (1, NULL)!=(2, NULL), STRUCT(1 AS x)=STRUCT(1 AS y)"
        )?
        .rows,
        [vec![Null, Bool(true), Bool(true)]]
    );
    Ok(())
}

#[test]
fn recursive_cte_steps_and_limits() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    assert_eq!(db.query_with("WITH RECURSIVE r AS (SELECT 1 AS n,0 AS a,1 AS b UNION ALL SELECT n+1,b,a+b FROM r WHERE n<@k) SELECT a FROM r ORDER BY n",&[Parameter::named("k",Type::Int64,Int(7))])?.rows,
      [0,1,1,2,3,5,8].map(|n|vec![Int(n)]));
    let error = db
        .query("WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n FROM r) SELECT n FROM r")
        .unwrap_err();
    assert!(error.contains("recursive CTE limit"), "{error}");
    Ok(())
}

#[test]
fn multiway_unnest_modes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    assert_eq!(
        db.query("SELECT x,y,i FROM UNNEST([1,2] AS x, [3,4,5] AS y) WITH OFFSET i ORDER BY i")?
            .rows,
        [
            vec![Int(1), Int(3), Int(0)],
            vec![Int(2), Int(4), Int(1)],
            vec![Null, Int(5), Int(2)]
        ]
    );
    assert_eq!(
        db.query("SELECT x,y FROM UNNEST([1,2] AS x, [3,4,5] AS y, mode=>'TRUNCATE') ORDER BY x")?
            .rows,
        [vec![Int(1), Int(3)], vec![Int(2), Int(4)]]
    );
    assert_eq!(
        db.query("SELECT x,y FROM UNNEST([1] AS x, [2] AS y, mode=>'STRICT')")?
            .rows,
        [vec![Int(1), Int(2)]]
    );
    let error = db
        .query("SELECT x FROM UNNEST([1] AS x,[2,3] AS y,mode=>'STRICT')")
        .unwrap_err();
    assert!(error.contains("equal array lengths"), "{error}");
    Ok(())
}

#[test]
fn dynamic_modes_and_offsets() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let mode = |s: &str| Parameter::named("mode", Type::String, Text(s.into()));
    let sql =
        "SELECT COUNT(*) FROM UNNEST([1] AS x,[2,3] AS y,mode=>CAST(@mode AS ARRAY_ZIP_MODE))";
    assert_eq!(
        db.query_with(sql, &[mode("TRUNCATE")])?.rows,
        [vec![Int(1)]]
    );
    assert_eq!(db.query_with(sql, &[mode("PAD")])?.rows, [vec![Int(2)]]);
    assert!(db.query_with(sql, &[mode("STRICT")]).is_err());
    assert!(matches!(
        db.query_with(sql, &[mode("OTHER")]),
        Err(message) if message.contains("ARRAY_ZIP_MODE")
    ));
    let sql = "SELECT SUM(n) OVER (ORDER BY n ROWS BETWEEN @d PRECEDING AND CURRENT ROW) FROM UNNEST([1,2,3]) n ORDER BY n";
    let d = |n| Parameter::named("d", Type::Int64, Int(n));
    assert_eq!(
        db.query_with(sql, &[d(1)])?.rows,
        [vec![Int(1)], vec![Int(3)], vec![Int(5)]]
    );
    assert!(db.query_with(sql, &[d(-1)]).is_err());
    assert_eq!(db.query("SELECT PERCENT_RANK() OVER(ORDER BY n),CUME_DIST() OVER(ORDER BY n) FROM UNNEST([1,2]) n ORDER BY n")?.rows,
        [vec![number(0.0)?,number(0.5)?],vec![number(1.0)?,number(1.0)?]]);
    Ok(())
}

#[test]
fn window_boundaries_and_dynamic_zip_per_row() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    assert_eq!(db.query("SELECT mode_name,x,y FROM UNNEST(['PAD','TRUNCATE']) AS mode_name, UNNEST([1] AS x,[2,3] AS y,mode=>CAST(mode_name AS ARRAY_ZIP_MODE)) ORDER BY mode_name,y")?.rows,
        [vec![Text("PAD".into()),Int(1),Int(2)],vec![Text("PAD".into()),Null,Int(3)],vec![Text("TRUNCATE".into()),Int(1),Int(2)]]);
    assert_eq!(db.query("SELECT COUNT(*) OVER(ORDER BY n RANGE BETWEEN 0.5 PRECEDING AND 0.5 FOLLOWING) FROM UNNEST([1.0,1.5,5.0]) n ORDER BY n")?.rows,[vec![Int(2)],vec![Int(2)],vec![Int(1)]]);
    assert_eq!(db.query("SELECT AVG(n) OVER(ORDER BY n ROWS BETWEEN CURRENT ROW AND 1 FOLLOWING), SUM(n) OVER(ORDER BY n ROWS BETWEEN 1 FOLLOWING AND UNBOUNDED FOLLOWING) FROM UNNEST([1,2,3]) n ORDER BY n")?.rows,[vec![number(1.5)?,Int(5)],vec![number(2.5)?,Int(3)],vec![number(3.0)?,Null]]);
    assert_eq!(db.query("SELECT COUNT(n) OVER(ORDER BY n RANGE BETWEEN 2 PRECEDING AND 2 FOLLOWING) FROM UNNEST([9223372036854775806,9223372036854775807]) n ORDER BY n")?.rows,[vec![Int(2)],vec![Int(2)]]);
    Ok(())
}

#[test]
fn bounded_execution_and_join_edges() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let ids = Parameter::named(
        "ids",
        Type::Array(&Type::Int64),
        Array((1..=10_000).map(Int).collect()),
    );
    assert_eq!(
        db.query_with("SELECT SUM(i) FROM UNNEST(@ids) i", &[ids])?
            .rows,
        [vec![Int(50_005_000)]]
    );
    let error=db.query("WITH t AS (SELECT i FROM UNNEST(GENERATE_ARRAY(1,1001)) i) SELECT COUNT(*) FROM t a CROSS JOIN t b").unwrap_err();
    assert!(error.contains("native query limit"), "{error}");
    let error = db
        .evaluate(
            "REPLACE(@x,'x',@x)",
            &[Parameter::named(
                "x",
                Type::String,
                Text("x".repeat(20_000)),
            )],
        )
        .unwrap_err();
    assert!(error.contains("native query limit"), "{error}");
    assert!(db.query(&" ".repeat((1 << 20) + 1)).is_err());
    let nested = format!(
        "SELECT {}i{} FROM UNNEST([1]) i",
        "ABS(".repeat(40),
        ")".repeat(40)
    );
    assert!(db.query(&nested).unwrap_err().contains("nesting limit"));
    // NULL keys on either side remain separate under USING.
    let sql = "WITH a AS (SELECT k FROM UNNEST([NULL,1,1,2]) k), b AS (SELECT k FROM UNNEST([NULL,1,3]) k) SELECT k,a.k,b.k FROM a FULL JOIN b USING(k) ORDER BY 1";
    assert_eq!(
        db.query(sql)?.rows,
        [
            vec![Null, Null, Null],
            vec![Null, Null, Null],
            vec![Int(1), Int(1), Int(1)],
            vec![Int(1), Int(1), Int(1)],
            vec![Int(2), Int(2), Null],
            vec![Int(3), Null, Int(3)]
        ]
    );
    assert_eq!(db.query("WITH a AS (SELECT k FROM UNNEST([1,2]) k) SELECT a.k,b.k FROM a RIGHT JOIN a b ON a.k<b.k ORDER BY 2")?.rows,[vec![Null,Int(1)],vec![Int(1),Int(2)]]);
    assert_eq!(db.query("SELECT x,y,i FROM UNNEST([1,2]) x LEFT JOIN UNNEST([1,NULL]) y WITH OFFSET i ON x=y ORDER BY x")?.rows,[vec![Int(1),Int(1),Int(0)],vec![Int(2),Null,Null]]);
    Ok(())
}

#[test]
fn cast_boundaries_and_invalid_input() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    for (input, expected) in [
        ("0x2a", Int(42)),
        ("-0X8000000000000000", Int(i64::MIN)),
        ("0x8000000000000000", Null),
        ("0x-2", Null),
        ("9223372036854775808", Null),
        ("", Null),
    ] {
        assert_eq!(
            db.evaluate(
                "SAFE_CAST(@s AS INT64)",
                &[Parameter::named("s", Type::String, Text(input.to_owned()))]
            )?,
            expected
        );
    }
    assert_eq!(db.query("SELECT CAST(2.5 AS INT64),CAST(-2.5 AS INT64),SAFE_CAST('2025-02-29' AS DATE),SAFE_CAST('abc' AS BOOL)")?.rows,[vec![Int(3),Int(-3),Null,Null]]);
    assert_eq!(
        db.evaluate(
            "[5][SAFE_ORDINAL(@n)]",
            &[Parameter::named("n", Type::Int64, Int(i64::MIN))]
        )?,
        Null
    );
    assert!(
        db.evaluate("GENERATE_ARRAY(-1,9223372036854775807)", &[])
            .is_err()
    );
    Ok(())
}

#[test]
fn grouping_sets_subtotals_and_nulls() -> ResultOf<()> {
    let table = Table {
        name: "metrics".into(),
        columns: ["a", "b", "v"]
            .into_iter()
            .map(|name| (name.into(), Type::Int64))
            .collect(),
        rows: vec![
            vec![Int(1), Int(1), Int(5)],
            vec![Int(1), Int(2), Int(7)],
            vec![Null, Int(1), Int(3)],
            vec![Int(1), Int(1), Int(2)],
        ],
    };
    let mut db = Database::new(vec![table])?;
    let expected = [
        vec![Null, Int(1), Int(0), Int(0), Int(3)],
        vec![Int(1), Int(1), Int(0), Int(0), Int(7)],
        vec![Int(1), Int(2), Int(0), Int(0), Int(7)],
        vec![Null, Null, Int(0), Int(1), Int(3)],
        vec![Int(1), Null, Int(0), Int(1), Int(14)],
        vec![Null, Null, Int(1), Int(1), Int(17)],
    ];
    for grouping in ["ROLLUP(a,b)", "GROUPING SETS ((a,b),(a),())"] {
        let sql = format!(
            "SELECT a,b,GROUPING(a),GROUPING(b),SUM(v) FROM metrics GROUP BY {grouping} ORDER BY 3,4,1,2"
        );
        assert_eq!(db.query(&sql)?.rows, expected, "{grouping}");
    }
    assert_eq!(
        db.query("SELECT a,b,SUM(v) FROM metrics GROUP BY ALL ORDER BY 1,2")?
            .rows,
        [
            vec![Null, Int(1), Int(3)],
            vec![Int(1), Int(1), Int(7)],
            vec![Int(1), Int(2), Int(7)]
        ]
    );
    assert_eq!(db.query("SELECT b,COUNT(DISTINCT a),SUM(v) FROM metrics GROUP BY CUBE(a,b) HAVING GROUPING(a)=1 ORDER BY 1")?.rows,[vec![Null,Int(1),Int(17)],vec![Int(1),Int(1),Int(10)],vec![Int(2),Int(1),Int(7)]]);
    assert_eq!(
        db.query("SELECT a, COUNT(*) FROM metrics GROUP BY GROUPING SETS ((a),(a)) ORDER BY 1")?
            .rows,
        [
            vec![Null, Int(1)],
            vec![Null, Int(1)],
            vec![Int(1), Int(3)],
            vec![Int(1), Int(3)]
        ]
    );
    assert_eq!(
        db.query(
            "SELECT a,GROUPING(a),SUM(v),COUNT(*) FROM metrics WHERE FALSE GROUP BY ROLLUP(a)"
        )?
        .rows,
        [vec![Null, Int(1), Null, Int(0)]]
    );
    assert_eq!(db.query("SELECT a,b,COUNT(*) FROM metrics GROUP BY a,GROUPING SETS ((b),()) HAVING GROUPING(b)=1 ORDER BY a")?.rows,[vec![Null,Null,Int(1)],vec![Int(1),Null,Int(3)]]);
    // Compare the complete cube to independent ordinary aggregates.
    let mut ordinary = vec![];
    for sql in [
        "SELECT a,b,SUM(v) FROM metrics GROUP BY a,b",
        "SELECT a,NULL,SUM(v) FROM metrics GROUP BY a",
        "SELECT NULL,b,SUM(v) FROM metrics GROUP BY b",
        "SELECT NULL,NULL,SUM(v) FROM metrics",
    ] {
        ordinary.extend(db.query(sql)?.rows);
    }
    ordinary.sort();
    let mut cube = db
        .query("SELECT a,b,SUM(v) FROM metrics GROUP BY CUBE(a,b)")?
        .rows;
    cube.sort();
    assert_eq!(cube, ordinary);
    assert_eq!(
        db.query("SELECT COUNT(*) FROM metrics WHERE FALSE GROUP BY GROUPING SETS ((),())")?
            .rows,
        [vec![Int(0)], vec![Int(0)]]
    );
    assert!(
        db.query("SELECT GROUPING(v) FROM metrics GROUP BY ROLLUP(a)")
            .is_err()
    );
    Ok(())
}

#[test]
fn string_agg_validates_bound_separator_before_joining_values() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let binding = [Parameter::named("sep", Type::String, Text(String::new()))];
    for sql in [
        "SELECT STRING_AGG(x, @sep) FROM UNNEST(['a']) x",
        "SELECT STRING_AGG(x, @sep) FROM UNNEST(['a']) x WHERE FALSE",
        "SELECT STRING_AGG(x, @sep) FROM UNNEST([CAST(NULL AS STRING)]) x",
        "SELECT STRING_AGG(x, @sep) FROM UNNEST(['a']) x GROUP BY x",
        "SELECT STRING_AGG(x, @sep) OVER (ORDER BY i ROWS BETWEEN 1 PRECEDING AND 1 PRECEDING)
         FROM UNNEST(['a']) x WITH OFFSET i",
    ] {
        let plan = db.prepare_with(sql, &binding)?;
        assert_eq!(
            plan.execute_with(&[], &[Null]).unwrap_err(),
            "Illegal NULL separator in STRING_AGG",
            "{sql}"
        );
        assert_eq!(plan.execute(&[])?.rows.len(), 1);
    }
    let empty = db.prepare_with(
        "SELECT STRING_AGG(x, @sep) FROM UNNEST(['a']) x WHERE FALSE GROUP BY x",
        &binding,
    )?;
    assert!(empty.execute_with(&[], &[Null])?.rows.is_empty());
    let bytes = db.prepare_with(
        "SELECT STRING_AGG(x, @sep) FROM UNNEST([b'a']) x",
        &[Parameter::named("sep", Type::Bytes, Bytes(vec![]))],
    )?;
    assert_eq!(
        bytes.execute_with(&[], &[Null]).unwrap_err(),
        "Illegal NULL separator in STRING_AGG"
    );
    assert_eq!(bytes.execute(&[])?.rows, [vec![Bytes(vec![b'a'])]]);
    Ok(())
}

#[test]
fn ordered_aggregates_and_enum_conversion() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    assert_eq!(db.query("SELECT CAST('PAD' AS ARRAY_ZIP_MODE), CAST(CAST('TRUNCATE' AS ARRAY_ZIP_MODE) AS STRING), CAST(CAST('STRICT' AS ARRAY_ZIP_MODE) AS INT64)")?.rows,
        [vec![Enum{number:1,name:"PAD".into()},Text("TRUNCATE".into()),Int(3)]]);
    assert_eq!(db.query("SELECT ARRAY_AGG(DISTINCT n IGNORE NULLS ORDER BY n DESC LIMIT 2), ARRAY_AGG(n RESPECT NULLS ORDER BY n LIMIT 3) FROM UNNEST([1,NULL,3,3,2]) n")?.rows,
        [vec![Array(vec![Int(3),Int(2)]),Array(vec![Null,Int(1),Int(2)])]]);
    let sql = "SELECT ARRAY_AGG(n ORDER BY k DESC LIMIT @n), STRING_AGG(CAST(n AS STRING),':' ORDER BY k DESC LIMIT @n) FROM UNNEST([2,3,1]) n WITH OFFSET k";
    let p = |n| Parameter::named("n", Type::Int64, Int(n));
    assert_eq!(
        db.query_with(sql, &[p(2)])?.rows,
        [vec![Array(vec![Int(1), Int(3)]), Text("1:3".into())]]
    );
    assert!(db.query_with(sql, &[p(-1)]).is_err());
    assert_eq!(db.query("SELECT ARRAY_AGG(n IGNORE NULLS), ARRAY_AGG(n RESPECT NULLS) FROM UNNEST([CAST(NULL AS INT64),NULL]) n")?.rows,[vec![Null,Array(vec![Null,Null])]]);
    assert_eq!(
        db.query("SELECT ARRAY_AGG(n ORDER BY n) FROM UNNEST([1,2]) n WHERE FALSE")?
            .rows,
        [vec![Null]]
    );
    assert_eq!(db.query("SELECT MOD(n,2) AS bucket, ARRAY_AGG(n ORDER BY n DESC LIMIT 1) FROM UNNEST([1,2,3,4]) n GROUP BY ROLLUP(bucket) ORDER BY bucket")?.rows,
       [vec![Null,Array(vec![Int(4)])],vec![Int(0),Array(vec![Int(4)])],vec![Int(1),Array(vec![Int(3)])]]);
    Ok(())
}

#[test]
fn navigation_null_modes_within_frames() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let sql = "SELECT FIRST_VALUE(x IGNORE NULLS) OVER w,
                      LAST_VALUE(x IGNORE NULLS) OVER w,
                      NTH_VALUE(x, 2 IGNORE NULLS) OVER w,
                      FIRST_VALUE(x RESPECT NULLS) OVER w
               FROM UNNEST([NULL,7,NULL,9,NULL,NULL,NULL]) x WITH OFFSET i
               WINDOW w AS (ORDER BY i ROWS BETWEEN 2 PRECEDING AND CURRENT ROW)
               ORDER BY i";
    assert_eq!(
        db.query(sql)?.rows,
        [
            vec![Null, Null, Null, Null],
            vec![Int(7), Int(7), Null, Null],
            vec![Int(7), Int(7), Null, Null],
            vec![Int(7), Int(9), Int(9), Int(7)],
            vec![Int(9), Int(9), Null, Null],
            vec![Int(9), Int(9), Null, Int(9)],
            vec![Null, Null, Null, Null],
        ]
    );
    let sql = "SELECT FIRST_VALUE(x IGNORE NULLS) OVER
                      (PARTITION BY MOD(i,2) ORDER BY i),
                      LAST_VALUE(x IGNORE NULLS) OVER
                      (ORDER BY i ROWS BETWEEN 1 FOLLOWING AND 1 FOLLOWING)
               FROM UNNEST([NULL,7,NULL,9]) x WITH OFFSET i ORDER BY i";
    assert_eq!(
        db.query(sql)?.rows,
        [
            vec![Null, Int(7)],
            vec![Int(7), Null],
            vec![Null, Int(9)],
            vec![Int(7), Null],
        ]
    );
    Ok(())
}

#[test]
fn decimal_guest_scalars_and_arrays() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let n = |s: &str| Value::Numeric(Numeric::parse(s, false).unwrap());
    let big = |s: &str| Value::Numeric(Numeric::parse(s, true).unwrap());
    let result=db.query("SELECT NUMERIC '0.1'+NUMERIC '0.2',BIGNUMERIC '1.234567890123456789'/2,ROUND(NUMERIC '2.5',0,'ROUND_HALF_EVEN'),SAFE_DIVIDE(NUMERIC '1',0), PARSE_NUMERIC('1,000.500'),ARRAY_AVG([NUMERIC '1.1',NUMERIC '2.2',NULL])")?;
    assert_eq!(
        result.rows,
        [vec![
            n("0.3"),
            big("0.6172839450617283945"),
            n("2"),
            Null,
            n("1000.5"),
            n("1.65")
        ]]
    );
    Ok(())
}
#[test]
fn decimal_guest_totals_and_windows() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let n = |s: &str| Value::Numeric(Numeric::parse(s, false).unwrap());
    let result=db.script("CREATE TABLE amounts(x NUMERIC);INSERT amounts VALUES(NUMERIC '1.5'),(NUMERIC '2.25'); SELECT SUM(x) OVER(ORDER BY x),AVG(x) OVER(),SUM(x) OVER(ORDER BY x ROWS BETWEEN 1 PRECEDING AND CURRENT ROW), CAST(x AS INT64) FROM amounts ORDER BY x;")?;
    assert_eq!(
        result.rows,
        [
            vec![n("1.5"), n("1.875"), n("1.5"), Int(2)],
            vec![n("3.75"), n("1.875"), n("3.75"), Int(2)]
        ]
    );
    Ok(())
}

#[test]
fn composition_pipe_group_and_replacement() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("FROM UNNEST([1,2,3,4]) x |> WHERE x>1 |> EXTEND x*2 AS y |> AGGREGATE SUM(y) AS total GROUP BY MOD(x,2) AS k |> ORDER BY k")?;
    assert_eq!(r.rows, [vec![Int(0), Int(12)], vec![Int(1), Int(6)]]);
    let r = db.query("SELECT * EXCEPT(b) REPLACE(a+1 AS a) FROM (SELECT 1 AS a,2 AS b,3 AS c)")?;
    assert_eq!(r.rows, [vec![Int(2), Int(3)]]);
    Ok(())
}
#[test]
fn composition_named_sets_nulls_and_limits() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "SELECT 1 AS a,2 AS b UNION ALL BY NAME SELECT 4 AS b,3 AS a ORDER BY a LIMIT 1+1",
    )?;
    assert_eq!(r.rows, [vec![Int(1), Int(2)], vec![Int(3), Int(4)]]);
    let r = db.query(
        "SELECT 1 AS a FULL OUTER UNION ALL BY NAME SELECT 2 AS b ORDER BY a NULLS LAST LIMIT ALL",
    )?;
    assert_eq!(r.rows, [vec![Int(1), Null], vec![Null, Int(2)]]);
    assert_eq!(
        db.query(
            "SELECT NULL IS NOT DISTINCT FROM NULL,NULL IS DISTINCT FROM 1,3 IS DISTINCT FROM 3"
        )?
        .rows,
        [vec![Bool(true), Bool(true), Bool(false)]]
    );
    Ok(())
}
#[test]
fn composition_lateral_and_nullable_array_join() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT x,k FROM UNNEST([1,2,3]) x LEFT JOIN LATERAL (SELECT x+1 AS k FROM UNNEST([1]) WHERE x>1) s ON k<4 ORDER BY x")?;
    assert_eq!(
        r.rows,
        [vec![Int(1), Null], vec![Int(2), Int(3)], vec![Int(3), Null]]
    );
    let r =
        db.query("SELECT COUNT(*) FROM (SELECT [1,NULL] AS a) JOIN (SELECT [1,NULL] AS b) ON a=b")?;
    assert_eq!(r.rows, [vec![Int(0)]]);
    Ok(())
}

#[test]
fn safe_aggregate_error_scope() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let from = "FROM UNNEST([9223372036854775807,1,-1]) v WITH OFFSET i";
    assert_eq!(
        db.query(&format!("SELECT SAFE.SUM(v) {from}"))?.rows,
        [vec![Int(i64::MAX)]]
    );
    assert_eq!(
        db.query(&format!(
            "SELECT SAFE.SUM(v) OVER (ORDER BY i ROWS UNBOUNDED PRECEDING) {from} ORDER BY i"
        ))?
        .rows,
        [vec![Int(i64::MAX)], vec![Null], vec![Int(i64::MAX)]]
    );
    assert_eq!(
        db.query("SELECT SAFE.SUM(v),COUNT(*) FROM UNNEST([9223372036854775807,1]) v")?
            .rows,
        [vec![Null, Int(2)]]
    );
    assert!(
        db.query("SELECT SAFE.SUM(DIV(1,v)) FROM UNNEST([0,1]) v")
            .is_err()
    );
    assert!(
        db.query("SELECT SUM(v) FROM UNNEST([9223372036854775807,1]) v")
            .is_err()
    );
    let query = "SELECT SAFE.NTILE(@n) OVER (ORDER BY x), SAFE.NTH_VALUE(x,@n) OVER (ORDER BY x) FROM UNNEST([1,2]) x";
    assert_eq!(
        db.query_with(query, &[Parameter::named("n", Type::Int64, Int(0))])?
            .rows,
        [vec![Null, Null], vec![Null, Null]]
    );
    Ok(())
}

#[test]
fn window_fixed_point_ranges_and_totals() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT SUM(x) OVER (ORDER BY x RANGE BETWEEN NUMERIC '0.5' PRECEDING AND CURRENT ROW) FROM UNNEST([NUMERIC '1',NUMERIC '1.5',NUMERIC '3']) x ORDER BY x")?;
    let n = |v: &str| Value::Numeric(Numeric::parse(v, false).unwrap());
    assert_eq!(r.rows, [vec![n("1")], vec![n("2.5")], vec![n("3")]]);
    let r=db.query("SELECT SUM(x) OVER (ORDER BY x RANGE BETWEEN 1 PRECEDING AND CURRENT ROW) FROM UNNEST(ARRAY<UINT64>[1,2,4]) x ORDER BY x")?;
    assert_eq!(r.rows, [vec![Uint64(1)], vec![Uint64(3)], vec![Uint64(4)]]);
    let r=db.query("SELECT SUM(INTERVAL x SECOND) OVER (ORDER BY x ROWS BETWEEN 1 PRECEDING AND CURRENT ROW) FROM UNNEST([1,2,4]) x ORDER BY x")?;
    assert_eq!(
        r.rows,
        [
            vec![Interval(SqlInterval::new(0, 0, 1000000)?)],
            vec![Interval(SqlInterval::new(0, 0, 3000000)?)],
            vec![Interval(SqlInterval::new(0, 0, 6000000)?)]
        ]
    );
    Ok(())
}

#[test]
fn group_rows_scoped_subqueries() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT MOD(x,2) AS k, ARRAY(SELECT x*3 FROM GROUP ROWS WHERE x>1 ORDER BY x DESC), (WITH g() AS GROUP ROWS SELECT COUNT(*) FROM g()), EXISTS(SELECT 1 FROM GROUP ROWS WHERE x=2) FROM UNNEST([1,2,3,4]) x GROUP BY k ORDER BY k")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(0), Array(vec![Int(12), Int(6)]), Int(2), Bool(true)],
            vec![Int(1), Array(vec![Int(9)]), Int(2), Bool(false)]
        ]
    );
    let r=db.query("SELECT ARRAY(SELECT x FROM GROUP ROWS), (SELECT MAX(x) FROM GROUP ROWS) FROM UNNEST(ARRAY<INT64>[]) x")?;
    assert_eq!(r.rows, [vec![Array(vec![]), Null]]);
    let r=db.query("SELECT (WITH g() AS GROUP ROWS SELECT SUM(a.x*b.x) FROM g() a CROSS JOIN g() b) FROM (SELECT x, x+1 AS y FROM UNNEST([1,2,3]) x)")?;
    assert_eq!(r.rows, [vec![Int(36)]]);
    assert!(db.query("SELECT x FROM GROUP ROWS").is_err());
    Ok(())
}

#[test]
fn deferred_group_errors() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT IF(FALSE,SUM(1/x),2.0), CASE WHEN COUNT(*)>0 THEN 9 ELSE MAX(1/x) END,COALESCE(7,SUM(1/x)) FROM UNNEST([0,1]) x")?;
    assert_eq!(r.rows, [vec![number(2.0)?, number(9.0)?, number(7.0)?]]);
    let r = db.query("SELECT IF(FALSE,SUM(x),0) FROM UNNEST([9223372036854775807,1]) x")?;
    assert_eq!(r.rows, [vec![Int(0)]]);
    assert!(
        db.query("SELECT IF(TRUE,SUM(1/x),0) FROM UNNEST([0]) x")
            .is_err()
    );
    let r = db.query("SELECT IF(TRUE,SUM(x) OVER(),0) FROM UNNEST([2]) x")?;
    assert_eq!(r.rows, [vec![Int(2)]]);
    let r = db.query("SELECT IF(x=0,0,SUM(10/x)) FROM UNNEST([0,1,2]) x GROUP BY x ORDER BY x")?;
    assert_eq!(
        r.rows,
        [vec![number(0.0)?], vec![number(10.0)?], vec![number(5.0)?]]
    );
    // An unused conditional arm cannot suppress unclassified resource errors.
    assert!(
        db.query(
            "SELECT IF(FALSE,SUM(ARRAY_LENGTH(GENERATE_ARRAY(1,x))),0) FROM UNNEST([1000001]) x"
        )
        .is_err()
    );
    assert!(!deferred_value_error("native query limit exceeded"));
    assert!(!deferred_value_error("unsupported aggregate"));
    // Query-local enabling must leave the analyzer usable for UDA registration.
    db.execute("CREATE AGGREGATE FUNCTION deferred_scale(x INT64,k INT64 NOT AGGREGATE) AS (COALESCE(SUM(x),0)*k)")?;
    assert_eq!(
        db.query("SELECT deferred_scale(x,3) FROM UNNEST([1,2]) x")?
            .rows,
        [vec![Int(9)]]
    );
    Ok(())
}
