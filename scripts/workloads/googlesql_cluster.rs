//! Native KMEANS with ordinary guest-checked typed arguments. Empty
//! clusters keep their preceding centers. Repeated runs retain the
//! lowest-inertia solution.
use super::*;
const NAME: &str = "__igata_kmeans_native";

impl Analyzer {
    pub(super) fn enable_kmeans(&mut self) -> ResultOf<()> {
        if self.native_clusters {
            return Ok(());
        }
        // The guest KMEANS constructor needs an unavailable constant
        // evaluator. Register a typed relation to check schemas and
        // project columns. tvf_call binds that signature to the native op.
        let declaration = format!(
            "CREATE TABLE FUNCTION {NAME}(points TABLE<v ARRAY<DOUBLE>>, cfg STRUCT<k INT64, iterations INT64, restarts INT64, progress DOUBLE, init_method STRING, strict BOOL, metric STRING>) RETURNS TABLE<cluster_id INT64, cluster_vector ARRAY<DOUBLE>> AS (SELECT cfg.k AS cluster_id,v AS cluster_vector FROM points)"
        );
        let owner = self.analyze("w_0_2", &declaration, &[])?;
        self.routine_owners.push(owner.clone());
        let stmt = self.read("w_615_9", &owner)?;
        let f = register(&mut self.vm, "w_1476_0", &encode(10, &stmt))?;
        let mut req = encode(10, &self.catalog);
        req.extend(encode(18, &f));
        if self.num("w_1482_84", &req)? != 1 {
            return Err("native KMEANS name conflict".into());
        }
        self.native_clusters = true;
        Ok(())
    }
    pub(super) fn cluster_input(&mut self, node: &[u8]) -> ResultOf<Op> {
        let args = self.list("w_1417_12", node)?;
        let [data, k] = args.as_slice() else {
            return Err("expected KMEANS relation and count".into());
        };
        let scan = self.read("w_1099_54", data)?;
        let ids = self.ids("w_1099_13", data)?;
        let [id] = ids.as_slice() else {
            return Err("expected vector column".into());
        };
        let k = self.read("w_1099_22", k)?;
        let indices = column_offsets(&self.read("w_1417_16", node)?)?;
        Ok(Op::Clusters(
            Box::new(self.scan(&scan)?),
            *id,
            self.expr(&k)?,
            indices,
        ))
    }
}
pub(super) fn matches(name: &str) -> bool {
    name == NAME
}

pub(super) fn call(
    input: &str,
    field: &str,
    k: &str,
    options: Option<&graph::Node>,
) -> ResultOf<String> {
    let mut settings = BTreeMap::new();
    if let Some(node) = options {
        match node.kind.as_str() {
            "NewConstructor" => {
                let ty = node.get("SimpleType")?.span.to_ascii_lowercase();
                if !matches!(ty.as_str(), "googlesql.kmeansoptions" | "kmeansoptions") {
                    return Err("expected KMeansOptions".into());
                }
            }
            "StructConstructorWithKeyword" => {}
            _ => return Err("expected a KMeansOptions constructor".into()),
        }
        for arg in &node.children {
            if arg.kind == "SimpleType" {
                continue;
            }
            let key = arg.find("Alias").unwrap_or(arg).key()?.to_ascii_lowercase();
            let value = arg.children.first().ok_or("missing KMeansOptions value")?;
            if settings.insert(key, value.span).is_some() {
                return Err("duplicate KMeansOptions field".into());
            }
        }
    }
    let fields = [
        ("num_iterations", "100"),
        ("num_restarts", "1"),
        ("min_relative_progress", "0.0"),
        ("init_method", "'FARTHEST'"),
        ("fail_on_invalid_vector", "TRUE"),
        ("distance_type", "'EUCLIDEAN'"),
    ]
    .map(|(key, default)| settings.remove(key).unwrap_or(default));
    if !settings.is_empty() {
        return Err("unknown KMeansOptions field".into());
    }
    Ok(format!(
        "{NAME}((SELECT {} AS v FROM ({input})),STRUCT(({k}),{}))",
        graph::quote(field),
        fields.join(",")
    ))
}

struct Options {
    iterations: usize,
    restarts: usize,
    progress: f64,
    init: String,
    strict: bool,
}

