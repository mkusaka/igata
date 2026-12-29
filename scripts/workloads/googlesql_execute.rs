//! Execute resolved plans without retaining guest memory or parsing SQL here.
use super::{ResultOf, Vm, encode, instance, invoke, take_field};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
#[path = "googlesql_plan.rs"]
mod plan;
use plan::Analyzer;

type Column = u64;
type Row = BTreeMap<Column, Value>;
type Handle = Vec<u8>;

/// Supported catalog column types. Every column accepts NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Int64,
    Bool,
    String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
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
        for (name, _) in &table.columns {
            if name.is_empty() || !cols.insert(name.to_ascii_lowercase()) {
                return Err(format!("invalid or duplicate column {name}"));
            }
        }
        for (i, row) in table.rows.iter().enumerate() {
            if row.len() != table.columns.len() {
                return Err(format!("{} row {i} has wrong width", table.name));
            }
            for ((name, ty), v) in table.columns.iter().zip(row) {
                if !matches!(
                    (ty, v),
                    (_, Null)
                        | (Type::Int64, Int(_))
                        | (Type::Bool, Bool(_))
                        | (Type::String, Text(_))
                ) {
                    return Err(format!("{} row {i}, {name}: expected {ty:?}", table.name));
                }
            }
        }
    }
    Ok(())
}

/// A translated analyzer and its registered in-memory tables.
pub struct Database {
    analyzer: Analyzer,
    tables: Vec<Table>,
}

impl Database {
    pub fn new(tables: Vec<Table>) -> ResultOf<Self> {
        validate(&tables)?;
        Ok(Self {
            analyzer: Analyzer::new(&tables)?,
            tables,
        })
    }
    /// Analyze SQL once. The plan is independent of the guest's lifetime.
    pub fn prepare(&mut self, sql: &str) -> ResultOf<Query> {
        self.analyzer.prepare(sql, &self.tables)
    }
    /// Analyze and execute against the tables supplied to new.
    pub fn query(&mut self, sql: &str) -> ResultOf<ResultSet> {
        self.prepare(sql)?.run(&self.tables)
    }
}

/// A resolved, reusable plan scoped to an ordered schema.
pub struct Query {
    schema: Vec<(String, Vec<(String, Type)>)>,
    output: Vec<(String, Column)>,
    input: Scan,
}

impl Query {
    /// Reuse this plan on a new batch of rows with the same schema.
    pub fn execute(&self, tables: &[Table]) -> ResultOf<ResultSet> {
        validate(tables)?;
        if !tables
            .iter()
            .map(|t| (&t.name, &t.columns))
            .eq(self.schema.iter().map(|(n, c)| (n, c)))
        {
            return Err("table schema does not match the plan".into());
        }
        self.run(tables)
    }
    fn run(&self, tables: &[Table]) -> ResultOf<ResultSet> {
        let rows = self
            .input
            .rows(tables, &Row::new())?
            .iter()
            .map(|row| self.output.iter().map(|(_, id)| lookup(row, *id)).collect())
            .collect::<ResultOf<_>>()?;
        Ok(ResultSet {
            columns: self.output.iter().map(|(s, _)| s.clone()).collect(),
            rows,
        })
    }
}

fn lookup(row: &Row, id: Column) -> ResultOf<Value> {
    row.get(&id)
        .cloned()
        .ok_or_else(|| format!("unbound resolved column {id}"))
}

enum Expr {
    Literal(Value),
    Ref(Column),
    Function(String, Vec<Expr>),
    Subquery(u64, Box<Scan>, Option<Box<Expr>>),
    Cast(Box<Expr>, Type, bool),
}

fn cast(v: Value, ty: Type) -> ResultOf<Value> {
    match (v, ty) {
        (Null, _) => Ok(Null),
        (Int(n), Type::String) => Ok(Text(n.to_string())),
        (Bool(b), Type::String) => Ok(Text(b.to_string())),
        (Int(n), Type::Bool) => Ok(Bool(n != 0)),
        (Bool(b), Type::Int64) => Ok(Int(i64::from(b))),
        (Text(s), Type::Int64) => s.parse().map(Int).map_err(|_| "invalid INT64".into()),
        (Text(s), Type::Bool) => s
            .to_ascii_lowercase()
            .parse()
            .map(Bool)
            .map_err(|_| "invalid BOOL".into()),
        (v, _) => Ok(v),
    }
}

fn contains(value: &Value, mut list: impl Iterator<Item = Value>) -> Value {
    let mut result = Bool(false);
    for item in &mut list {
        if value == &Null || item == Null {
            result = Null
        } else if &item == value {
            return Bool(true);
        }
    }
    result
}

