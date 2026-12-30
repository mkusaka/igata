//! The Value ABI has no map iterator. Serialize folded literals into
//! one reusable guest ValueProto and traverse its typed children.
use super::*;
impl Analyzer {
    pub(super) fn map_literal(&mut self, v: &[u8]) -> ResultOf<Value> {
        let ty = self.read("w_1570_157", v)?;
        let ty = self.declared_type(&ty)?;
        if self.value_proto.is_empty() {
            self.value_proto = register(&mut self.vm, "w_1572_0", &[])?;
        }
        let mut req = v.to_vec();
        req.extend(encode(18, &self.value_proto));
        let root = encode(10, &self.value_proto);
        self.read("w_1570_102", &req)?;
        let result = self.proto_value(&root, ty);
        self.read("w_1572_2", &root)?;
        result
    }
    fn proto_value(&mut self, p: &[u8], ty: Type) -> ResultOf<Value> {
        if self.num("w_1572_183", p)? == 1 {
            return Ok(Null);
        }
        Ok(match ty {
            Type::Numeric | Type::BigNumeric => {
                let big = ty == Type::BigNumeric;
                let data = self.read(if big { "w_1572_12" } else { "w_1572_108" }, p)?;
                let bytes = if data.is_empty() {
                    &[][..]
                } else {
                    take_field(10, &data)?.0
                };
                Value::Numeric(Numeric::from_coefficient(bytes, big)?)
            }
            Type::Time => {
                let packed = self.num("w_1572_160", p)?;
                let nanos = packed & 0x3fffffff;
                if !nanos.is_multiple_of(1000) {
                    return Err("submicrosecond time unsupported".into());
                }
                Time(TimeOfDay::packed(((packed >> 30) << 20) + nanos / 1000)?)
            }
            Type::DateTime => {
                let data = self.read("w_1572_49", p)?;
                let seconds = self.num("w_1575_10", &data)?;
                let nanos = self.num("w_1575_15", &data)?;
                if !nanos.is_multiple_of(1000) {
                    return Err("submicrosecond datetime unsupported".into());
                }
                DateTime(CivilDateTime::packed((seconds << 20) + nanos / 1000)?)
            }
            Type::Interval => {
                let data = self.read("w_1572_87", p)?;
                let bytes = take_field(10, &data)?.0;
                if bytes.len() != 16 {
                    return Err("invalid interval field".into());
                }
                let us = i64::from_le_bytes(bytes[..8].try_into().unwrap());
                let days = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                let bits = u32::from_le_bytes(bytes[12..].try_into().unwrap());
                if bits & 1023 != 0 {
                    return Err("submicrosecond interval unsupported".into());
                }
                let months =
                    i64::from((bits & 0x7fffffff) >> 13) * if bits >> 31 == 0 { 1 } else { -1 };
                Interval(SqlInterval::new(months, i64::from(days), us)?)
            }
            Type::Int32 => Int32(self.num("w_1572_85", p)? as i32),
            Type::Uint32 => Uint32(self.num("w_1572_164", p)? as u32),
            Type::Uint64 => Uint64(self.num("w_1572_165", p)?),
            Type::Float32 => widths::decode(&self.read("w_1572_52", p)?)?,
            Type::Int64 => Int(self.num("w_1572_86", p)? as i64),
            Type::Bool => Bool(self.num("w_1572_13", p)? != 0),
            Type::Date => Date(CivilDate::from_days(
                self.num("w_1572_48", p)? as i32 as i64
            )?),
            Type::Uuid => {
                let data = self.read("w_1572_182", p)?;
                let bytes: [u8; 16] = take_field(10, &data)?
                    .0
                    .try_into()
                    .map_err(|_| "invalid UUID literal")?;
                Uuid(SqlUuid(bytes))
            }
            Type::String => Text(string(&self.read("w_1572_158", p)?)?),
            Type::Enum(name) => {
                let n = self.num("w_1572_51", p)? as i32;
                let desc = self
                    .descriptors
                    .get_enum_by_name(name)
                    .ok_or("unregistered protocol enum")?;
                let label = desc.get_value(n).ok_or("unknown folded enum value")?;
                Enum {
                    number: i64::from(n),
                    name: label.name().into(),
                }
            }
            Type::Message(_) => {
                // ValueProto holds exactly one typed field. The descriptor
                // already establishes its type, so skip the complete wire tag.
                let data = self.read("w_10_19", p)?;
                let bytes = take_field(10, &data)?.0;
                let last = bytes
                    .iter()
                    .position(|b| *b < 128)
                    .ok_or("invalid message tag")?;
                if last >= 5 || bytes[0] & 7 != 2 {
                    return Err("invalid message tag".into());
                }
                let (wire, tail) = take_field(bytes[last], &bytes[last..])?;
                if !tail.is_empty() {
                    return Err("unexpected message payload".into());
                }
                let value = Value::Message(wire.to_vec());
                dynamic::validate_message(&self.descriptors, ty, &value)?;
                value
            }
            Type::Bytes => {
                let bytes = self.read("w_1572_14", p)?;
                Bytes(if bytes.is_empty() {
                    vec![]
                } else {
                    take_field(10, &bytes)?.0.to_vec()
                })
            }
            Type::Double => {
                let b = self.read("w_1572_50", p)?;
                values::ieee(if b.is_empty() {
                    0.
                } else {
                    f64::from_le_bytes(b[1..].try_into().map_err(|_| "invalid double")?)
                })
            }
            Type::Variant | Type::Vector => {
                return Err("unsupported folded extended literal".into());
            }
            Type::Geography => return Err("geography literal requires a constructor".into()),
            Type::Json => Value::Json(string(&self.read("w_1572_88", p)?)?.parse()?),
            Type::Array(ty) => {
                let array = self.read("w_1572_11", p)?;
                let mut values = vec![];
                for i in 0..self.num("w_1573_13", &array)? {
                    let elem = self.read("w_1573_12", &argument(array.clone(), i))?;
                    values.push(self.proto_value(&elem, *ty)?)
                }
                Array(values)
            }
            Type::Struct(fields) => {
                let st = self.read("w_1572_159", p)?;
                let mut output = vec![];
                if self.num("w_1579_13", &st)? as usize != fields.len() {
                    return Err("map field count mismatch".into());
                }
                for (i, (name, ty)) in fields.iter().enumerate() {
                    let elem = self.read("w_1579_12", &argument(st.clone(), i as u64))?;
                    output.push(((*name).into(), self.proto_value(&elem, *ty)?))
                }
                Struct(output)
            }
            Type::Map(k, v) => {
                let m = self.read("w_1572_89", p)?;
                let mut out = BTreeMap::new();
                for i in 0..self.num("w_1576_13", &m)? {
                    let item = self.read("w_1576_12", &argument(m.clone(), i))?;
                    let key = self.read("w_1577_14", &item)?;
                    let value = self.read("w_1577_25", &item)?;
                    out.insert(self.proto_value(&key, *k)?, self.proto_value(&value, *v)?);
                }
                Map(out)
            }
            Type::Range(t) => {
                let range = self.read("w_1572_109", p)?;
                let start = self.read("w_1578_21", &range)?;
                let end = self.read("w_1578_12", &range)?;
                Range(Box::new(SqlRange::new(
                    self.proto_value(&start, *t)?,
                    self.proto_value(&end, *t)?,
                )?))
            }
            Type::Timestamp => Timestamp(timestamp_proto(&self.read("w_10_19", p)?)?),
        })
    }
}

