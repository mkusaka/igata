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
    ]
    .iter()
    .any(|n| lower.contains(n))
}
pub(super) struct TableTemplate {
    formals: Vec<(String, String)>,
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
        for param in &params.children {
            let kind = param
                .children
                .get(1)
                .ok_or("missing table function parameter type")?;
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
                call.finish(3)?;
                self.enable_kmeans()?;
                let alias = node
                    .find("Alias")
                    .map_or_else(String::new, |a| format!(" {}", a.span));
                return Ok(Some(format!(
                    "{}{alias}",
                    cluster::call(&data, &col, count)
                )));
            }
            "vector_search" => vector_search(call)?,
            "range_sessionize" => sessionize(call)?,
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
            let arg = call.get(i, name).ok_or("missing table function argument")?;
            let qname = quote(name);
            let tag = ty
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_uppercase();
            if tag == "ANY TABLE" || tag.starts_with("TABLE") {
                ctes.push(format!("{qname} AS ({})", relation(arg)?));
            } else {
                let value = if tag == "ANY TYPE" {
                    format!("({})", arg.span)
                } else {
                    format!("CAST(({}) AS {ty})", arg.span)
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
            .named
            .remove("query_column_to_search")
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
    call.finish(if query.is_empty() { 2 } else { 3 })?;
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
        "SELECT {result} FROM (SELECT *,ROW_NUMBER() OVER ({partition}ORDER BY distance) AS __rank FROM ({candidates}) {filter}) WHERE __rank<=({top})"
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
