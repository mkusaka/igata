//! Lower bounded property graph patterns to ordinary joins. The guest
//! supplies every AST boundary and validates the resulting expression types.
use super::*;

struct Node<'s> {
    kind: String,
    span: &'s str,
    id: String,
    children: Vec<Node<'s>>,
}
impl<'s> Node<'s> {
    fn find(&self, kind: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.kind == kind)
    }
    fn get(&self, kind: &str) -> ResultOf<&Self> {
        self.find(kind)
            .ok_or_else(|| format!("missing {kind} in {}", self.kind))
    }
    fn ids(&self) -> Vec<String> {
        self.children
            .iter()
            .filter(|c| c.kind == "Identifier")
            .map(|c| c.id.clone())
            .collect()
    }
    fn key(&self) -> ResultOf<String> {
        Ok(self.get("Identifier")?.id.clone())
    }
    fn descend<'a>(&'a self, kind: &str, out: &mut Vec<&'a Self>) {
        if self.kind == kind {
            out.push(self);
            return;
        }
        for c in &self.children {
            c.descend(kind, out)
        }
    }
    fn all(&self, kind: &str) -> Vec<&Self> {
        let mut out = vec![];
        self.descend(kind, &mut out);
        out
    }
}

impl Analyzer {
    fn graph_node<'s>(&mut self, sql: &'s str, node: &[u8], depth: u8) -> ResultOf<Node<'s>> {
        if depth >= 64 {
            return Err("graph nesting limit".into());
        }
        let kind = string(&self.read("w_380_7", node)?)?;
        let span = self.span(sql, node)?;
        let id = if kind == "Identifier" {
            string(&self.read("w_323_1", node)?)?
        } else {
            String::new()
        };
        let mut children = vec![];
        for h in self.ast_children(node)? {
            children.push(self.graph_node(sql, &h, depth + 1)?)
        }
        Ok(Node {
            kind,
            span,
            id,
            children,
        })
    }
    pub(super) fn register_graph(
        &mut self,
        name: &str,
        sql: &str,
        tables: &[Table],
    ) -> ResultOf<()> {
        let root = self.parse_script(sql, |a, list| a.graph_node(sql, list, 0))?;
        let mut elements = BTreeMap::new();
        for n in root.all("GraphElementTable") {
            let source = n.get("PathExpression")?.key()?;
            let table = tables
                .iter()
                .find(|t| eq(&t.name, &source))
                .ok_or("unknown graph table")?;
            let alias = if let Some(a) = n.find("Alias") {
                a.key()?
            } else {
                source.clone()
            };
            let mut keys = n.find("ColumnList").map(Node::ids).unwrap_or_default();
            if keys.is_empty() {
                keys = table.columns.iter().map(|(n, _)| n.clone()).collect()
            }
            let mut labels = vec![];
            let mut properties = BTreeMap::new();
            for pair in n.all("GraphElementLabelAndProperties") {
                labels.push(
                    pair.find("Identifier")
                        .map(|i| i.id.clone())
                        .unwrap_or_else(|| alias.clone()),
                );
                let p = pair.get("GraphProperties")?;
                let props = p.all("GraphDerivedProperty");
                if props.is_empty() && !p.span.trim_start().to_ascii_lowercase().starts_with("no ")
                {
                    let excluded = p.find("ColumnList").map(Node::ids).unwrap_or_default();
                    for (column, _) in &table.columns {
                        if !excluded.iter().any(|n| eq(n, column)) {
                            properties.insert(column.clone(), quote(column));
                        }
                    }
                }
                for prop in props {
                    let expr = prop.children.first().ok_or("missing property expression")?;
                    let field = if let Some(a) = prop.find("Alias") {
                        a.key()?
                    } else {
                        expr.key()?
                    };
                    properties.insert(field, expr.span.into());
                }
            }
            let mut refs = vec![];
            for target in n.all("GraphNodeTableReference") {
                let cols = target.all("ColumnList");
                refs.push(Link {
                    node: target.key()?,
                    edge: cols.first().ok_or("missing edge columns")?.ids(),
                    keys: cols.get(1).map(|c| c.ids()).unwrap_or_default(),
                });
            }
            if !matches!(refs.len(), 0 | 2) {
                return Err("invalid edge references".into());
            }
            elements.insert(
                alias.to_ascii_lowercase(),
                Element {
                    alias,
                    source,
                    keys,
                    labels,
                    properties,
                    refs,
                },
            );
        }
        self.graphs
            .insert(name.to_ascii_lowercase(), Graph { elements });
        Ok(())
    }
    pub(super) fn expand_graph(&mut self, sql: &str) -> ResultOf<String> {
        let root = self.parse_script(sql, |a, list| a.graph_node(sql, list, 0))?;
        let mut text = sql.to_owned();
        for query in root.all("GraphTableQuery").into_iter().rev() {
            let name = query.get("PathExpression")?.key()?.to_ascii_lowercase();
            let graph = self.graphs.get(&name).ok_or("unknown property graph")?;
            let body = graph.query(query)?;
            let start = query.span.as_ptr() as usize - sql.as_ptr() as usize;
            if body.len() + text.len() - query.span.len() > 1 << 20 {
                return Err("graph SQL exceeds 1 MiB".into());
            }
            text.replace_range(start..start + query.span.len(), &body);
        }
        Ok(text)
    }
}
fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}
fn quote(s: &str) -> String {
    format!("`{}`", s.replace('\\', "\\\\").replace('`', "\\`"))
}
fn literal(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
fn field(a: &str, c: &str) -> String {
    format!("{}.{}", quote(a), quote(c))
}
fn array(s: &[String]) -> String {
    format!(
        "ARRAY<STRING>[{}]",
        s.iter().map(|x| literal(x)).collect::<Vec<_>>().join(",")
    )
}
struct Link {
    node: String,
    edge: Vec<String>,
    keys: Vec<String>,
}
struct Element {
    alias: String,
    source: String,
    keys: Vec<String>,
    labels: Vec<String>,
    properties: BTreeMap<String, String>,
    refs: Vec<Link>,
}
pub(super) struct Graph {
    elements: BTreeMap<String, Element>,
}
struct Pattern<'a> {
    graph: &'a Graph,
    vars: BTreeMap<String, &'a Element>,
    paths: BTreeMap<String, Vec<String>>,
    sources: Vec<String>,
    conditions: Vec<String>,
}
fn key_alias(name: &str) -> String {
    format!("__igata_graph_key_{name}")
}
fn key_field(var: &str, col: &str) -> String {
    field(&key_alias(var), col)
}
fn identity(name: &str, cols: &[String], var: &str) -> String {
    let fields = cols
        .iter()
        .enumerate()
        .map(|(i, k)| format!("{} AS k{i}", key_field(var, k)))
        .collect::<Vec<_>>()
        .join(",");
    format!("CONCAT({},TO_JSON_STRING(STRUCT({fields})))", literal(name))
}
impl<'a> Pattern<'a> {
    fn bind(&mut self, node: &Node) -> ResultOf<String> {
        let edge = node.kind == "GraphEdgePattern";
        let label = node
            .all("GraphElementLabel")
            .into_iter()
            .next()
            .map(Node::key)
            .transpose()?;
        let alias = node
            .find("GraphElementPatternFiller")
            .and_then(|n| n.find("Identifier"))
            .map(|n| n.id.to_ascii_lowercase())
            .unwrap_or_else(|| format!("_igata_graph_{}", self.vars.len()));
        let mut matches = self.graph.elements.values().filter(|e| {
            e.refs.is_empty() != edge
                && label
                    .as_ref()
                    .is_none_or(|l| e.labels.iter().any(|x| eq(x, l)))
        });
        let element = matches.next().ok_or("no matching graph label")?;
        if matches.next().is_some() {
            return Err("ambiguous graph label".into());
        }
        if let Some(old) = self.vars.insert(alias.clone(), element) {
            if old.alias != element.alias {
                return Err("inconsistent graph binding".into());
            }
        } else {
            // Keep endpoint keys distinct from the graph's public projection.
            // Derived and renamed properties are evaluated in the source table scope.
            let props = element
                .properties
                .iter()
                .map(|(name, expr)| format!("({expr}) AS {}", quote(name)))
                .collect::<Vec<_>>()
                .join(",");
            let mut keys = element.keys.clone();
            for link in &element.refs {
                keys.extend(link.edge.iter().cloned())
            }
            if !edge {
                for link in self
                    .graph
                    .elements
                    .values()
                    .flat_map(|e| &e.refs)
                    .filter(|l| eq(&l.node, &element.alias))
                {
                    keys.extend(link.keys.iter().cloned())
                }
            }
            keys.sort_by_key(|n| n.to_ascii_lowercase());
            keys.dedup_by(|a, b| eq(a, b));
            let keys = keys
                .iter()
                .map(|k| format!("{} AS {}", quote(k), quote(k)))
                .collect::<Vec<_>>()
                .join(",");
            self.sources.push(format!(
                "(SELECT STRUCT({props}) AS {},STRUCT({keys}) AS {} FROM {})",
                quote(&alias),
                quote(&key_alias(&alias)),
                quote(&element.source)
            ));
        }
        for p in node.all("GraphPropertyNameAndValue") {
            let expr = p.children.get(1).ok_or("missing property value")?;
            self.conditions
                .push(format!("{}=({})", field(&alias, &p.key()?), expr.span));
        }
        Ok(alias)
    }
    fn join(&mut self, a: &str, e: &str, b: &str, edge: &Node) -> ResultOf<()> {
        let dir = edge.span.trim();
        let orientations = if dir.starts_with('<') {
            vec![(b, a)]
        } else if dir.ends_with('>') {
            vec![(a, b)]
        } else {
            vec![(a, b), (b, a)]
        };
        let mut any = vec![];
        for (src, dest) in orientations {
            let mut tests = vec![];
            for (var, link) in [src, dest].into_iter().zip(&self.vars[e].refs) {
                let element = self.vars[var];
                if !eq(&element.alias, &link.node) {
                    tests.clear();
                    break;
                }
                let keys = if link.keys.is_empty() {
                    &element.keys
                } else {
                    &link.keys
                };
                if keys.len() != link.edge.len() {
                    return Err("graph key mismatch".into());
                }
                for (left, right) in keys.iter().zip(&link.edge) {
                    tests.push(format!("{}={}", key_field(var, left), key_field(e, right)))
                }
            }
            if !tests.is_empty() {
                any.push(format!("({})", tests.join(" AND ")))
            }
        }
        self.conditions.push(if any.is_empty() {
            "FALSE".into()
        } else {
            format!("({})", any.join(" OR "))
        });
        Ok(())
    }
    fn add(&mut self, path: &Node) -> ResultOf<()> {
        let mut names = vec![];
        let mut nodes = vec![];
        for child in &path.children {
            match child.kind.as_str() {
                "Identifier" => continue,
                "GraphNodePattern" | "GraphEdgePattern" => {
                    names.push(self.bind(child)?);
                    nodes.push(child)
                }
                _ => return Err(format!("unsupported path clause {}", child.kind)),
            }
        }
        if names.is_empty() || names.len() % 2 == 0 {
            return Err("invalid graph path".into());
        }
        for i in (1..names.len()).step_by(2) {
            self.join(&names[i - 1], &names[i], &names[i + 1], nodes[i])?;
        }
        if let Some(id) = path.find("Identifier") {
            self.paths.insert(id.id.to_ascii_lowercase(), names);
        }
        Ok(())
    }
    fn id(&self, var: &str) -> ResultOf<String> {
        let e = self.vars.get(var).ok_or("unknown graph element")?;
        Ok(identity(&e.alias, &e.keys, var))
    }
    fn compare(&self, names: &[String], same: bool, simple: bool) -> ResultOf<String> {
        let ids = names
            .iter()
            .map(|n| self.id(n))
            .collect::<ResultOf<Vec<_>>>()?;
        let mut conditions = vec![];
        for (i, left) in ids.iter().enumerate() {
            for (j, right) in ids.iter().enumerate().skip(i + 1) {
                if simple && i == 0 && j + 1 == ids.len() {
                    continue;
                }
                if conditions.len() >= 4096 {
                    return Err("graph comparison limit".into());
                }
                conditions.push(format!("{left}{}{right}", if same { "=" } else { "!=" }));
            }
        }
        Ok(if conditions.is_empty() {
            "TRUE".into()
        } else {
            format!("({})", conditions.join(" AND "))
        })
    }
    fn endpoint(&self, var: &str, edge: &str, dest: bool) -> ResultOf<String> {
        let link = self
            .vars
            .get(edge)
            .and_then(|e| e.refs.get(usize::from(dest)))
            .ok_or("expected graph edge")?;
        let element = self.vars.get(var).ok_or("expected graph node")?;
        if !element.refs.is_empty() {
            return Err("expected graph node".into());
        }
        if !eq(&element.alias, &link.node) {
            return Ok("FALSE".into());
        }
        let keys = if link.keys.is_empty() {
            &element.keys
        } else {
            &link.keys
        };
        if keys.len() != link.edge.len() {
            return Err("graph endpoint key count mismatch".into());
        }
        Ok(format!(
            "({})",
            keys.iter()
                .zip(&link.edge)
                .map(|(k, e)| format!("{}={}", key_field(var, k), key_field(edge, e)))
                .collect::<Vec<_>>()
                .join(" AND ")
        ))
    }
    fn path(&self, n: &Node) -> ResultOf<Option<(Vec<String>, Vec<String>)>> {
        if n.kind == "PathExpression" {
            return Ok(self
                .paths
                .get(&n.span.to_ascii_lowercase())
                .map(|p| (p.clone(), vec![])));
        }
        if n.kind == "ConcatExpr" {
            let mut path = Vec::<String>::new();
            let mut checks = vec![];
            for item in &n.children {
                let Some((part, tests)) = self.path(item)? else {
                    return Ok(None);
                };
                checks.extend(tests);
                if let Some(last) = path.last() {
                    if last != &part[0] {
                        checks.push(format!("{}={}", self.id(last)?, self.id(&part[0])?))
                    }
                    path.extend(part.into_iter().skip(1));
                } else {
                    path = part
                }
            }
            if path.is_empty() {
                return Err("empty graph concatenation".into());
            }
            return Ok(Some((path, checks)));
        }
        if n.kind == "FunctionCall" && eq(n.get("PathExpression")?.span, "path") {
            let path = n.children[1..]
                .iter()
                .map(|v| v.span.to_ascii_lowercase())
                .collect::<Vec<_>>();
            if path.len() % 2 == 0 {
                return Err("expected alternating graph nodes and edges".into());
            }
            let mut checks = vec![];
            for i in (1..path.len()).step_by(2) {
                let (a, e, b) = (&path[i - 1], &path[i], &path[i + 1]);
                checks.push(format!(
                    "(({} AND {}) OR ({} AND {}))",
                    self.endpoint(a, e, false)?,
                    self.endpoint(b, e, true)?,
                    self.endpoint(b, e, false)?,
                    self.endpoint(a, e, true)?
                ))
            }
            return Ok(Some((path, checks)));
        }
        Ok(None)
    }
    fn checked(value: String, tests: Vec<String>) -> String {
        if tests.is_empty() {
            value
        } else {
            format!(
                "IF({}, {value}, ERROR('disconnected graph path'))",
                tests.join(" AND ")
            )
        }
    }
    fn special(&self, n: &Node) -> ResultOf<Option<String>> {
        if n.kind == "GraphIsLabeledPredicate" {
            let var = n.get("PathExpression")?.span.to_ascii_lowercase();
            let label = n.get("GraphElementLabel")?.key()?;
            let e = self.vars.get(&var).ok_or("unknown labeled element")?;
            let yes = e.labels.iter().any(|l| eq(l, &label));
            return Ok(Some(
                (yes ^ n.span.split_whitespace().any(|x| eq(x, "not"))).to_string(),
            ));
        }
        if n.kind == "BinaryExpression"
            && let [a, e] = &n.children[..]
        {
            let start = a.span.as_ptr() as usize + a.span.len() - n.span.as_ptr() as usize;
            let end = e.span.as_ptr() as usize - n.span.as_ptr() as usize;
            if let Some(op) = n.span.get(start..end) {
                let op = op
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_uppercase();
                if matches!(
                    op.as_str(),
                    "IS SOURCE OF"
                        | "IS DESTINATION OF"
                        | "IS NOT SOURCE OF"
                        | "IS NOT DESTINATION OF"
                ) {
                    let test = self.endpoint(
                        &a.span.to_ascii_lowercase(),
                        &e.span.to_ascii_lowercase(),
                        op.contains("DESTINATION"),
                    )?;
                    return Ok(Some(if op.contains("NOT") {
                        format!("NOT {test}")
                    } else {
                        test
                    }));
                }
            }
        }
        if let Some((path, checks)) = self.path(n)? {
            let fields = path
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{} AS part{i}", quote(v)))
                .collect::<Vec<_>>()
                .join(",");
            return Ok(Some(Self::checked(format!("STRUCT({fields})"), checks)));
        }
        if n.kind == "FunctionCall" {
            return self.call(n);
        }
        Ok(None)
    }
    fn call(&self, n: &Node) -> ResultOf<Option<String>> {
        let func = n.get("PathExpression")?.span.to_ascii_lowercase();
        let args = &n.children[1..];
        let Some(arg) = args.first() else {
            return Ok(None);
        };
        let key = arg.span.to_ascii_lowercase();
        if matches!(func.as_str(), "same" | "all_different") {
            let names = args
                .iter()
                .map(|n| n.span.to_ascii_lowercase())
                .collect::<Vec<_>>();
            return self.compare(&names, func == "same", false).map(Some);
        }
        if let Some((path, checks)) = self.path(arg)? {
            let nodes = path.iter().step_by(2).cloned().collect::<Vec<_>>();
            let edges = path.iter().skip(1).step_by(2).cloned().collect::<Vec<_>>();
            return Ok(Some(Self::checked(
                match func.as_str() {
                    "path_length" => edges.len().to_string(),
                    "path_first" => quote(&path[0]),
                    "path_last" => quote(path.last().unwrap()),
                    "nodes" | "edges" => {
                        let vars = if func == "nodes" { nodes } else { edges };
                        format!(
                            "[{}]",
                            vars.iter().map(|v| quote(v)).collect::<Vec<_>>().join(",")
                        )
                    }
                    "is_trail" => self.compare(&edges, false, false)?,
                    "is_simple" | "is_acyclic" => {
                        self.compare(&nodes, false, func == "is_simple")?
                    }
                    _ => return Ok(None),
                },
                checks,
            )));
        }
        let Some(e) = self.vars.get(&key) else {
            return Ok(None);
        };
        let properties = e.properties.keys().cloned().collect::<Vec<_>>();
        Ok(Some(match func.as_str() {
            "element_id" => self.id(&key)?,
            "labels" => array(&e.labels),
            "element_definition_name" => literal(&e.alias),
            "property_names" => array(&properties),
            "property_exists" | "element_definition_name_is" => {
                let rhs = args.get(1).ok_or("missing graph argument")?.span;
                if func == "property_exists" {
                    format!("({rhs} IN UNNEST({}))", array(&properties))
                } else {
                    format!("({rhs}={})", literal(&e.alias))
                }
            }
            "source_node_id" | "destination_node_id" => {
                let link = e
                    .refs
                    .get(usize::from(func == "destination_node_id"))
                    .ok_or("expected edge")?;
                identity(&link.node, &link.edge, &key)
            }
            _ => return Ok(None),
        }))
    }
    fn rewrite(&self, n: &Node) -> ResultOf<String> {
        let mut out = n.span.to_owned();
        let mut pending = vec![n];
        while let Some(c) = pending.pop() {
            if let Some(value) = self.special(c)? {
                let start = c.span.as_ptr() as usize - n.span.as_ptr() as usize;
                if value.len() + out.len() > 1 << 20 {
                    return Err("expanded graph expression limit".into());
                }
                out.replace_range(start..start + c.span.len(), &value);
                continue;
            }
            pending.extend(&c.children);
        }
        Ok(out)
    }
}
impl Graph {
    fn query(&self, n: &Node) -> ResultOf<String> {
        let mut pattern = Pattern {
            graph: self,
            vars: BTreeMap::new(),
            paths: BTreeMap::new(),
            sources: vec![],
            conditions: vec![],
        };
        for path in n.all("GraphPathPattern") {
            pattern.add(path)?
        }
        if pattern.sources.is_empty() {
            return Err("missing graph pattern".into());
        }
        for clause in n.all("WhereClause") {
            let condition = clause.children.first().ok_or("missing graph predicate")?;
            pattern
                .conditions
                .push(format!("({})", pattern.rewrite(condition)?))
        }
        let columns = n.find("Select");
        let select = match columns {
            Some(c) => c.get("SelectList")?,
            None => n
                .all("GqlReturn")
                .first()
                .ok_or("missing graph result")?
                .get("Select")?,
        };
        let mut sql = format!(
            "SELECT {} FROM {}",
            pattern.rewrite(select)?,
            pattern.sources.join(" CROSS JOIN ")
        );
        if !pattern.conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&pattern.conditions.join(" AND "));
        }
        if let Some(tail) = n.all("GqlOrderByAndPage").first() {
            sql.push(' ');
            sql.push_str(tail.span);
        }
        Ok(if columns.is_some() {
            format!("({sql})")
        } else {
            sql
        })
    }
}

