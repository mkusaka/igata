//! Decode the pinned wasmify ABI into an owned query plan.
use super::*;
#[path = "googlesql_cluster.rs"]
pub(super) mod cluster;
#[path = "googlesql_dynamic.rs"]
pub(super) mod dynamic;
#[path = "googlesql_graph.rs"]
mod graph;
#[path = "googlesql_map_literal.rs"]
mod map_literal;
#[path = "googlesql_mutation.rs"]
mod mutation;
#[path = "googlesql_pipeline.rs"]
pub(super) mod pipeline;
#[path = "googlesql_privacy.rs"]
pub(super) mod privacy;
#[path = "googlesql_recognize.rs"]
pub(super) mod recognize;
#[path = "googlesql_reshape.rs"]
mod reshape;
#[path = "googlesql_sample.rs"]
pub(super) mod sample;
#[path = "googlesql_template.rs"]
mod template;
#[path = "googlesql_threshold.rs"]
pub(super) mod threshold;
#[path = "googlesql_tvfs.rs"]
mod tvfs;

fn scalar(data: &[u8]) -> ResultOf<u64> {
    if data.is_empty() {
        return Ok(0);
    }
    if data[0] != 8 {
        return Err("expected scalar".into());
    }
    let mut n = 0;
    for (i, &b) in data[1..].iter().take(10).enumerate() {
        n |= u64::from(b & 127) << (7 * i);
        if b < 128 {
            return Ok(n);
        }
    }
    Err("truncated scalar".into())
}

// Repeated int32 fields use packed varints. One byte is insufficient for
// the 129th column, even in a projection containing just one value.
fn column_offsets(data: &[u8]) -> ResultOf<Vec<usize>> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let (mut bytes, rest) = take_field(10, data)?;
    if !rest.is_empty() {
        return Err("unexpected field after column offsets".into());
    }
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let mut n = 0u32;
        for i in 0..5 {
            let (&b, next) = bytes.split_first().ok_or("truncated column offset")?;
            bytes = next;
            if i == 4 && b > 7 {
                return Err("invalid column offset".into());
            }
            n |= u32::from(b & 127) << (7 * i);
            if b < 128 {
                break;
            }
        }
        out.push(n as usize);
    }
    Ok(out)
}
fn handles(mut data: &[u8]) -> ResultOf<Vec<Handle>> {
    let mut out = vec![];
    while !data.is_empty() {
        let (item, next) = take_field(10, data)?;
        out.push(encode(10, item));
        data = next;
    }
    Ok(out)
}

fn string(data: &[u8]) -> ResultOf<String> {
    if data.is_empty() {
        return Ok(String::new());
    }
    String::from_utf8(take_field(10, data)?.0.to_vec()).map_err(|_| "invalid UTF-8".into())
}

fn register(vm: &mut Vm, method: &str, request: &[u8]) -> ResultOf<Handle> {
    let r = invoke(vm, method, request)?;
    if r.first() == Some(&122) {
        return Err(String::from_utf8_lossy(take_field(122, &r)?.0).into_owned());
    }
    Ok(r)
}

// Wasmify uses a one-based binding for FEATURE_ENFORCE_CONDITIONAL_EVALUATION
// (upstream enum 14054). Leave the feature off outside these narrow scopes.
const CONDITIONAL_EVALUATION: u64 = 14055;

fn with_conditional_evaluation<T>(
    vm: &mut Vm,
    language: &[u8],
    run: impl FnOnce(&mut Vm) -> ResultOf<T>,
) -> ResultOf<ResultOf<T>> {
    let request = argument(language.to_vec(), CONDITIONAL_EVALUATION);
    register(vm, "w_742_6", &request)?;
    let result = run(vm);
    // Distinguish failure to restore the analyzer state from a SQL failure.
    register(vm, "w_742_4", &request)?;
    Ok(result)
}

fn catalog_type(
    vm: &mut Vm,
    factory: &Handle,
    messages: &BTreeMap<String, Handle>,
    kind: Type,
) -> ResultOf<Handle> {
    let mut request = encode(10, factory);
    match kind {
        Type::Vector => messages
            .get("builtin:vector")
            .cloned()
            .ok_or_else(|| "missing vector descriptor".into()),
        Type::Enum(name) => messages
            .get(&format!("enum:{name}"))
            .cloned()
            .ok_or_else(|| format!("unregistered protocol enum {name}")),
        Type::Message(name) => messages
            .get(name)
            .cloned()
            .ok_or_else(|| format!("unregistered protocol type {name}")),
        Type::Range(t) => {
            let h = catalog_type(vm, factory, messages, *t)?;
            request.extend(encode(18, take_field(10, &h)?.0));
            let reply = register(vm, "w_1561_31", &request)?;
            Ok(encode(10, take_field(18, &reply)?.0))
        }
        Type::Map(k, v) => {
            for (tag, ty) in [(18, k), (26, v)] {
                let h = catalog_type(vm, factory, messages, *ty)?;
                request.extend(encode(tag, take_field(10, &h)?.0));
            }
            register(vm, "w_1561_24", &request)
        }
        Type::Array(child) => {
            let ty = catalog_type(vm, factory, messages, *child)?;
            request.extend(encode(18, take_field(10, &ty)?.0));
            register(vm, "w_1561_12", &request)
        }
        Type::Struct(fields) => {
            for (name, ty) in fields {
                let ty = catalog_type(vm, factory, messages, *ty)?;
                let mut field = encode(10, name.as_bytes());
                field.extend(encode(18, take_field(10, &ty)?.0));
                request.extend(encode(18, &field));
            }
            let response = register(vm, "w_1561_35", &request)?;
            Ok(encode(10, take_field(18, &response)?.0))
        }
        ty => {
            request.extend([16, ty.kind()]);
            register(vm, "w_1561_34", &request)
        }
    }
}

// Append protobuf field 2 (varint) after the receiver.
fn argument(mut req: Handle, mut i: u64) -> Handle {
    req.push(16);
    while i >= 128 {
        req.push(i as u8 | 128);
        i >>= 7
    }
    req.push(i as u8);
    req
}