// Decode ValueProto field 16 through MessageLite.SerializeAsString.
// Signed seconds and positive fractional nanos are distinct on both
// sides of the epoch. Empty Timestamp messages encode the epoch.
fn timestamp_proto(raw: &[u8]) -> ResultOf<SqlTimestamp> {
    fn varint(bytes: &mut &[u8]) -> ResultOf<u64> {
        let mut out = 0;
        for shift in (0..64).step_by(7) {
            let (&b, next) = bytes.split_first().ok_or("truncated timestamp")?;
            if shift == 63 && b > 1 {
                return Err("timestamp integer overflow".into());
            }
            *bytes = next;
            out |= u64::from(b & 127) << shift;
            if b < 128 {
                return Ok(out);
            }
        }
        Err("invalid timestamp integer".into())
    }
    let (mut bytes, rest) = take_field(10, raw)?;
    if !rest.is_empty() || varint(&mut bytes)? != 130 || varint(&mut bytes)? != bytes.len() as u64 {
        return Err("invalid timestamp payload".into());
    }
    let (mut seconds, mut nanos) = (None, None);
    while !bytes.is_empty() {
        match varint(&mut bytes)? {
            8 if seconds.is_none() => seconds = Some(varint(&mut bytes)? as i64),
            16 if nanos.is_none() => nanos = Some(varint(&mut bytes)?),
            _ => return Err("invalid timestamp field".into()),
        }
    }
    let nanos = nanos.unwrap_or_default();
    if nanos >= 1_000_000_000 || !nanos.is_multiple_of(1000) {
        return Err("invalid or submicrosecond timestamp fraction".into());
    }
    SqlTimestamp::new(
        seconds
            .unwrap_or_default()
            .checked_mul(1_000_000)
            .and_then(|s| s.checked_add((nanos / 1000) as i64))
            .ok_or("timestamp overflow")?,
    )
}

#[test]
fn maps_timestamp_literals() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT MAP{1:TIMESTAMP '1970-01-01 00:00:00+00',2:TIMESTAMP '1969-12-31 23:59:59.999999+00',3:TIMESTAMP '0001-01-01 00:00:00+00'}, MAP{TIMESTAMP '9999-12-31 23:59:59.999999+00':STRUCT(TIMESTAMP '2000-01-01 12:34:56+00' AS t)}")?;
    assert_eq!(
        r.rows,
        [vec![
            Map(BTreeMap::from([
                (Int(1), Timestamp(SqlTimestamp::new(0)?)),
                (Int(2), Timestamp(SqlTimestamp::new(-1)?)),
                (Int(3), Timestamp(SqlTimestamp::new(-62135596800000000)?)),
            ])),
            Map(BTreeMap::from([(
                Timestamp(SqlTimestamp::new(253402300799999999)?),
                Struct(vec![(
                    "t".into(),
                    Timestamp(SqlTimestamp::new(946730096000000)?)
                )]),
            )])),
        ]]
    );
    for data in [
        &[130, 1, 2, 16, 1][..],
        &[130, 1, 1, 8],
        &[130, 1, 4, 8, 1, 8, 2],
        &[130, 1, 6, 16, 128, 148, 235, 220, 3],
        &[
            130, 1, 11, 8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 2,
        ],
    ] {
        assert!(timestamp_proto(&encode(10, data)).is_err());
    }
    Ok(())
}
