//! Prioritized pattern matching for MATCH_RECOGNIZE. The guest resolves
//! variable predicates, navigation columns, partition keys and measures.
use super::*;

enum Pattern {
    Empty,
    Anchor(bool),
    Variable(usize),
    Choice(bool, Vec<Pattern>),
    Repeat(Box<Pattern>, Box<Expr>, Option<Box<Expr>>, bool),
}
enum Measure {
    Aggregate(Box<Aggregate>),
    Pick(Expr, bool),
}
pub(in super::super) struct Match {
    partition: Vec<Column>,
    order: Vec<Order>,
    definitions: Vec<(String, Expr)>,
    pattern: Pattern,
    next: bool,
    output: [Column; 3],
    measures: Vec<(Option<usize>, Column, Measure)>,
    windows: Vec<Window>,
    longest: Option<Expr>,
}
fn variable(definitions: &[(String, Expr)], name: &str) -> ResultOf<usize> {
    definitions
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("unknown pattern variable {name}"))
}

impl Analyzer {
    fn match_pattern(&mut self, n: &[u8], defs: &[(String, Expr)], depth: u8) -> ResultOf<Pattern> {
        if depth > 48 {
            return Err("pattern depth limit".into());
        }
        Ok(match self.num("w_1293_23", n)? {
            269 => Pattern::Empty,
            270 => Pattern::Variable(variable(defs, &string(&self.read("w_1275_5", n)?)?)?),
            271 => {
                let choice = match self.num("w_1271_11", n)? {
                    2 => false,
                    3 => true,
                    _ => return Err("unknown pattern operation".into()),
                };
                let parts = self
                    .list("w_1271_13", n)?
                    .iter()
                    .map(|c| self.match_pattern(c, defs, depth + 1))
                    .collect::<ResultOf<_>>()?;
                Pattern::Choice(choice, parts)
            }
            272 => {
                let child = self.read("w_1273_14", n)?;
                let min = self.read("w_1273_10", n)?;
                let max = self.read("w_1273_23", n)?;
                Pattern::Repeat(
                    Box::new(self.match_pattern(&child, defs, depth + 1)?),
                    Box::new(self.expr(&min)?),
                    if max.is_empty() {
                        None
                    } else {
                        Some(Box::new(self.expr(&max)?))
                    },
                    self.num("w_1273_8", n)? != 0,
                )
            }
            277 => Pattern::Anchor(self.num("w_1265_5", n)? == 2),
            k => return Err(format!("unsupported row pattern {k}")),
        })
    }
    pub(super) fn match_scan(&mut self, n: &[u8]) -> ResultOf<Op> {
        let input = self.input("w_1277_20", n)?;
        let mut partition = vec![];
        let p = self.read("w_1277_37", n)?;
        if !p.is_empty() {
            for c in self.list("w_1455_22", &p)? {
                partition.push(self.column("w_925_6", &c)?)
            }
        }
        let o = self.read("w_1277_36", n)?;
        let order = if o.is_empty() {
            vec![]
        } else {
            self.order("w_1453_16", &o)?
        };
        let mut defs = vec![];
        for d in self.list("w_1277_40", n)? {
            let name = string(&self.read("w_1279_8", &d)?)?;
            let expr = self.read("w_1279_12", &d)?;
            defs.push((name, self.expr(&expr)?));
        }
        let raw = self.read("w_1277_38", n)?;
        let pattern = self.match_pattern(&raw, &defs, 0)?;
        let next = self.num("w_1277_12", n)? == 3;
        let output = [
            self.column("w_1277_22", n)?,
            self.column("w_1277_24", n)?,
            self.column("w_1277_18", n)?,
        ];
        let mut measures = vec![];
        for g in self.list("w_1277_26", n)? {
            let key = self.read("w_1281_15", &g)?;
            let var = if key.is_empty() {
                None
            } else {
                Some(variable(&defs, &string(&self.read("w_1275_5", &key)?)?)?)
            };
            for (col, expr) in self.computed("w_1281_9", &g)? {
                let f = self.read("w_1102_22", &expr)?;
                let name = string(&self.read("w_700_31", &f)?)?;
                let m = if matches!(name.as_str(), "first" | "last") {
                    let (_, mut args, _) = self.function(&expr)?;
                    Measure::Pick(
                        args.pop().ok_or("missing navigation argument")?,
                        name == "last",
                    )
                } else {
                    Measure::Aggregate(Box::new(self.aggregate(&expr, 0)?))
                };
                measures.push((var, col, m));
            }
        }
        let mut windows = vec![];
        for w in self.list("w_1277_14", n)? {
            let window = self.window(&w)?;
            if !window.calls.is_empty() {
                windows.push(window)
            }
        }
        let mut longest = None;
        for opt in self.list("w_1277_32", n)? {
            if !string(&self.read("w_1301_10", &opt)?)?.eq_ignore_ascii_case("use_longest_match") {
                return Err("unsupported MATCH_RECOGNIZE option".into());
            }
            let value = self.read("w_1301_21", &opt)?;
            longest = Some(self.expr(&value)?);
        }
        Ok(Op::Match(
            input,
            Box::new(Match {
                partition,
                order,
                definitions: defs,
                pattern,
                next,
                output,
                measures,
                windows,
                longest,
            }),
        ))
    }
}