fn configure_language(vm: &mut Vm, language: Handle) -> ResultOf<()> {
    register(vm, "w_742_20", &language)?;
    // Pinned wasmify enum values for struct and array grouping, PIVOT, UNPIVOT, QUALIFY, aggregate GROUP BY and filters, SAFE calls, week start, recursive depth, aggregate HAVING, REPEAT, FOR IN, CASE, labels, nested DML correlation, array updates, offsets, analytics, recursive WITH,
    // multiway UNNEST, implicit INSERT columns, type changes, renaming,
    // NOT NULL, column defaults, UPDATE FROM, THEN RETURN,
    // foreign keys, CHECK, unenforced primary keys, generated columns, ROLLUP, GROUPING,
    // GROUPING SETS, GROUP BY ALL
    // and combined grouping sets. The final four features enable
    // aggregate ordering, limits and analytic/aggregate NULL handling.
    for feature in [
        // Named arguments, inline lambdas, array comparison, access, reduction, lookup and zip.
        // Pipe queries, SELECT star modifiers, null ordering, name-based
        // set operations, dynamic limits, lateral joins and LIMIT ALL.
        // Integer and floating point bit casts to and from BYTES.
        58, 142, 104, 61, 62, 67, 110, 15, 16, 60, 14107, 26,
        13024, // GEOGRAPHY and extended parsers.
        181,   // Property graph DDL, directed patterns, paths and graph operators.
        14009, 14037, 14042, 14060, 14063, 14064, 14070, 14068,
        // WITH in table-valued subqueries and query-constant frame expressions.
        // Lateral references, aggregate UDF nesting, typed literals, angle and
        // lambda overloads, geography parsers, and extended networking.
        // ANONYMIZATION, case-insensitive options, DIFFERENTIAL_PRIVACY and
        // max_rows_contributed. Public groups, nested privacy, reports and
        // per-aggregation budgets are not enabled by this provider path.
        25, 86, 89, 96,
        // Wasmify binding for FEATURE_AGGREGATION_THRESHOLD (upstream enum 92).
        93, 11002, 13027, 13028, 14035, 14014, 14015, 178, 175, 14119, 14117, 14046, 13015, 13011,
        144, 14032, 14103, 14104, 198, 14110, 183, 26, 13024, 14131,
        13022, // GROUP ROWS and WITH alias() AS GROUP ROWS.
        11003, 15002, // Cast operators, array element conversions and SQL format models.
        182, 11006, 13030, 13046, // Enable comparisons between native JSON expressions.
        140,   // Descriptor-aware ONEOF_CASE, REPLACE_FIELDS and FILTER_FIELDS.
        51, 13008, 13033, 14061, // Property graph terminal DML and path modes.
        161, 187, 190, 197, 14108, 14092, 14093,
        // Function defaults, positional STRUCT fields and JSONPath selectors.
        65, 81, 14011, 14095, 14052, 189, 54, 14038,
        // Top-level TABLE, ASSERT, LOG, IF, DESCRIBE, FORK, TEE and FINISH.
        153, 114, 121, 126, 113, 14099, 129, 132, 165,
        // WITH expressions and ROUNDING_MODE syntax.
        14001, 77, 14107, // Pipe INSERT and CREATE TABLE, table calls and joined deletes.
        131, 134, 14106, 186, 195,
        // Unsigned Unix timestamp inputs, BYTES bit aggregates and parse precision.
        127, 14075, 14113, 14094,
        // Dynamic graph labels and properties, measure expressions and AGG.
        14073, 14079, 14096, 14100, 14039, 14126, 14129, 14135,
        // UUID, proto wrappers and fields, nested arrays.
        // MATCH_RECOGNIZE and caller-provided session attributes.
        14069, 168, 24, 13016, 14056, 29, 14058, 83, 13002, 13003, 13013, 13014, 14084, 15001, 74,
        120, 14044, 14127, 14133, 14115, 50, 72, 106, 13020, 14105, 14137, 14036, 73, 78, 14030,
        14029, 13021, 14028, 14091, 14081, 14008, 14047, 14049, 14050, 14051, 13042, 13039, 14026,
        14027, 14048, 14128, 13018, 14, 20, 57, 107, 154, 3, 23, 27, 14072, 102, 136, 146, 11004,
        13009, 13029, 14019, 14024, 14043, 14071, 14076, 14087, 14090, 14114, 9, 10, 11, 12002,
        13019, 13023, 116, 117, 138, 155, 174, 44, 59, 69, 82, 94, 99, 119, 14054, 17, 42, 32,
        13025, 11007, 13005, 14005, 13045, 14006, 14007, 14033, 14124, 12004, 12006, 13026, 13031,
        13034, 14059, 14074, 12003, 12009, 14053, 11009, 13035, 13037, 13040, 13043, 12008, 12010,
        12011, 2, 13012, 14034, 13006, 63, 68, 18, 13036, 7, 13032, 28, 30, 41, 12012, 13, 14021,
        14022, 14040, 14102, 11005, 11008, 11010, 11011,
    ] {
        register(vm, "w_742_6", &argument(language.clone(), feature))?;
    }
    let mut row_keyword = language.clone();
    row_keyword.extend(encode(18, b"MATCH_RECOGNIZE"));
    row_keyword.extend([24, 1]);
    register(vm, "w_742_9", &row_keyword)?;
    let mut graph_keyword = language.clone();
    graph_keyword.extend(encode(18, b"GRAPH_TABLE"));
    graph_keyword.extend([24, 1]);
    register(vm, "w_742_9", &graph_keyword)?;
    let mut keyword = language;
    keyword.extend(encode(18, b"QUALIFY"));
    keyword.extend([24, 1]);
    register(vm, "w_742_9", &keyword)?;
    Ok(())
}

pub(super) struct Analyzer {
    vm: Vm,
    options: Handle,
    factory: Handle,
    catalog: Handle,
    tables: Vec<Handle>,
    ctes: BTreeMap<String, Rc<Scan>>,
    depth: usize,
    named: BTreeMap<String, usize>,
    variables: BTreeMap<String, Value>,
    user_aggregates: BTreeMap<String, Rc<UserAggregate>>,
    views: BTreeMap<usize, Rc<TableFunction>>,
    table_functions: BTreeMap<String, Rc<TableFunction>>,
    templates: BTreeMap<String, template::Template>,
    table_templates: BTreeMap<String, tvfs::TableTemplate>,
    native_clusters: bool,
    tvf_columns: BTreeMap<String, Vec<(String, Type)>>,
    graphs: BTreeMap<String, graph::Graph>,
    pub(super) session: Rc<Session>,
    routines: BTreeMap<String, Rc<Expr>>,
    arguments: Vec<String>,
    routine_owners: Vec<Handle>,
    handler_message: Option<String>,
    value_proto: Handle,
    descriptors: prost_reflect::DescriptorPool,
    messages: BTreeMap<String, Handle>,
    formula_columns: BTreeMap<String, Column>,
    inputs: Option<BTreeSet<Column>>,
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        let _ = invoke(&mut self.vm, "w_1482_129", &encode(10, &self.catalog));
        for owner in &self.routine_owners {
            let _ = invoke(&mut self.vm, "w_615_12", owner);
        }
        for t in &self.tables {
            let _ = invoke(&mut self.vm, "w_1520_30", &encode(10, t));
        }
        let _ = invoke(&mut self.vm, "w_1561_69", &encode(10, &self.factory));
        let _ = invoke(&mut self.vm, "w_611_87", &encode(10, &self.options));
    }
}

impl Analyzer {
    #[cfg(test)]
    pub(super) fn new(tables: &[Table], rules: &[TableRules]) -> ResultOf<Self> {
        Self::new_with_files(tables, rules, &[])
    }
    fn new_with_files(
        tables: &[Table],
        rules: &[TableRules],
        files: &[Rc<[u8]>],
    ) -> ResultOf<Self> {
        let mut vm = instance()?;
        let options = register(&mut vm, "w_611_0", &[])?;
        let language = register(&mut vm, "w_611_47", &encode(10, &options))?;
        configure_language(&mut vm, language.clone())?;
        // Preserve resolved UNPIVOT, PIVOT and array scans for native execution.
        // Rewrite 17 would expand builtins into per-element subqueries.
        // Rewrite 4 expands protobuf maps into nested scalar subqueries.
        // Keep FLATTEN, array lambdas and WITH bindings native. Otherwise
        // a single expression becomes a tree of correlated subqueries.
        for rewrite in [2, 4, 5, 6, 7, 8, 10, 17, 26] {
            register(
                &mut vm,
                "w_611_31",
                &argument(encode(10, &options), rewrite),
            )?;
        }
        let factory = register(&mut vm, "w_1561_0", &[])?;
        let mut request = encode(10, b"catalog");
        request.extend(encode(18, &factory));
        let catalog = register(&mut vm, "w_1482_0", &request)?;
        // The default catalog omits signatures enabled by the language.
        let mut builtin_options = encode(10, &catalog);
        builtin_options.extend(encode(18, &language));
        with_conditional_evaluation(&mut vm, &language, |vm| {
            register(vm, "w_1482_20", &builtin_options)
        })??;
        let (descriptors, mut messages) =
            dynamic::install_files(&mut vm, &catalog, &factory, files)?;
        // VECTOR is an extended type. GetSimpleType(38) is invalid. Obtain
        // the factory-owned descriptor from a typed null expression.
        let mut vector_request = encode(10, b"CAST(NULL AS VECTOR)");
        vector_request.extend(encode(18, &options));
        vector_request.extend(encode(26, &catalog));
        vector_request.extend(encode(34, &factory));
        let response = register(&mut vm, "w_0_0", &vector_request)?;
        let owner = encode(10, take_field(18, &response)?.0);
        let expr = register(&mut vm, "w_615_7", &owner)?;
        let vector = register(&mut vm, "w_1075_10", &expr)?;
        register(&mut vm, "w_615_12", &owner)?;
        messages.insert("builtin:vector".into(), vector);
        let mut handles = vec![];
        for (index, table) in tables.iter().enumerate() {
            let id = i32::try_from(index + 1).map_err(|_| "table id overflow")?;
            let req = argument(encode(10, table.name.as_bytes()), id as u64);
            let t = register(&mut vm, "w_1520_0", &req)?;
            if rules[index].value_table {
                if table.columns.len() != 1 {
                    return Err("expected one value table column".into());
                }
                register(&mut vm, "w_1520_29", &argument(encode(10, &t), 1))?;
            }
            for ((name, kind), rule) in table.columns.iter().zip(&rules[index].columns) {
                let ty = catalog_type(&mut vm, &factory, &messages, *kind)?;
                let mut req = encode(10, table.name.as_bytes());
                req.extend(encode(18, name.as_bytes()));
                req.extend(encode(26, take_field(10, &ty)?.0));
                req.extend([40, u8::from(rule.writable())]); // SimpleColumn.is_writable_column
                let col = register(&mut vm, "w_1485_0", &req)?;
                let mut req = encode(10, &t);
                req.extend(encode(18, &col));
                register(&mut vm, "w_1520_4", &req)?;
            }
            let mut req = encode(10, &catalog);
            req.extend(encode(18, &t));
            register(&mut vm, "w_1482_79", &req)?;
            handles.push(t);
        }
        Ok(Self {
            vm,
            options,
            factory,
            catalog,
            tables: handles,
            ctes: BTreeMap::new(),
            depth: 0,
            named: BTreeMap::new(),
            variables: BTreeMap::new(),
            user_aggregates: BTreeMap::new(),
            views: BTreeMap::new(),
            table_functions: BTreeMap::new(),
            templates: BTreeMap::new(),
            table_templates: BTreeMap::new(),
            native_clusters: false,
            tvf_columns: tables
                .iter()
                .map(|t| (t.name.to_ascii_lowercase(), t.columns.clone()))
                .collect(),
            graphs: BTreeMap::new(),
            session: Rc::default(),
            routines: BTreeMap::new(),
            arguments: vec![],
            routine_owners: vec![],
            handler_message: None,
            value_proto: vec![],
            descriptors,
            messages,
            formula_columns: BTreeMap::new(),
            inputs: None,
        })
    }