impl Expr {
    fn eval(&self, row: &Row, tables: &[Table]) -> ResultOf<Value> {
        let (name, children) = match self {
            Self::Literal(v) => return Ok(v.clone()),
            Self::Ref(id) => return lookup(row, *id),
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
                    (4, Some(expr)) => Ok(contains(
                        &expr.eval(row, tables)?,
                        rows.iter().map(|r| r[col].clone()),
                    )),
                    _ => Err("unsupported subquery".into()),
                };
            }
            Self::Function(name, args) => (name.as_str(), args),
        };
        let eval = |e: &Expr| e.eval(row, tables);
        // Conditional functions must only evaluate selected branches.
        match (name, children.as_slice()) {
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
            ("$case_no_value", args) if args.len() % 2 == 1 => {
                for pair in args.chunks_exact(2) {
                    if eval(&pair[0])? == Bool(true) {
                        return eval(&pair[1]);
                    }
                }
                return eval(args.last().unwrap());
            }
            _ => {}
        }
        let args = children.iter().map(eval).collect::<ResultOf<Vec<_>>>()?;
        let checked = |v: Option<i64>| v.map(Int).ok_or("INT64 arithmetic error");
        Ok(match (name, args.as_slice()) {
            ("$is_null", [v]) => Bool(*v == Null),
            ("$is_true", [v]) => Bool(*v == Bool(true)),
            ("$is_false", [v]) => Bool(*v == Bool(false)),
            ("$in", [v, items @ ..]) => contains(v, items.iter().cloned()),
            ("nullif", [a, b]) => {
                if a == b {
                    Null
                } else {
                    a.clone()
                }
            }
            ("$and", a) if a.contains(&Bool(false)) => Bool(false),
            ("$or", a) if a.contains(&Bool(true)) => Bool(true),
            (_, a) if a.contains(&Null) => Null,
            ("$and", _) => Bool(true),
            ("$or", _) => Bool(false),
            ("$not", [Bool(b)]) => Bool(!b),
            ("$add", [Int(a), Int(b)]) => checked(a.checked_add(*b))?,
            ("$subtract", [Int(a), Int(b)]) => checked(a.checked_sub(*b))?,
            ("$multiply", [Int(a), Int(b)]) => checked(a.checked_mul(*b))?,
            ("$unary_minus", [Int(a)]) => checked(a.checked_neg())?,
            ("div", [Int(a), Int(b)]) => checked(a.checked_div(*b))?,
            ("mod", [Int(a), Int(b)]) => checked(a.checked_rem(*b))?,
            ("abs", [Int(a)]) => checked(a.checked_abs())?,
            ("length" | "char_length", [Text(s)]) => Int(s.chars().count() as i64),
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
            ("$equal", [a, b]) => Bool(a == b),
            ("$not_equal", [a, b]) => Bool(a != b),
            ("$less", [a, b]) => Bool(a < b),
            ("$less_or_equal", [a, b]) => Bool(a <= b),
            ("$greater", [a, b]) => Bool(a > b),
            ("$greater_or_equal", [a, b]) => Bool(a >= b),
            ("$between", [a, b, c]) => Bool(b <= a && a <= c),
            _ => return Err(format!("unsupported function {name}")),
        })
    }
}

struct Aggregate {
    name: String,
    args: Vec<Expr>,
    distinct: bool,
}

impl Aggregate {
    fn eval(&self, rows: &[Row], tables: &[Table]) -> ResultOf<Value> {
        if self.name == "$count_star" {
            return Ok(Int(rows.len() as i64));
        }
        let [arg] = self.args.as_slice() else {
            return Err(format!("unsupported aggregate {}", self.name));
        };
        let mut seen = BTreeSet::new();
        let mut values = vec![];
        for row in rows {
            let v = arg.eval(row, tables)?;
            if v != Null && (!self.distinct || seen.insert(v.clone())) {
                values.push(v)
            }
        }
        Ok(match self.name.as_str() {
            "count" => Int(values.len() as i64),
            "countif" => Int(values.iter().filter(|v| **v == Bool(true)).count() as i64),
            "min" => values.into_iter().min().unwrap_or(Null),
            "max" => values.into_iter().max().unwrap_or(Null),
            "logical_and" | "logical_or" if values.is_empty() => Null,
            "logical_and" => Bool(!values.contains(&Bool(false))),
            "logical_or" => Bool(values.contains(&Bool(true))),
            "sum" if values.is_empty() => Null,
            "sum" => {
                let mut sum = 0i128;
                for v in values {
                    let Int(n) = v else {
                        return Err("expected INT64".into());
                    };
                    sum += i128::from(n);
                }
                Int(sum.try_into().map_err(|_| "INT64 overflow")?)
            }
            _ => return Err(format!("unsupported aggregate {}", self.name)),
        })
    }
}

struct Order {
    id: Column,
    descending: bool,
    nulls_first: bool,
}

struct Scan {
    ids: Vec<Column>,
    op: Op,
}

