//! Exact squared Euclidean assignments with deterministic farthest-first
//! initialization. Empty clusters keep their preceding centers.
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
            "CREATE TABLE FUNCTION {NAME}(points TABLE<v ARRAY<DOUBLE>>, k INT64) RETURNS TABLE<cluster_id INT64, cluster_vector ARRAY<DOUBLE>> AS (SELECT k AS cluster_id,v AS cluster_vector FROM points)"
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
pub(super) fn call(input: &str, field: &str, k: &str) -> String {
    format!(
        "{NAME}((SELECT {} AS v FROM ({input})),({k}))",
        graph::quote(field)
    )
}
fn distance(a: &[f64], b: &[f64]) -> ResultOf<f64> {
    let d = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>();
    if !d.is_finite() {
        return Err("KMEANS distance overflow".into());
    }
    Ok(d)
}
fn train(points: &[Vec<f64>], k: usize, db: &Execution<'_>) -> ResultOf<Vec<Vec<f64>>> {
    if k == 0 || k > points.len() {
        return Err("KMEANS k exceeds input size or is zero".into());
    }
    let width = points[0].len();
    if width == 0 {
        return Err("empty KMEANS vector".into());
    }
    let cells = points.len().saturating_mul(width);
    db.bytes(cells.saturating_mul(32))?;
    let mut centers = vec![points[0].clone()];
    let mut closest = vec![f64::INFINITY; points.len()];
    for i in 1..k {
        db.work(cells)?;
        let mut pivot = 0;
        for (j, point) in points.iter().enumerate() {
            closest[j] = closest[j].min(distance(&centers[i - 1], point)?);
            if closest[j] > closest[pivot] {
                pivot = j
            }
        }
        centers.push(points[pivot].clone());
    }
    let mut assignments = vec![usize::MAX; points.len()];
    let mut next = vec![vec![0.0; width]; k];
    let mut counts = vec![0_usize; k];
    for _ in 0..100 {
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
            let label = best.1;
            changed |= *previous != label;
            *previous = label;
            counts[label] += 1;
            for (mean, v) in next[label].iter_mut().zip(point) {
                *mean += (*v - *mean) / (counts[label] as f64);
            }
        }
        if !changed {
            break;
        }
        for ((current, new), count) in centers.iter_mut().zip(&mut next).zip(&counts) {
            if *count > 0 {
                std::mem::swap(current, new)
            }
        }
    }
    Ok(centers)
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
    let Int(k) = k else {
        return Err("expected integer cluster count".into());
    };
    let k = usize::try_from(k).map_err(|_| "invalid cluster count")?;
    let mut points = Vec::<Vec<f64>>::new();
    for row in rows {
        let Array(items) = lookup(&row, id)? else {
            return Err("expected vector array".into());
        };
        if points.first().is_some_and(|p| p.len() != items.len()) {
            return Err("KMEANS vector size mismatch".into());
        }
        let values = items
            .iter()
            .map(|x| match x {
                Float32(d) | Double(d) if d.get().is_finite() => Ok(d.get()),
                _ => Err("expected finite KMEANS component"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        points.push(values);
    }
    let centers = train(&points, k, db)?;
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
