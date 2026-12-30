//! Bind SQL table templates and catalog TVFs from guest parser spans.
//! Expressions remain SQL text until the guest reanalyzes the expansion.
use super::*;
use graph::{Node, quote};

pub(super) fn contains_builtin(sql: &str) -> bool {
    let lower = sql.to_ascii_lowercase();
    [
        "lookuptable",
        "vector_search",
        "kmeans",
        "range_sessionize",
        "tumble",
        "hop",
        "gap_fill",
    ]
    .iter()
    .any(|n| lower.contains(n))
}
pub(super) struct TableTemplate {
    formals: Vec<(String, String)>,
    inputs: BTreeMap<String, Vec<(String, String)>>,
    defaults: BTreeMap<String, String>,
    result: Vec<(String, String)>,
    body: String,
    references: Vec<(std::ops::Range<usize>, String)>,
}
struct Call<'a> {
    positional: Vec<&'a Node<'a>>,
    named: BTreeMap<String, &'a Node<'a>>,
}
impl<'a> Call<'a> {
    fn parse(node: &'a Node<'a>) -> ResultOf<Self> {
        let mut call = Self {
            positional: vec![],
            named: BTreeMap::new(),
        };
        for n in node.children.iter().filter(|v| v.kind == "TVFArgument") {
            let arg = n.children.first().ok_or("missing TVF argument")?;
            if arg.kind == "NamedArgument" {
                let name = arg.key()?.to_ascii_lowercase();
                let value = arg.children.get(1).ok_or("missing named TVF argument")?;
                if call.named.insert(name, value).is_some() {
                    return Err("duplicate TVF argument".into());
                }
            } else if call.named.is_empty() {
                call.positional.push(arg)
            } else {
                return Err("positional TVF argument after named argument".into());
            }
        }
        Ok(call)
    }
    fn get(&mut self, i: usize, name: &str) -> Option<&'a Node<'a>> {
        self.positional
            .get(i)
            .copied()
            .or_else(|| self.named.remove(&name.to_ascii_lowercase()))
    }
    fn finish(&self, n: usize) -> ResultOf<()> {
        if self.positional.len() > n || !self.named.is_empty() {
            return Err("unexpected TVF argument".into());
        }
        Ok(())
    }
}
fn relation(node: &Node) -> ResultOf<String> {
    match node.kind.as_str() {
        "ExpressionSubquery" => Ok(node.get("Query")?.span.to_string()),
        "TableClause" => Ok(format!(
            "SELECT * FROM {}",
            node.children.first().ok_or("missing TABLE argument")?.span
        )),
        _ => Err("expected TABLE or query argument".into()),
    }
}
fn constant(node: &Node) -> ResultOf<String> {
    let text = node.span.as_bytes();
    if node.kind != "StringLiteral"
        || text.len() < 2
        || !matches!(text[0], b'\'' | b'"')
        || text.last() != text.first()
    {
        return Err("expected quoted TVF identifier".into());
    }
    let value = &node.span[1..text.len() - 1];
    if value.is_empty() || value.contains(['\\', '\'', '"']) {
        return Err("invalid TVF identifier".into());
    }
    Ok(value.into())
}
fn schema(n: &Node) -> ResultOf<Vec<(String, String)>> {
    n.children
        .iter()
        .filter(|c| c.kind == "TVFSchemaColumn")
        .map(|c| {
            Ok((
                c.key()?,
                c.children
                    .get(1)
                    .ok_or("missing TVF column type")?
                    .span
                    .to_string(),
            ))
        })
        .collect()
}
fn project(body: String, fields: &[(String, String)]) -> String {
    if fields.is_empty() {
        return body;
    }
    let columns = fields
        .iter()
        .map(|(name, ty)| {
            let name = quote(name);
            format!("CAST({name} AS {ty}) AS {name}")
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("SELECT {columns} FROM ({body})")
}
impl Analyzer {
    pub(super) fn register_table_template(&mut self, name: &str, sql: &str) -> ResultOf<()> {
        let root = self.parse_script(sql, |a, list| a.graph_node(sql, list, 0))?;
        let stmt = root.get("CreateTableFunctionStatement")?;
        let params = stmt.get("FunctionDeclaration")?.get("FunctionParameters")?;
        let mut formals = vec![];
        let mut inputs = BTreeMap::new();
        let mut defaults = BTreeMap::new();
        for param in &params.children {
            let kind = param
                .children
                .get(1)
                .ok_or("missing table function parameter type")?;
            if kind.kind == "TVFSchema" {
                inputs.insert(param.key()?, schema(kind)?);
            }
            if let Some(v) = param.children.get(2) {
                defaults.insert(param.key()?, v.span.into());
            }
            formals.push((param.key()?, kind.span.to_string()));
        }
        let result = stmt
            .find("TVFSchema")
            .map(schema)
            .transpose()?
            .unwrap_or_default();
        let query = stmt.get("Query")?;
        let mut references = vec![];
        let mut pending = vec![query];
        while let Some(n) = pending.pop() {
            if n.kind == "PathExpression" {
                let first = n.get("Identifier")?;
                if let Some((name, _)) = formals.iter().find(|(k, ty)| {
                    k.eq_ignore_ascii_case(&first.id)
                        && !ty.eq_ignore_ascii_case("ANY TABLE")
                        && !ty.to_ascii_uppercase().starts_with("TABLE")
                }) {
                    let start = first.span.as_ptr() as usize - query.span.as_ptr() as usize;
                    references.push((start..start + first.span.len(), name.clone()))
                }
            } else {
                pending.extend(n.children.iter().skip(usize::from(matches!(
                    n.kind.as_str(),
                    "FunctionCall" | "TVF"
                ))));
            }
        }
        references.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        self.table_templates.insert(
            name.to_ascii_lowercase(),
            TableTemplate {
                formals,
                inputs,
                defaults,
                result,
                body: query.span.into(),
                references,
            },
        );
        Ok(())
    }
    pub(super) fn expand_tvf(&mut self, sql: &str, handle: &[u8]) -> ResultOf<Option<String>> {
        let node = self.graph_node(sql, handle, 0)?;
        let path = node.get("PathExpression")?.ids();
        let [name] = path.as_slice() else {
            return Ok(None);
        };
        let name = name.to_ascii_lowercase();
        let mut call = Call::parse(&node)?;
        let body = match name.as_str() {
            "lookuptable" => {
                let table = constant(call.get(0, "table_name").ok_or("missing table name")?)?;
                call.finish(1)?;
                format!("SELECT * FROM {}", quote(&table))
            }
            "kmeans" => {
                let data = relation(call.get(0, "points").ok_or("missing KMEANS table")?)?;
                let col = constant(
                    call.get(1, "vectors_column")
                        .ok_or("missing KMEANS vector column")?,
                )?;
                let count = call.get(2, "k").map_or("10", |n| n.span);
                let options = call.get(3, "options");
                call.finish(4)?;
                self.enable_kmeans()?;
                let alias = node
                    .find("Alias")
                    .map_or_else(String::new, |a| format!(" {}", a.span));
                return Ok(Some(format!(
                    "{}{alias}",
                    cluster::call(&data, &col, count, options)?
                )));
            }
            "vector_search" => vector_search(call)?,
            "range_sessionize" => sessionize(call)?,
            "gap_fill" => self.gap_fill(call)?,
            "tumble" | "hop" => time_windows(call, name == "hop")?,
            _ => {
                let Some(template) = self.table_templates.get(&name) else {
                    return Ok(None);
                };
                template.expand(call)?
            }
        };
        let alias = node
            .find("Alias")
            .map_or_else(String::new, |a| format!(" {}", a.span));
        Ok(Some(format!("({body}){alias}")))
    }
}
impl TableTemplate {
    fn expand(&self, mut call: Call) -> ResultOf<String> {
        let mut ctes = vec![];
        let mut args = vec![];
        for (i, (name, ty)) in self.formals.iter().enumerate() {
            let arg = call.get(i, name);
            let qname = quote(name);
            let tag = ty
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_uppercase();
            if tag == "ANY TABLE" || tag.starts_with("TABLE") {
                let source = relation(arg.ok_or("missing table function argument")?)?;
                let input = match self.inputs.get(name) {
                    Some(cols) => project(source, cols),
                    None => source,
                };
                ctes.push(format!("{qname} AS ({input})"));
            } else {
                let expr = arg
                    .map(|n| n.span)
                    .or_else(|| self.defaults.get(name).map(String::as_str))
                    .ok_or("missing table function argument")?;
                let value = if tag == "ANY TYPE" {
                    format!("({expr})")
                } else {
                    format!("CAST(({expr}) AS {ty})")
                };
                args.push(format!("{value} AS {qname}"));
            }
        }
        call.finish(self.formals.len())?;
        let mut body = self.body.clone();
        if !args.is_empty() {
            ctes.push(format!("__igata_tvf_values AS (SELECT {})", args.join(",")));
            for (range, name) in &self.references {
                let replacement = format!("(SELECT {} FROM __igata_tvf_values)", quote(name));
                if body.len() + replacement.len() > 1 << 20 {
                    return Err("table template expansion limit".into());
                }
                body.replace_range(range.clone(), &replacement);
            }
        }
        let body = project(body, &self.result);
        Ok(format!("WITH {} SELECT * FROM ({body})", ctes.join(",")))
    }
}
fn vector_search(mut call: Call) -> ResultOf<String> {
    let base = relation(call.get(0, "base_table").ok_or("missing vector table")?)?;
    let column = constant(
        call.get(1, "column_to_search")
            .ok_or("missing vector column")?,
    )?;
    let metric = call
        .named
        .remove("distance_type")
        .map(constant)
        .transpose()?
        .unwrap_or_else(|| "EUCLIDEAN".into());
    let function = match metric.to_ascii_uppercase().as_str() {
        "EUCLIDEAN" => "EUCLIDEAN_DISTANCE",
        "COSINE" => "COSINE_DISTANCE",
        "DOT_PRODUCT" => "-DOT_PRODUCT",
        _ => return Err("unsupported vector distance".into()),
    };
    let top = call.named.remove("top_k").map_or("10", |n| n.span);
    let filter = call
        .named
        .remove("max_distance")
        .map_or_else(String::new, |n| format!("WHERE distance<=({})", n.span));
    let (query, key, fields, partition) = if let Some(value) = call.named.remove("query_value") {
        (String::new(), format!("({})", value.span), "", "")
    } else {
        let relation = relation(call.get(2, "query_table").ok_or("missing vector query")?)?;
        let query_column = call
            .get(3, "query_column_to_search")
            .map(constant)
            .transpose()?
            .unwrap_or_else(|| column.clone());
        (
            format!(
                " CROSS JOIN (SELECT q AS query,ROW_NUMBER() OVER() AS __number FROM ({relation}) AS q)"
            ),
            format!("query.{}", quote(&query_column)),
            "query,__number,",
            "PARTITION BY __number ",
        )
    };
    call.finish(if query.is_empty() { 2 } else { 4 })?;
    let result = if query.is_empty() {
        "base,distance"
    } else {
        "query,base,distance"
    };
    let candidates = format!(
        "SELECT {fields}b AS base,{function}(b.{},{key}) AS distance FROM ({base}) AS b{query}",
        quote(&column)
    );
    Ok(format!(
        "SELECT {result} FROM (SELECT *,ROW_NUMBER() OVER ({partition}ORDER BY distance) AS __rank FROM ({candidates}) {filter}) WHERE ({top})<0 OR __rank<=({top})"
    ))
}

#[test]
fn template_table_parameters_and_alias() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE items(id INT64); INSERT items VALUES(3),(1);
       CREATE TEMP TABLE FUNCTION bump(src ANY TABLE,step ANY TYPE) AS (SELECT id+step AS value FROM src);")?;
    let r = db.query("SELECT b.value FROM bump(TABLE items,step=>5) AS b ORDER BY b.value")?;
    assert_eq!(r.rows, [vec![Int(6)], vec![Int(8)]]);
    let r = db.query("SELECT value FROM bump((SELECT 4 AS id),0.5)")?;
    assert_eq!(r.rows, [vec![number(4.5)?]]);
    let r = db.query("SELECT id FROM LookupTable('items') ORDER BY id")?;
    assert_eq!(r.rows, [vec![Int(1)], vec![Int(3)]]);
    Ok(())
}
#[test]
fn template_table_scalar_and_result() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute(
        "CREATE TABLE FUNCTION one(i ANY TYPE,n INT64) RETURNS TABLE<v INT64> AS (SELECT i+n AS v)",
    )?;
    assert_eq!(
        db.query("SELECT * FROM one(n=>4,i=>2)")?.rows,
        [vec![Int(6)]]
    );
    assert!(db.query("SELECT * FROM one(1)").is_err());
    Ok(())
}
#[test]
fn tvf_vector_search() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE items(id INT64,v ARRAY<DOUBLE>); INSERT items VALUES(1,[1.0,0.0]),(2,[0.0,1.0]),(3,[1.0,1.0]);")?;
    let r=db.query("SELECT base.id,distance FROM VECTOR_SEARCH(TABLE items,'v',query_value=>[1.0,0.0],top_k=>1)")?;
    assert_eq!(r.rows, [vec![Int(1), number(0.)?]]);
    let r=db.query("SELECT query.id,base.id FROM VECTOR_SEARCH(TABLE items,'v',(SELECT 1 AS id,[0.0,1.0] AS v UNION ALL SELECT 2,[1.0,0.0]),top_k=>1,distance_type=>'COSINE') ORDER BY query.id")?;
    assert_eq!(r.rows, [vec![Int(1), Int(2)], vec![Int(2), Int(1)]]);
    Ok(())
}