enum Op {
    Single,
    Table(usize, Vec<usize>),
    Join(Box<Scan>, Box<Scan>, Expr, u64),
    Filter(Box<Scan>, Expr),
    Project(Box<Scan>, Vec<(Column, Expr)>),
    Group(Box<Scan>, Vec<(Column, Expr)>, Vec<(Column, Aggregate)>),
    OrderBy(Box<Scan>, Vec<Order>),
    Limit(Box<Scan>, usize, usize),
    Remap(Rc<Scan>),
    Union(Vec<(Scan, Vec<Column>)>, bool),
}

impl Scan {
    fn rows(&self, tables: &[Table], outer: &Row) -> ResultOf<Vec<Row>> {
        let remap = |row: &Row, ids: &[Column]| -> ResultOf<Row> {
            if ids.len() != self.ids.len() {
                return Err("column count mismatch".into());
            }
            let mut out = outer.clone();
            for (&src, &dest) in ids.iter().zip(&self.ids) {
                out.insert(dest, lookup(row, src)?);
            }
            Ok(out)
        };
        Ok(match &self.op {
            Op::Single => vec![outer.clone()],
            Op::Table(i, cols) => tables[*i]
                .rows
                .iter()
                .map(|source| {
                    let mut row = outer.clone();
                    for (&id, &index) in self.ids.iter().zip(cols) {
                        row.insert(id, source[index].clone());
                    }
                    row
                })
                .collect(),
            Op::Join(left, right, on, kind) => {
                let rhs = right.rows(tables, outer)?;
                let mut matched = vec![false; rhs.len()];
                let mut out = vec![];
                for l in left.rows(tables, outer)? {
                    let mut found = false;
                    for (i, r) in rhs.iter().enumerate() {
                        let mut row = l.clone();
                        row.extend(r.clone());
                        if on.eval(&row, tables)? == Bool(true) {
                            matched[i] = true;
                            found = true;
                            out.push(row);
                        }
                    }
                    if !found && matches!(kind, 2 | 4) {
                        let mut row = l;
                        row.extend(right.ids.iter().map(|&c| (c, Null)));
                        out.push(row);
                    }
                }
                if matches!(kind, 3 | 4) {
                    for (mut r, hit) in rhs.into_iter().zip(matched) {
                        if !hit {
                            r.extend(left.ids.iter().map(|&c| (c, Null)));
                            out.push(r)
                        }
                    }
                }
                out
            }
            Op::Filter(input, expr) => {
                let mut out = vec![];
                for r in input.rows(tables, outer)? {
                    if expr.eval(&r, tables)? == Bool(true) {
                        out.push(r)
                    }
                }
                out
            }
            Op::Project(input, cols) => {
                let mut rows = input.rows(tables, outer)?;
                for row in &mut rows {
                    for (id, expr) in cols {
                        row.insert(*id, expr.eval(row, tables)?);
                    }
                }
                rows
            }
            Op::Group(input, keys, aggregates) => {
                let mut groups: BTreeMap<Row, Vec<Row>> = BTreeMap::new();
                if keys.is_empty() {
                    groups.insert(outer.clone(), vec![]);
                }
                for row in input.rows(tables, outer)? {
                    let mut key = outer.clone();
                    for (id, expr) in keys {
                        key.insert(*id, expr.eval(&row, tables)?);
                    }
                    groups.entry(key).or_default().push(row);
                }
                let mut out = vec![];
                for (mut key, rows) in groups {
                    for (id, agg) in aggregates {
                        key.insert(*id, agg.eval(&rows, tables)?);
                    }
                    out.push(key);
                }
                out
            }
            Op::OrderBy(input, keys) => {
                let mut rows = input.rows(tables, outer)?;
                rows.sort_by(|a, b| {
                    for key in keys {
                        let (a, b) = (&a[&key.id], &b[&key.id]);
                        let reverse = if a == &Null || b == &Null {
                            !key.nulls_first
                        } else {
                            key.descending
                        };
                        let order = if reverse { b.cmp(a) } else { a.cmp(b) };
                        if !order.is_eq() {
                            return order;
                        }
                    }
                    std::cmp::Ordering::Equal
                });
                rows
            }
            Op::Limit(input, skip, take) => input
                .rows(tables, outer)?
                .into_iter()
                .skip(*skip)
                .take(*take)
                .collect(),
            Op::Remap(src) => src
                .rows(tables, outer)?
                .iter()
                .map(|r| remap(r, &src.ids))
                .collect::<ResultOf<_>>()?,
            Op::Union(inputs, distinct) => {
                let mut out = vec![];
                let mut seen = BTreeSet::new();
                for (src, cols) in inputs {
                    for r in src.rows(tables, outer)? {
                        let row = remap(&r, cols)?;
                        if !distinct || seen.insert(row.clone()) {
                            out.push(row)
                        }
                    }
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
        assert!(db.query("SELECT missing FROM sales").is_err());
        assert!(db.query("SELECT SQRT(4)").is_err());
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
