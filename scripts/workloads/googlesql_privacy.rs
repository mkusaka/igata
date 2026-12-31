//! Explicit provider boundary for anonymization and differential privacy.
//! Only the provider can release output. A missing provider, a refusal, or
//! an invalid result never falls through to ordinary aggregation.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivacyMode {
    Anonymization,
    DifferentialPrivacy,
}

// The guest also registers report variants and rewrite-internal helper
// names. They are not executable through this simple provider boundary.
fn supported_call(mode: PrivacyMode, name: &str) -> bool {
    match mode {
        PrivacyMode::Anonymization => matches!(
            name,
            "$anon_count_star"
                | "anon_avg"
                | "anon_count"
                | "anon_percentile_cont"
                | "anon_quantiles"
                | "anon_stddev_pop"
                | "anon_sum"
                | "anon_var_pop"
        ),
        PrivacyMode::DifferentialPrivacy => matches!(
            name,
            "$differential_privacy_approx_count_distinct"
                | "$differential_privacy_approx_quantiles"
                | "$differential_privacy_avg"
                | "$differential_privacy_count"
                | "$differential_privacy_count_star"
                | "$differential_privacy_percentile_cont"
                | "$differential_privacy_stddev_pop"
                | "$differential_privacy_sum"
                | "$differential_privacy_var_pop"
        ),
    }
}

/// One guest-resolved aggregate in output order.
pub struct PrivacyCall {
    pub name: String,
    pub output: Type,
    pub distinct: bool,
}

/// Input row with one evaluated argument tuple per aggregate. Privacy unit
/// identifiers may contain sensitive data. No input type implements Debug.
pub struct Contribution {
    pub unit: Option<Value>,
    pub group: Vec<Value>,
    pub arguments: Vec<Vec<Value>>,
}

/// All groups enter one invocation so the provider can apply contribution
/// bounds, selection, composition and release policy across the query.
pub struct PrivacyRequest {
    pub mode: PrivacyMode,
    pub options: BTreeMap<String, Value>,
    pub grouping: Vec<Type>,
    pub calls: Vec<PrivacyCall>,
    pub rows: Vec<Contribution>,
}

/// Trusted, caller-selected implementation. Return grouping columns followed
/// by aggregates in request order. Return None to refuse a release. Preparing
/// a statement retains its provider. Each execution is a separate invocation.
/// The trusted provider owns its release policy, accounting and any privacy
/// guarantees. This interface alone does not provide differential privacy.
pub trait PrivacyProvider {
    fn release(&self, request: &PrivacyRequest) -> Option<Vec<Vec<Value>>>;
}
impl Database {
    /// Clearing or replacing this provider affects new plans only. Existing
    /// prepared plans retain the provider they were explicitly bound to.
    pub fn set_privacy_provider(&mut self, provider: Option<Rc<dyn PrivacyProvider>>) {
        Rc::make_mut(&mut self.routines.session).privacy = provider;
        self.analyzer.session = self.routines.session.clone();
    }
}