impl Options {
    fn read(value: &Value) -> ResultOf<(usize, Self)> {
        let Struct(args) = value else {
            return Err("expected KMEANS settings".into());
        };
        let [
            (_, Int(k)),
            (_, Int(iterations)),
            (_, Int(restarts)),
            (_, Double(progress)),
            (_, Text(init)),
            (_, Bool(strict)),
            (_, Text(metric)),
        ] = &args[..]
        else {
            return Err("invalid KMEANS settings".into());
        };
        let init = init.to_ascii_uppercase();
        if !metric.eq_ignore_ascii_case("EUCLIDEAN")
            || !matches!(
                init.as_str(),
                "FARTHEST" | "RANDOM" | "KMEANSPP" | "INIT_METHOD_UNSPECIFIED"
            )
            || *iterations <= 0
            || *restarts <= 0
            || !(0.0..=1.0).contains(&progress.get())
        {
            return Err("invalid KMeansOptions".into());
        }
        Ok((
            usize::try_from(*k).map_err(|_| "invalid cluster count")?,
            Self {
                iterations: *iterations as usize,
                restarts: *restarts as usize,
                progress: progress.get(),
                init,
                strict: *strict,
            },
        ))
    }
}

// Deterministic sampling stream for reproducible KMEANSPP restarts.
struct Sample(u64);
impl Sample {
    fn next(&mut self) -> f64 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        self.0 = s;
        (s >> 11) as f64 / (1u64 << 53) as f64
    }
    fn choose(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}
fn distance(a: &[f64], b: &[f64]) -> ResultOf<f64> {
    let d = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>();
    if !d.is_finite() {
        return Err("KMEANS distance overflow".into());
    }
    Ok(d)
}
fn train(
    points: &[Vec<f64>],
    k: usize,
    config: &Options,
    run: usize,
    rng: &mut Sample,
    db: &Execution<'_>,
) -> ResultOf<(f64, Vec<Vec<f64>>)> {
    if k == 0 || k > points.len() {
        return Err("KMEANS k exceeds input size or is zero".into());
    }
    let width = points[0].len();
    if width == 0 {
        return Err("empty KMEANS vector".into());
    }
    let cells = points.len().saturating_mul(width);
    db.bytes(cells.saturating_mul(32))?;
    let sample = config.init == "RANDOM" || config.init == "KMEANSPP";
    let first = if sample || run > 0 {
        rng.choose(points.len())
    } else {
        0
    };
    let mut centers = vec![points[first].clone()];
    let mut random = if config.init == "RANDOM" {
        (0..points.len()).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if !random.is_empty() {
        random.swap_remove(first);
    }

    let mut closest = vec![f64::INFINITY; points.len()];
    for i in 1..k {
        db.work(cells)?;
        if !random.is_empty() {
            let index = random.swap_remove(rng.choose(random.len()));
            centers.push(points[index].clone());
            continue;
        }
        let mut pivot = 0;
        for (j, point) in points.iter().enumerate() {
            closest[j] = closest[j].min(distance(&centers[i - 1], point)?);
            if closest[j] > closest[pivot] {
                pivot = j
            }
        }
        if config.init == "KMEANSPP" && closest[pivot] > 0.0 {
            let scale = closest[pivot];
            let mut target = rng.next() * closest.iter().map(|d| d / scale).sum::<f64>();
            for (i, d) in closest.iter().enumerate() {
                target -= d / scale;
                if target < 0.0 {
                    pivot = i;
                    break;
                }
            }
        }
        centers.push(points[pivot].clone());
    }
    let mut assignments = vec![usize::MAX; points.len()];
    let mut next = vec![vec![0.0; width]; k];
    let mut counts = vec![0_usize; k];
    let mut last = f64::INFINITY;
    for _ in 0..config.iterations {
        let mut loss = 0.0;
        db.work(cells.saturating_mul(k))?;
        counts.fill(0);
        for c in &mut next {
            c.fill(0.)
        }
        let mut changed = false;
        for (point, previous) in points.iter().zip(&mut assignments) {
            let mut best = (f64::INFINITY, 0);
            for (i, center) in centers.iter().enumerate() {
                let d = distance(center, point)?;
                if d < best.0 {
                    best = (d, i)
                }
            }
            loss += best.0;
            let label = best.1;
            changed |= *previous != label;
            *previous = label;
            counts[label] += 1;
            for (mean, v) in next[label].iter_mut().zip(point) {
                *mean += (*v - *mean) / (counts[label] as f64);
            }
        }
        if !loss.is_finite() {
            return Err("KMEANS loss overflow".into());
        }
        if !changed
            || last.is_finite() && config.progress > 0.0 && last - loss <= config.progress * last
        {
            return Ok((loss, centers));
        }
        last = loss;
        for ((current, new), count) in centers.iter_mut().zip(&mut next).zip(&counts) {
            if *count > 0 {
                std::mem::swap(current, new)
            }
        }
    }
    let mut score = 0.0;
    if config.restarts > 1 {
        db.work(cells.saturating_mul(k))?;
        for point in points {
            let mut best = f64::INFINITY;
            for center in &centers {
                best = best.min(distance(point, center)?)
            }
            score += best;
        }
        if !score.is_finite() {
            return Err("KMEANS loss overflow".into());
        }
    }
    Ok((score, centers))
}
pub(in super::super) fn rows(
    rows: Vec<Row>,
    id: Column,
    k: Value,
    indices: &[usize],
    columns: &[Column],
    outer: &Row,
    db: &Execution<'_>,
) -> ResultOf<Vec<Row>> {
    let (k, config) = Options::read(&k)?;
    let mut points = Vec::<Vec<f64>>::new();
    for row in rows {
        let Array(items) = lookup(&row, id)? else {
            if !config.strict {
                continue;
            }
            return Err("expected vector array".into());
        };
        if items.is_empty() || points.first().is_some_and(|p| p.len() != items.len()) {
            if !config.strict {
                continue;
            }
            return Err("KMEANS vector size mismatch".into());
        }
        let values = items
            .iter()
            .map(|x| match x {
                Float32(d) | Double(d) if d.get().is_finite() => Ok(d.get()),
                _ => Err("expected finite KMEANS component"),
            })
            .collect::<Result<Vec<_>, _>>();
        if values.is_err() && !config.strict {
            continue;
        }
        points.push(values?);
    }
    let mut rng = Sample(0x67ac_79bb_9183_2137);
    let mut best = train(&points, k, &config, 0, &mut rng, db)?;
    for run in 1..config.restarts {
        let candidate = train(&points, k, &config, run, &mut rng, db)?;
        if candidate.0 < best.0 {
            best = candidate
        }
    }
    let centers = best.1;
    db.rows(k)?;
    centers
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut out = outer.clone();
            for (&column, &index) in columns.iter().zip(indices) {
                let value = match index {
                    0 => Int(i as i64),
                    1 => Array(c.iter().copied().map(ieee).collect()),
                    _ => return Err("invalid KMEANS projection".into()),
                };
                out.insert(column, value)
            }
            Ok(out)
        })
        .collect()
}
#[test]
fn tvf_kmeans_centroids_and_limits() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE points(v ARRAY<DOUBLE>);INSERT points VALUES([0.0,0.0]),([2.0,2.0]),([8.0,8.0]),([10.0,10.0]);")?;
    let r=db.query("SELECT cluster_vector FROM KMEANS(TABLE points,'v',k=>2) ORDER BY cluster_vector[OFFSET(0)]")?;
    assert_eq!(
        r.rows,
        [
            vec![Array(vec![ieee(1.), ieee(1.)])],
            vec![Array(vec![ieee(9.), ieee(9.)])]
        ]
    );
    assert!(
        db.query("SELECT * FROM KMEANS(TABLE points,'v',5)")
            .is_err()
    );
    assert!(
        db.query("SELECT * FROM KMEANS(TABLE points,'v',0)")
            .is_err()
    );
    Ok(())
}