#[cfg(test)]
fn graph_db() -> ResultOf<Database> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE people(id INT64, name STRING);
       INSERT people VALUES(1,'Ada'),(2,'Bob'),(3,'Cy');
       CREATE TABLE friends(src INT64,dst INT64);
       INSERT friends VALUES(1,2),(2,3);
       CREATE PROPERTY GRAPH social
       NODE TABLES (people AS p KEY (id) LABEL Person PROPERTIES (id,name))
       EDGE TABLES (friends KEY(src,dst) SOURCE KEY(src) REFERENCES p(id) DESTINATION KEY(dst) REFERENCES p(id) LABEL Knows);")?;
    Ok(db)
}
#[test]
fn graph_directed_and_filtered() -> ResultOf<()> {
    let mut db = graph_db()?;
    let r=db.query("SELECT * FROM GRAPH_TABLE(social MATCH (a:Person)-[e:Knows]->(b:Person) WHERE a.id=1 COLUMNS(a.name AS src,b.name AS dst, ELEMENT_ID(a)=SOURCE_NODE_ID(e) AS same_source))")?;
    assert_eq!(
        r.rows,
        [vec![Text("Ada".into()), Text("Bob".into()), Bool(true)]]
    );
    let r=db.query("GRAPH social MATCH (a:Person)<-[e]-(b:Person) RETURN a.name AS dst,b.name AS src ORDER BY dst")?;
    assert_eq!(
        r.rows,
        [
            vec![Text("Bob".into()), Text("Ada".into())],
            vec![Text("Cy".into()), Text("Bob".into())]
        ]
    );
    Ok(())
}
#[test]
fn graph_paths_and_properties() -> ResultOf<()> {
    let mut db = graph_db()?;
    let r=db.query("GRAPH social MATCH route=(a:Person)-[f]->(b:Person)-[g]->(c:Person) RETURN a.name AS first_name,c.name AS last_name,PATH_LENGTH(route) AS steps,IS_ACYCLIC(route) AS distinct_nodes,IS_TRAIL(route) AS trail, LABELS(a) AS labels, PROPERTY_NAMES(a) AS properties")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("Ada".into()),
            Text("Cy".into()),
            Int(2),
            Bool(true),
            Bool(true),
            Array(vec![Text("Person".into())]),
            Array(vec![Text("id".into()), Text("name".into())])
        ]]
    );
    Ok(())
}
#[test]
fn graph_catalog_lifetime() -> ResultOf<()> {
    let mut db = graph_db()?;
    let r = db.query("GRAPH social MATCH (a:Person {id: 1}) RETURN a.name AS name")?;
    assert_eq!(r.rows, [vec![Text("Ada".into())]]);
    assert!(db.execute("DROP TABLE people").is_err());
    db.execute("DROP PROPERTY GRAPH social")?;
    assert!(
        db.query("GRAPH social MATCH (a:Person) RETURN a.name AS name")
            .is_err()
    );
    Ok(())
}

