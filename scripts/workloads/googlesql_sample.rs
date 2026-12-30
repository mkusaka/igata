//! TABLESAMPLE on materialized rows. One reservoir per partition.
use super::*;
use std::hash::BuildHasher;

pub(in super::super) struct Sample {
    input: Box<Scan>,
    method: Method,
    size: Expr,
    seed: Option<Expr>,
    partition: Vec<Expr>,
    weight: Option<Column>,
}
enum Method {
    Reservoir,
    Bernoulli,
    System,
}

impl Analyzer {
    pub(super) fn sample(&mut self, node: &[u8]) -> ResultOf<Op> {
        let method = string(&self.read("w_1373_11", node)?)?;
        let method = match (method.as_str(), self.num("w_1373_35", node)?) {
            ("reservoir", 1) => Method::Reservoir,
            ("bernoulli", 2) => Method::Bernoulli,
            ("system", 2) => Method::System,
            _ => return Err("unsupported TABLESAMPLE method or unit".into()),
        };
        let seed = self.read("w_1373_24", node)?;
        let size = self.read("w_1373_33", node)?;
        let weight = self.read("w_1373_37", node)?;
        let partition = self
            .list("w_1373_15", node)?
            .iter()
            .map(|e| self.expr(e))
            .collect::<ResultOf<Vec<_>>>()?;
        if !partition.is_empty() && !matches!(method, Method::Reservoir) {
            return Err("partition sampling requires RESERVOIR".into());
        }
        Ok(Op::Sample(Box::new(Sample {
            input: self.input("w_1373_9", node)?,
            method,
            size: self.expr(&size)?,
            seed: if seed.is_empty() {
                None
            } else {
                Some(self.expr(&seed)?)
            },
            partition,
            weight: if weight.is_empty() {
                None
            } else {
                Some(self.column("w_922_6", &weight)?)
            },
        })))
    }
}

// SplitMix64 supplies a deterministic stream for REPEATABLE. Use rejection
// sampling before reduction to avoid bias for non-power-of-two row counts.
struct Generator(u64);
impl Generator {
    fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> usize {
        let threshold = n.wrapping_neg() % n;
        loop {
            let v = self.draw();
            if v >= threshold {
                return (v % n) as usize;
            }
        }
    }
}
impl Sample {
    pub(in super::super) fn run(
        &self,
        db: &Execution<'_>,
        outer: &Row,
        recursive: Option<(&[Column], &[Row])>,
    ) -> ResultOf<Vec<Row>> {
        let mut rng = Generator(if let Some(e) = &self.seed {
            let Int(n) = e.eval(outer, db)? else {
                return Err("invalid sample seed".into());
            };
            n.try_into().map_err(|_| "negative sample seed")?
        } else {
            std::collections::hash_map::RandomState::new().hash_one(0u64)
        });
        let size = self.size.eval(outer, db)?;
        let rows = self.input.rows_with(db, outer, recursive)?;
        db.work(rows.len().saturating_mul(self.partition.len().max(1)))?;
        let weighted = |mut row: Row, weight: f64| -> ResultOf<Row> {
            if let Some(id) = self.weight {
                row.insert(id, number(weight)?)
            }
            Ok(row)
        };
        let mut out = vec![];
        match self.method {
            Method::Reservoir => {
                let Int(k) = size else {
                    return Err("integer sample size required".into());
                };
                let k = usize::try_from(k).map_err(|_| "negative sample size")?;
                if k == 0 {
                    return Ok(out);
                }
                let mut samples = BTreeMap::<Vec<Value>, (u64, Vec<Row>)>::new();
                for row in rows {
                    let key = self
                        .partition
                        .iter()
                        .map(|e| e.eval(&row, db))
                        .collect::<ResultOf<_>>()?;
                    let (count, bucket) = samples.entry(key).or_default();
                    *count += 1;
                    if bucket.len() < k {
                        bucket.push(row)
                    } else {
                        let i = rng.below(*count);
                        if i < k {
                            bucket[i] = row
                        }
                    }
                }
                for (n, rows) in samples.into_values() {
                    let w = n as f64 / rows.len() as f64;
                    for row in rows {
                        out.push(weighted(row, w)?)
                    }
                }
            }
            Method::Bernoulli | Method::System => {
                let percent = match size {
                    Int(n) => n as f64,
                    Double(n) => n.get(),
                    _ => return Err("numeric sample percentage required".into()),
                };
                if !(0.0..=100.0).contains(&percent) {
                    return Err("invalid sample percentage".into());
                }
                let block = if matches!(self.method, Method::System) {
                    1024
                } else {
                    1
                };
                let mut include = false;
                let threshold = (percent / 100.0) * (1u64 << 53) as f64;
                for (i, row) in rows.into_iter().enumerate() {
                    if i % block == 0 {
                        include = ((rng.draw() >> 11) as f64) < threshold
                    }
                    if include {
                        out.push(weighted(row, 100.0 / percent)?)
                    }
                }
            }
        }
        Ok(out)
    }
}

#[test]
fn sampling_partition_weight_and_repetition() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE t(k INT64,v INT64);INSERT t VALUES(1,2),(1,3),(1,4),(2,9);")?;
    let sql = "SELECT k,v,w FROM t TABLESAMPLE RESERVOIR(1 ROWS PARTITION BY k) WITH WEIGHT AS w REPEATABLE(7) ORDER BY k";
    let first = db.query(sql)?;
    assert_eq!(first.rows, db.query(sql)?.rows);
    assert_eq!(first.rows.len(), 2);
    assert_eq!(first.rows[0][2], number(3.0)?);
    assert_eq!(first.rows[1], vec![Int(2), Int(9), number(1.0)?]);
    Ok(())
}
#[test]
fn sampling_percent_and_empty() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE t(x INT64);INSERT t VALUES(1),(2),(3);")?;
    assert_eq!(
        db.query("SELECT COUNT(*) FROM t TABLESAMPLE SYSTEM (100 PERCENT)")?
            .rows,
        [vec![Int(3)]]
    );
    assert_eq!(
        db.query("SELECT COUNT(*) FROM t TABLESAMPLE BERNOULLI (0 PERCENT)")?
            .rows,
        [vec![Int(0)]]
    );
    assert_eq!(
        db.query("SELECT COUNT(*) FROM t TABLESAMPLE RESERVOIR (0 ROWS)")?
            .rows,
        [vec![Int(0)]]
    );
    Ok(())
}
