//! Lower graph patterns to joins and terminal writes to ordinary DML. The guest
//! supplies every AST boundary and validates the resulting expression types.
use super::*;

pub(super) struct Node<'s> {
    pub(super) kind: String,
    pub(super) span: &'s str,
    pub(super) id: String,
    pub(super) children: Vec<Node<'s>>,
}
impl<'s> Node<'s> {
    pub(super) fn find(&self, kind: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.kind == kind)
    }
    pub(super) fn get(&self, kind: &str) -> ResultOf<&Self> {
        self.find(kind)
            .ok_or_else(|| format!("missing {kind} in {}", self.kind))
    }
    pub(super) fn ids(&self) -> Vec<String> {
        self.children
            .iter()
            .filter(|c| c.kind == "Identifier")
            .map(|c| c.id.clone())
            .collect()
    }
    pub(super) fn key(&self) -> ResultOf<String> {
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
    pub(super) fn all(&self, kind: &str) -> Vec<&Self> {
        let mut out = vec![];
        self.descend(kind, &mut out);
        out
    }
}

impl Analyzer {
    pub(super) fn graph_node<'s>(
        &mut self,
        sql: &'s str,
        node: &[u8],
        depth: u8,
    ) -> ResultOf<Node<'s>> {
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
            let mut writable = BTreeMap::new();
            let mut measures = BTreeMap::new();
            let dynamic = n
                .find("GraphDynamicProperties")
                .map(|node| node.span.to_string());
            let dynamic_label = n.find("GraphDynamicLabel").map(|node| {
                let is_array = table
                    .columns
                    .iter()
                    .any(|(col, ty)| eq(col, node.span) && matches!(ty, Type::Array(_)));
                if is_array {
                    format!("IFNULL({},ARRAY<STRING>[])", node.span)
                } else {
                    format!("IF({0} IS NULL,ARRAY<STRING>[],[{0}])", node.span)
                }
            });
            for pair in n.all("GraphElementLabelAndProperties") {
                if pair.span.is_empty() && dynamic_label.is_some() {
                    continue;
                }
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
                            writable.insert(column.to_ascii_lowercase(), column.clone());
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
                    if expr.kind == "FunctionCall"
                        && eq(expr.get("PathExpression")?.span, "measure")
                    {
                        let body = expr.children.get(1).ok_or("missing measure expression")?;
                        let mut refs = vec![];
                        for path in body.all("PathExpression") {
                            let Some(name) = path.ids().into_iter().next() else {
                                continue;
                            };
                            if table.columns.iter().any(|(c, _)| eq(c, &name)) {
                                let start =
                                    path.span.as_ptr() as usize - body.span.as_ptr() as usize;
                                refs.push((
                                    start..start + path.get("Identifier")?.span.len(),
                                    name,
                                ));
                            }
                        }
                        measures.insert(
                            field.to_ascii_lowercase(),
                            Measure {
                                sql: body.span.into(),
                                refs,
                            },
                        );
                    } else {
                        if expr.kind == "PathExpression"
                            && let [column] = expr.ids().as_slice()
                            && table.columns.iter().any(|(name, _)| eq(name, column))
                        {
                            writable.insert(field.to_ascii_lowercase(), column.clone());
                        }
                        properties.insert(field, expr.span.into());
                    }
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
                    writable,
                    dynamic,
                    dynamic_label,
                    measures,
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
            let body = if query.has_graph_write() {
                graph.write(query)?
            } else {
                graph.query(query)?
            };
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
pub(super) fn quote(s: &str) -> String {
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
    writable: BTreeMap<String, String>,
    measures: BTreeMap<String, Measure>,
    dynamic: Option<String>,
    dynamic_label: Option<String>,
    refs: Vec<Link>,
}
struct Measure {
    sql: String,
    refs: Vec<(std::ops::Range<usize>, String)>,
}
impl Measure {
    fn aggregate(&self, var: &str) -> String {
        let mut sql = self.sql.clone();
        for (range, name) in self.refs.iter().rev() {
            sql.replace_range(range.clone(), &key_field(var, name));
        }
        format!("({sql})")
    }
}
fn dynamic_props(var: &str) -> String {
    quote(&format!("__igata_graph_data_{var}"))
}
fn dynamic_labels(var: &str) -> String {
    quote(&format!("__igata_graph_labels_{var}"))
}
impl Element {
    fn is_dynamic(&self, key: &str) -> bool {
        self.dynamic.is_some() && !self.properties.keys().any(|k| eq(k, key))
    }
    fn label_expr(&self, var: &str, node: &Node) -> ResultOf<String> {
        match node.kind.as_str() {
            "GraphLabelFilter" => {
                self.label_expr(var, node.children.first().ok_or("missing graph label")?)
            }
            "GraphElementLabel" => Ok(self.label_test(var, &node.key()?)),
            "GraphLabelOperation" => {
                let mut args = node.children.iter();
                let first = args.next().ok_or("empty graph label operation")?;
                let mut lhs = self.label_expr(var, first)?;
                let Some(second) = args.next() else {
                    if !node.span.contains('!') {
                        return Ok(lhs);
                    }
                    return Ok(match lhs.as_str() {
                        "TRUE" => "FALSE".into(),
                        "FALSE" => "TRUE".into(),
                        _ => format!("(NOT {lhs})"),
                    });
                };
                let start =
                    first.span.as_ptr() as usize + first.span.len() - node.span.as_ptr() as usize;
                let end = second.span.as_ptr() as usize - node.span.as_ptr() as usize;
                let op = node
                    .span
                    .get(start..end)
                    .ok_or("invalid graph label span")?;
                let (identity, absorbs, join) = if op.contains('&') {
                    ("TRUE", "FALSE", "AND")
                } else if op.contains('|') {
                    ("FALSE", "TRUE", "OR")
                } else {
                    return Err("unsupported graph label operator".into());
                };
                for item in std::iter::once(second).chain(args) {
                    let rhs = self.label_expr(var, item)?;
                    if lhs == absorbs || rhs == absorbs {
                        return Ok(absorbs.into());
                    }
                    if lhs == identity {
                        lhs = rhs
                    } else if rhs != identity {
                        lhs = format!("({lhs} {join} {rhs})")
                    }
                }
                Ok(lhs)
            }
            _ => Err("unknown graph label expression".into()),
        }
    }
    fn label_test(&self, var: &str, label: &str) -> String {
        if self.labels.iter().any(|x| eq(x, label)) {
            "TRUE".into()
        } else if self.dynamic_label.is_some() {
            format!("({} IN UNNEST({}))", literal(label), dynamic_labels(var))
        } else {
            "FALSE".into()
        }
    }
}
pub(super) struct Graph {
    elements: BTreeMap<String, Element>,
}
struct Pattern<'a> {
    graph: &'a Graph,
    selected: BTreeMap<String, String>,
    vars: BTreeMap<String, &'a Element>,
    paths: BTreeMap<String, Vec<String>>,
    walk: Option<String>,
    repeated_edge: Option<String>,
    groups: BTreeMap<String, Vec<String>>,
    sources: Vec<(String, String)>,
    joins: Vec<(String, String, String)>,
    conditions: Vec<String>,
}
fn key_field(var: &str, col: &str) -> String {
    quote(&format!("__igata_graph_key_{}_{}_{}", var.len(), var, col))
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
    fn bind(&mut self, node: &Node, generated: bool) -> ResultOf<String> {
        let edge = node.kind == "GraphEdgePattern";
        let label = node.all("GraphLabelFilter").into_iter().next();
        let alias = node
            .find("GraphElementPatternFiller")
            .filter(|_| !generated)
            .and_then(|n| n.find("Identifier"))
            .map(|n| n.id.to_ascii_lowercase())
            .unwrap_or_else(|| format!("_igata_graph_{}", self.vars.len()));
        let element = if let Some(name) = self.selected.get(&binding_key(node)) {
            self.graph.elements.get(name).ok_or("unknown graph table")?
        } else {
            let mut candidates = self
                .graph
                .elements
                .values()
                .filter(|e| e.refs.is_empty() != edge);
            let element = candidates.next().ok_or("missing anonymous graph table")?;
            if candidates.next().is_some() {
                return Err("ambiguous intermediate graph node".into());
            }
            element
        };
        if let Some(label) = label {
            let test = element.label_expr(&alias, label)?;
            if test != "TRUE" {
                self.conditions.push(test)
            }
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
            let mut extra = String::new();
            if let Some(expr) = &element.dynamic {
                extra.push_str(&format!(",({expr}) AS {}", dynamic_props(&alias)));
            }
            if let Some(expr) = &element.dynamic_label {
                extra.push_str(&format!(",({expr}) AS {}", dynamic_labels(&alias)));
            }
            let mut keys = element.keys.clone();
            for measure in element.measures.values() {
                keys.extend(measure.refs.iter().map(|(_, name)| name.clone()))
            }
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
                .map(|k| format!(",{} AS {}", quote(k), key_field(&alias, k)))
                .collect::<Vec<_>>()
                .join("");
            self.sources.push((
                alias.clone(),
                format!(
                    "(SELECT STRUCT({props}) AS {}{keys}{extra} FROM {})",
                    quote(&alias),
                    quote(&element.source)
                ),
            ));
        }
        for p in node.all("GraphPropertyNameAndValue") {
            let expr = p.children.get(1).ok_or("missing property value")?;
            let name = p.key()?;
            if element.is_dynamic(&name) {
                let lhs = format!("{}[{}]", dynamic_props(&alias), literal(&name));
                self.conditions.push(format!(
                    "({lhs} IS NOT NULL AND TO_JSON_STRING({lhs})=TO_JSON_STRING({}))",
                    expr.span
                ));
            } else {
                self.conditions
                    .push(format!("{}=({})", field(&alias, &name), expr.span));
            }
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
        if orientations.len() == 1 {
            let (src, dest) = orientations[0];
            // Push each endpoint into the earliest JOIN that owns both scalar
            // keys. The native equijoin index then avoids a Cartesian product.
            for (var, link) in [src, dest].into_iter().zip(&self.vars[e].refs) {
                let element = self.vars[var];
                if !eq(&element.alias, &link.node) {
                    self.conditions.push("FALSE".into());
                    continue;
                }
                let keys = if link.keys.is_empty() {
                    &element.keys
                } else {
                    &link.keys
                };
                if keys.len() != link.edge.len() {
                    return Err("graph key mismatch".into());
                }
                for (l, r) in keys.iter().zip(&link.edge) {
                    self.joins.push((
                        var.into(),
                        e.into(),
                        format!("{}={}", key_field(var, l), key_field(e, r)),
                    ));
                }
            }
            return Ok(());
        }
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
    fn from_clause(&self) -> String {
        let mut sql = String::new();
        let mut bound = BTreeSet::new();
        for (name, source) in &self.sources {
            let predicates = self
                .joins
                .iter()
                .filter(|(l, r, _)| {
                    (l == name && bound.contains(r)) || (r == name && bound.contains(l))
                })
                .map(|(_, _, p)| p.as_str())
                .collect::<Vec<_>>();
            if sql.is_empty() {
                sql.push_str(source)
            } else if predicates.is_empty() {
                sql.push_str(" CROSS JOIN ");
                sql.push_str(source)
            } else {
                sql.push_str(" JOIN ");
                sql.push_str(source);
                sql.push_str(" ON ");
                sql.push_str(&predicates.join(" AND "))
            }
            bound.insert(name.clone());
        }
        sql
    }
    fn add(&mut self, path: &Node, lengths: &mut impl Iterator<Item = usize>) -> ResultOf<()> {
        let mut names = Vec::<String>::new();
        let mut edges = vec![];
        let mut zero = false;
        let anonymous = Node {
            kind: "GraphNodePattern".into(),
            span: "()",
            id: String::new(),
            children: vec![],
        };
        for child in &path.children {
            match child.kind.as_str() {
                "Identifier" | "GraphPathMode" => continue,
                "GraphNodePattern" => {
                    let name = self.bind(child, false)?;
                    if zero {
                        let left = names.last().ok_or("missing path start")?;
                        if left != &name {
                            let l = self.vars[left];
                            if l.alias != self.vars[&name].alias {
                                self.conditions.push("FALSE".into())
                            }
                            for k in &l.keys {
                                self.joins.push((
                                    left.clone(),
                                    name.clone(),
                                    format!("{}={}", key_field(left, k), key_field(&name, k)),
                                ));
                            }
                        }
                        zero = false;
                    } else {
                        names.push(name)
                    }
                }
                "GraphEdgePattern" => {
                    names.push(self.bind(child, false)?);
                    edges.push(child);
                }
                "GraphPathPattern" => {
                    let count = lengths.next().ok_or("missing graph quantifier")?;
                    let edge = child.get("GraphEdgePattern")?;
                    let mut group = vec![];
                    for i in 0..count {
                        if i > 0 {
                            names.push(self.bind(&anonymous, true)?)
                        }
                        let name = self.bind(edge, true)?;
                        group.push(name.clone());
                        names.push(name);
                        edges.push(edge);
                    }
                    if let Some(id) = edge
                        .find("GraphElementPatternFiller")
                        .and_then(|f| f.find("Identifier"))
                    {
                        self.groups.insert(id.id.to_ascii_lowercase(), group);
                    }
                    zero = count == 0;
                }
                _ => return Err(format!("unsupported path clause {}", child.kind)),
            }
        }
        if zero || names.is_empty() || names.len() % 2 == 0 || names.len() != edges.len() * 2 + 1 {
            return Err("invalid graph path".into());
        }
        for i in (1..names.len()).step_by(2) {
            self.join(&names[i - 1], &names[i], &names[i + 1], edges[i / 2])?;
        }
        if let Some(mode) = path.find("GraphPathMode") {
            let kind = mode.span.trim().to_ascii_uppercase();
            if kind != "WALK" {
                if !matches!(kind.as_str(), "TRAIL" | "ACYCLIC" | "SIMPLE") {
                    return Err("unknown graph path mode".into());
                }
                let items = names
                    .iter()
                    .skip(usize::from(kind == "TRAIL"))
                    .step_by(2)
                    .cloned()
                    .collect::<Vec<_>>();
                self.conditions
                    .push(self.compare(&items, false, kind == "SIMPLE")?);
            }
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
        if n.kind == "PathExpression" {
            let ids = n.ids();
            if let [name] = ids.as_slice()
                && self.repeated_edge.as_ref().is_some_and(|v| eq(v, name))
            {
                return Ok(Some("__walk.edges".into()));
            }
            if let [name] = ids.as_slice()
                && let Some(group) = self.groups.get(&name.to_ascii_lowercase())
            {
                return Ok(Some(format!(
                    "[{}]",
                    group.iter().map(|v| quote(v)).collect::<Vec<_>>().join(",")
                )));
            }
            if let [var, key] = ids.as_slice()
                && self
                    .vars
                    .get(&var.to_ascii_lowercase())
                    .is_some_and(|e| e.is_dynamic(key))
            {
                return Ok(Some(format!(
                    "{}[{}]",
                    dynamic_props(&var.to_ascii_lowercase()),
                    literal(key)
                )));
            }
        }
        if n.kind == "ArrayElement"
            && let [var, _, key] = n.children.as_slice()
        {
            let var = var.span.to_ascii_lowercase();
            if self.vars.get(&var).is_some_and(|e| e.dynamic.is_some()) {
                return Ok(Some(format!("{}[{}]", dynamic_props(&var), key.span)));
            }
        }
        if n.kind == "GraphIsLabeledPredicate" {
            let var = n.get("PathExpression")?.span.to_ascii_lowercase();
            let label = n.children.get(1).ok_or("missing label predicate")?;
            let e = self.vars.get(&var).ok_or("unknown labeled element")?;
            let test = e.label_expr(&var, label)?;
            return Ok(Some(if n.span.split_whitespace().any(|x| eq(x, "not")) {
                format!("NOT {test}")
            } else {
                test
            }));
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
        if self.walk.as_ref() == Some(&key) {
            let value = match func.as_str() {
                "path_length" => "__walk.hops",
                "path_first" => "__walk.nodes[OFFSET(0)]",
                "path_last" => "ARRAY_LAST(__walk.nodes)",
                "nodes" => "__walk.nodes",
                "edges" => "__walk.edges",
                "is_trail" => "__walk.trail",
                "is_simple" => "__walk.simple",
                "is_acyclic" => "__walk.acyclic",
                _ => return Ok(None),
            };
            return Ok(Some(value.into()));
        }
        if func == "array_length"
            && let Some(group) = self.groups.get(&key)
        {
            return Ok(Some(group.len().to_string()));
        }
        if func == "agg" {
            let ids = arg.ids();
            let [var, name] = ids.as_slice() else {
                return Err("expected graph measure reference".into());
            };
            let var = var.to_ascii_lowercase();
            let measure = self
                .vars
                .get(&var)
                .and_then(|e| e.measures.get(&name.to_ascii_lowercase()))
                .ok_or("unknown graph measure")?;
            return Ok(Some(measure.aggregate(&var)));
        }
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
        let properties = e
            .properties
            .keys()
            .chain(e.measures.keys())
            .cloned()
            .collect::<Vec<_>>();
        let names = if e.dynamic.is_some() {
            format!(
                "ARRAY_CONCAT({},IFNULL(JSON_KEYS({},1),ARRAY<STRING>[]))",
                array(&properties),
                dynamic_props(&key)
            )
        } else {
            array(&properties)
        };
        Ok(Some(match func.as_str() {
            "element_id" => self.id(&key)?,
            "labels" if e.dynamic_label.is_some() => format!(
                "ARRAY_CONCAT({},{})",
                array(&e.labels),
                dynamic_labels(&key)
            ),
            "labels" => array(&e.labels),
            "element_definition_name" => literal(&e.alias),
            "property_names" => names,
            "property_exists" | "element_definition_name_is" => {
                let rhs = args.get(1).ok_or("missing graph argument")?.span;
                if func == "property_exists" {
                    format!("({rhs} IN UNNEST({names}))")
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

impl Pattern<'_> {
    // Lift graph-specific expressions out of the outer SQL projection.
    // Aggregates, DISTINCT and ORDER BY then see all lengths together.
    fn projection(&self, select: &Node) -> ResultOf<(String, String)> {
        let mut columns = vec!["1 AS __igata_graph_row".to_string()];
        let mut result = select.span.to_owned();
        let mut pending = vec![select];
        while let Some(n) = pending.pop() {
            let special = self.special(n)?;
            let value = match special {
                Some(value) => value,
                None if n.kind == "PathExpression"
                    && n.ids()
                        .first()
                        .is_some_and(|name| self.vars.contains_key(&name.to_ascii_lowercase())) =>
                {
                    n.span.to_owned()
                }
                None => {
                    if n.kind == "FunctionCall" {
                        pending.extend(n.children.iter().skip(1))
                    } else {
                        pending.extend(&n.children)
                    }
                    continue;
                }
            };
            let start = n.span.as_ptr() as usize - select.span.as_ptr() as usize;
            let name = format!("__igata_graph_projection_{}", columns.len());
            if start + n.span.len() > result.len() {
                return Err("invalid graph expression span".into());
            }
            result.replace_range(start..start + n.span.len(), &name);
            columns.push(format!("({value}) AS {name}"));
        }
        Ok((result, columns.join(",")))
    }
}
fn quantifier(node: &Node) -> ResultOf<std::ops::RangeInclusive<usize>> {
    let number = |s: &str| {
        s.trim()
            .parse::<usize>()
            .map_err(|_| "expected finite graph repetition bound")
    };
    let (min, max) = if let Some(n) = node.find("FixedQuantifier") {
        let value = number(n.span)?;
        (value, value)
    } else if let Some(q) = node.find("BoundedQuantifier") {
        let [a, b] = &q.children[..] else {
            return Err("expected two graph repetition bounds".into());
        };
        let min = if a.span.trim().is_empty() {
            0
        } else {
            number(a.span)?
        };
        (min, number(b.span)?)
    } else {
        return Err("expected bounded edge quantifier".into());
    };
    if max > 12 || min > max {
        return Err("invalid graph repetition bounds (maximum 12)".into());
    }
    Ok(min..=max)
}
fn binding_key(node: &Node) -> String {
    node.find("GraphElementPatternFiller")
        .and_then(|f| f.find("Identifier"))
        .map(|v| v.id.to_ascii_lowercase())
        .unwrap_or_else(|| format!("#{}", node.span.as_ptr() as usize))
}
impl Graph {
    fn bindings(&self, root: &Node) -> ResultOf<Vec<BTreeMap<String, String>>> {
        let mut sets = BTreeMap::<String, BTreeSet<String>>::new();
        for node in root
            .all("GraphNodePattern")
            .into_iter()
            .chain(root.all("GraphEdgePattern"))
        {
            let edge = node.kind == "GraphEdgePattern";
            let label = node.all("GraphLabelFilter").into_iter().next();
            let mut candidates = BTreeSet::new();
            for (name, e) in &self.elements {
                if e.refs.is_empty() == edge {
                    continue;
                }
                if let Some(label) = label
                    && e.label_expr("test", label)? == "FALSE"
                {
                    continue;
                }
                candidates.insert(name.clone());
            }
            let names = sets
                .entry(binding_key(node))
                .and_modify(|old| old.retain(|k| candidates.contains(k)))
                .or_insert(candidates);
            if names.is_empty() {
                return Err("no matching graph label".into());
            }
        }
        let mut choices = vec![BTreeMap::new()];
        for (key, names) in sets {
            if names.len().saturating_mul(choices.len()) > 64 {
                return Err("graph label expansion limit".into());
            }
            let mut next = vec![];
            for binding in choices {
                for name in &names {
                    let mut binding = binding.clone();
                    binding.insert(key.clone(), name.clone());
                    next.push(binding);
                }
            }
            choices = next;
        }
        Ok(choices)
    }
    fn query(&self, n: &Node) -> ResultOf<String> {
        let paths = n.all("GraphPathPattern");
        if let [path] = paths.as_slice()
            && let Some(segment) = path.find("GraphPathPattern")
            && (path.find("GraphPathSearchPrefix").is_some()
                || segment.find("SymbolQuantifier").is_some()
                || segment
                    .find("BoundedQuantifier")
                    .is_some_and(|q| q.children.last().is_some_and(|b| b.span.trim().is_empty())))
        {
            return self.walk(n, path, segment);
        }
        let mut choices = vec![vec![]];
        for segment in paths
            .iter()
            .flat_map(|p| &p.children)
            .filter(|n| n.kind == "GraphPathPattern")
        {
            let bounds = quantifier(segment)?;
            let mut expanded = vec![];
            for old in choices {
                for count in bounds.clone() {
                    if expanded.len() >= 64 {
                        return Err("graph path expansion limit".into());
                    }
                    let mut lengths = old.clone();
                    lengths.push(count);
                    expanded.push(lengths);
                }
            }
            choices = expanded;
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
        let bindings = self.bindings(n)?;
        let variants = bindings.len().saturating_mul(choices.len());
        if variants > 64 {
            return Err("graph branch limit".into());
        }
        let multiple = variants > 1;
        let mut outer = String::new();
        let mut branches = vec![];
        let mut budget = 1usize << 20;
        for (choice, selected) in choices
            .iter()
            .flat_map(|c| bindings.iter().map(move |b| (c, b)))
        {
            let mut lengths = choice.iter().copied();
            let mut pattern = Pattern {
                graph: self,
                selected: selected.clone(),
                vars: BTreeMap::new(),
                paths: BTreeMap::new(),
                walk: None,
                repeated_edge: None,
                groups: BTreeMap::new(),
                sources: vec![],
                joins: vec![],
                conditions: vec![],
            };
            for path in &paths {
                pattern.add(path, &mut lengths)?
            }
            if pattern.sources.is_empty() {
                return Err("missing graph pattern".into());
            }
            for clause in n.all("WhereClause") {
                let condition = clause.children.first().ok_or("missing graph predicate")?;
                pattern
                    .conditions
                    .push(format!("({})", pattern.rewrite(condition)?));
            }
            let projection = if multiple {
                let (result, inner) = pattern.projection(select)?;
                if !outer.is_empty() && outer != result {
                    return Err("inconsistent graph path projection".into());
                }
                outer = result;
                inner
            } else {
                pattern.rewrite(select)?
            };
            let mut branch = format!("SELECT {projection} FROM {}", pattern.from_clause());
            if !pattern.conditions.is_empty() {
                branch.push_str(" WHERE ");
                branch.push_str(&pattern.conditions.join(" AND "))
            }
            budget = budget
                .checked_sub(branch.len())
                .ok_or("graph SQL exceeds 1 MiB")?;
            branches.push(branch)
        }
        let mut sql = if multiple {
            format!("SELECT {outer} FROM ({})", branches.join(" UNION ALL "))
        } else {
            branches.remove(0)
        };
        if let Some(tail) = n.all("GqlOrderByAndPage").first() {
            sql.push(' ');
            sql.push_str(tail.span)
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

#[test]
fn graph_dynamic_labels_and_properties() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script(r#"CREATE TABLE items(id INT64,labels ARRAY<STRING>,props JSON);
        INSERT items VALUES (1,['Active','Fruit'],JSON '{"name":"apple","price":3}'),(2,['Fruit'],JSON '{"name":"pear","price":4}');
        CREATE PROPERTY GRAPH catalog NODE TABLES(items KEY(id) LABEL Product PROPERTIES(id) DYNAMIC LABEL(labels) DYNAMIC PROPERTIES(props));"#)?;
    let r=db.query("GRAPH catalog MATCH (p:Fruit {name:'apple'}) RETURN p.id AS id, STRING(p.name) AS item, INT64(p['price']) AS price,p IS LABELED Active AS active,PROPERTY_EXISTS(p,'name') AS known")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(1),
            Text("apple".into()),
            Int(3),
            Bool(true),
            Bool(true)
        ]]
    );
    let r = db.query("GRAPH catalog MATCH (p:Active) RETURN LABELS(p) AS labels")?;
    assert_eq!(
        r.rows,
        [vec![Array(vec![
            Text("Product".into()),
            Text("Active".into()),
            Text("Fruit".into())
        ])]]
    );
    Ok(())
}
#[test]
fn graph_aggregate_measure() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE sales(id INT64, amount INT64);
        INSERT sales VALUES(1,20),(2,30),(3,15);
        CREATE PROPERTY GRAPH report NODE TABLES(sales KEY(id) LABEL Sale PROPERTIES(id,MEASURE(SUM(amount)) AS total, MEASURE(COUNT(*)) AS n));")?;
    let r = db.query(
        "GRAPH report MATCH (s:Sale) WHERE s.id>1 RETURN AGG(s.total) AS total,AGG(s.n) AS n",
    )?;
    assert_eq!(r.rows, [vec![Int(45), Int(2)]]);
    Ok(())
}

#[test]
fn graph_indexed_join_avoids_cartesian_product() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE people(id INT64); INSERT people SELECT id FROM UNNEST(GENERATE_ARRAY(1,300)) id;
        CREATE TABLE friends(src INT64,dst INT64); INSERT friends SELECT id,id+1 FROM people WHERE id<300;
        CREATE PROPERTY GRAPH g NODE TABLES(people KEY(id) LABEL Person PROPERTIES(id)) EDGE TABLES(friends KEY(src,dst) SOURCE KEY(src) REFERENCES people(id) DESTINATION KEY(dst) REFERENCES people(id) LABEL Knows);")?;
    let r = db.query("GRAPH g MATCH (a)-[e]->(b) RETURN COUNT(*) AS pairs")?;
    assert_eq!(r.rows, [vec![Int(299)]]);
    let r = db.query("SELECT COUNT(*) FROM people a JOIN people b ON a.id=b.id AND a.id<=100")?;
    assert_eq!(r.rows, [vec![Int(100)]]);
    Ok(())
}

#[test]
fn graph_bounded_path_lengths() -> ResultOf<()> {
    let mut db = graph_db()?;
    let r=db.query("GRAPH social MATCH p=(a)-[e]->{1,3}(b) RETURN a.name AS src,b.name AS dst,PATH_LENGTH(p) AS hops,ARRAY_LENGTH(e) AS edges ORDER BY hops,src")?;
    assert_eq!(
        r.rows,
        [
            vec![Text("Ada".into()), Text("Bob".into()), Int(1), Int(1)],
            vec![Text("Bob".into()), Text("Cy".into()), Int(1), Int(1)],
            vec![Text("Ada".into()), Text("Cy".into()), Int(2), Int(2)]
        ]
    );
    let r = db.query("GRAPH social MATCH p=(a)-[e]->{0,2}(b) RETURN COUNT(*) AS paths")?;
    assert_eq!(r.rows, [vec![Int(6)]]);
    let r = db.query("GRAPH social MATCH p=(a)-[e]->{2}(b) RETURN b.name AS target")?;
    assert_eq!(r.rows, [vec![Text("Cy".into())]]);
    assert!(
        db.query("GRAPH social MATCH p=(a)-[e]->{1,90}(b) RETURN b.name")
            .is_err()
    );
    Ok(())
}

#[test]
fn graph_compound_label_filters() -> ResultOf<()> {
    let mut db = graph_db()?;
    db.script("CREATE TABLE places(id INT64,name STRING);INSERT places VALUES(4,'Kyoto');CREATE PROPERTY GRAPH mixed NODE TABLES (people KEY(id) LABEL Person PROPERTIES(id,name),places KEY(id) LABEL City PROPERTIES(id,name));")?;
    let r = db.query(
        "GRAPH mixed MATCH (n:Person|City) FILTER n.id>=3 RETURN n.name AS title ORDER BY title",
    )?;
    assert_eq!(
        r.rows,
        [vec![Text("Cy".into())], vec![Text("Kyoto".into())]]
    );
    let r = db.query("GRAPH mixed MATCH (n:!Person) RETURN n.name AS title")?;
    assert_eq!(r.rows, [vec![Text("Kyoto".into())]]);
    let r = db.query("GRAPH mixed MATCH (n) RETURN COUNT(*) AS total")?;
    assert_eq!(r.rows, [vec![Int(4)]]);
    Ok(())
}

impl Node<'_> {
    pub(super) fn has_write(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "PipeInsert" | "PipeCreateTable" | "GqlInsert" | "GqlDelete" | "GqlSet" | "GqlRemove"
        ) || self.children.iter().any(Node::has_write)
    }
    pub(super) fn has_graph_write(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "GqlInsert" | "GqlDelete" | "GqlSet" | "GqlRemove"
        ) || self.children.iter().any(Node::has_graph_write)
    }
}
impl Element {
    fn target(&self, name: &str) -> ResultOf<String> {
        self.writable
            .get(&name.to_ascii_lowercase())
            .map(|s| quote(s))
            .ok_or_else(|| format!("property {name} is not a writable source column"))
    }
}
impl Graph {
    // All writes re-enter the normal SQL mutation planner, including its
    // generated-column, uniqueness, constraint and transaction checks.
    fn write(&self, node: &Node) -> ResultOf<String> {
        let operations = ["GqlInsert", "GqlDelete", "GqlSet", "GqlRemove"]
            .into_iter()
            .flat_map(|k| node.all(k))
            .collect::<Vec<_>>();
        let [op] = operations.as_slice() else {
            return Err("expected one terminal graph mutation".into());
        };
        if !node.all("GqlReturn").is_empty() {
            return Err("expected non-returning graph mutation".into());
        }
        let bindings = self.bindings(node)?;
        let [selected] = bindings.as_slice() else {
            return Err("ambiguous graph mutation target".into());
        };
        let mut p = Pattern {
            graph: self,
            selected: selected.clone(),
            vars: BTreeMap::new(),
            paths: BTreeMap::new(),
            walk: None,
            repeated_edge: None,
            groups: BTreeMap::new(),
            sources: vec![],
            joins: vec![],
            conditions: vec![],
        };
        for path in node.all("GraphPathPattern") {
            p.add(path, &mut std::iter::empty())?;
        }
        for clause in node.all("WhereClause") {
            let condition = clause.children.first().ok_or("missing graph predicate")?;
            p.conditions.push(format!("({})", p.rewrite(condition)?));
        }
        let mut source = if p.sources.is_empty() {
            String::new()
        } else {
            format!(" FROM {}", p.from_clause())
        };
        if !p.conditions.is_empty() {
            source.push_str(&format!(" WHERE {}", p.conditions.join(" AND ")))
        }
        if op.kind == "GqlInsert" {
            let [path] = op.children.as_slice() else {
                return Err("one insertion path required".into());
            };
            let (filler, endpoints) = match path.children.as_slice() {
                [n] => (n.get("GraphInsertElementPatternFiller")?, None),
                [a, e, b] => {
                    let mut ends = [
                        a.get("GraphInsertElementPatternFiller")?
                            .key()?
                            .to_ascii_lowercase(),
                        b.get("GraphInsertElementPatternFiller")?
                            .key()?
                            .to_ascii_lowercase(),
                    ];
                    if e.span.starts_with('<') {
                        ends.swap(0, 1)
                    } else if !e.span.ends_with('>') {
                        return Err("insert requires a directed edge".into());
                    }
                    (e.get("GraphInsertElementPatternFiller")?, Some(ends))
                }
                _ => return Err("expected one node or edge insertion".into()),
            };
            let label = filler.find("GraphLabelFilter");
            let mut matching = vec![];
            for table in self.elements.values() {
                if table.refs.is_empty() != endpoints.is_none() {
                    continue;
                }
                if let Some(label) = label
                    && table.label_expr("candidate", label)? != "TRUE"
                {
                    continue;
                }
                matching.push(table);
            }
            let [target] = matching.as_slice() else {
                return Err("expected one graph insert target".into());
            };
            let mut cols = vec![];
            let mut exprs = vec![];
            if let Some(ends) = endpoints {
                for (var, link) in ends.into_iter().zip(&target.refs) {
                    let element = p.vars.get(&var).ok_or("missing matched endpoint")?;
                    if !eq(&element.alias, &link.node) {
                        return Err("incorrect endpoint table".into());
                    }
                    let keys = if link.keys.is_empty() {
                        &element.keys
                    } else {
                        &link.keys
                    };
                    if keys.len() != link.edge.len() {
                        return Err("invalid endpoint keys".into());
                    }
                    for (key, edge) in keys.iter().zip(&link.edge) {
                        cols.push(quote(edge));
                        exprs.push(key_field(&var, key))
                    }
                }
            }
            for pair in filler.all("GraphPropertyNameAndValue") {
                cols.push(target.target(&pair.key()?)?);
                exprs.push(p.rewrite(pair.children.get(1).ok_or("missing property value")?)?);
            }
            if cols.is_empty() {
                return Err("missing inserted properties".into());
            }
            return Ok(format!(
                "INSERT INTO {} ({}) SELECT {}{source}",
                quote(&target.source),
                cols.join(","),
                exprs.join(",")
            ));
        }
        let deleting = op.kind == "GqlDelete";
        let mut var = None;
        let mut changes = vec![];
        if deleting {
            if op.span.to_ascii_uppercase().starts_with("DETACH") {
                return Err("DETACH DELETE requires multi-table mutation".into());
            }
            let [item] = op.children.as_slice() else {
                return Err("expected one graph delete target".into());
            };
            var = Some(item.key()?.to_ascii_lowercase());
        } else {
            for item in &op.children {
                let path = item.get("PathExpression")?.ids();
                let [v, key] = path.as_slice() else {
                    return Err("expected a property target".into());
                };
                let v = v.to_ascii_lowercase();
                if var.as_ref().is_some_and(|old| old != &v) {
                    return Err("expected one graph update target".into());
                }
                let target = p.vars.get(&v).ok_or("unknown update target")?;
                let col = target.target(key)?;
                let value = if op.kind == "GqlRemove" {
                    "NULL".into()
                } else {
                    p.rewrite(item.children.get(1).ok_or("missing value")?)?
                };
                changes.push((col, value));
                var = Some(v)
            }
        }
        let var = var.ok_or("missing graph mutation variable")?;
        let target = p.vars.get(&var).ok_or("unknown mutation target")?;
        let table = quote(&target.source);
        let mut projected = vec![];
        let mut keys = vec![];
        for (i, col) in target.keys.iter().enumerate() {
            projected.push(format!("{} AS k{i}", key_field(&var, col)));
            keys.push(format!("__target.{}=__patch.k{i}", quote(col)));
        }
        if keys.is_empty() {
            return Err("graph mutation requires keys".into());
        }
        let key = keys.join(" AND ");
        if deleting {
            let fields = projected.join(",");
            return Ok(format!(
                "DELETE FROM {table} AS __target WHERE EXISTS (SELECT 1 FROM (SELECT {fields}{source}) AS __patch WHERE {key})"
            ));
        }
        let mut assignments = vec![];
        for (i, (col, value)) in changes.into_iter().enumerate() {
            if eq(value.trim(), "NULL") {
                // Leave an untyped NULL in assignment position so that the
                // guest resolves it against the destination column type.
                assignments.push(format!("{col}=NULL"));
                continue;
            }
            projected.push(format!("({value}) AS v{i}"));
            assignments.push(format!("{col}=__patch.v{i}"))
        }
        let set = assignments.join(",");
        let fields = projected.join(",");
        Ok(format!(
            "UPDATE {table} AS __target SET {set} FROM (SELECT {fields}{source}) AS __patch WHERE {key}"
        ))
    }
}

#[test]
fn graph_terminal_mutations() -> ResultOf<()> {
    let mut db = graph_db()?;
    assert_eq!(
        db.execute("GRAPH social INSERT (a:Person {id:4,name:'Dee'})")?,
        1
    );
    assert_eq!(
        db.execute("GRAPH social MATCH (a:Person) WHERE a.id=4 SET a.name=UPPER(a.name)")?,
        1
    );
    assert_eq!(
        db.query("SELECT name FROM people WHERE id=4")?.rows,
        [vec![Text("DEE".into())]]
    );
    assert_eq!(
        db.execute(
            "GRAPH social MATCH (a:Person {id:3}), (b:Person {id:4}) INSERT (a)-[:Knows]->(b)"
        )?,
        1
    );
    assert_eq!(
        db.query("SELECT dst FROM friends WHERE src=3")?.rows,
        [vec![Int(4)]]
    );
    let r=db.script("BEGIN TRANSACTION; GRAPH social MATCH (a:Person) WHERE a.id=4 REMOVE a.name; ROLLBACK; SELECT name FROM people WHERE id=4")?;
    assert_eq!(r.rows, [vec![Text("DEE".into())]]);
    assert_eq!(
        db.execute("GRAPH social MATCH (a:Person)-[e:Knows]->(b:Person) WHERE b.id=4 DELETE e")?,
        1
    );
    assert_eq!(
        db.execute("GRAPH social MATCH (a:Person) WHERE a.id=4 DELETE a")?,
        1
    );
    assert!(db.query("SELECT * FROM people WHERE id=4")?.rows.is_empty());
    Ok(())
}

impl Graph {
    // Materialize directed adjacency once. Each recursive step extends the
    // frontier over indexed endpoints and carries only values and identities.
    fn walk(&self, n: &Node, path: &Node, segment: &Node) -> ResultOf<String> {
        let mut bindings = self.bindings(n)?;
        if bindings.len() != 1 {
            return Err("ambiguous repeated graph path".into());
        }
        let nodes = path
            .children
            .iter()
            .filter(|v| v.kind == "GraphNodePattern")
            .collect::<Vec<_>>();
        let [start, end] = &nodes[..] else {
            return Err("expected one repeated edge between two nodes".into());
        };
        let edge = segment.get("GraphEdgePattern")?;
        let selected = bindings.remove(0);
        let make = || Pattern {
            graph: self,
            selected: selected.clone(),
            vars: BTreeMap::new(),
            paths: BTreeMap::new(),
            walk: None,
            repeated_edge: None,
            groups: BTreeMap::new(),
            sources: vec![],
            joins: vec![],
            conditions: vec![],
        };
        let mut result = make();
        let a = result.bind(start, false)?;
        let b = result.bind(end, false)?;
        let node = result.vars[&a];
        if node.alias != result.vars[&b].alias {
            return Err("repetition requires a common node table".into());
        }
        result.walk = path.find("Identifier").map(|n| n.id.to_ascii_lowercase());
        result.repeated_edge = edge
            .find("GraphElementPatternFiller")
            .and_then(|f| f.find("Identifier"))
            .map(|id| id.id.to_ascii_lowercase());
        let anonymous = Node {
            kind: "GraphNodePattern".into(),
            span: "()",
            id: String::new(),
            children: vec![],
        };
        let mut step = make();
        step.selected
            .insert(binding_key(&anonymous), node.alias.to_ascii_lowercase());
        let x = step.bind(&anonymous, true)?;
        let e = step.bind(edge, false)?;
        let y = step.bind(&anonymous, true)?;
        step.join(&x, &e, &y, edge)?;
        let cost = edge
            .find("GraphElementPatternFiller")
            .and_then(|f| {
                f.children.iter().find(|item| {
                    !matches!(
                        item.kind.as_str(),
                        "Identifier"
                            | "GraphLabelFilter"
                            | "GraphPropertySpecification"
                            | "WhereClause"
                    )
                })
            })
            .map(|expr| step.rewrite(expr))
            .transpose()?;
        let weight = cost.as_ref().map_or_else(
            || "1.0".to_string(),
            |sql| format!("CAST(({sql}) AS DOUBLE)"),
        );
        let mut links = format!(
            "SELECT {} AS src,{} AS dst,{} AS eid,{} AS vertex,{} AS link,{weight} AS weight FROM {}",
            step.id(&x)?,
            step.id(&y)?,
            step.id(&e)?,
            quote(&y),
            quote(&e),
            step.from_clause()
        );
        if !step.conditions.is_empty() {
            links.push_str(&format!(" WHERE {}", step.conditions.join(" AND ")))
        }
        let mode = path
            .find("GraphPathMode")
            .map(|v| v.span.trim().to_ascii_uppercase())
            .unwrap_or_else(|| "WALK".into());
        let prefix = path.find("GraphPathSearchPrefix").map(|v| {
            v.span
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_uppercase()
        });
        let (lo, hi) = if let Some(q) = segment.find("SymbolQuantifier") {
            match q.span {
                "+" => (1, None),
                "*" => (0, None),
                "?" => (0, Some(1)),
                _ => return Err("invalid path quantifier".into()),
            }
        } else if let Some(q) = segment.find("BoundedQuantifier")
            && q.children.last().is_some_and(|b| b.span.trim().is_empty())
        {
            let lower = q
                .children
                .first()
                .ok_or("missing path lower bound")?
                .span
                .trim();
            (
                lower
                    .parse::<usize>()
                    .map_err(|_| "invalid path lower bound")?,
                None,
            )
        } else {
            let bounds = quantifier(segment)?;
            (*bounds.start(), Some(*bounds.end()))
        };
        let mut checks = Vec::<String>::new();
        if let Some(max) = hi {
            checks.push(format!("w.hops<{max}"))
        }
        match mode.as_str() {
            "ACYCLIC" => checks.push("NOT ARRAY_INCLUDES(w.node_ids,l.dst)".into()),
            "TRAIL" => checks.push("NOT ARRAY_INCLUDES(w.edge_ids,l.eid)".into()),
            "SIMPLE" => checks
                .push("w.acyclic AND (w.src=l.dst OR NOT ARRAY_INCLUDES(w.node_ids,l.dst))".into()),
            "WALK" if hi.is_some() => {}
            "WALK" if prefix.is_some() => checks
                .push("w.acyclic AND (w.src=l.dst OR NOT ARRAY_INCLUDES(w.node_ids,l.dst))".into()),
            _ => return Err("unbounded WALK requires a finite path search".into()),
        }
        let cheapest = prefix.as_deref().is_some_and(|s| s.contains("CHEAPEST"));
        if cost.is_some() && !cheapest {
            return Err("COST requires a cheapest path search".into());
        }
        let metric = if cheapest { "total_cost" } else { "hops" };
        let ranking = match prefix.as_deref() {
            None => String::new(),
            Some("ALL SHORTEST" | "ALL CHEAPEST") => {
                format!(" QUALIFY RANK() OVER(PARTITION BY src,dst ORDER BY {metric})=1")
            }
            Some("ANY" | "ANY SHORTEST" | "ANY CHEAPEST") => {
                format!(" QUALIFY ROW_NUMBER() OVER(PARTITION BY src,dst ORDER BY {metric})=1")
            }
            Some(prefix) if prefix.starts_with("SHORTEST ") || prefix.starts_with("CHEAPEST ") => {
                let count = prefix[9..]
                    .parse::<usize>()
                    .map_err(|_| "invalid path count")?;
                if count == 0 {
                    return Err("zero path count".into());
                }
                format!(
                    " QUALIFY ROW_NUMBER() OVER(PARTITION BY src,dst ORDER BY {metric})<={count}"
                )
            }
            _ => return Err("unknown path search prefix".into()),
        };
        let source = &step.sources[0].1;
        let id = step.id(&x)?;
        let seed = quote(&x);
        let guard = checks.join(" AND ");
        let ctes=format!("WITH RECURSIVE __links AS ({links}), __reach AS (
            SELECT {id} AS src,{id} AS dst,0 AS hops,0.0 AS total_cost,[{id}] AS node_ids,ARRAY<STRING>[] AS edge_ids,[{seed}] AS nodes,ARRAY(SELECT link FROM __links WHERE FALSE) AS edges,TRUE AS trail,TRUE AS acyclic,TRUE AS simple FROM {source}
            UNION ALL
            SELECT w.src,l.dst,w.hops+1,w.total_cost+IF(l.weight>=0 AND NOT IS_INF(l.weight),l.weight,ERROR('invalid edge weight')),ARRAY_CONCAT(w.node_ids,[l.dst]),ARRAY_CONCAT(w.edge_ids,[l.eid]),ARRAY_CONCAT(w.nodes,[l.vertex]),ARRAY_CONCAT(w.edges,[l.link]),
                w.trail AND NOT ARRAY_INCLUDES(w.edge_ids,l.eid),w.acyclic AND NOT ARRAY_INCLUDES(w.node_ids,l.dst),
                w.acyclic AND (w.src=l.dst OR NOT ARRAY_INCLUDES(w.node_ids,l.dst))
            FROM __reach AS w JOIN __links AS l ON w.dst=l.src WHERE {guard}
        ), __walk AS (SELECT * FROM __reach WHERE hops>={lo}{ranking})");
        result.sources.insert(0, ("__walk".into(), "__walk".into()));
        result.joins.push((
            "__walk".into(),
            a.clone(),
            format!("__walk.src={}", result.id(&a)?),
        ));
        result.joins.push((
            "__walk".into(),
            b.clone(),
            format!("__walk.dst={}", result.id(&b)?),
        ));
        for condition in n.all("WhereClause") {
            result.conditions.push(
                result.rewrite(
                    condition
                        .children
                        .first()
                        .ok_or("missing graph condition")?,
                )?,
            )
        }
        let columns = n.find("Select");
        let projection = match columns {
            Some(c) => c.get("SelectList")?,
            None => n
                .all("GqlReturn")
                .first()
                .ok_or("expected path result")?
                .get("Select")?,
        };
        let mut sql = format!(
            "{ctes} SELECT {} FROM {}",
            result.rewrite(projection)?,
            result.from_clause()
        );
        if !result.conditions.is_empty() {
            sql.push_str(&format!(" WHERE {}", result.conditions.join(" AND ")))
        }
        if let Some(tail) = n.all("GqlOrderByAndPage").first() {
            sql.push(' ');
            sql.push_str(tail.span)
        }
        Ok(if columns.is_some() {
            format!("({sql})")
        } else {
            sql
        })
    }
}
#[test]
fn graph_recursive_shortest_and_path_modes() -> ResultOf<()> {
    let mut db = graph_db()?;
    db.execute("INSERT friends VALUES (3,1)")?;
    let r=db.query("GRAPH social MATCH p=ANY SHORTEST (a:Person)-[:Knows]->+(b:Person) WHERE a.id=1 AND b.id=3 RETURN PATH_LENGTH(p) AS steps,ARRAY_LENGTH(NODES(p)) AS vertices,IS_TRAIL(p) AS trail")?;
    assert_eq!(r.rows, [vec![Int(2), Int(3), Bool(true)]]);
    let r=db.query("GRAPH social MATCH p=TRAIL (a:Person)-[:Knows]->*(b:Person) WHERE a.id=1 AND b.id=1 RETURN PATH_LENGTH(p) AS steps ORDER BY steps")?;
    assert_eq!(r.rows, [vec![Int(0)], vec![Int(3)]]);
    let r=db.query("GRAPH social MATCH p=ACYCLIC (a:Person)-[:Knows]->{1,3}(b:Person) WHERE a.id=1 RETURN COUNT(*) AS n")?;
    assert_eq!(r.rows, [vec![Int(2)]]);
    Ok(())
}

#[test]
fn graph_cheapest_weighted_search() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE cities(id INT64);INSERT cities VALUES(1),(2),(3);
        CREATE TABLE routes(a INT64,b INT64,cost INT64);INSERT routes VALUES(1,3,9),(1,2,2),(2,3,3);
        CREATE PROPERTY GRAPH roads NODE TABLES (cities KEY(id) LABEL City)
        EDGE TABLES (routes KEY(a,b) SOURCE KEY(a) REFERENCES cities(id) DESTINATION KEY(b) REFERENCES cities(id) LABEL Route);")?;
    let r=db.query("GRAPH roads MATCH p=ANY CHEAPEST (a:City)-[e:Route COST e.cost]->+(b:City) WHERE a.id=1 AND b.id=3 RETURN PATH_LENGTH(p) AS steps")?;
    assert_eq!(r.rows, [vec![Int(2)]]);
    let r=db.query("GRAPH roads MATCH p=ALL SHORTEST (a:City)-[e:Route]->+(b:City) WHERE a.id=1 AND b.id=3 RETURN PATH_LENGTH(p) AS steps")?;
    assert_eq!(r.rows, [vec![Int(1)]]);
    Ok(())
}