struct Projection {
    id: Column,
    ty: Type,
    expr: Expr,
}
struct Call {
    id: Column,
    ty: Type,
    aggregate: Aggregate,
}
pub(in super::super) struct PrivateScan {
    input: Box<Scan>,
    provider: Rc<dyn PrivacyProvider>,
    mode: PrivacyMode,
    unit: Option<Expr>,
    options: BTreeMap<String, Expr>,
    groups: Vec<Projection>,
    calls: Vec<Call>,
}
impl Analyzer {
    pub(super) fn private_scan(&mut self, node: &[u8], kind: u64) -> ResultOf<Op> {
        let provider = self
            .session
            .privacy
            .clone()
            .ok_or("private aggregation requires an explicit provider")?;
        let (mode, method, threshold) = if kind == 222 {
            (PrivacyMode::DifferentialPrivacy, "w_1031_13", "w_1031_9")
        } else {
            (PrivacyMode::Anonymization, "w_873_9", "w_873_13")
        };
        if !self.read(threshold, node)?.is_empty()
            || !self.list("w_802_30", node)?.is_empty()
            || !self.list("w_802_26", node)?.is_empty()
        {
            return Err("unsupported rewritten private aggregation".into());
        }
        for c in self.list("w_802_18", node)? {
            if !c.is_empty() && (self.num("w_913_4", &c)? != 0 || self.collation(&c)?) {
                return Err("unsupported collated private grouping".into());
            }
        }
        let mut unit = None;
        let mut options = BTreeMap::new();
        for option in self.list(method, node)? {
            let name = string(&self.read("w_1301_10", &option)?)?.to_ascii_lowercase();
            let value = self.read("w_1301_21", &option)?;
            let value = self.expr(&value)?;
            let duplicate = if name == "privacy_unit_column" {
                unit.replace(value).is_some()
            } else {
                options.insert(name, value).is_some()
            };
            if duplicate {
                return Err("duplicate private aggregation option".into());
            }
        }
        let mut groups = vec![];
        for (id, expr) in self.computed("w_802_22", node)? {
            let ty = self.read("w_1075_10", &expr)?;
            groups.push(Projection {
                id,
                ty: self.declared_type(&ty)?,
                expr: self.expr(&expr)?,
            })
        }
        let mut calls = vec![];
        for (id, expr) in self.computed("w_802_14", node)? {
            let ty = self.read("w_1075_10", &expr)?;
            let aggregate = self.aggregate(&expr, 0)?;
            if !supported_call(mode, &aggregate.name) {
                return Err(format!("unsupported private aggregate {}", aggregate.name));
            }
            if aggregate.safe
                || aggregate.level.is_some()
                || aggregate.having.is_some()
                || aggregate.filter.is_some()
                || aggregate.collated
                || !aggregate.order.is_empty()
                || aggregate.limit.is_some()
                || aggregate.user.is_some()
                || aggregate.group_rows.is_some()
                || aggregate.deferred.is_some()
                || aggregate.pivot.is_some()
            {
                return Err("unsupported private aggregate modifiers".into());
            }
            calls.push(Call {
                id,
                ty: self.declared_type(&ty)?,
                aggregate,
            })
        }
        Ok(Op::Private(Box::new(PrivateScan {
            input: self.input("w_802_34", node)?,
            mode,
            provider,
            groups,
            calls,
            unit,
            options,
        })))
    }
}
impl PrivateScan {
    pub(in super::super) fn run(
        &self,
        db: &Execution<'_>,
        outer: &Row,
        recursive: Option<(&[Column], &[Row])>,
    ) -> ResultOf<Vec<Row>> {
        let options = self
            .options
            .iter()
            .map(|(name, e)| Ok((name.clone(), e.eval(outer, db)?)))
            .collect::<ResultOf<BTreeMap<_, _>>>()?;
        db.work(options.len())?;
        for (name, value) in &options {
            db.bytes(name.len())?;
            db.payload(value)?;
        }
        let input = self.input.rows_with(db, outer, recursive)?;
        let width = self
            .calls
            .iter()
            .fold(self.groups.len().saturating_add(1), |n, c| {
                n.saturating_add(c.aggregate.args.len())
            });
        db.work(input.len().saturating_mul(width))?;
        db.bytes(
            input
                .len()
                .saturating_mul(width)
                .saturating_mul(std::mem::size_of::<Value>()),
        )?;
        let mut rows = Vec::with_capacity(input.len());
        for row in input {
            let eval = |expr: &Expr| expr.eval(&row, db);
            let unit = self.unit.as_ref().map(eval).transpose()?;
            let group = self
                .groups
                .iter()
                .map(|g| eval(&g.expr))
                .collect::<ResultOf<Vec<_>>>()?;
            let arguments = self
                .calls
                .iter()
                .map(|c| {
                    c.aggregate
                        .args
                        .iter()
                        .map(eval)
                        .collect::<ResultOf<Vec<_>>>()
                })
                .collect::<ResultOf<Vec<_>>>()?;
            if let Some(unit) = &unit {
                db.payload(unit)?;
            }
            group
                .iter()
                .chain(arguments.iter().flatten())
                .try_for_each(|value| db.payload(value))?;
            rows.push(Contribution {
                unit,
                group,
                arguments,
            });
        }
        let request = PrivacyRequest {
            mode: self.mode,
            options,
            rows,
            grouping: self.groups.iter().map(|g| g.ty).collect(),
            calls: self
                .calls
                .iter()
                .map(|c| PrivacyCall {
                    name: c.aggregate.name.clone(),
                    output: c.ty,
                    distinct: c.aggregate.distinct,
                })
                .collect(),
        };
        let released = self
            .provider
            .release(&request)
            .ok_or("private aggregation provider refused release")?;
        let columns = self
            .groups
            .iter()
            .map(|g| (g.id, g.ty))
            .chain(self.calls.iter().map(|c| (c.id, c.ty)))
            .collect::<Vec<_>>();
        db.rows(released.len())?;
        db.work(released.len().saturating_mul(columns.len()))?;
        db.bytes(
            released.len().saturating_mul(
                std::mem::size_of::<Row>().saturating_add(
                    outer
                        .0
                        .len()
                        .saturating_add(columns.len())
                        .saturating_mul(std::mem::size_of::<(Column, Rc<Value>)>()),
                ),
            ),
        )?;
        let mut output = Vec::with_capacity(released.len());
        for selected in released {
            if selected.len() != columns.len() {
                return Err("invalid private result width".into());
            }
            let mut row = outer.clone();
            for (value, &(id, ty)) in selected.into_iter().zip(&columns) {
                if !ty.accepts(&value) {
                    return Err("invalid private result type".into());
                }
                db.payload(&value)?;
                row.insert(id, value)
            }
            output.push(row)
        }
        Ok(output)
    }
}
#[test]
fn explicit_privacy_provider() -> ResultOf<()> {
    struct TestProvider(u8);
    impl PrivacyProvider for TestProvider {
        fn release(&self, r: &PrivacyRequest) -> Option<Vec<Vec<Value>>> {
            if self.0 == 0 {
                return None;
            }
            if self.0 == 1 {
                return Some(vec![vec![]]);
            }
            if self.0 == 2 {
                return Some(vec![vec![Text("wrong".into())]]);
            }
            if r.mode == PrivacyMode::Anonymization {
                assert_eq!(r.calls[0].name, "$anon_count_star");
                return Some(vec![vec![Int(17)]]);
            }
            assert_eq!(r.options.get("epsilon"), Some(&number(1.0).ok()?));
            assert_eq!(r.calls[0].name, "$differential_privacy_count_star");
            assert_eq!(r.rows.len(), 3);
            assert_eq!(r.rows[0].unit, Some(Int(1)));
            if !r.grouping.is_empty() {
                assert_eq!(r.calls.len(), 2);
                assert_eq!(r.calls[1].name, "$differential_privacy_sum");
                assert_eq!(r.rows[0].group, [Int(1)]);
                assert_eq!(r.rows[0].arguments[1][0], Int(1));
                return Some(vec![vec![Int(1), Int(7), Int(8)]]);
            }
            Some(vec![vec![Int(41)]])
        }
    }
    assert!(!supported_call(
        PrivacyMode::Anonymization,
        "$anon_count_star_with_report_json"
    ));
    assert!(!supported_call(
        PrivacyMode::DifferentialPrivacy,
        "$differential_privacy_init_for_dp_approx_count_distinct"
    ));
    assert!(!supported_call(
        PrivacyMode::DifferentialPrivacy,
        "$count_star"
    ));
    let mut db = Database::new(vec![])?;
    let sql = "SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,2,3]) x";
    assert_eq!(
        db.query(sql).err().as_deref(),
        Some("private aggregation requires an explicit provider")
    );
    for (i, expected) in [
        "private aggregation provider refused release",
        "invalid private result width",
        "invalid private result type",
    ]
    .into_iter()
    .enumerate()
    {
        db.set_privacy_provider(Some(Rc::new(TestProvider(i as u8))));
        assert_eq!(db.query(sql).err().as_deref(), Some(expected));
    }
    db.set_privacy_provider(Some(Rc::new(TestProvider(3))));
    let p = db.prepare(sql)?;
    let r=db.query("SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) MOD(x,2) k, COUNT(*) n, SUM(x,contribution_bounds_per_group=>(0,5)) s FROM UNNEST([1,2,3]) x GROUP BY k")?;
    assert_eq!(r.rows, [vec![Int(1), Int(7), Int(8)]]);
    assert_eq!(db.query("SELECT WITH ANONYMIZATION OPTIONS(epsilon=1,delta=0.01) ANON_COUNT(*) FROM UNNEST([1,2]) x")?.rows,[vec![Int(17)]]);
    db.set_privacy_provider(None);
    assert_eq!(
        db.query(sql).err().as_deref(),
        Some("private aggregation requires an explicit provider")
    );
    assert_eq!(p.execute(&[])?.rows, [vec![Int(41)]]);
    Ok(())
}

