//! Dense vectors stream without allocation. Sparse pairs use a sorted
//! union of dimensions with implicit zeros for missing coordinates.
use super::*;
pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "vector_encoding"
            | "vector_dimension_count"
            | "encode_vector"
            | "decode_vector"
            | "cosine_distance"
            | "euclidean_distance"
            | "manhattan_distance"
            | "dot_product"
            | "l1_norm"
            | "l2_norm"
            | "approx_cosine_distance"
            | "approx_euclidean_distance"
            | "approx_dot_product"
    )
}
fn component(v: &Value) -> ResultOf<f64> {
    match v {
        Int(n) => Ok(*n as f64),
        Double(d) | Float32(d) => Ok(d.get()),
        _ => Err("invalid vector element".into()),
    }
}
fn sparse(items: &[Value]) -> ResultOf<BTreeMap<&Value, f64>> {
    let mut points = BTreeMap::new();
    for v in items {
        let Struct(fields) = v else {
            return Err("invalid vector element".into());
        };
        let [(_, key), (_, n)] = fields.as_slice() else {
            return Err("invalid vector element".into());
        };
        if *key == Null {
            return Err("invalid vector element".into());
        }
        if points.insert(key, component(n)?).is_some() {
            return Err("duplicate sparse dimension".into());
        }
    }
    Ok(points)
}

pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let name = name.strip_prefix("approx_").unwrap_or(name);
    match (name, args) {
        ("encode_vector", [Array(items), rest @ ..]) => {
            db.work(items.len())?;
            if items.is_empty()
                || !items
                    .iter()
                    .all(|v| matches!(v,Float32(x) if x.get().is_finite()))
            {
                return Err("invalid vector element".into());
            }
            if let [Int(dims), ..] = rest
                && *dims != items.len() as i64
            {
                return Err("vector length mismatch".into());
            }
            if let [_, Text(encoding)] = rest
                && !encoding.eq_ignore_ascii_case("FLOAT32")
            {
                return Err("invalid vector encoding".into());
            }
            db.bytes(std::mem::size_of_val(items.as_slice()))?;
            return Ok(Vector(items.clone()));
        }
        ("decode_vector", [Vector(items)]) => {
            db.bytes(std::mem::size_of_val(items.as_slice()))?;
            return Ok(Array(items.clone()));
        }
        ("vector_dimension_count", [Vector(items)]) => return Ok(Int(items.len() as i64)),
        ("vector_encoding", [Vector(_)]) => return Ok(Text("FLOAT32".into())),
        _ => {}
    }
    let (a, b) = match args {
        [Vector(a)] => (&a[..], None),
        [Vector(a), Vector(b)] => (&a[..], Some(&b[..])),
        [Array(a)] => (&a[..], None),
        [Array(a), Array(b)] | [Array(a), Array(b), Value::Json(_)] => (&a[..], Some(&b[..])),
        _ => return Err("invalid vector arguments".into()),
    };
    db.work(a.len() + b.map_or(0, <[Value]>::len))?;
    let mut sum = 0.0f64;
    let mut compensation = 0.0;
    let mut norm_a = 0.0f64;
    let mut norm_b = 0.0f64;
    let mut scales = [0.0f64; 2];
    let mut special = false;
    let mut add = |x: f64, y: f64| {
        special |= !x.is_finite() || !y.is_finite();
        let term = match name {
            "l2_norm" | "euclidean_distance" => {
                sum = sum.hypot(x - y);
                return;
            }
            "l1_norm" | "manhattan_distance" => (x - y).abs(),
            "cosine_distance" => {
                // Renormalize the partial dot product whenever an axis
                // reaches a larger scale. Products stay bounded even for
                // inputs close to the ends of the DOUBLE exponent range.
                let mut scale = |n: f64, i: usize, norm: &mut f64| {
                    if n.abs() > scales[i] {
                        let ratio = scales[i] / n.abs();
                        *norm *= ratio;
                        sum *= ratio;
                        compensation *= ratio;
                        scales[i] = n.abs();
                    }
                    let scaled = if n == 0.0 { 0.0 } else { n / scales[i] };
                    *norm = norm.hypot(scaled);
                    scaled
                };
                scale(x, 0, &mut norm_a) * scale(y, 1, &mut norm_b)
            }
            _ => x * y,
        };
        let next = sum + term;
        if next.is_finite() {
            compensation += if sum.abs() >= term.abs() {
                (sum - next) + term
            } else {
                (term - next) + sum
            };
        }
        sum = next;
    };
    if let Some(b) = b {
        if matches!(a.first(), Some(Struct(_))) || matches!(b.first(), Some(Struct(_))) {
            let left = sparse(a)?;
            let mut right = sparse(b)?;
            for (key, x) in left {
                add(x, right.remove(key).unwrap_or(0.0));
            }
            for y in right.into_values() {
                add(0.0, y);
            }
        } else {
            if a.len() != b.len() {
                return Err("vector length mismatch".into());
            }
            for (x, y) in a.iter().zip(b) {
                add(component(x)?, component(y)?);
            }
        }
    } else {
        for x in a {
            add(component(x)?, 0.0);
        }
    }
    sum += compensation;
    if name == "cosine_distance" {
        if norm_a == 0.0 || norm_b == 0.0 {
            return Err("zero cosine vector".into());
        }
        // Rounding can put cosine similarity just outside [-1, 1].
        sum = 1.0 - (sum / norm_a / norm_b).clamp(-1.0, 1.0);
    }
    if special {
        Ok(values::ieee(sum))
    } else {
        number(sum)
    }
}
#[test]
fn vectors_dense_and_sparse() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT L1_NORM([3,-4]), L2_NORM([3,-4]), DOT_PRODUCT([1,2],[3,4]), MANHATTAN_DISTANCE([2,3],[4,1]), EUCLIDEAN_DISTANCE([0.0,0.0],[3.0,4.0]), COSINE_DISTANCE([1.0,0.0],[0.0,1.0])")?;
    assert_eq!(
        r.rows,
        [vec![
            number(7.)?,
            number(5.)?,
            number(11.)?,
            number(4.)?,
            number(5.)?,
            number(1.)?
        ]]
    );
    let r =
        db.query("SELECT COSINE_DISTANCE([1e308],[1e308]), COSINE_DISTANCE([1e-280],[1e-280])")?;
    assert_eq!(r.rows, [vec![number(0.)?, number(0.)?]]);
    let r=db.query("SELECT EUCLIDEAN_DISTANCE([('a',3.0)],[('b',4.0)]),COSINE_DISTANCE([(1,3.0)],[(1,2.0)]),SAFE.COSINE_DISTANCE([0.0],[1.0])")?;
    assert_eq!(r.rows, [vec![number(5.)?, number(0.)?, Null]]);
    for query in [
        "SELECT EUCLIDEAN_DISTANCE([(1,1.0),(1,2.0)],[(1,3.0)])",
        "SELECT L1_NORM([1,NULL])",
        "SELECT DOT_PRODUCT([1,2],[3])",
    ] {
        assert!(db.query(query).is_err(), "{query}")
    }
    Ok(())
}
#[test]
fn vectors_approx_exact_fallback() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT APPROX_COSINE_DISTANCE([1.0],[2.0]),APPROX_DOT_PRODUCT([3],[4]),APPROX_EUCLIDEAN_DISTANCE([1.0],[2.0])")?;
    assert_eq!(r.rows, [vec![number(0.)?, number(12.)?, number(1.)?]]);
    Ok(())
}