// Compare each lower bound with the greatest preceding upper bound.
// LAG alone would split a range nested inside an earlier, longer interval.
fn sessionize(mut call: Call) -> ResultOf<String> {
    let data = relation(call.get(0, "table").ok_or("missing session table")?)?;
    let range = quote(&constant(
        call.get(1, "range_column").ok_or("missing range column")?,
    )?);
    let partitions = call
        .get(2, "partitioning_columns")
        .ok_or("missing partitioning columns")?;
    if partitions.kind != "ArrayConstructor" {
        return Err("expected partition column array".into());
    }
    let mut keys = vec![];
    for key in &partitions.children {
        if key.kind == "ArrayType" {
            continue;
        }
        keys.push(format!("__record.{}", quote(&constant(key)?)));
    }
    let option = call
        .get(3, "sessionize_option")
        .map(constant)
        .transpose()?
        .unwrap_or_else(|| "MEETS".into());
    call.finish(4)?;
    let compare = match option.to_ascii_uppercase().as_str() {
        "MEETS" => ">",
        "OVERLAPS" => ">=",
        _ => return Err("invalid sessionize option".into()),
    };
    let partition = if keys.is_empty() {
        String::new()
    } else {
        format!("PARTITION BY {} ", keys.join(","))
    };
    let order = format!("{partition}ORDER BY __lo, __row_id");
    let before = format!("({order} ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING)");
    keys.push("__session".into());
    let window = format!("(PARTITION BY {})", keys.join(","));
    Ok(format!("WITH intervals AS (
      SELECT t AS __record,RANGE_START(t.{range}) AS __lo,RANGE_END(t.{range}) AS __hi,ROW_NUMBER() OVER() AS __row_id FROM ({data}) AS t
    ), previous AS (
      SELECT *, MAX(__hi) OVER {before} AS __prev, COUNTIF(__hi IS NULL) OVER {before} AS __open FROM intervals
    ), grouped AS (
      SELECT *, SUM(IF(__open=0 AND __lo {compare} __prev,1,0)) OVER ({order} ROWS UNBOUNDED PRECEDING) AS __session FROM previous
    )
    SELECT __record.*, RANGE(
      IF(COUNTIF(__lo IS NULL) OVER {window}>0,NULL,MIN(__lo) OVER {window}),
      IF(COUNTIF(__hi IS NULL) OVER {window}>0,NULL,MAX(__hi) OVER {window})
    ) AS session_range FROM grouped"))
}
fn time_windows(mut call: Call, hop: bool) -> ResultOf<String> {
    let relation = relation(call.get(0, "input").ok_or("missing time-window input")?)?;
    let descriptor = call
        .get(1, "time_column")
        .ok_or("missing time descriptor")?;
    let col = if descriptor.kind == "Descriptor" {
        let columns = descriptor.all("DescriptorColumn");
        let [column] = &columns[..] else {
            return Err("expected one time column".into());
        };
        quote(&column.key()?)
    } else {
        quote(&constant(descriptor)?)
    };
    let stride = call
        .get(2, if hop { "slide" } else { "size" })
        .ok_or("missing time window interval")?
        .span;
    let size = if hop {
        call.get(3, "size").ok_or("missing time window size")?.span
    } else {
        stride
    };
    call.finish(if hop { 4 } else { 3 })?;
    if !hop {
        return Ok(format!(
            "SELECT t.*, TIMESTAMP_BUCKET(t.{col},{size}) AS window_start,TIMESTAMP_BUCKET(t.{col},{size})+({size}) AS window_end FROM ({relation}) AS t"
        ));
    }
    Ok(format!(
        "SELECT t.*,w AS window_start,w+({size}) AS window_end FROM ({relation}) AS t CROSS JOIN UNNEST(GENERATE_TIMESTAMP_ARRAY(TIMESTAMP_BUCKET(t.{col}-({size}),{stride})+({stride}),t.{col},{stride})) AS w"
    ))
}
#[test]
fn tvf_range_session_partition_modes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE spans(id INT64,r RANGE<DATE>);
       INSERT spans VALUES(1,RANGE<DATE> '[2020-01-01, 2020-01-06)'),(1,RANGE<DATE> '[2020-01-02, 2020-01-03)'),(1,RANGE<DATE> '[2020-01-06, 2020-01-08)'),(2,RANGE<DATE> '[2020-01-01, 2020-01-02)');")?;
    let r=db.query("SELECT id, STRING(RANGE_END(session_range)) FROM RANGE_SESSIONIZE(TABLE spans, 'r', ['id']) ORDER BY id")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(1), Text("2020-01-08".into())],
            vec![Int(1), Text("2020-01-08".into())],
            vec![Int(1), Text("2020-01-08".into())],
            vec![Int(2), Text("2020-01-02".into())]
        ]
    );
    let r=db.query("SELECT COUNT(*) FROM RANGE_SESSIONIZE(TABLE spans,'r',['id'],'OVERLAPS') WHERE RANGE_END(session_range)=DATE '2020-01-06'")?;
    assert_eq!(r.rows, [vec![Int(2)]]);
    Ok(())
}
#[test]
fn tvf_time_windows_and_constant_frames() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE events(ts TIMESTAMP);INSERT events VALUES(TIMESTAMP '1970-01-01 00:17:00+00');")?;
    let r=db.query("SELECT UNIX_SECONDS(window_start),UNIX_SECONDS(window_end) FROM TUMBLE(TABLE events, DESCRIPTOR(ts), INTERVAL 10 MINUTE)")?;
    assert_eq!(r.rows, [vec![Int(600), Int(1200)]]);
    let r=db.query("SELECT UNIX_SECONDS(window_start) AS n FROM HOP(TABLE events,DESCRIPTOR(ts),INTERVAL 5 MINUTE,INTERVAL 10 MINUTE) ORDER BY n")?;
    assert_eq!(r.rows, [vec![Int(600)], vec![Int(900)]]);
    let r=db.query("SELECT SUM(x) OVER (ORDER BY x ROWS BETWEEN (2-1) PRECEDING AND CURRENT ROW) FROM UNNEST([1,2,3]) x")?;
    assert_eq!(r.rows, [vec![Int(1)], vec![Int(3)], vec![Int(5)]]);
    Ok(())
}

