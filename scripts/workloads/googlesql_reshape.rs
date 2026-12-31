//! Keep resolved PIVOT and UNPIVOT column identities through lowering.
use super::*;

impl Analyzer {
    pub(super) fn pivot(&mut self, node: &[u8]) -> ResultOf<Op> {
        let input = self.input("w_1327_18", node)?;
        let keys = self.expressions("w_1327_14", node)?;
        let selector = self.read("w_1327_12", node)?;
        let selector = Rc::new(self.expr(&selector)?);
        let calls = self.list("w_1327_26", node)?;
        let values = self
            .list("w_1327_32", node)?
            .iter()
            .map(|h| self.expr(h).map(Rc::new))
            .collect::<ResultOf<Vec<_>>>()?;
        let mut aggregates = vec![];
        for item in self.list("w_1327_22", node)? {
            let id = self.column("w_1325_6", &item)?;
            let call = self.num("w_1325_10", &item)? as usize;
            let value = self.num("w_1325_12", &item)? as usize;
            let mut aggregate = self.aggregate(calls.get(call).ok_or("bad PIVOT aggregate")?, 0)?;
            aggregate.pivot = Some((
                selector.clone(),
                values.get(value).ok_or("bad PIVOT value")?.clone(),
            ));
            aggregates.push((id, aggregate));
        }
        Ok(Op::Group {
            threshold: None,
            input,
            keys,
            aggregates,
            sets: vec![GroupingSet {
                missing: vec![],
                indicators: vec![],
            }],
        })
    }
    pub(super) fn unpivot(&mut self, node: &[u8]) -> ResultOf<Op> {
        let labels = self.list("w_1433_18", node)?;
        let args = self.list("w_1433_41", node)?;
        let columns = self.ids("w_1433_45", node)?;
        if labels.len() != args.len() {
            return Err("UNPIVOT label count mismatch".into());
        }
        let mut groups = vec![];
        for (label, arg) in labels.iter().zip(args) {
            let refs = self.list("w_1431_9", &arg)?;
            if refs.len() != columns.len() {
                return Err("UNPIVOT width mismatch".into());
            }
            let ids = refs
                .iter()
                .map(|r| self.column("w_925_6", r))
                .collect::<ResultOf<_>>()?;
            groups.push((self.expr(label)?, ids));
        }
        Ok(Op::Unpivot {
            input: self.input("w_1433_14", node)?,
            columns,
            label: self.column("w_1433_16", node)?,
            keep_null: self.num("w_1433_12", node)? != 0,
            fields: self.expressions("w_1433_25", node)?,
            groups,
        })
    }
}

#[test]
fn reshape_pivot_implicit_keys_and_empty_groups() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT * FROM (SELECT 1 k,'a' label,2 v UNION ALL SELECT 1,'b',4 UNION ALL SELECT 1,'a',5 UNION ALL SELECT 2,NULL,8) PIVOT (SUM(v) AS s,COUNT(*) AS c FOR label IN ('a' a,'b' b,NULL z)) ORDER BY k")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(1), Int(7), Int(2), Int(4), Int(1), Null, Int(0)],
            vec![Int(2), Null, Int(0), Null, Int(0), Int(8), Int(1)]
        ]
    );
    Ok(())
}
#[test]
fn reshape_unpivot_label_and_null_policy() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT id,kind,x,y FROM (SELECT 1 id,2 a,CAST(NULL AS INT64) b,CAST(NULL AS INT64) c,CAST(NULL AS INT64) d) UNPIVOT ((x,y) FOR kind IN ((a,b) AS 'ab',(c,d) AS 'cd'))")?;
    assert_eq!(r.rows, [vec![Int(1), Text("ab".into()), Int(2), Null]]);
    assert_eq!(db.query("SELECT * FROM (SELECT 1 a,CAST(NULL AS INT64) b) UNPIVOT INCLUDE NULLS (v FOR label IN (a,b)) ORDER BY label")?.rows,[vec![Int(1),Text("a".into())],vec![Null,Text("b".into())]]);
    Ok(())
}
#[test]
fn reshape_group_levels_and_qualify() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let q = "WITH t AS (SELECT 1 k, 2 v UNION ALL SELECT 1,3 UNION ALL SELECT 2,4) SELECT SUM(MAX(v) GROUP BY k),COUNT(* WHERE v>2),SUM(v WHERE v<4) FROM t";
    assert_eq!(db.query(q)?.rows, [vec![Int(7), Int(2), Int(5)]]);
    assert_eq!(
        db.query("SELECT v FROM UNNEST([1,2,3]) v QUALIFY ROW_NUMBER() OVER (ORDER BY v DESC)=1")?
            .rows,
        [vec![Int(3)]]
    );
    assert_eq!(
        db.query("SELECT COUNT(*) FROM UNNEST([1,1,2]) x GROUP BY [x],STRUCT(x) ORDER BY 1")?
            .rows,
        [vec![Int(1)], vec![Int(2)]]
    );
    Ok(())
}