#[test]
fn extended_vector_values() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT ENCODE_VECTOR(ARRAY<FLOAT>[3,4],2,'float32') AS v) SELECT VECTOR_ENCODING(v),VECTOR_DIMENSION_COUNT(v),DECODE_VECTOR(v),L2_NORM(v),DOT_PRODUCT(v,v),APPROX_COSINE_DISTANCE(v,v) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("FLOAT32".into()),
            Int(2),
            Array(vec![widths::float(3.0), widths::float(4.0)]),
            number(5.0)?,
            number(25.0)?,
            number(0.0)?
        ]]
    );
    let r=db.query("SELECT SAFE.ENCODE_VECTOR(ARRAY<FLOAT>[]),SAFE.ENCODE_VECTOR(ARRAY<FLOAT>[NULL]),SAFE.ENCODE_VECTOR(ARRAY<FLOAT>[1,2],1)")?;
    assert_eq!(r.rows, [vec![Null, Null, Null]]);
    // The annotation framework rejects unknown constant encodings at analysis.
    assert!(
        db.query("SELECT SAFE.ENCODE_VECTOR(ARRAY<FLOAT>[1],1,'BAD')")
            .is_err()
    );
    db.script(
        "CREATE TABLE features(v VECTOR);INSERT features VALUES(ENCODE_VECTOR(ARRAY<FLOAT>[3,4]))",
    )?;
    assert_eq!(
        db.query("SELECT L1_NORM(v) FROM features")?.rows,
        [vec![number(7.0)?]]
    );
    Ok(())
}

#[test]
fn cosine_distance_stays_in_its_mathematical_range() -> ResultOf<()> {
    let db = Execution::new(&[]);
    let a = Array(vec![number(1.0)?, number(1.0)?, number(3.0)?]);
    let reversed = Array(vec![number(-1.0)?, number(-1.0)?, number(-3.0)?]);

    let Double(same) = eval("cosine_distance", &[a.clone(), a.clone()], &db)? else {
        return Err("expected DOUBLE cosine distance".into());
    };
    let Double(opposite) = eval("cosine_distance", &[a, reversed], &db)? else {
        return Err("expected DOUBLE cosine distance".into());
    };
    let tolerance = 4.0 * f64::EPSILON;
    assert!((0.0..=tolerance).contains(&same.get()));
    assert!((2.0 - tolerance..=2.0).contains(&opposite.get()));
    Ok(())
}
