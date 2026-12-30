//! Runtime STRUCT schemas for the existing borrowed, Copy public Type API.
//! Keep metadata in bounded process-lifetime slots. No SQL, rows, handles or
//! parameter values are retained. Equal schemas share the same slot.
use super::*;
use std::sync::{Mutex, OnceLock};

type Fields = &'static [(&'static str, Type)];
struct Schema {
    source: Vec<(String, Type)>,
    fields: OnceLock<Vec<(&'static str, Type)>>,
}
#[derive(Default)]
struct Index {
    by_shape: BTreeMap<&'static [(String, Type)], usize>,
    bytes: usize,
}
fn reserve(slots: usize, used: usize, bytes: usize) -> ResultOf<usize> {
    if slots >= 4096 || used.saturating_add(bytes) > 8 << 20 {
        return Err("schema metadata limit exceeded".into());
    }
    Ok(used + bytes)
}
#[test]
fn valuetable_schema_limits() -> ResultOf<()> {
    assert_eq!(reserve(4095, (8 << 20) - 1, 1)?, 8 << 20);
    assert!(reserve(4096, 0, 1).is_err());
    assert!(reserve(1, 8 << 20, 1).is_err());
    assert!(reserve(1, 1, usize::MAX).is_err());
    Ok(())
}
fn intern(source: Vec<(String, Type)>) -> ResultOf<Fields> {
    static SLOTS: [OnceLock<Schema>; 4096] = [const { OnceLock::new() }; 4096];
    static INDEX: OnceLock<Mutex<Index>> = OnceLock::new();
    let mut index = INDEX
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "schema index unavailable")?;
    let slot = if let Some(&i) = index.by_shape.get(source.as_slice()) {
        SLOTS[i].get().ok_or("missing schema")?
    } else {
        let bytes = source
            .iter()
            .map(|(name, _)| {
                name.len()
                    + std::mem::size_of::<(String, Type)>()
                    + std::mem::size_of::<(&str, Type)>()
            })
            .sum::<usize>();
        let i = index.by_shape.len();
        index.bytes = reserve(i, index.bytes, bytes)?;
        let slot = SLOTS[i].get_or_init(|| Schema {
            source,
            fields: OnceLock::new(),
        });
        index.by_shape.insert(&slot.source, i);

        slot
    };
    Ok(slot.fields.get_or_init(|| {
        slot.source
            .iter()
            .map(|(n, ty)| (n.as_str(), *ty))
            .collect()
    }))
}
impl Analyzer {
    pub(super) fn catalog_field(&mut self, ty: &[u8], depth: u8) -> ResultOf<Type> {
        if depth > 32 {
            return Err("schema nesting exceeds 32 levels".into());
        }
        Ok(match self.num("w_1559_96", ty)? {
            2 => Type::Int32,
            4 => Type::Uint32,
            5 => Type::Uint64,
            7 => Type::Float32,
            3 => Type::Int64,
            6 => Type::Bool,
            8 => Type::Double,
            9 => Type::String,
            16 => {
                let e = self.read("w_1559_3", ty)?;
                let desc = self.read("w_681_18", &e)?;
                let full = string(&self.read("w_3_7", &desc)?)?;
                if self.descriptors.get_enum_by_name(&full).is_none() {
                    return Err("unregistered protocol enum".into());
                }
                Type::Enum(intern(vec![(full, Type::Int32)])?[0].0)
            }
            19 => {
                let desc = self.message_type(ty)?;
                Type::Message(intern(vec![(desc.full_name().into(), Type::Bytes)])?[0].0)
            }
            33 => Type::Uuid,
            10 => Type::Bytes,
            11 => Type::Date,
            20 => Type::Timestamp,
            28 => Type::Interval,
            30 => {
                let range = self.read("w_1559_10", ty)?;
                let element = self.read("w_780_7", &range)?;
                match self.num("w_1559_96", &element)? {
                    11 => Type::Range(&Type::Date),
                    20 => Type::Range(&Type::Timestamp),
                    22 => Type::Range(&Type::DateTime),
                    _ => return Err("invalid temporal range type".into()),
                }
            }
            32 => {
                let map = self.read("w_1559_7", ty)?;
                let k = self.read("w_746_12", &map)?;
                let v = self.read("w_746_14", &map)?;
                let pair = intern(vec![
                    ("key".into(), self.catalog_field(&k, depth + 1)?),
                    ("value".into(), self.catalog_field(&v, depth + 1)?),
                ])?;
                Type::Map(&pair[0].1, &pair[1].1)
            }
            21 => Type::Time,
            22 => Type::DateTime,
            24 => Type::Numeric,
            25 => Type::BigNumeric,
            23 => Type::Geography,
            27 => Type::Json,
            38 => Type::Vector,
            40 => Type::Variant,
            17 => {
                let array = self.read("w_1559_1", ty)?;
                let item = self.read("w_651_14", &array)?;
                let child = self.catalog_field(&item, depth + 1)?;
                Type::Array(&intern(vec![(String::new(), child)])?[0].1)
            }
            18 => {
                let st = self.read("w_1559_13", ty)?;
                let mut fields = vec![];
                for f in self.list("w_1528_17", &st)? {
                    let msg = take_field(10, &f)?.0;
                    let (name, rest) = if msg.first() == Some(&10) {
                        let (name, r) = take_field(10, msg)?;
                        (
                            std::str::from_utf8(name)
                                .map_err(|_| "invalid field name")?
                                .to_owned(),
                            r,
                        )
                    } else {
                        (String::new(), msg)
                    };
                    let field = encode(10, take_field(18, rest)?.0);
                    fields.push((name, self.catalog_field(&field, depth + 1)?));
                }
                Type::Struct(intern(fields)?)
            }
            _ => return Err("unsupported table column type".into()),
        })
    }
}

#[test]
fn valuetable_ctas_and_live_view() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE nums AS SELECT AS VALUE x FROM UNNEST([4,1,3]) x; CREATE VIEW doubles AS SELECT AS VALUE n*2 FROM nums n; SELECT d FROM doubles d ORDER BY d;")?;
    assert_eq!(r.rows, [vec![Int(2)], vec![Int(6)], vec![Int(8)]]);
    Ok(())
}
#[test]
fn valuetable_struct_and_array_schema() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE records AS SELECT AS STRUCT 1 AS id, STRUCT('abc' AS s) AS info; CREATE TABLE t(points ARRAY<STRUCT<x INT64,y INT64>>);INSERT t VALUES ([STRUCT(1 AS x,2 AS y)]); SELECT r.id,r.info.s,p.x+p.y AS total FROM records r CROSS JOIN t CROSS JOIN UNNEST(t.points) p;")?;
    assert_eq!(r.rows, [vec![Int(1), Text("abc".into()), Int(3)]]);
    let a = intern(vec![("name".into(), Type::String)])?;
    let b = intern(vec![("name".into(), Type::String)])?;
    assert!(std::ptr::eq(a, b));
    Ok(())
}
