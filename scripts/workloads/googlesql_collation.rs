//! Unicode root collation with secondary strength for und:ci. Preserve
//! original values while comparing grouping, sorting and DISTINCT keys.
use super::*;
use icu_collator::{
    Collator, CollatorBorrowed,
    options::{CollatorOptions, Strength},
};
use std::cmp::Ordering;

pub(super) fn enabled(name: &str) -> ResultOf<bool> {
    if name.is_empty() || name.eq_ignore_ascii_case("binary") {
        Ok(false)
    } else if name.eq_ignore_ascii_case("und:ci") {
        Ok(true)
    } else {
        Err(format!("unsupported collation {name}"))
    }
}
fn collator() -> &'static CollatorBorrowed<'static> {
    static ROOT: std::sync::OnceLock<CollatorBorrowed<'static>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Secondary);
        Collator::try_new(Default::default(), options).expect("bundled ICU root data")
    })
}
pub(super) fn compare(a: &Value, b: &Value, active: bool) -> Ordering {
    if active && let (Text(a), Text(b)) = (a, b) {
        return collator().compare(a, b);
    }
    a.cmp(b)
}
pub(super) struct Term(pub(super) Value, pub(super) bool);
impl Ord for Term {
    fn cmp(&self, rhs: &Self) -> Ordering {
        self.1
            .cmp(&rhs.1)
            .then_with(|| compare(&self.0, &rhs.0, self.1))
    }
}
impl PartialOrd for Term {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}
impl PartialEq for Term {
    fn eq(&self, rhs: &Self) -> bool {
        self.cmp(rhs).is_eq()
    }
}
impl Eq for Term {}

pub(super) struct Group<'a>(pub(super) Row, pub(super) &'a [Column]);
impl Ord for Group<'_> {
    fn cmp(&self, rhs: &Self) -> Ordering {
        let order = self.1.cmp(rhs.1);
        if !order.is_eq() {
            return order;
        }
        if self.1.is_empty() {
            return self.0.cmp(&rhs.0);
        }
        for ((left, a), (right, b)) in self.0.0.iter().zip(&rhs.0.0) {
            let order = left
                .cmp(right)
                .then_with(|| compare(a, b, self.1.contains(left)));
            if !order.is_eq() {
                return order;
            }
        }
        self.0.0.len().cmp(&rhs.0.0.len())
    }
}
impl PartialOrd for Group<'_> {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}
impl PartialEq for Group<'_> {
    fn eq(&self, rhs: &Self) -> bool {
        self.cmp(rhs).is_eq()
    }
}
impl Eq for Group<'_> {}

pub(super) fn scalar(name: &str, args: Vec<Value>, tables: &Execution<'_>) -> ResultOf<Value> {
    let cmp = |a: &Value, b: &Value| compare(a, b, true);
    match (name, args.as_slice()) {
        ("$is_distinct_from", [a, b]) => Ok(Bool(!cmp(a, b).is_eq())),
        ("$is_not_distinct_from", [a, b]) => Ok(Bool(cmp(a, b).is_eq())),
        ("$in" | "$in_array", [v, rest @ ..]) => {
            let items = match rest {
                [Array(xs)] if name == "$in_array" => xs.as_slice(),
                _ => rest,
            };
            let mut missing = false;
            for item in items {
                if item == &Null || v == &Null {
                    missing = true
                } else if cmp(v, item).is_eq() {
                    return Ok(Bool(true));
                }
            }
            Ok(if missing { Null } else { Bool(false) })
        }
        ("$between", [v, a, b]) => {
            if v == &Null {
                return Ok(Null);
            }
            if a != &Null && cmp(v, a).is_lt() || b != &Null && cmp(v, b).is_gt() {
                return Ok(Bool(false));
            }
            Ok(if a == &Null || b == &Null {
                Null
            } else {
                Bool(true)
            })
        }
        ("nullif", [a, b]) => Ok(if cmp(a, b).is_eq() { Null } else { a.clone() }),
        (_, [a, b]) if a != &Null && b != &Null => {
            let order = cmp(a, b);
            Ok(Bool(match name {
                "$equal" => order.is_eq(),
                "$not_equal" => !order.is_eq(),
                "$less" => order.is_lt(),
                "$less_or_equal" => order.is_le(),
                "$greater" => order.is_gt(),
                "$greater_or_equal" => order.is_ge(),
                _ => return Err(format!("unsupported collated comparison {name}")),
            }))
        }
        _ => Expr::scalar(name, args, tables),
    }
}
#[test]
fn unicode_collation_and_windows() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT COLLATE('A','und:ci')='a', COLLATE('é','und:ci')='É', COLLATE('é','und:ci')='e', NULLIF(COLLATE('x','und:ci'),'X'), COLLATE('b','und:ci') BETWEEN 'A' AND 'C',COLLATE('a','und:ci') IN UNNEST(['A','b'])")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(true),
            Bool(false),
            Null,
            Bool(true),
            Bool(true)
        ]]
    );
    let r = db.query(
        "SELECT x FROM UNNEST(['B','a','C',NULL]) x ORDER BY x COLLATE 'und:ci' NULLS LAST",
    )?;
    assert_eq!(
        r.rows,
        [
            vec![Text("a".into())],
            vec![Text("B".into())],
            vec![Text("C".into())],
            vec![Null]
        ]
    );
    let r = db.query(
        "SELECT COUNT(*),COUNT(DISTINCT COLLATE(x,'und:ci')) FROM UNNEST(['A','a','B']) x",
    )?;
    assert_eq!(r.rows, [vec![Int(3), Int(2)]]);
    let r = db.query(
        "SELECT COUNT(*) n FROM UNNEST(['A','a','B']) x GROUP BY COLLATE(x,'und:ci') ORDER BY n",
    )?;
    assert_eq!(r.rows, [vec![Int(1)], vec![Int(2)]]);
    let r=db.query("SELECT DENSE_RANK() OVER(ORDER BY x COLLATE 'und:ci') r,COUNT(*) OVER(PARTITION BY COLLATE(x,'und:ci')) n FROM UNNEST(['A','a','B']) x ORDER BY r")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(1), Int(2)],
            vec![Int(1), Int(2)],
            vec![Int(2), Int(1)]
        ]
    );
    Ok(())
}