    fn read(&mut self, method: &str, node: &[u8]) -> ResultOf<Handle> {
        if node.is_empty() || scalar(take_field(10, node)?.0)? == 0 {
            return Err(format!("missing receiver for {method}"));
        }
        register(&mut self.vm, method, node)
    }

    fn num(&mut self, method: &str, node: &[u8]) -> ResultOf<u64> {
        scalar(&self.read(method, node)?)
    }
    fn list(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<Handle>> {
        handles(&self.read(method, node)?)
    }
    fn ids(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<Column>> {
        self.list(method, node)?
            .iter()
            .map(|col| self.num("w_915_8", col))
            .collect()
    }
    fn column(&mut self, method: &str, node: &[u8]) -> ResultOf<Column> {
        let col = self.read(method, node)?;
        self.num("w_915_8", &col)
    }
    fn function(&mut self, node: &[u8]) -> ResultOf<(String, Vec<Expr>, bool)> {
        let safe = match self.num("w_1102_20", node)? {
            1 => false,
            2 => true,
            _ => return Err("unsupported function error mode".into()),
        };
        let f = self.read("w_1102_22", node)?;
        let name = string(&self.read("w_700_31", &f)?)?;
        let args = self
            .list("w_1102_12", node)?
            .iter()
            .map(|arg| self.expr(arg))
            .collect::<ResultOf<_>>()?;
        Ok((name, args, safe))
    }
    fn field_names(&mut self, ty: Handle) -> ResultOf<Vec<String>> {
        let st = self.read("w_1559_13", &ty)?;
        self.list("w_1528_17", &st)?
            .into_iter()
            .map(|field| {
                let msg = take_field(10, &field)?.0;
                if msg.first() == Some(&10) {
                    string(msg)
                } else {
                    Ok(String::new())
                }
            })
            .collect()
    }
    fn literal(&mut self, v: Handle) -> ResultOf<Value> {
        if self.depth >= 32 {
            return Err("resolved plan exceeds nesting limit".into());
        }
        self.depth += 1;
        let result = self.literal_inner(v);
        self.depth -= 1;
        result
    }
    fn literal_inner(&mut self, v: Handle) -> ResultOf<Value> {
        Ok(if self.num("w_1570_140", &v)? != 0 {
            Null
        } else {
            match self.num("w_1570_158", &v)? {
                28 => {
                    let data = self.read("w_1570_138", &v)?;
                    if self.num("w_737_18", &data)? != 0 {
                        return Err("submicrosecond interval unsupported".into());
                    }
                    Interval(SqlInterval::new(
                        self.num("w_737_17", &data)? as i64,
                        self.num("w_737_15", &data)? as i64,
                        self.num("w_737_16", &data)? as i64,
                    )?)
                }
                30 => {
                    let a = self.read("w_1570_154", &v)?;
                    let b = self.read("w_1570_127", &v)?;
                    Range(Box::new(SqlRange::new(self.literal(a)?, self.literal(b)?)?))
                }
                33 => {
                    let id = self.read("w_1570_161", &v)?;
                    Uuid(string(&self.read("w_1569_7", &id)?)?.parse()?)
                }
                19 | 32 => self.map_literal(&v)?,
                2 => Int32(self.num("w_1570_136", &v)? as i32),
                4 => Uint32(self.num("w_1570_159", &v)? as u32),
                5 => Uint64(self.num("w_1570_160", &v)?),
                7 => widths::decode(&self.read("w_1570_132", &v)?)?,
                3 => Int(self.num("w_1570_137", &v)? as i64),
                6 => Bool(self.num("w_1570_118", &v)? != 0),
                20 => Timestamp(SqlTimestamp::new(self.num("w_1570_113", &v)? as i64)?),
                21 => Time(TimeOfDay::packed(self.num("w_1570_109", &v)?)?),
                22 => DateTime(CivilDateTime::packed(self.num("w_1570_108", &v)?)?),
                27 => Value::Json(string(&self.read("w_1570_144", &v)?)?.parse()?),
                kind @ (24 | 25) => {
                    let (get, fmt) = if kind == 24 {
                        ("w_1570_150", "w_756_36")
                    } else {
                        ("w_1570_117", "w_653_37")
                    };
                    let n = self.read(get, &v)?;
                    Value::Numeric(Numeric::parse(&string(&self.read(fmt, &n)?)?, kind == 25)?)
                }
                10 => {
                    let data = self.read("w_1570_119", &v)?;
                    Bytes(if data.is_empty() {
                        vec![]
                    } else {
                        take_field(10, &data)?.0.to_vec()
                    })
                }
                9 => Text(string(&self.read("w_1570_155", &v)?)?),
                8 => {
                    let bytes = self.read("w_1570_123", &v)?;
                    let f = if bytes.is_empty() {
                        0.0
                    } else if bytes.first() == Some(&9) && bytes.len() == 9 {
                        f64::from_le_bytes(bytes[1..].try_into().unwrap())
                    } else {
                        return Err("invalid DOUBLE encoding".into());
                    };
                    values::ieee(f)
                }
                11 => Date(CivilDate::from_days(
                    self.num("w_1570_121", &v)? as i32 as i64
                )?),
                16 => Enum {
                    number: self.num("w_1570_128", &v)? as i64,
                    name: string(&self.read("w_1570_67", &v)?)?,
                },
                17 => {
                    let n = self.num("w_1570_147", &v)?;
                    let mut items = vec![];
                    for i in 0..n {
                        let req = argument(v.clone(), i);
                        let child = self.read("w_1570_124", &req)?;
                        items.push(self.literal(child)?);
                    }
                    Array(items)
                }
                18 => {
                    let ty = self.read("w_1570_157", &v)?;
                    let fields = self.field_names(ty)?;
                    let mut values = Vec::with_capacity(fields.len());
                    for (i, name) in fields.into_iter().enumerate() {
                        let child = self.read("w_1570_130", &argument(v.clone(), i as u64))?;
                        values.push((name, self.literal(child)?));
                    }
                    Struct(values)
                }
                ty => return Err(format!("unsupported literal type {ty}")),
            }
        })
    }
    fn expr(&mut self, node: &[u8]) -> ResultOf<Expr> {
        if self.depth >= 32 {
            return Err("resolved plan exceeds nesting limit".into());
        }
        self.depth += 1;
        let result = self.expr_inner(node);
        self.depth -= 1;
        result
    }
    fn expr_inner(&mut self, node: &[u8]) -> ResultOf<Expr> {
        Ok(match self.num("w_1293_23", node)? {
            4 => {
                let v = self.read("w_1247_17", node)?;
                Expr::Literal(self.literal(v)?)
            }
            336 => {
                let obj = self.read("w_1127_8", node)?;
                let field = string(&self.read("w_1127_10", node)?)?;
                Expr::Function(
                    "$subscript".into(),
                    vec![self.expr(&obj)?, Expr::Literal(Text(field))],
                )
            }
            198 => {
                let bindings = self.expressions("w_1459_9", node)?;
                let body = self.read("w_1459_13", node)?;
                Expr::Let(bindings, Box::new(self.expr(&body)?))
            }
            150 => {
                let source = self.read("w_1093_11", node)?;
                let source = self.expr(&source)?;
                let fields = self.list("w_1093_13", node)?;
                if fields.is_empty() {
                    let mut args = vec![source];
                    let depth = self.read("w_1093_9", node)?;
                    if !depth.is_empty() {
                        args.push(self.expr(&depth)?)
                    }
                    Expr::Collection(Box::new(arrays::Call {
                        name: "flatten".into(),
                        args,
                        aliases: vec![],
                        lambda: None,
                        finisher: None,
                        safe: false,
                    }))
                } else {
                    let mut steps = vec![];
                    for field in fields {
                        let ty = self.read("w_1075_10", &field)?;
                        let array = self.num("w_1559_96", &ty)? == 17;
                        steps.push((self.expr(&field)?, array))
                    }
                    Expr::Flatten(Box::new(source), steps)
                }
            }
            // Guest-assigned column identifiers are strictly positive.
            151 => Expr::Ref(0),
            166 => {
                let parent = self.read("w_1117_8", node)?;
                let key = string(&self.read("w_1117_10", node)?)?;
                Expr::Function(
                    "$subscript".into(),
                    vec![self.expr(&parent)?, Expr::Literal(Text(key))],
                )
            }
            140 => {
                let path = handles(&self.read("w_1415_7", node)?)?
                    .iter()
                    .map(|name| string(name))
                    .collect::<ResultOf<Vec<_>>>()?
                    .join(".")
                    .to_ascii_lowercase();
                if path != "error.message" {
                    return Err("unknown system variable".into());
                }
                Expr::Literal(
                    self.handler_message
                        .clone()
                        .map(Text)
                        .ok_or("outside exception handler")?,
                )
            }
            79 => {
                let name = string(&self.read("w_881_7", node)?)?;
                let i = self
                    .arguments
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(&name))
                    .ok_or("unbound function argument")?;
                Expr::Ref(slot(i))
            }
            104 => {
                let constant = self.read("w_941_5", node)?;
                let name = string(&self.read("w_663_5", &constant)?)?.to_ascii_lowercase();
                Expr::Literal(
                    self.variables
                        .get(&name)
                        .ok_or("unknown script constant")?
                        .clone(),
                )
            }
            5 => {
                let position = self.num("w_1311_11", node)?;
                let index = if position > 0 {
                    position as usize - 1
                } else {
                    let name = string(&self.read("w_1311_7", node)?)?;
                    *self
                        .named
                        .get(&name.to_ascii_lowercase())
                        .ok_or("unknown parameter")?
                };
                Expr::Ref(slot(index))
            }
            7 => {
                let id = if self.formula_columns.is_empty() || self.inputs.is_none() {
                    self.column("w_925_6", node)?
                } else {
                    let col = self.read("w_925_6", node)?;
                    let name = string(&self.read("w_915_9", &col)?)?.to_ascii_lowercase();
                    *self
                        .formula_columns
                        .get(&name)
                        .ok_or("unbound generated column input")?
                };
                if let Some(inputs) = &mut self.inputs {
                    inputs.insert(id);
                }
                Expr::Ref(id)
            }
            13 => {
                let ty = self.read("w_1075_10", node)?;
                let names = self.field_names(ty)?;
                let fields = self.list("w_1263_9", node)?;
                if names.len() != fields.len() {
                    return Err("STRUCT arity mismatch".into());
                }
                Expr::Struct(
                    names
                        .into_iter()
                        .zip(fields)
                        .map(|(name, v)| Ok((name, self.expr(&v)?)))
                        .collect::<ResultOf<_>>()?,
                )
            }
            14 => return self.message_constructor(node),
            k @ (130 | 131 | 175) => return self.message_edit(node, k),
            17 => {
                let parent = self.read("w_1119_10", node)?;
                let field = self.read("w_1119_12", node)?;
                let name = string(&self.read("w_5_38", &field)?)?;
                let qualified = string(&self.read("w_5_22", &field)?)?;
                if let Some((message, _)) = qualified.rsplit_once('.')
                    && let Some(desc) = self.descriptors.get_message_by_name(message)
                    && let Some(field) = desc.get_field_by_name(&name)
                {
                    return Ok(Expr::Dynamic(Box::new(dynamic::Action::Field(
                        field,
                        self.expr(&parent)?,
                        self.num("w_1119_14", node)? != 0,
                        self.num("w_1119_19", node)? != 0,
                    ))));
                }
                Expr::ProtoField(
                    Box::new(self.expr(&parent)?),
                    name,
                    self.num("w_1119_14", node)? != 0,
                )
            }
            16 => {
                let parent = self.read("w_1125_8", node)?;
                Expr::Field(
                    Box::new(self.expr(&parent)?),
                    self.num("w_1125_12", node)? as usize,
                )
            }
            324 => {
                let mut args = vec![];
                for e in self.list("w_1255_9", node)? {
                    for method in ["w_1256_8", "w_1256_16"] {
                        let expr = self.read(method, &e)?;
                        args.push(self.expr(&expr)?);
                    }
                }
                Expr::Function("$make_map".into(), args)
            }
            9 => {
                let (name, mut args, safe) = self.function(node)?;
                if name == "collate" {
                    let [_, Expr::Literal(Text(label))] = args.as_slice() else {
                        return Err("expected a literal collation".into());
                    };
                    collation::enabled(label)?;
                    return Ok(args.remove(0));
                }
                if matches!(
                    name.as_str(),
                    "$equal"
                        | "$not_equal"
                        | "$less"
                        | "$less_or_equal"
                        | "$greater"
                        | "$greater_or_equal"
                        | "$is_distinct_from"
                        | "$is_not_distinct_from"
                        | "$in"
                        | "$in_array"
                        | "$between"
                        | "$case_with_value"
                        | "nullif"
                ) && self.collated_call(node)?
                {
                    return Ok(Expr::Ci(name, args));
                }
                if matches!(
                    name.as_str(),
                    "$proto_map_at_key"
                        | "$safe_proto_map_at_key"
                        | "proto_map_contains_key"
                        | "proto_modify_map"
                ) {
                    return self.proto_map_call(node, name, args, safe);
                }
                if protection::supports(&name) {
                    return Ok(Expr::Protect(self.session.clone(), name, args, safe));
                }
                if name == "session_user" {
                    return Ok(Expr::Literal(Text(self.session.user.clone())));
                }
                if name == "secure_context" {
                    return Ok(Expr::Context(
                        self.session.clone(),
                        Box::new(args.pop().ok_or("missing context key")?),
                    ));
                }
                if let Some(body) = self.routines.get(&name.to_ascii_lowercase()) {
                    return Ok(Expr::User(body.clone(), args, safe));
                }
                if matches!(name.as_str(), "zeroifnull" | "nullifzero") {
                    let ty = self.read("w_1075_10", node)?;
                    let zero = match self.num("w_1559_96", &ty)? {
                        2 => Int32(0),
                        3 => Int(0),
                        4 => Uint32(0),
                        5 => Uint64(0),
                        7 => widths::float(0.0),
                        8 => number(0.0)?,
                        k @ (24 | 25) => Value::Numeric(Numeric::parse("0", k == 25)?),
                        _ => return Err("unsupported zero type".into()),
                    };
                    let mut args = args;
                    args.push(Expr::Literal(zero));
                    return Ok(Expr::Function(
                        if name == "zeroifnull" {
                            "ifnull"
                        } else {
                            "nullif"
                        }
                        .into(),
                        args,
                    ));
                }
                if arrays::supports(&name) || (name == "nullif" && args.is_empty()) {
                    let mut call = arrays::Call {
                        name,
                        args,
                        safe,
                        aliases: vec![],
                        lambda: None,
                        finisher: None,
                    };
                    if call.args.is_empty() {
                        for arg in self.list("w_1102_24", node)? {
                            let expr = self.read("w_1099_22", &arg)?;
                            if !expr.is_empty() {
                                call.args.push(self.expr(&expr)?);
                                call.aliases.push(string(&self.read("w_1099_11", &arg)?)?);
                                continue;
                            }
                            let lambda = self.read("w_1099_28", &arg)?;
                            if lambda.is_empty()
                                || call.finisher.is_some()
                                || (call.lambda.is_some() && call.name != "array_reduce")
                            {
                                return Err("unsupported array function argument".into());
                            }
                            let ids = self.ids("w_1233_10", &lambda)?;
                            let body = self.read("w_1233_14", &lambda)?;
                            let function = Some((ids, self.expr(&body)?));
                            if call.lambda.is_some() {
                                call.finisher = function
                            } else {
                                call.lambda = function
                            }
                        }
                    }
                    return Ok(Expr::Collection(Box::new(call)));
                }
                if !matches!(
                    name.as_str(),
                    "to_proto"
                        | "from_proto"
                        | "enum_value_descriptor_proto"
                        | "new_uuid"
                        | "parse_numeric"
                        | "parse_bignumeric"
                        | "$with_side_effects"
                        | "if"
                        | "nullif"
                        | "ifnull"
                        | "coalesce"
                        | "format"
                        | "$make_array"
                        | "array_length"
                        | "array_reverse"
                        | "array_concat"
                        | "array_to_string"
                        | "generate_array"
                        | "split"
                        | "$array_at_offset"
                        | "$array_at_ordinal"
                        | "$safe_array_at_offset"
                        | "$safe_array_at_ordinal"
                        | "$in_array"
                        | "$case_no_value"
                        | "$case_with_value"
                        | "$like"
                        | "$extract"
                        | "date_from_unix_date"
                        | "unix_date"
                        | "$divide"
                        | "sqrt"
                        | "pow"
                        | "round"
                        | "floor"
                        | "ceil"
                        | "starts_with"
                        | "ends_with"
                        | "trim"
                        | "ltrim"
                        | "rtrim"
                        | "reverse"
                        | "replace"
                        | "substr"
                        | "$is_null"
                        | "$is_true"
                        | "$is_false"
                        | "$in"
                        | "$and"
                        | "$or"
                        | "$not"
                        | "$add"
                        | "$subtract"
                        | "$multiply"
                        | "$unary_minus"
                        | "div"
                        | "mod"
                        | "abs"
                        | "length"
                        | "char_length"
                        | "upper"
                        | "lower"
                        | "concat"
                        | "$is_distinct_from"
                        | "$is_not_distinct_from"
                        | "$equal"
                        | "$not_equal"
                        | "$less"
                        | "$less_or_equal"
                        | "$greater"
                        | "$greater_or_equal"
                        | "$between"
                ) && !strings::supported(&name)
                    && !pattern::supported(&name)
                    && !name.starts_with("st_")
                    && !name.starts_with("s2_")
                    && !scalars::supported(&name)
                    && !document::supported(&name)
                    && !temporal::supported(&name)
                    && !binary::supported(&name)
                {
                    return Err(format!("unsupported function {name}"));
                }
                if safe {
                    Expr::Safe(name, args)
                } else {
                    Expr::Function(name, args)
                }
            }
            12 => {
                let source = self.read("w_905_8", node)?;
                let ty = self.read("w_1075_10", node)?;
                let ty = match self.num("w_1559_96", &ty)? {
                    2 => Type::Int32,
                    4 => Type::Uint32,
                    5 => Type::Uint64,
                    7 => Type::Float32,
                    3 => Type::Int64,
                    8 => Type::Double,
                    11 => Type::Date,
                    6 => Type::Bool,
                    20 => Type::Timestamp,
                    28 => Type::Interval,
                    17 | 18 | 30 | 32 => self.declared_type(&ty)?,
                    21 => Type::Time,
                    22 => Type::DateTime,
                    23 => Type::Geography,
                    27 => Type::Json,
                    38 => Type::Vector,
                    40 => Type::Variant,
                    24 => Type::Numeric,
                    25 => Type::BigNumeric,
                    33 => Type::Uuid,
                    10 => Type::Bytes,
                    9 => Type::String,
                    19 => {
                        return Ok(Expr::Dynamic(Box::new(dynamic::Action::Cast(
                            self.message_type(&ty)?,
                            self.expr(&source)?,
                            self.num("w_905_20", node)? != 0,
                        ))));
                    }
                    16 => {
                        let en = self.read("w_1559_3", &ty)?;
                        let desc = self.read("w_681_18", &en)?;
                        let mut labels = Vec::new();
                        for index in 0..self.num("w_3_16", &desc)? {
                            let item = self.read("w_3_15", &argument(desc.clone(), index))?;
                            let name = string(&self.read("w_4_4", &item)?)?;
                            if !name.ends_with("_INVALID") {
                                labels.push((self.num("w_4_5", &item)? as i32 as i64, name));
                            }
                        }
                        return Ok(Expr::EnumCast(
                            Box::new(self.expr(&source)?),
                            labels,
                            self.num("w_905_20", node)? != 0,
                        ));
                    }
                    k => return Err(format!("unsupported cast type {k}")),
                };
                let fmt = self.read("w_905_12", node)?;
                let zone = self.read("w_905_29", node)?;
                let source = Box::new(self.expr(&source)?);
                let safe = self.num("w_905_20", node)? != 0;
                if fmt.is_empty() && zone.is_empty() {
                    Expr::Cast(source, ty, safe)
                } else {
                    let fmt = (!fmt.is_empty())
                        .then(|| self.expr(&fmt))
                        .transpose()?
                        .map(Box::new);
                    let zone = (!zone.is_empty())
                        .then(|| self.expr(&zone))
                        .transpose()?
                        .map(Box::new);
                    Expr::FormattedCast(source, ty, fmt, zone, safe)
                }
            }
            18 => {
                let kind = self.num("w_1413_35", node)?;
                let arg = if kind == 4 {
                    let expr = self.read("w_1413_16", node)?;
                    Some(Box::new(self.expr(&expr)?))
                } else {
                    None
                };
                Expr::Subquery(kind, self.input("w_1413_34", node)?, arg)
            }
            k => return Err(format!("unsupported resolved expression {k}")),
        })
    }

    fn computed(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<(Column, Handle)>> {
        self.list(method, node)?
            .iter()
            .map(|col| {
                if self.num("w_1293_23", col)? != 33 {
                    return Err("unsupported computed column".into());
                }
                Ok((self.column("w_929_8", col)?, self.read("w_929_10", col)?))
            })
            .collect()
    }
    fn expressions(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<(Column, Expr)>> {
        self.computed(method, node)?
            .into_iter()
            .map(|(id, e)| Ok((id, self.expr(&e)?)))
            .collect()
    }
    fn input(&mut self, method: &str, node: &[u8]) -> ResultOf<Box<Scan>> {
        let child = self.read(method, node)?;
        self.scan(&child).map(Box::new)
    }
    fn collation(&mut self, c: &[u8]) -> ResultOf<bool> {
        if c.is_empty() || self.num("w_913_4", c)? != 0 {
            return Ok(false);
        }
        collation::enabled(&string(&self.read("w_913_2", c)?)?)
    }
    fn collated_call(&mut self, node: &[u8]) -> ResultOf<bool> {
        for c in self.list("w_1102_16", node)? {
            if self.collation(&c)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn order(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<Order>> {
        self.list(method, node)?
            .iter()
            .map(|key| {
                let col = self.read("w_1303_12", key)?;
                let Expr::Ref(id) = self.expr(&col)? else {
                    return Err("expected sort column".into());
                };
                let descending = self.num("w_1303_14", key)? != 0;
                let nulls_first = match self.num("w_1303_18", key)? {
                    1 => !descending,
                    2 => true,
                    3 => false,
                    _ => return Err("unknown null order".into()),
                };
                let c = self.read("w_1303_8", key)?;
                Ok(Order {
                    collated: self.collation(&c)?,
                    id,
                    descending,
                    nulls_first,
                })
            })
            .collect()
    }
    fn boundary(&mut self, node: &[u8], end: bool) -> ResultOf<Boundary> {
        Ok(match self.num("w_1450_9", node)? {
            1 if !end => Boundary::Unbounded,
            5 if end => Boundary::Unbounded,
            3 => Boundary::Current,
            kind @ (2 | 4) => {
                let expr = self.read("w_1450_11", node)?;
                Boundary::Offset {
                    amount: self.expr(&expr)?,
                    following: kind == 4,
                }
            }
            _ => return Err("unsupported window boundary".into()),
        })
    }
    fn window(&mut self, group: &[u8]) -> ResultOf<Window> {
        let ordering = self.read("w_867_15", group)?;
        let order = if ordering.is_empty() {
            vec![]
        } else {
            self.order("w_1453_16", &ordering)?
        };
        let part = self.read("w_867_17", group)?;
        let mut partition = vec![];
        if !part.is_empty() {
            let collations = self.list("w_1455_11", &part)?;
            for (i, col) in self.list("w_1455_22", &part)?.into_iter().enumerate() {
                let ci = if let Some(c) = collations.get(i) {
                    self.collation(c)?
                } else {
                    false
                };
                partition.push((self.column("w_925_6", &col)?, ci));
            }
        }
        let mut calls = vec![];
        for (id, expr) in self.computed("w_867_9", group)? {
            if self.num("w_1293_23", &expr)? != 11 {
                return Err("expected analytic call".into());
            }
            let (name, args, safe) = self.function(&expr)?;
            let distinct = self.num("w_1295_8", &expr)? != 0;
            let ignore_nulls = match self.num("w_1295_10", &expr)? {
                1 => matches!(name.as_str(), "percentile_cont" | "percentile_disc"),
                mode @ (2 | 3)
                    if matches!(
                        name.as_str(),
                        "first_value"
                            | "last_value"
                            | "nth_value"
                            | "array_agg"
                            | "percentile_cont"
                            | "percentile_disc"
                    ) =>
                {
                    mode == 2
                }
                _ => return Err(format!("unsupported analytic NULL handling on {name}")),
            };
            let frame = self.read("w_865_12", &expr)?;
            let frame = if matches!(name.as_str(), "percentile_cont" | "percentile_disc") {
                Frame::All
            } else if frame.is_empty() {
                Frame::Ranking
            } else {
                let start = self.read("w_1449_20", &frame)?;
                let end = self.read("w_1449_9", &frame)?;
                let start = self.boundary(&start, false)?;
                let end = self.boundary(&end, true)?;
                let range = match self.num("w_1449_11", &frame)? {
                    1 => false,
                    2 => true,
                    _ => return Err("unsupported window unit".into()),
                };
                if matches!(name.as_str(), "first_value" | "last_value" | "nth_value") {
                    Frame::Bounded { start, end, range }
                } else {
                    match (&start, &end, range) {
                        (Boundary::Unbounded, Boundary::Unbounded, _) => Frame::All,
                        (Boundary::Unbounded, Boundary::Current, false) => Frame::Rows,
                        (Boundary::Unbounded, Boundary::Current, true) => Frame::Range,
                        _ => Frame::Bounded { start, end, range },
                    }
                }
            };
            calls.push((
                id,
                Aggregate {
                    deferred: None,
                    collated: self.collated_call(&expr)?,
                    group_rows: None,
                    safe,
                    user: None,
                    name,
                    args,
                    distinct,
                    order: vec![],
                    limit: None,
                    having: None,
                    filter: self.filter(&expr)?,
                    level: None,
                    pivot: None,
                    ignore_nulls,
                },
                frame,
            ));
        }
        Ok(Window {
            partition,
            order,
            calls,
        })
    }

    fn filter(&mut self, agg: &[u8]) -> ResultOf<Option<Box<Expr>>> {
        let expr = self.read("w_1295_16", agg)?;
        if expr.is_empty() {
            Ok(None)
        } else {
            Ok(Some(Box::new(self.expr(&expr)?)))
        }
    }
    fn aggregates(
        &mut self,
        method: &str,
        node: &[u8],
        depth: u8,
    ) -> ResultOf<Vec<(Column, Aggregate)>> {
        self.list(method, node)?
            .iter()
            .map(|column| {
                let (key, value, side) = match self.num("w_1293_23", column)? {
                    33 => ("w_929_8", "w_929_10", None),
                    256 => (
                        "w_1017_8",
                        "w_1017_10",
                        Some(self.column("w_1017_18", column)?),
                    ),
                    _ => return Err("unsupported computed aggregate".into()),
                };
                let id = self.column(key, column)?;
                let call = self.read(value, column)?;
                let mut agg = self.aggregate(&call, depth)?;
                agg.deferred = side;
                Ok((id, agg))
            })
            .collect()
    }
    fn aggregate(&mut self, agg: &[u8], depth: u8) -> ResultOf<Aggregate> {
        if depth >= 16 {
            return Err("nested aggregates exceed 16 levels".into());
        }
        match self.num("w_1293_23", agg)? {
            18 => {
                return Ok(Aggregate {
                    deferred: None,
                    collated: false,
                    group_rows: Some(Box::new(self.expr(agg)?)),
                    safe: false,
                    user: None,
                    level: None,
                    filter: None,
                    pivot: None,
                    name: "group_rows".into(),
                    args: vec![],
                    distinct: false,
                    order: vec![],
                    limit: None,
                    having: None,
                    ignore_nulls: false,
                });
            }
            10 => {}
            _ => return Err("expected aggregate".into()),
        }
        let modifier = self.read("w_797_28", agg)?;
        let having = if modifier.is_empty() {
            None
        } else {
            let max = match self.num("w_799_11", &modifier)? {
                2 => true,
                3 => false,
                _ => return Err("invalid aggregate HAVING mode".into()),
            };
            let expr = self.read("w_799_9", &modifier)?;
            Some((max, self.expr(&expr)?))
        };
        let filter = self.filter(agg)?;
        let keys = self.expressions("w_797_22", agg)?;
        let level = if keys.is_empty() {
            None
        } else {
            let inner = self.aggregates("w_797_14", agg, depth + 1)?;
            Some(Box::new(GroupLevel { keys, inner }))
        };
        let distinct = self.num("w_1295_8", agg)? != 0;
        let (name, args, safe) = self.function(agg)?;
        let (name, distinct) = if name == "approx_count_distinct" {
            (String::from("count"), true)
        } else {
            (name, distinct)
        };
        let order = self.order("w_797_34", agg)?;
        let limit = self.read("w_797_30", agg)?;
        let limit = if limit.is_empty() {
            None
        } else {
            Some(self.expr(&limit)?)
        };
        if (!order.is_empty() || limit.is_some())
            && !matches!(
                name.as_str(),
                "array_agg" | "string_agg" | "array_concat_agg"
            )
        {
            return Err(format!("unsupported aggregate modifiers on {name}"));
        }
        let ignore_nulls = match self.num("w_1295_10", agg)? {
            1 => name == "approx_quantiles",
            2 => true,
            3 if matches!(name.as_str(), "array_agg" | "approx_quantiles") => false,
            _ => return Err(format!("unsupported NULL handling on {name}")),
        };

        Ok(Aggregate {
            deferred: None,
            collated: self.collated_call(agg)?,
            group_rows: None,
            safe,
            user: self
                .user_aggregates
                .get(&name.to_ascii_lowercase())
                .cloned(),
            name,
            args,
            distinct,
            order,
            limit,
            having,
            ignore_nulls,
            filter,
            level,
            pivot: None,
        })
    }
    fn scan(&mut self, node: &[u8]) -> ResultOf<Scan> {
        if self.depth >= 32 {
            return Err("resolved plan exceeds nesting limit".into());
        }
        self.depth += 1;
        let result = self.scan_inner(node);
        self.depth -= 1;
        result
    }
    fn scan_inner(&mut self, node: &[u8]) -> ResultOf<Scan> {
        let ids = self.ids("w_1375_13", node)?;
        let op = match self.num("w_1293_23", node)? {
            kind @ (113 | 222) => self.private_scan(node, kind)?,
            177 => {
                let mut cols = self.expressions("w_1213_9", node)?;
                cols.retain(|(id, _)| ids.contains(id));
                Op::GroupRows(cols)
            }
            266 => self.match_scan(node)?,
            kind @ (252 | 253 | 273 | 318) => self.pipeline_scan(node, kind)?,
            275 => Op::RecursiveRef,
            20 => Op::Single,
            32 => self.sample(node)?,
            82 => self.tvf_call(node)?,
            90 => {
                let name = string(&self.read("w_1345_7", node)?)?;
                Op::Relation(
                    self.arguments
                        .iter()
                        .position(|n| n.eq_ignore_ascii_case(&name))
                        .ok_or("unknown table parameter")?,
                )
            }
            21 => {
                let t = self.read("w_1421_40", node)?;
                let ptr = take_field(10, &t)?.0;
                let index = self
                    .tables
                    .iter()
                    .position(|h| h == ptr)
                    .ok_or("unregistered table")?;
                let data = self.read("w_1421_12", node)?;
                let indices = column_offsets(&data)?;
                if ids.len() != indices.len() {
                    return Err("column mapping mismatch".into());
                }
                if let Some(view) = self.views.get(&index) {
                    let columns = indices
                        .iter()
                        .map(|&i| {
                            view.columns
                                .get(i)
                                .copied()
                                .ok_or("invalid view projection")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Op::Call(view.clone(), vec![], columns)
                } else {
                    Op::Table(index, indices)
                }
            }
            22 => {
                let kind = self.num("w_1243_15", node)?;
                let on = self.read("w_1243_13", node)?;
                let on = if on.is_empty() {
                    Expr::Literal(Bool(true))
                } else {
                    self.expr(&on)?
                };
                let left = self.input("w_1243_17", node)?;
                let right = self.input("w_1243_29", node)?;
                if self.num("w_1243_11", node)? != 0 {
                    if !matches!(kind, 1 | 2) {
                        return Err("unsupported lateral join kind".into());
                    }
                    Op::Lateral(left, right, on, kind == 2)
                } else {
                    Op::Join(left, right, on, kind)
                }
            }
            23 => {
                let src = self.read("w_885_24", node)?;
                let input = if src.is_empty() {
                    Box::new(Scan {
                        ids: vec![],
                        op: Op::Single,
                    })
                } else {
                    Box::new(self.scan(&src)?)
                };
                let arrays = self.list("w_885_11", node)?;
                let columns = self.ids("w_885_20", node)?;
                if arrays.is_empty() || arrays.len() != columns.len() {
                    return Err("invalid UNNEST arity".into());
                }
                let arrays = columns
                    .into_iter()
                    .zip(arrays)
                    .map(|(col, v)| Ok((col, self.expr(&v)?)))
                    .collect::<ResultOf<_>>()?;
                let mode = self.read("w_885_17", node)?;
                let mode = if mode.is_empty() {
                    Expr::Literal(Int(1))
                } else {
                    self.expr(&mode)?
                };
                let offset = self.read("w_885_15", node)?;
                let offset = if offset.is_empty() {
                    None
                } else {
                    Some(self.column("w_922_6", &offset)?)
                };
                let condition = self.read("w_885_28", node)?;
                let predicate = if condition.is_empty() {
                    None
                } else {
                    Some(self.expr(&condition)?)
                };
                Op::Unnest {
                    input,
                    arrays,
                    mode,
                    offset,
                    predicate,
                    left: self.num("w_885_26", node)? != 0,
                }
            }
            25 => {
                let expr = self.read("w_1087_8", node)?;
                Op::Filter(self.input("w_1087_10", node)?, self.expr(&expr)?)
            }
            162 => self.pivot(node)?,
            173 => self.unpivot(node)?,
            kind @ (26 | 229) => {
                let mut keys = self.expressions("w_802_22", node)?;
                for ((_, expr), c) in keys.iter_mut().zip(self.list("w_802_18", node)?) {
                    if self.collation(&c)? {
                        let original = std::mem::replace(expr, Expr::Literal(Null));
                        *expr = Expr::CiKey(Box::new(original))
                    }
                }
                let mut flags = vec![];
                for call in self.list("w_802_26", node)? {
                    let reference = self.read("w_1215_8", &call)?;
                    let key = self.column("w_925_6", &reference)?;
                    flags.push((self.column("w_1215_12", &call)?, key));
                }
                let mut sets = vec![];
                for set in self.list("w_802_30", node)? {
                    if sets.len() >= 4096 {
                        return Err("grouping set limit exceeded".into());
                    }
                    if self.num("w_1293_23", &set)? != 94 {
                        return Err("expected expanded grouping set".into());
                    }
                    let active = self
                        .list("w_1217_9", &set)?
                        .iter()
                        .map(|col| self.column("w_925_6", col))
                        .collect::<ResultOf<BTreeSet<_>>>()?;
                    let missing = keys
                        .iter()
                        .filter_map(|(id, _)| (!active.contains(id)).then_some(*id))
                        .collect();
                    let indicators = flags
                        .iter()
                        .map(|(out, key)| (*out, i64::from(!active.contains(key))))
                        .collect();
                    sets.push(GroupingSet {
                        missing,
                        indicators,
                    });
                }
                if sets.is_empty() {
                    sets.push(GroupingSet {
                        missing: vec![],
                        indicators: flags.into_iter().map(|(out, _)| (out, 0)).collect(),
                    });
                }
                let aggregates = self.aggregates("w_802_14", node, 0)?;
                let threshold = if kind == 229 {
                    if sets.len() != 1 || !sets[0].missing.is_empty() {
                        return Err("grouping sets not supported for aggregation threshold".into());
                    }
                    Some(self.threshold(node)?)
                } else {
                    None
                };
                Op::Group {
                    threshold,
                    input: self.input("w_802_34", node)?,
                    keys,
                    aggregates,
                    sets,
                }
            }
            27 => {
                let kind = self.num("w_1387_19", node)?;
                if !(1..=6).contains(&kind) {
                    return Err("unsupported set operation".into());
                }
                let mut inputs = vec![];
                for entry in self.list("w_1387_13", node)? {
                    inputs.push((
                        *self.input("w_1385_18", &entry)?,
                        self.ids("w_1385_12", &entry)?,
                    ));
                }
                Op::Set(inputs, kind)
            }
            28 => {
                let keys = self.order("w_1305_13", node)?;
                Op::OrderBy(self.input("w_1305_9", node)?, keys)
            }
            29 => {
                let mut bound = |method, default| -> ResultOf<Expr> {
                    let expr = self.read(method, node)?;
                    if expr.is_empty() {
                        Ok(Expr::Literal(Int(default)))
                    } else {
                        self.expr(&expr)
                    }
                };
                let count = bound("w_1245_10", i64::MAX)?;
                let offset = bound("w_1245_14", 0)?;
                Op::Limit(self.input("w_1245_8", node)?, offset, count)
            }
            30 => {
                let name = string(&self.read("w_1463_8", node)?)?;
                Op::Remap(self.ctes.get(&name).ok_or("unknown CTE")?.clone())
            }
            31 => {
                let windows = self
                    .list("w_869_9", node)?
                    .iter()
                    .map(|g| self.window(g))
                    .collect::<ResultOf<_>>()?;
                Op::Window(self.input("w_869_13", node)?, windows)
            }
            36 => Op::Project(
                self.input("w_1333_13", node)?,
                self.expressions("w_1333_9", node)?,
            ),
            148 => Op::RecursiveRef,
            149 => {
                let modifier = self.read("w_1343_14", node)?;
                let depth = if modifier.is_empty() {
                    None
                } else {
                    let holder = self.read("w_1339_12", &modifier)?;
                    let column = self.column("w_922_6", &holder)?;
                    if ids.last() != Some(&column) {
                        return Err("unexpected recursion depth column".into());
                    }
                    let mut bound = |method| -> ResultOf<Option<Expr>> {
                        let expr = self.read(method, &modifier)?;
                        if expr.is_empty() {
                            Ok(None)
                        } else {
                            Ok(Some(self.expr(&expr)?))
                        }
                    };
                    Some(Box::new(RecursionDepth {
                        column,
                        lower: bound("w_1339_8")?,
                        upper: bound("w_1339_20")?,
                    }))
                };
                let distinct = match self.num("w_1343_12", node)? {
                    1 => false,
                    2 => true,
                    _ => return Err("unsupported recursive set operation".into()),
                };
                let mut item = |method| {
                    let item = self.read(method, node)?;
                    Ok::<_, String>((
                        self.input("w_1385_18", &item)?,
                        self.ids("w_1385_12", &item)?,
                    ))
                };
                Op::Recursive {
                    seed: item("w_1343_10")?,
                    step: item("w_1343_16")?,
                    depth,
                    distinct,
                }
            }
            52 => {
                for entry in self.list("w_1465_20", node)? {
                    let name = string(&self.read("w_1457_13", &entry)?)?;
                    let scan = self.input("w_1457_15", &entry)?;
                    self.ctes.insert(name, Rc::from(scan));
                }
                return self.input("w_1465_11", node).map(|s| *s);
            }
            k => return Err(format!("unsupported resolved scan {k}")),
        };
        Ok(Scan { ids, op })
    }

    fn analyze(&mut self, method: &str, sql: &str, parameters: &[Parameter]) -> ResultOf<Handle> {
        self.analyze_inner(method, sql, parameters, false)
    }
    fn analyze_inner(
        &mut self,
        method: &str,
        sql: &str,
        parameters: &[Parameter],
        conditional: bool,
    ) -> ResultOf<Handle> {
        if sql.len() > 1 << 20 {
            return Err("SQL text exceeds 1 MiB".into());
        }
        let lowered;
        let sql = if method == "w_0_2" && pipeline::may_rewrite(sql) {
            lowered = self.expand_pipe_targets(sql)?;
            lowered.as_str()
        } else {
            sql
        };
        let graph_sql;
        let sql = if !self.graphs.is_empty()
            && method == "w_0_2"
            && sql.to_ascii_lowercase().contains("graph")
        {
            graph_sql = self.expand_graph(sql)?;
            graph_sql.as_str()
        } else {
            sql
        };
        let expansion;
        let sql = if self.templates.is_empty()
            && self.table_templates.is_empty()
            && !tvfs::contains_builtin(sql)
        {
            sql
        } else {
            expansion = self.expand_templates(sql, method == "w_0_0")?;
            expansion.as_str()
        };
        // ValueProto serialization in the guest rejects non-null VARIANTs.
        // Preserve their CAST nodes so native execution sees the typed value.
        let fold = !sql
            .as_bytes()
            .windows(7)
            .any(|s| s.eq_ignore_ascii_case(b"variant"));
        self.read(
            "w_611_73",
            &argument(encode(10, &self.options), u64::from(fold)),
        )?;
        let mut options = encode(10, &self.options);
        // The guest stores positional and named declarations separately.
        for op in ["w_611_21", "w_611_22"] {
            self.read(op, &options)?;
        }
        self.named.clear();
        let named = parameters.first().is_none_or(|p| p.name.is_some());
        options.extend([16, if named { 1 } else { 2 }]);
        self.read("w_611_77", &options)?;
        for (i, p) in parameters.iter().enumerate() {
            if p.name.is_some() != named {
                return Err("cannot mix named and positional parameters".into());
            }
            p.ty.validate(0)?;
            if !p.ty.accepts(&p.value) {
                return Err(format!("parameter {} type mismatch", i + 1));
            }
            let ty = catalog_type(&mut self.vm, &self.factory, &self.messages, p.ty)?;
            dynamic::validate_message(&self.descriptors, p.ty, &p.value)?;
            let mut req = encode(10, &self.options);
            if let Some(name) = &p.name {
                if name.is_empty() || self.named.insert(name.to_ascii_lowercase(), i).is_some() {
                    return Err("empty or duplicate parameter".into());
                }
                req.extend(encode(18, name.as_bytes()));
                req.extend(encode(26, take_field(10, &ty)?.0));
                self.read("w_611_4", &req)?;
            } else {
                req.extend(encode(18, take_field(10, &ty)?.0));
                self.read("w_611_3", &req)?;
            }
        }
        let mut request = encode(10, sql.as_bytes());
        request.extend(encode(18, &self.options));
        request.extend(encode(26, &self.catalog));
        request.extend(encode(34, &self.factory));
        let response = if conditional {
            let language = self.read("w_611_47", &encode(10, &self.options))?;
            let result = with_conditional_evaluation(&mut self.vm, &language, |vm| {
                register(vm, method, &request)
            })?;
            // A pinned upstream limitation rejects deferred analytical calls.
            // Ordinary analytical queries retain their previous eager error
            // behavior; this is not support for deferred window errors.
            match result {
                Err(message)
                    if message.starts_with(
                        "Analytic functions in side effect scopes are not yet implemented",
                    ) =>
                {
                    register(&mut self.vm, method, &request)?
                }
                other => other?,
            }
        } else {
            // Force the ordinary mode even if a previous query failed to
            // restore its language options. Refuse analysis if this reset fails.
            let language = self.read("w_611_47", &encode(10, &self.options))?;
            register(
                &mut self.vm,
                "w_742_4",
                &argument(language, CONDITIONAL_EVALUATION),
            )?;
            register(&mut self.vm, method, &request)?
        };
        Ok(encode(10, take_field(18, &response)?.0))
    }

    pub(super) fn expression(&mut self, expr: &str, parameters: &[Parameter]) -> ResultOf<Expr> {
        let owner = self.analyze("w_0_0", expr, parameters)?;
        let result = self
            .read("w_615_7", &owner)
            .and_then(|node| self.expr(&node));
        self.ctes.clear();
        self.read("w_615_12", &owner)?;
        result
    }

    pub(super) fn prepare(
        &mut self,
        sql: &str,
        tables: &[Table],
        parameters: &[Parameter],
    ) -> ResultOf<Query> {
        self.prepare_query(sql, tables, parameters, None)
    }
    fn prepare_query(
        &mut self,
        sql: &str,
        tables: &[Table],
        parameters: &[Parameter],
        mut fields: Option<&mut Vec<(String, Type)>>,
    ) -> ResultOf<Query> {
        let owner = self.analyze_inner("w_0_2", sql, parameters, true)?;
        let query = (|| {
            let stmt = self.read("w_615_9", &owner)?;
            let (input, output) = self.pipeline_statement(&stmt, fields.as_deref_mut())?;
            let schema = tables
                .iter()
                .map(|t| (t.name.clone(), t.columns.clone()))
                .collect();
            Ok(Query {
                parameters: parameters.to_vec(),
                schema,
                output,
                input,
            })
        })();
        self.ctes.clear();
        self.read("w_615_12", &owner)?;
        query
    }
}
// Re-read signatures from the pinned guest, independent of dispatch tables.
#[cfg(test)]
fn catalog_inventory() -> ResultOf<(usize, Vec<(String, String)>)> {
    let mut a = Analyzer::new(&[], &[])?;
    let mut entries = Vec::new();
    let functions = a.list("w_1482_115", &encode(10, &a.catalog))?;
    for function in &functions {
        let name = string(&a.read("w_700_31", function)?)?;
        for sig in a.list("w_700_57", function)? {
            let signature = string(&a.read("w_708_8", &sig)?)?;
            entries.push((name.clone(), signature.replace(['\n', '\r', '\t'], " ")));
        }
    }
    Ok((functions.len(), entries))
}

#[cfg(test)]
fn check_builtin_inventory(functions: usize, entries: Vec<(String, String)>, documentation: &str) {
    use std::collections::BTreeSet;

    assert_eq!((functions, entries.len()), (626, 1221));
    let unique: BTreeSet<_> = entries.into_iter().collect();
    assert_eq!(unique.len(), 1174, "distinct name and signature pairs");
    let guest: BTreeSet<_> = unique.iter().map(|(name, _)| name.as_str()).collect();
    let mut documented = BTreeSet::new();
    for (title, count) in [
        ("Native expression, aggregate and analytic dispatch", 450),
        ("Resolved by the guest or a dedicated plan node", 46),
        ("Private aggregation and internal catalog entries", 30),
        (
            "Native geography and S2 dispatch with partial signature coverage",
            74,
        ),
    ] {
        let heading = format!("{title} ({count})");
        let listed = documentation
            .split("\n## ")
            .skip(1)
            .filter_map(|section| section.split_once('\n'))
            .find_map(|(name, body)| (name.trim_end() == heading).then_some(body))
            .unwrap_or_else(|| panic!("missing GoogleSQL function section: {heading}"));
        let names: Vec<_> = listed
            .lines()
            .filter(|line| line.starts_with('`'))
            .flat_map(|line| line.split('`').skip(1).step_by(2))
            .collect();
        assert_eq!(names.len(), count, "documented name count for {title}");
        for name in names {
            assert!(documented.insert(name), "duplicate documented name: {name}");
        }
    }
    let missing: Vec<_> = guest.difference(&documented).collect();
    let extra: Vec<_> = documented.difference(&guest).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing from docs: {missing:?}; absent from guest: {extra:?}"
    );
}

#[test]
fn builtin_inventory_matches_documentation() -> ResultOf<()> {
    let (functions, entries) = catalog_inventory()?;
    check_builtin_inventory(functions, entries, include_str!("builtin_inventory.md"));
    Ok(())
}

#[test]
#[ignore = "print the pinned guest function inventory"]
fn builtin_inventory() -> ResultOf<()> {
    let (functions, mut entries) = catalog_inventory()?;
    entries.sort_unstable();
    println!("{functions} functions, {} signatures", entries.len());
    for (name, signature) in &entries {
        println!("{name}\t{signature}");
    }
    assert_eq!((functions, entries.len()), (626, 1221));
    Ok(())
}

#[test]
fn quantifiers_lists_and_arrays() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT 2=ANY(1,2,NULL), 3<>ALL(1,2,NULL), 3>ALL UNNEST([1,2]), 3=SOME UNNEST(ARRAY<INT64>[]), 3>=ALL UNNEST(ARRAY<INT64>[]), 3<ANY(SELECT x FROM UNNEST([2,4]) x)")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Null,
            Bool(true),
            Bool(false),
            Bool(true),
            Bool(true)
        ]]
    );
    Ok(())
}
#[test]
fn quantifiers_patterns_and_nulls() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT 'abc' LIKE ANY ('d%','a%'), 'abc' NOT LIKE ALL ('a%','d%'), 'abc' NOT LIKE SOME ('a%','d%'), 'abc' LIKE ALL(SELECT p FROM UNNEST(['a%',NULL]) p), b'abc' LIKE ANY UNNEST([b'a%',b'b%'])")?;
    assert_eq!(
        r.rows,
        [vec![Bool(true), Bool(false), Bool(true), Null, Bool(true)]]
    );
    Ok(())
}
#[test]
fn quantifiers_typeof() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT TYPEOF(1),TYPEOF(1.2),TYPEOF(STRUCT(1 AS n)),TYPEOF([TRUE]),TYPEOF(CAST(NULL AS STRING))")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("INT64".into()),
            Text("DOUBLE".into()),
            Text("STRUCT<n INT64>".into()),
            Text("ARRAY<BOOL>".into()),
            Text("STRING".into())
        ]]
    );
    Ok(())
}