impl Analyzer {
    fn gap_fill(&self, mut call: Call) -> ResultOf<String> {
        let input = call.get(0, "table").ok_or("missing GAP_FILL input")?;
        let data = relation(input)?;
        let metadata = input
            .find("PathExpression")
            .and_then(|n| self.tvf_columns.get(&n.span.to_ascii_lowercase()));
        let ts_name = constant(call.get(1, "ts_column").ok_or("missing time column")?)?;
        let ts = quote(&ts_name);
        let bucket = match metadata
            .and_then(|cols| cols.iter().find(|(n, _)| n.eq_ignore_ascii_case(&ts_name)))
            .map(|(_, t)| *t)
        {
            Some(Type::Date) => "DATE_BUCKET",
            Some(Type::DateTime) => "DATETIME_BUCKET",
            _ => "TIMESTAMP_BUCKET",
        };
        let step = call
            .get(2, "bucket_width")
            .ok_or("missing bucket width")?
            .span;
        let origin = call
            .named
            .remove("origin")
            .map_or_else(String::new, |n| format!(",{}", n.span));
        let ignore = match call.named.remove("ignore_null_values") {
            None => true,
            Some(n) if n.span.eq_ignore_ascii_case("true") => true,
            Some(n) if n.span.eq_ignore_ascii_case("false") => false,
            _ => return Err("expected constant ignore_null_values".into()),
        };
        let mut keys = vec![];
        let mut values = vec![];
        if let Some(partition) = call.named.remove("partitioning_columns") {
            if partition.kind != "ArrayConstructor" {
                return Err("expected partition column array".into());
            }
            for key in &partition.children {
                if key.kind != "ArrayType" {
                    keys.push(quote(&constant(key)?))
                }
            }
        }
        if let Some(columns) = call.named.remove("value_columns") {
            if columns.kind != "ArrayConstructor" {
                return Err("expected array of value columns".into());
            }
            for item in &columns.children {
                if item.kind == "ArrayType" {
                    continue;
                }
                let [col, mode] = &item.children[..] else {
                    return Err("expected value column and method".into());
                };
                let name = constant(col)?;
                let ty = metadata
                    .and_then(|cols| cols.iter().find(|(c, _)| c.eq_ignore_ascii_case(&name)))
                    .map(|(_, ty)| *ty);
                values.push((quote(&name), constant(mode)?.to_ascii_lowercase(), ty));
            }
        }
        call.finish(3)?;
        let mut select = keys.clone();
        select.push(format!("__stamp AS {ts}"));
        let key_list = keys.join(",");
        let partition = if key_list.is_empty() {
            String::new()
        } else {
            format!("PARTITION BY {key_list} ")
        };
        let group = if key_list.is_empty() {
            String::new()
        } else {
            format!("GROUP BY {key_list}")
        };
        let prefix = if key_list.is_empty() {
            String::new()
        } else {
            format!("{key_list},")
        };
        let join = keys
            .iter()
            .map(|k| format!(" AND g.{k} IS NOT DISTINCT FROM d.{k}"))
            .collect::<String>();
        let mut projections = keys
            .iter()
            .map(|k| format!("g.{k} AS {k}"))
            .collect::<Vec<_>>();
        projections.push("g.__stamp".into());
        projections.push("d.__slot IS NOT NULL AS __found".into());
        let mut windows = vec!["*".to_string()];
        for (i, (col, method, ty)) in values.into_iter().enumerate() {
            projections.push(format!("d.{col} AS __v{i}"));
            if method == "null" {
                select.push(format!("__v{i} AS {col}"));
                continue;
            }
            let present = if ignore {
                format!("__v{i} IS NOT NULL")
            } else {
                "__found".to_string()
            };
            let sample = format!("IF({present},STRUCT(__v{i} AS val,__idx AS pos),NULL)");
            windows.push(format!("LAST_VALUE({sample} IGNORE NULLS) OVER ({partition}ORDER BY __stamp ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) AS __l{i}"));
            match method.as_str() {
                "locf" => select.push(format!("__l{i}.val AS {col}")),
                "linear" => {
                    windows.push(format!("FIRST_VALUE({sample} IGNORE NULLS) OVER ({partition}ORDER BY __stamp ROWS BETWEEN CURRENT ROW AND UNBOUNDED FOLLOWING) AS __r{i}"));
                    let scalar = match ty {
                        Some(Type::Numeric) => "NUMERIC",
                        Some(Type::BigNumeric) => "BIGNUMERIC",
                        Some(Type::Int64 | Type::Int32 | Type::Uint32 | Type::Uint64) => {
                            "BIGNUMERIC"
                        }
                        _ => "DOUBLE",
                    };
                    let interpolation = format!(
                        "CAST(__l{i}.val AS {scalar})+(CAST(__r{i}.val AS {scalar})-CAST(__l{i}.val AS {scalar}))*(__idx-__l{i}.pos)/(__r{i}.pos-__l{i}.pos)"
                    );
                    let target = match ty {
                        Some(Type::Int64) => "INT64",
                        Some(Type::Int32) => "INT32",
                        Some(Type::Uint32) => "UINT32",
                        Some(Type::Uint64) => "UINT64",
                        Some(Type::Float32) => "FLOAT",
                        _ => scalar,
                    };
                    select.push(format!(
                        "IF({present},__v{i},CAST(({interpolation}) AS {target})) AS {col}"
                    ));
                }
                _ => return Err("unknown GAP_FILL method".into()),
            }
        }
        Ok(format!("WITH source_data AS (
            SELECT *, {bucket}({ts},{step}{origin}) AS __slot FROM ({data}) WHERE {ts} IS NOT NULL
        ), span_data AS (
            SELECT {prefix} MIN(__slot) AS __lo, MAX(__slot) AS __hi FROM source_data {group}
        ), grid AS (
            SELECT {prefix} stamp AS __stamp FROM span_data CROSS JOIN UNNEST(
                IF(__lo=__hi,[__lo], ARRAY_CONCAT(ARRAY(SELECT RANGE_START(part) FROM UNNEST(GENERATE_RANGE_ARRAY(RANGE(__lo,__hi),{step})) part),[__hi]))
            ) stamp WHERE __lo IS NOT NULL
        ), aligned AS (
            SELECT {} FROM grid g LEFT JOIN source_data d ON g.__stamp=d.__slot{join}
        ), numbered AS (
            SELECT *, ROW_NUMBER() OVER ({partition}ORDER BY __stamp) AS __idx FROM aligned
        ), filled AS (
            SELECT {} FROM numbered
        ) SELECT {} FROM filled",projections.join(","),windows.join(","),select.join(",")))
    }
}
#[test]
fn tvf_gap_fill_partitioned_time_series() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE samples(sensor INT64,ts TIMESTAMP,v INT64,status STRING);
       INSERT samples VALUES(1,TIMESTAMP_SECONDS(0),10,'on'),(1,TIMESTAMP_SECONDS(120),20,'off'),(2,TIMESTAMP_SECONDS(60),100,'off');")?;
    let r=db.query("SELECT sensor,UNIX_SECONDS(ts),v,status FROM GAP_FILL(TABLE samples,ts_column=>'ts',bucket_width=>INTERVAL 1 MINUTE,partitioning_columns=>['sensor'],value_columns=>[('v','linear'),('status','locf')]) ORDER BY sensor,ts")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(1), Int(0), Int(10), Text("on".into())],
            vec![Int(1), Int(60), Int(15), Text("on".into())],
            vec![Int(1), Int(120), Int(20), Text("off".into())],
            vec![Int(2), Int(60), Int(100), Text("off".into())]
        ]
    );
    Ok(())
}