#[test]
fn tvf_kmeans_typed_options() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE points(v ARRAY<DOUBLE>);INSERT points VALUES([0.0]),([4.0]),([10.0]),([12.0]),([1.0,2.0]);")?;
    let r=db.query("SELECT cluster_vector FROM KMEANS(TABLE points,'v',k=>2,options=>NEW googlesql.KMeansOptions(20 AS num_iterations,3 AS num_restarts,0.001 AS min_relative_progress,'KMEANSPP' AS init_method,'EUCLIDEAN' AS distance_type,FALSE AS fail_on_invalid_vector)) ORDER BY cluster_vector[OFFSET(0)]")?;
    assert_eq!(
        r.rows,
        [vec![Array(vec![ieee(2.)])], vec![Array(vec![ieee(11.)])]]
    );
    let r=db.query("SELECT cluster_vector FROM KMEANS(TABLE points,'v',1,STRUCT(1 AS num_iterations,'RANDOM' AS init_method,FALSE AS fail_on_invalid_vector))")?;
    assert_eq!(r.rows, [vec![Array(vec![ieee(6.5)])]]);
    assert!(db.query("SELECT * FROM KMEANS(TABLE points,'v',1,NEW googlesql.KMeansOptions(0 AS num_iterations))").is_err());
    Ok(())
}