#[test]
fn graph_explicit_paths_and_endpoints() -> ResultOf<()> {
    let mut db = graph_db()?;
    let r=db.query("GRAPH social MATCH p=(a)-[e]->(b),q=(b)-[f]->(c) RETURN a IS SOURCE OF e AS src,b IS DESTINATION OF e AS dst,b IS SOURCE OF e AS wrong,PATH_LENGTH(p || q) AS hops,PATH_LENGTH(PATH(a,e,b)) AS steps, a IS LABELED Person AS human,e IS NOT LABELED Knows AS unknown")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(true),
            Bool(false),
            Int(2),
            Int(1),
            Bool(true),
            Bool(false)
        ]]
    );
    Ok(())
}
#[test]
fn graph_derived_property_projection() -> ResultOf<()> {
    let mut db = graph_db()?;
    db.execute("CREATE PROPERTY GRAPH projected NODE TABLES (people KEY(id) LABEL Person PROPERTIES (UPPER(name) AS label)) EDGE TABLES (friends KEY(src,dst) SOURCE KEY(src) REFERENCES people(id) DESTINATION KEY(dst) REFERENCES people(id) LABEL Knows)")?;
    let r=db.query("GRAPH projected MATCH (a:Person)-[e]->(b:Person) RETURN a.label AS first_name,b.label AS last_name ORDER BY first_name")?;
    assert_eq!(
        r.rows,
        [
            vec![Text("ADA".into()), Text("BOB".into())],
            vec![Text("BOB".into()), Text("CY".into())]
        ]
    );
    assert!(
        db.query("GRAPH projected MATCH (a:Person) RETURN a.name AS hidden")
            .is_err()
    );
    Ok(())
}