#[test]
fn tvf_gap_fill_calendar_grids() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE dates(d DATE,v INT64);INSERT dates VALUES(DATE '2024-02-28',5),(DATE '2024-03-01',9);
 CREATE TABLE times(t DATETIME,v STRING);INSERT times VALUES(DATETIME '2024-01-01 23:00:00','a'),(DATETIME '2024-01-02 01:00:00','b')")?;
    let r=db.query("SELECT v FROM GAP_FILL(TABLE dates,ts_column=>'d',bucket_width=>INTERVAL 1 DAY,value_columns=>[('v','linear')]) ORDER BY d")?;
    assert_eq!(r.rows, [vec![Int(5)], vec![Int(7)], vec![Int(9)]]);
    let r=db.query("SELECT v FROM GAP_FILL(TABLE times,ts_column=>'t',bucket_width=>INTERVAL 1 HOUR,value_columns=>[('v','locf')]) ORDER BY t")?;
    assert_eq!(
        r.rows,
        [
            vec![Text("a".into())],
            vec![Text("a".into())],
            vec![Text("b".into())]
        ]
    );
    Ok(())
}
#[test]
fn tvf_mixed_schema_and_generic_scalar() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE FUNCTION convert_values(src TABLE<id INT64>, delta ANY TYPE) AS (SELECT *,id+delta AS next_id FROM src)")?;
    let r = db.query("SELECT * FROM convert_values((SELECT 7 AS id, 9 AS extra),5)")?;
    assert_eq!(r.rows, [vec![Int(7), Int(12)]]);
    Ok(())
}

#[test]
fn tvf_vector_search_positional_column() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE pts(v ARRAY<DOUBLE>); INSERT pts VALUES([0.0]),([1.0]),([2.0]);")?;
    let r=db.query("SELECT distance FROM VECTOR_SEARCH(TABLE pts,'v',(SELECT [0.0] AS x),'x',top_k=>-1,max_distance=>1.0) ORDER BY distance")?;
    assert_eq!(r.rows, [vec![ieee(0.)], vec![ieee(1.)]]);
    Ok(())
}
