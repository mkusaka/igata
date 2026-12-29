//! A small Rust executor for resolved GoogleSQL trees. Only the translated
//! guest parses SQL, resolves columns, chooses overloads and folds constants.
use super::{Vm, call, encode, field, instance};
use std::collections::{BTreeMap, BTreeSet};

type Handle = Vec<u8>;
type Column = u64;
type Row = BTreeMap<Column, Value>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
}
use Value::*;

fn scalar(data: &[u8]) -> u64 {
    if data.is_empty() {
        return 0;
    }
    assert_eq!(data[0], 8);
    let mut n = 0;
    for (i, &b) in data[1..].iter().enumerate() {
        assert!(i < 9 || (i == 9 && b <= 1));
        n |= u64::from(b & 127) << (7 * i);
        if b < 128 {
            assert_eq!(data.len(), i + 2);
            return n;
        }
    }
    panic!("truncated varint")
}

fn handles(mut data: &[u8]) -> Vec<Handle> {
    let mut out = vec![];
    while !data.is_empty() {
        let len = 2 + field(10, data).len();
        out.push(data[..len].to_vec());
        data = &data[len..];
    }
    out
}

fn string(data: &[u8]) -> String {
    if data.is_empty() {
        String::new()
    } else {
        String::from_utf8(field(10, data).to_vec()).unwrap()
    }
}

enum Expr {
    Literal(Value),
    Ref(Column),
    Function(String, Vec<Expr>),
}

impl Expr {
    fn eval(&self, row: &Row) -> Value {
        let (name, children) = match self {
            Self::Literal(value) => return value.clone(),
            Self::Ref(id) => return row[id].clone(),
            Self::Function(name, children) => (name.as_str(), children),
        };
        let args: Vec<_> = children.iter().map(|e| e.eval(row)).collect();
        match (name, args.as_slice()) {
            ("$is_null", [v]) => Bool(*v == Null),
            ("$and", a) if a.contains(&Bool(false)) => Bool(false),
            ("$or", a) if a.contains(&Bool(true)) => Bool(true),
            (
                "$and" | "$or" | "$not" | "$add" | "$subtract" | "$multiply" | "$equal"
                | "$not_equal" | "$less" | "$less_or_equal" | "$greater" | "$greater_or_equal",
                a,
            ) if a.contains(&Null) => Null,
            ("$and", _) => Bool(true),
            ("$or", _) => Bool(false),
            ("$not", [Bool(b)]) => Bool(!b),
            ("$add", [Int(a), Int(b)]) => Int(a.checked_add(*b).expect("INT64 overflow")),
            ("$subtract", [Int(a), Int(b)]) => Int(a.checked_sub(*b).expect("INT64 overflow")),
            ("$multiply", [Int(a), Int(b)]) => Int(a.checked_mul(*b).expect("INT64 overflow")),
            ("$equal", [a, b]) => Bool(a == b),
            ("$not_equal", [a, b]) => Bool(a != b),
            ("$less", [a, b]) => Bool(a < b),
            ("$less_or_equal", [a, b]) => Bool(a <= b),
            ("$greater", [a, b]) => Bool(a > b),
            ("$greater_or_equal", [a, b]) => Bool(a >= b),
            _ => panic!("unsupported function {name} with {args:?}"),
        }
    }
}

struct Aggregate {
    name: String,
    args: Vec<Expr>,
    distinct: bool,
}

impl Aggregate {
    fn eval(&self, rows: &[Row]) -> Value {
        if self.name == "$count_star" {
            assert!(self.args.is_empty() && !self.distinct);
            return Int(rows.len() as i64);
        }
        assert_eq!(self.args.len(), 1);
        let mut seen = BTreeSet::new();
        let mut values = rows
            .iter()
            .map(|r| self.args[0].eval(r))
            .filter(|v| *v != Null && (!self.distinct || seen.insert(v.clone())));
        match self.name.as_str() {
            "count" => Int(values.count() as i64),
            "min" => values.min().unwrap_or(Null),
            "max" => values.max().unwrap_or(Null),
            "sum" => {
                let Some(first) = values.next() else {
                    return Null;
                };
                values.fold(first, |a, b| match (a, b) {
                    (Int(a), Int(b)) => Int(a.checked_add(b).expect("INT64 overflow")),
                    _ => panic!("expected INT64"),
                })
            }
            _ => panic!("unsupported aggregate {}", self.name),
        }
    }
}

struct Order {
    id: Column,
    descending: bool,
    nulls_first: bool,
}

enum Scan {
    Single,
    Table(Vec<(Column, usize)>),
    Join(Box<Scan>, Box<Scan>, Expr),
    Filter(Box<Scan>, Expr),
    Project(Box<Scan>, Vec<(Column, Expr)>),
    Group(Box<Scan>, Vec<(Column, Expr)>, Vec<(Column, Aggregate)>),
    OrderBy(Box<Scan>, Vec<Order>),
    Limit(Box<Scan>, usize, usize),
}