#[derive(Clone, Copy)]
enum Instruction {
    Accept,
    Branch(usize, usize),
    Anchor(bool, usize),
    Consume(usize, usize),
}
fn append(code: &mut Vec<Instruction>, ins: Instruction) -> ResultOf<usize> {
    if code.len() >= 65536 {
        return Err("row pattern program limit".into());
    }
    let at = code.len();
    code.push(ins);
    Ok(at)
}
impl Pattern {
    fn compile(
        &self,
        code: &mut Vec<Instruction>,
        mut next: usize,
        outer: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<usize> {
        db.work(1)?;
        match self {
            Self::Empty => Ok(next),
            Self::Anchor(begin) => append(code, Instruction::Anchor(*begin, next)),
            Self::Variable(id) => append(code, Instruction::Consume(*id, next)),
            Self::Choice(false, parts) => {
                for p in parts.iter().rev() {
                    next = p.compile(code, next, outer, db)?
                }
                Ok(next)
            }
            Self::Choice(true, parts) => {
                let mut options = parts.iter().rev();
                let mut entry = options
                    .next()
                    .ok_or("empty pattern choice")?
                    .compile(code, next, outer, db)?;
                for p in options {
                    let first = p.compile(code, next, outer, db)?;
                    entry = append(code, Instruction::Branch(first, entry))?;
                }
                Ok(entry)
            }
            Self::Repeat(p, lo, hi, reluctant) => {
                let bound = |arg: &Expr| -> ResultOf<usize> {
                    let v = nonnegative(arg.eval(outer, db)?)?;
                    if v > 65536 {
                        return Err("pattern repetition limit".into());
                    }
                    Ok(v)
                };
                let min = bound(lo)?;
                let fork = |a, b| {
                    if *reluctant {
                        Instruction::Branch(b, a)
                    } else {
                        Instruction::Branch(a, b)
                    }
                };
                if let Some(hi) = hi {
                    let max = bound(hi)?;
                    if max < min {
                        return Err("invalid pattern bounds".into());
                    }
                    for _ in min..max {
                        let branch = p.compile(code, next, outer, db)?;
                        next = append(code, fork(branch, next))?;
                    }
                } else {
                    let loop_start = append(code, Instruction::Accept)?;
                    let branch = p.compile(code, loop_start, outer, db)?;
                    code[loop_start] = fork(branch, next);
                    next = loop_start;
                }
                for _ in 0..min {
                    next = p.compile(code, next, outer, db)?
                }
                Ok(next)
            }
        }
    }
}

// Paths arriving at the same instruction and row have identical futures.
// Keep the first, highest-priority path. Track captures by predecessor
// index so that a branch does not copy a growing classifier sequence.
fn find(
    code: &[Instruction],
    entry: usize,
    start: usize,
    tests: &[Vec<bool>],
    longest: bool,
    db: &Execution<'_>,
) -> ResultOf<Option<Vec<usize>>> {
    let mut pending = vec![(entry, start, 0usize)];
    let mut trail = vec![(0usize, 0usize)];
    let mut seen = BTreeSet::new();
    let mut chosen = None;
    while let Some((pc, i, trace)) = pending.pop() {
        db.work(1)?;
        if !seen.insert((pc, i)) {
            continue;
        }
        db.bytes(64)?;
        match code[pc] {
            Instruction::Accept => {
                if chosen.is_none_or(|(end, _)| i > end) {
                    chosen = Some((i, trace))
                }
                if !longest {
                    break;
                }
            }
            Instruction::Branch(a, b) => {
                pending.push((b, i, trace));
                pending.push((a, i, trace));
            }
            Instruction::Anchor(begin, target) => {
                if i == if begin { 0 } else { tests.len() } {
                    pending.push((target, i, trace))
                }
            }
            Instruction::Consume(var, target) => {
                if i < tests.len() && tests[i][var] {
                    trail.push((trace, var));
                    pending.push((target, i + 1, trail.len() - 1))
                }
            }
        }
    }
    let Some((_, mut k)) = chosen else {
        return Ok(None);
    };
    let mut labels = vec![];
    while k != 0 {
        let (prev, id) = trail[k];
        labels.push(id);
        k = prev;
    }
    labels.reverse();
    Ok(Some(labels))
}

impl Match {
    pub(in super::super) fn run(
        &self,
        mut rows: Vec<Row>,
        outer: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<Vec<Row>> {
        let mut code = vec![Instruction::Accept];
        let entry = self.pattern.compile(&mut code, 0, outer, db)?;
        let longest = if let Some(v) = &self.longest {
            v.eval(outer, db)? == Bool(true)
        } else {
            false
        };
        for w in &self.windows {
            rows = w.evaluate(rows, db)?
        }
        let mut parts = BTreeMap::<Vec<Value>, Vec<Row>>::new();
        for r in rows {
            let key = self
                .partition
                .iter()
                .map(|id| lookup(&r, *id))
                .collect::<ResultOf<_>>()?;
            parts.entry(key).or_default().push(r);
        }
        let mut output = vec![];
        for mut rows in parts.into_values() {
            rows.sort_by(|a, b| compare(&self.order, a, b));
            let mut tests = Vec::with_capacity(rows.len());
            for r in &rows {
                db.work(self.definitions.len())?;
                tests.push(
                    self.definitions
                        .iter()
                        .map(|(_, e)| Ok(e.eval(r, db)? == Bool(true)))
                        .collect::<ResultOf<Vec<bool>>>()?,
                );
            }
            let mut i = 0;
            let mut serial = 0;
            while i < rows.len() {
                let Some(labels) = find(&code, entry, i, &tests, longest, db)? else {
                    i += 1;
                    continue;
                };
                serial += 1;
                let mut base = rows[i].clone();
                let [number, index, classifier] = self.output;
                base.insert(number, Int(serial));
                let mut matched = Vec::with_capacity(labels.len());
                for (k, &v) in labels.iter().enumerate() {
                    let mut r = rows[i + k].clone();
                    r.insert(number, Int(serial));
                    r.insert(index, Int(k as i64 + 1));
                    r.insert(classifier, Text(self.definitions[v].0.clone()));
                    matched.push((v, r));
                }
                for (filter, col, m) in &self.measures {
                    let mut input = matched
                        .iter()
                        .filter(|(id, _)| filter.is_none_or(|n| n == *id))
                        .map(|(_, r)| r);
                    let result = match m {
                        Measure::Pick(expr, last) => {
                            let r = if *last {
                                input.next_back()
                            } else {
                                input.next()
                            };
                            r.map(|r| expr.eval(r, db)).transpose()?.unwrap_or(Null)
                        }
                        Measure::Aggregate(func) => {
                            let mut state = Accumulator::new();
                            let limit = func.limit(&base, db)?;
                            for r in input {
                                state.push_group(func, r, db, limit)?
                            }
                            state.finish_group(func, db, limit, &base)?
                        }
                    };
                    base.insert(*col, result)
                }
                db.rows(1)?;
                output.push(base);
                i += if self.next { 1 } else { labels.len().max(1) };
            }
        }
        Ok(output)
    }
}

#[test]
fn pattern_greedy_and_classifiers() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT * FROM (SELECT x FROM UNNEST([1,2,3,4,5]) x) MATCH_RECOGNIZE(ORDER BY x MEASURES SUM(A.x) AS s,COUNT(B.x) AS c, MATCH_NUMBER() AS m, ARRAY_AGG(CLASSIFIER()) AS names, ARRAY_AGG(MATCH_ROW_NUMBER()) AS pos PATTERN (A+ B) DEFINE A AS x<3, B AS x>=3)")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(3),
            Int(1),
            Int(1),
            Array(vec![Text("A".into()), Text("A".into()), Text("B".into())]),
            Array(vec![Int(1), Int(2), Int(3)])
        ]]
    );
    Ok(())
}
#[test]
fn pattern_partition_and_navigation() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT * FROM (SELECT x, MOD(x,2) AS k FROM UNNEST([1,2,3,4,5]) x) MATCH_RECOGNIZE(PARTITION BY k ORDER BY x MEASURES FIRST(A.x) AS f,LAST(A.x) AS l, COUNT(*) AS c PATTERN (A+) DEFINE A AS x>0) ORDER BY k")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(0), Int(2), Int(4), Int(2)],
            vec![Int(1), Int(1), Int(5), Int(3)]
        ]
    );
    let r=db.query("SELECT * FROM (SELECT x FROM UNNEST([1,2,3,4,5]) x) MATCH_RECOGNIZE(ORDER BY x MEASURES COUNT(*) AS c PATTERN (A+) DEFINE A AS x>PREV(x) AND x<NEXT(x))")?;
    assert_eq!(r.rows, [vec![Int(3)]]);
    Ok(())
}
#[test]
fn pattern_choice_longest_overlap() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT * FROM (SELECT x FROM UNNEST([1,2,3]) x) MATCH_RECOGNIZE(ORDER BY x MEASURES COUNT(*) AS c AFTER MATCH SKIP TO NEXT ROW PATTERN (A | A{2,3}) DEFINE A AS x>0 OPTIONS(use_longest_match=true))")?;
    assert_eq!(r.rows, [vec![Int(3)], vec![Int(2)], vec![Int(1)]]);
    Ok(())
}
#[test]
fn session_attributes_survive_schema_changes() -> ResultOf<()> {
    let mut db = Database::with_context(
        vec![],
        "reader".into(),
        BTreeMap::from([("project".into(), "research".into())]),
    )?;
    db.execute("CREATE TABLE t(k INT64)")?;
    let r =
        db.query("SELECT SESSION_USER(),SECURE_CONTEXT('project'),SECURE_CONTEXT('missing')")?;
    assert_eq!(
        r.rows,
        [vec![Text("reader".into()), Text("research".into()), Null]]
    );
    Ok(())
}
#[test]
fn window_first_and_last_flags() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT IS_FIRST(1) OVER(ORDER BY x),IS_LAST(1) OVER(ORDER BY x) FROM UNNEST([1,2,3]) x ORDER BY x")?;
    assert_eq!(
        r.rows,
        [
            vec![Bool(true), Bool(false)],
            vec![Bool(false), Bool(false)],
            vec![Bool(false), Bool(true)]
        ]
    );
    Ok(())
}