#[test]
fn private_provider_output_quota() -> ResultOf<()> {
    struct OversizedProvider(Rc<Cell<u32>>);
    impl PrivacyProvider for OversizedProvider {
        fn release(&self, _: &PrivacyRequest) -> Option<Vec<Vec<Value>>> {
            self.0.set(self.0.get() + 1);
            Some(vec![vec![Int(1)]; 64])
        }
    }
    let calls = Rc::new(Cell::new(0));
    let mut db = Database::new(vec![])?;
    db.set_privacy_provider(Some(Rc::new(OversizedProvider(calls.clone()))));
    let p=db.prepare("SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,2,3]) x")?;
    let execution = Execution::new(&[]);
    execution.rows.set(32);
    assert_eq!(
        p.input.rows(&execution, &Row::default()).err().as_deref(),
        Some("native query limit exceeded")
    );
    assert_eq!(calls.get(), 1);
    let limited = Execution::new(&[]);
    limited.bytes.set(0);
    assert_eq!(
        p.input.rows(&limited, &Row::default()).err().as_deref(),
        Some("native query limit exceeded")
    );
    assert_eq!(calls.get(), 1);
    Ok(())
}

/// Experimental adapter to OpenDP for one ungrouped bounded COUNT(*).
/// The caller fixes a ceiling on epsilon and each unit's contribution.
/// One instance may authorize one invocation. This is not a privacy
/// guarantee for SQL, the data source, or multiple independent instances.
#[cfg(feature = "opendp")]
pub struct OpenDpCount {
    epsilon_ceiling: f64,
    per_unit: i64,
    used: Cell<bool>,
}
#[cfg(feature = "opendp")]
impl OpenDpCount {
    pub fn new(epsilon_ceiling: f64, per_unit: i64) -> ResultOf<Self> {
        if !epsilon_ceiling.is_finite()
            || epsilon_ceiling <= 0.0
            || !(1..=1_000_000).contains(&per_unit)
        {
            return Err("invalid OpenDP count policy".into());
        }
        Ok(Self {
            epsilon_ceiling,
            per_unit,
            used: Cell::new(false),
        })
    }
}
#[cfg(feature = "opendp")]
impl PrivacyProvider for OpenDpCount {
    fn release(&self, r: &PrivacyRequest) -> Option<Vec<Vec<Value>>> {
        use opendp::{
            domains::AtomDomain, measurements::make_laplace, measures::MaxDivergence,
            metrics::AbsoluteDistance,
        };
        if self.used.get() || r.mode != PrivacyMode::DifferentialPrivacy || !r.grouping.is_empty() {
            return None;
        }
        let [call] = r.calls.as_slice() else {
            return None;
        };
        if call.name != "$differential_privacy_count_star"
            || call.output != Type::Int64
            || call.distinct
        {
            return None;
        }
        if !r
            .options
            .keys()
            .all(|k| matches!(k.as_str(), "epsilon" | "delta" | "max_rows_contributed"))
        {
            return None;
        }
        let Double(epsilon) = r.options.get("epsilon")? else {
            return None;
        };
        let epsilon = epsilon.get();
        if !epsilon.is_finite() || epsilon <= 0.0 || epsilon > self.epsilon_ceiling {
            return None;
        }
        if let Some(delta) = r.options.get("delta")
            && !matches!(delta,Double(n) if (0.0..1.0).contains(&n.get()))
        {
            return None;
        }
        let cap = match r.options.get("max_rows_contributed") {
            None => self.per_unit,
            Some(Int(n)) if (1..=self.per_unit).contains(n) => *n,
            _ => return None,
        };
        let mut totals = BTreeMap::new();
        for row in &r.rows {
            if !row.group.is_empty() {
                return None;
            }
            let unit = row.unit.as_ref()?;
            if !matches!(unit, Int(_) | Text(_) | Bytes(_)) {
                return None;
            }
            let [args] = row.arguments.as_slice() else {
                return None;
            };
            if !args.iter().all(|v| v == &Null) {
                return None;
            }
            let count = totals.entry(unit).or_insert(0i64);
            if *count < cap {
                *count += 1
            }
        }
        let count = totals.into_values().try_fold(0i64, i64::checked_add)?;
        let scale = (cap as f64 / epsilon).next_up();
        if !scale.is_finite() {
            return None;
        }
        let m = make_laplace::<_, _, MaxDivergence>(
            AtomDomain::<i64>::default(),
            AbsoluteDistance::<i64>::default(),
            scale,
            None,
        )
        .ok()?;
        if !m.check(&cap, &epsilon).ok()? {
            return None;
        }
        self.used.set(true);
        Some(vec![vec![Int(m.invoke(&count).ok()?)]])
    }
}
#[cfg(feature = "opendp")]
#[test]
fn private_count_opendp() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.set_privacy_provider(Some(Rc::new(OpenDpCount::new(1.0, 1)?)));
    let sql = "SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,1,2]) x";
    assert!(db.query(&sql.replace("epsilon=1", "epsilon=2")).is_err());
    let first = db.prepare(sql)?;
    let second = db.prepare(sql)?;
    db.set_privacy_provider(None);
    assert!(db.query(sql).is_err());
    let result = first.execute(&[])?;
    assert!(matches!(result.rows[0][0], Int(_)));
    assert_eq!(
        second.execute(&[]).err().as_deref(),
        Some("private aggregation provider refused release")
    );
    Ok(())
}