impl Scan {
    fn rows(&self, table: &[[Value; 3]]) -> Vec<Row> {
        match self {
            Self::Single => vec![Row::new()],
            Self::Table(columns) => table
                .iter()
                .map(|r| columns.iter().map(|&(id, i)| (id, r[i].clone())).collect())
                .collect(),
            Self::Join(left, right, on) => {
                let right = right.rows(table);
                let mut out = vec![];
                for l in left.rows(table) {
                    for r in &right {
                        let mut row = l.clone();
                        row.extend(r.clone());
                        if on.eval(&row) == Bool(true) {
                            out.push(row);
                        }
                    }
                }
                out
            }
            Self::Filter(input, expr) => input
                .rows(table)
                .into_iter()
                .filter(|r| expr.eval(r) == Bool(true))
                .collect(),
            Self::Project(input, cols) => {
                let mut rows = input.rows(table);
                for row in &mut rows {
                    for (id, expr) in cols {
                        row.insert(*id, expr.eval(row));
                    }
                }
                rows
            }
            Self::Group(input, keys, aggregates) => {
                let mut groups: BTreeMap<Row, Vec<Row>> = BTreeMap::new();
                if keys.is_empty() {
                    groups.insert(Row::new(), vec![]);
                }
                for row in input.rows(table) {
                    let key = keys
                        .iter()
                        .map(|(id, expr)| (*id, expr.eval(&row)))
                        .collect();
                    groups.entry(key).or_default().push(row);
                }
                groups
                    .into_iter()
                    .map(|(mut key, rows)| {
                        for (id, agg) in aggregates {
                            key.insert(*id, agg.eval(&rows));
                        }
                        key
                    })
                    .collect()
            }
            Self::OrderBy(input, keys) => {
                let mut rows = input.rows(table);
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
            Self::Limit(input, skip, take) => input
                .rows(table)
                .into_iter()
                .skip(*skip)
                .take(*take)
                .collect(),
        }
    }
}

struct Query {
    output: Vec<(String, Column)>,
    input: Scan,
}

impl Query {
    fn execute(&self, rows: &[[Value; 3]]) -> Vec<Vec<Value>> {
        self.input
            .rows(rows)
            .iter()
            .map(|row| self.output.iter().map(|(_, id)| row[id].clone()).collect())
            .collect()
    }
}

struct Analyzer {
    vm: Vm,
    options: Handle,
    factory: Handle,
    catalog: Handle,
    table: Handle,
}

impl Analyzer {
    fn new() -> Self {
        let mut vm = instance();
        let options = call(&mut vm, "w_611_0", &[]);
        let factory = call(&mut vm, "w_1561_0", &[]);
        let mut request = encode(10, b"catalog");
        request.extend(encode(18, &factory));
        let catalog = call(&mut vm, "w_1482_0", &request);
        assert!(call(&mut vm, "w_1482_3", &encode(10, &catalog)).is_empty());
        let mut request = encode(10, b"sales");
        request.extend([16, 1]);
        let table = call(&mut vm, "w_1520_0", &request);
        for (name, kind) in [("item", 9), ("qty", 3), ("price", 3)] {
            let mut request = encode(10, &factory);
            request.extend([16, kind]);
            let ty = call(&mut vm, "w_1561_34", &request);
            let mut request = encode(10, b"sales");
            request.extend(encode(18, name.as_bytes()));
            request.extend(encode(26, field(10, &ty)));
            let column = call(&mut vm, "w_1485_0", &request);
            let mut request = encode(10, &table);
            request.extend(encode(18, &column));
            // SimpleTable takes ownership of each column.
            assert!(call(&mut vm, "w_1520_4", &request).is_empty());
        }
        let mut request = encode(10, &catalog);
        request.extend(encode(18, &table));
        assert!(call(&mut vm, "w_1482_79", &request).is_empty());
        Self {
            vm,
            options,
            factory,
            catalog,
            table,
        }
    }

    fn close(mut self) {
        for (op, handle) in [
            ("w_1482_129", self.catalog),
            ("w_1520_30", self.table),
            ("w_1561_69", self.factory),
            ("w_611_87", self.options),
        ] {
            assert!(call(&mut self.vm, op, &encode(10, &handle)).is_empty());
        }
    }

    fn read(&mut self, method: &str, handle: &[u8]) -> Handle {
        assert!(
            scalar(field(10, handle)) != 0,
            "missing receiver for {method}"
        );
        call(&mut self.vm, method, handle)
    }

    fn column(&mut self, node: &[u8], getter: &str) -> Column {
        let col = self.read(getter, node);
        scalar(&self.read("w_915_8", &col))
    }

