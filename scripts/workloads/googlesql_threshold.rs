//! Distinct privacy-unit thresholds with optional per-unit contribution
//! bounds. These release exact aggregates, with no differential privacy.
use super::*;

pub(in super::super) struct Threshold {
    unit: Expr,
    minimum: Expr,
    rows: Option<Expr>,
    groups: Option<Expr>,
}
impl Analyzer {
    pub(super) fn threshold(&mut self, node: &[u8]) -> ResultOf<Box<Threshold>> {
        let (mut minimum, mut unit, mut rows, mut groups) = (None, None, None, None);
        for option in self.list("w_805_11", node)? {
            let name = string(&self.read("w_1301_10", &option)?)?;
            let expr = self.read("w_1301_21", &option)?;
            let slot = match name.to_ascii_lowercase().as_str() {
                "threshold" => &mut minimum,
                "privacy_unit_column" => &mut unit,
                "max_rows_contributed" => &mut rows,
                "max_groups_contributed" => &mut groups,
                _ => return Err(format!("unsupported aggregation threshold option {name}")),
            };
            if slot.replace(self.expr(&expr)?).is_some() {
                return Err("duplicate aggregation threshold option".into());
            }
        }
        if rows.is_some() && groups.is_some() {
            return Err("conflicting contribution bounds".into());
        }
        Ok(Box::new(Threshold {
            minimum: minimum.ok_or("aggregate threshold requires threshold")?,
            unit: unit.ok_or("aggregate threshold requires privacy_unit_column")?,
            rows,
            groups,
        }))
    }
}

// Partial Fisher-Yates selection gives each row (or group) equal probability.
// The selected indices are applied in their original order below.
fn sample<T>(values: &mut Vec<T>, cap: usize) -> ResultOf<()> {
    if values.len() <= cap {
        return Ok(());
    }
    for i in 0..cap {
        let n = (values.len() - i) as u64;
        let min = n.wrapping_neg() % n;
        let chosen = loop {
            let r = getrandom::u64().map_err(|_| "random source unavailable")?;
            if r >= min {
                break i + (r % n) as usize;
            }
        };
        values.swap(i, chosen);
    }
    values.truncate(cap);
    Ok(())
}
impl Threshold {
    pub(in super::super) fn apply(
        &self,
        mut rows: Vec<Row>,
        keys: &[(Column, Expr)],
        ci: &[Column],
        outer: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<Vec<Row>> {
        let bound = |e: &Expr| -> ResultOf<usize> {
            let n = nonnegative(e.eval(outer, db)?)?;
            if n == 0 {
                return Err("thresholds and contribution bounds must be positive".into());
            }
            Ok(n)
        };
        let threshold = bound(&self.minimum)?;
        let row_cap = self
            .rows
            .as_ref()
            .map(bound)
            .transpose()?
            .unwrap_or(usize::MAX);
        let group_cap = self
            .groups
            .as_ref()
            .map(bound)
            .transpose()?
            .unwrap_or(usize::MAX);
        db.work(rows.len().saturating_mul(keys.len() + 2))?;
        db.bytes(rows.len().saturating_mul(96 + keys.len() * 32))?;
        let mut units = BTreeMap::<Value, Vec<usize>>::new();
        for (i, row) in rows.iter().enumerate() {
            let unit = self.unit.eval(row, db)?;
            if unit != Null {
                units.entry(unit).or_default().push(i)
            }
        }
        let mut output = BTreeMap::<collation::Group<'_>, (usize, Vec<usize>)>::new();
        for (_, mut indices) in units {
            sample(&mut indices, row_cap)?;
            let mut groups = BTreeMap::<collation::Group<'_>, Vec<usize>>::new();
            for index in indices {
                let row = &mut rows[index];
                let mut key = Row::default();
                for (id, expr) in keys {
                    let value = expr.eval(row, db)?;
                    row.insert(*id, value);
                    key.0.insert(*id, row.0[id].clone());
                }
                groups
                    .entry(collation::Group(key, ci))
                    .or_default()
                    .push(index)
            }
            let mut groups = groups.into_iter().collect::<Vec<_>>();
            sample(&mut groups, group_cap)?;
            for (key, mut items) in groups {
                let (count, values) = output.entry(key).or_default();
                *count += 1;
                values.append(&mut items)
            }
        }
        let mut selected = vec![false; rows.len()];
        for (count, items) in output.into_values() {
            if count >= threshold {
                for i in items {
                    selected[i] = true
                }
            }
        }
        Ok(rows
            .into_iter()
            .zip(selected)
            .filter_map(|(row, keep)| keep.then_some(row))
            .collect())
    }
}
#[test]
fn thresholded_distinct_contributions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT WITH AGGREGATION_THRESHOLD OPTIONS(threshold=2,privacy_unit_column=x) MOD(x,2) k, COUNT(*) n FROM UNNEST([1,1,2,2,3]) x GROUP BY k")?;
    assert_eq!(r.rows, [vec![Int(1), Int(3)]]);
    let r=db.query("SELECT WITH AGGREGATION_THRESHOLD OPTIONS(threshold=2,privacy_unit_column=x,max_rows_contributed=1) COUNT(*) FROM UNNEST([1,1,2,2,3]) x")?;
    assert_eq!(r.rows, [vec![Int(3)]]);
    let r=db.query("SELECT WITH AGGREGATION_THRESHOLD OPTIONS(threshold=2,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,1]) x")?;
    assert!(r.rows.is_empty());
    let r=db.query("SELECT WITH AGGREGATION_THRESHOLD OPTIONS(threshold=1,privacy_unit_column=x,max_groups_contributed=1) k,COUNT(*) FROM UNNEST([1]) x CROSS JOIN UNNEST(['a','b']) k GROUP BY k")?;
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0][1], Int(1));
    for opts in [
        "threshold=0,privacy_unit_column=x",
        "threshold=2",
        "privacy_unit_column=x",
    ] {
        assert!(
            db.query(&format!(
                "SELECT WITH AGGREGATION_THRESHOLD OPTIONS({opts}) COUNT(*) FROM UNNEST([1]) x"
            ))
            .is_err()
        )
    }
    Ok(())
}