#[cfg(feature = "opendp")]
#[test]
fn private_count_opendp_rejects_unsupported_requests() -> ResultOf<()> {
    assert!(OpenDpCount::new(f64::NAN, 1).is_err());
    assert!(OpenDpCount::new(1.0, 0).is_err());
    let provider = OpenDpCount::new(1.0, 1)?;
    let mut request = PrivacyRequest {
        mode: PrivacyMode::DifferentialPrivacy,
        options: BTreeMap::from([("epsilon".into(), number(1.0)?)]),
        grouping: vec![],
        calls: vec![PrivacyCall {
            name: "$differential_privacy_count_star".into(),
            output: Type::Int64,
            distinct: false,
        }],
        rows: vec![Contribution {
            unit: Some(Int(1)),
            group: vec![],
            arguments: vec![vec![]],
        }],
    };
    request.mode = PrivacyMode::Anonymization;
    assert!(provider.release(&request).is_none());
    request.mode = PrivacyMode::DifferentialPrivacy;
    request.grouping.push(Type::Int64);
    assert!(provider.release(&request).is_none());
    request.grouping.clear();
    request.rows[0].group.push(Int(1));
    assert!(provider.release(&request).is_none());
    request.rows[0].group.clear();
    request.calls[0].distinct = true;
    assert!(provider.release(&request).is_none());
    request.calls[0].distinct = false;
    request.calls[0].output = Type::Double;
    assert!(provider.release(&request).is_none());
    request.calls[0].output = Type::Int64;
    request
        .options
        .insert("max_rows_contributed".into(), Int(2));
    assert!(provider.release(&request).is_none());
    request.options.remove("max_rows_contributed");
    request.rows[0].unit = Some(Null);
    assert!(provider.release(&request).is_none());
    request.rows[0].unit = Some(Int(1));
    request.rows[0].arguments[0].push(Int(3));
    assert!(provider.release(&request).is_none());
    request.rows[0].arguments[0].clear();
    let values = provider
        .release(&request)
        .ok_or("eligible private release refused")?;
    assert!(matches!(values.as_slice(), [row] if matches!(row.as_slice(), [Int(_)])));
    assert!(provider.release(&request).is_none());
    Ok(())
}