    fn function(&mut self, node: &[u8]) -> (String, Vec<Expr>) {
        let function = self.read("w_1102_22", node);
        let name = string(&self.read("w_700_31", &function));
        let args = handles(&self.read("w_1102_12", node))
            .iter()
            .map(|arg| self.expr(arg))
            .collect();
        (name, args)
    }

    fn expr(&mut self, node: &[u8]) -> Expr {
        match scalar(&self.read("w_1293_23", node)) {
            4 => {
                let value = self.read("w_1247_17", node);
                Expr::Literal(if scalar(&self.read("w_1570_140", &value)) != 0 {
                    Null
                } else {
                    match scalar(&self.read("w_1570_158", &value)) {
                        3 => Int(scalar(&self.read("w_1570_137", &value)) as i64),
                        6 => Bool(scalar(&self.read("w_1570_118", &value)) != 0),
                        9 => Text(string(&self.read("w_1570_155", &value))),
                        kind => panic!("unsupported literal type {kind}"),
                    }
                })
            }
            7 => Expr::Ref(self.column(node, "w_925_6")),
            9 => {
                let (name, args) = self.function(node);
                Expr::Function(name, args)
            }
            kind => panic!("unsupported resolved expression {kind}"),
        }
    }

    fn computed(&mut self, node: &[u8], method: &str) -> Vec<(Column, Handle)> {
        handles(&self.read(method, node))
            .iter()
            .map(|col| {
                assert_eq!(scalar(&self.read("w_1293_23", col)), 33);
                (self.column(col, "w_929_8"), self.read("w_929_10", col))
            })
            .collect()
    }

    fn expressions(&mut self, node: &[u8], method: &str) -> Vec<(Column, Expr)> {
        self.computed(node, method)
            .into_iter()
            .map(|(id, expr)| (id, self.expr(&expr)))
            .collect()
    }

    fn input(&mut self, node: &[u8], method: &str) -> Box<Scan> {
        let child = self.read(method, node);
        Box::new(self.scan(&child))
    }

    fn scan(&mut self, node: &[u8]) -> Scan {
        match scalar(&self.read("w_1293_23", node)) {
            20 => Scan::Single,
            21 => {
                assert_eq!(field(10, &self.read("w_1421_40", node)), self.table);
                let cols = handles(&self.read("w_1375_13", node));
                let indices = self.read("w_1421_12", node);
                let indices = if indices.is_empty() {
                    &[]
                } else {
                    field(10, &indices)
                };
                assert_eq!(cols.len(), indices.len());
                Scan::Table(
                    cols.iter()
                        .zip(indices)
                        .map(|(col, &i)| {
                            assert!(i < 3);
                            (scalar(&self.read("w_915_8", col)), usize::from(i))
                        })
                        .collect(),
                )
            }
            22 => {
                assert_eq!(scalar(&self.read("w_1243_15", node)), 1, "only inner joins");
                let on = self.read("w_1243_13", node);
                let predicate = if on.is_empty() {
                    Expr::Literal(Bool(true))
                } else {
                    self.expr(&on)
                };
                Scan::Join(
                    self.input(node, "w_1243_17"),
                    self.input(node, "w_1243_29"),
                    predicate,
                )
            }
            25 => {
                let predicate = self.read("w_1087_8", node);
                Scan::Filter(self.input(node, "w_1087_10"), self.expr(&predicate))
            }
            26 => {
                let groups = self.expressions(node, "w_802_22");
                let aggregates = self
                    .computed(node, "w_802_14")
                    .into_iter()
                    .map(|(id, agg)| {
                        assert_eq!(scalar(&self.read("w_1293_23", &agg)), 10);
                        // No aggregate HAVING modifier, LIMIT or local ORDER BY.
                        for op in ["w_797_28", "w_797_30", "w_797_34"] {
                            assert!(self.read(op, &agg).is_empty());
                        }
                        let distinct = scalar(&self.read("w_1295_8", &agg)) != 0;
                        let (name, args) = self.function(&agg);
                        (
                            id,
                            Aggregate {
                                name,
                                args,
                                distinct,
                            },
                        )
                    })
                    .collect();
                Scan::Group(self.input(node, "w_802_34"), groups, aggregates)
            }
            28 => {
                let keys = handles(&self.read("w_1305_13", node))
                    .iter()
                    .map(|key| {
                        let col = self.read("w_1303_12", key);
                        let Expr::Ref(id) = self.expr(&col) else {
                            panic!("expected sort column")
                        };
                        let descending = scalar(&self.read("w_1303_14", key)) != 0;
                        let nulls_first = match scalar(&self.read("w_1303_18", key)) {
                            1 => !descending,
                            2 => true,
                            3 => false,
                            _ => panic!("unknown null order"),
                        };
                        Order {
                            id,
                            descending,
                            nulls_first,
                        }
                    })
                    .collect();
                Scan::OrderBy(self.input(node, "w_1305_9"), keys)
            }
            29 => {
                let mut bound = |method| {
                    let expr = self.read(method, node);
                    if expr.is_empty() {
                        return 0;
                    }
                    let Int(n) = self.expr(&expr).eval(&Row::new()) else {
                        panic!("expected integer bound")
                    };
                    usize::try_from(n).unwrap()
                };
                let count = bound("w_1245_10");
                let offset = bound("w_1245_14");
                Scan::Limit(self.input(node, "w_1245_8"), offset, count)
            }
            36 => Scan::Project(
                self.input(node, "w_1333_13"),
                self.expressions(node, "w_1333_9"),
            ),
            kind => panic!("unsupported resolved scan {kind}"),
        }
    }

    fn prepare(&mut self, sql: &str) -> Query {
        let mut request = encode(10, sql.as_bytes());
        request.extend(encode(18, &self.options));
        request.extend(encode(26, &self.catalog));
        request.extend(encode(34, &self.factory));
        let response = call(&mut self.vm, "w_0_2", &request);
        assert_eq!(
            response[0],
            18,
            "{sql}: {}",
            String::from_utf8_lossy(&response)
        );
        let owner = encode(10, field(18, &response));
        let statement = self.read("w_615_9", &owner);
        assert_eq!(scalar(&self.read("w_1293_23", &statement)), 39);
        let output = handles(&self.read("w_1335_13", &statement))
            .iter()
            .map(|col| {
                (
                    string(&self.read("w_1307_8", col)),
                    self.column(col, "w_1307_6"),
                )
            })
            .collect();
        let root = self.read("w_1335_17", &statement);
        let input = self.scan(&root);
        // The Rust plan now owns all values and retains no guest pointers.
        assert!(self.read("w_615_12", &owner).is_empty());
        Query { input, output }
    }
}

#[test]
fn run_resolved_queries() {
    let mut db = Analyzer::new();
    let a = Text("apple".into());
    let b = Text("bread".into());
    let c = Text("coffee".into());
    let rows = [
        [a.clone(), Int(3), Int(2)],
        [b.clone(), Int(2), Int(5)],
        [a.clone(), Int(1), Int(3)],
        [c.clone(), Null, Int(4)],
        [a.clone(), Int(3), Int(2)],
    ];
    assert_eq!(
        db.prepare("SELECT 1 + 2 * 3, 5 - 8, 3 < 4").execute(&[]),
        [vec![Int(7), Int(-3), Bool(true)]]
    );
    let totals = db.prepare(
        "SELECT item, qty * price AS total FROM sales WHERE qty >= 2 ORDER BY total DESC, item",
    );
    assert_eq!(
        totals
            .output
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["item", "total"]
    );
    assert_eq!(
        totals.execute(&rows),
        [
            vec![b.clone(), Int(10)],
            vec![a.clone(), Int(6)],
            vec![a.clone(), Int(6)]
        ]
    );
    assert_eq!(db.prepare("SELECT item, SUM(qty * price) AS n, COUNT(*) FROM sales GROUP BY item HAVING COUNT(*) >= 2 ORDER BY n").execute(&rows),
               [vec![a.clone(),Int(15),Int(3)]]);
    let stats = db.prepare(
        "SELECT COUNT(*),COUNT(qty),COUNT(DISTINCT qty),SUM(qty),MIN(price),MAX(price) FROM sales",
    );
    assert_eq!(
        stats.execute(&rows),
        [vec![Int(5), Int(4), Int(3), Int(9), Int(2), Int(5)]]
    );
    assert_eq!(
        stats.execute(&[]),
        [vec![Int(0), Int(0), Int(0), Null, Null, Null]]
    );
    assert_eq!(db.prepare("SELECT item,qty+1 FROM sales WHERE qty IS NULL OR (item='bread' AND price>2) ORDER BY qty").execute(&rows),
               [vec![c.clone(),Null],vec![b.clone(),Int(3)]]);
    assert_eq!(
        db.prepare("SELECT item FROM sales ORDER BY qty DESC, price LIMIT 2 OFFSET 1")
            .execute(&rows),
        [vec![a.clone()], vec![b.clone()]]
    );
    assert_eq!(db.prepare("SELECT l.item,r.item FROM sales l JOIN sales r ON l.price + 1 = r.price WHERE l.item != r.item ORDER BY l.item").execute(&rows),
               [vec![a.clone(),c.clone()],vec![c.clone(),b.clone()]]);
    db.close();
    // Execute the same plan on different data after closing the analyzer.
    assert_eq!(
        totals.execute(&[[c.clone(), Int(4), Int(8)]]),
        [vec![c, Int(32)]]
    );
    assert!(totals.execute(&[]).is_empty());
}
