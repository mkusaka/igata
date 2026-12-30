//! Bind caller-provided FileDescriptorProto bytes to the analyzer and
//! the owned execution plan. No guest handles escape the analyzer.
use super::*;
use prost::Message as _;
use prost_reflect::{
    DescriptorPool, DynamicMessage, FieldDescriptor, Kind, MessageDescriptor, Value as Wire,
};

impl Database {
    /// Register one binary FileDescriptorProto after its dependencies.
    /// Rebuild the catalog before replacing it so failures are atomic.
    pub fn register_proto_file(&mut self, file: &[u8]) -> ResultOf<()> {
        self.register_proto_files([file])
    }
    /// Register a dependency-ordered collection in a single catalog refresh.
    pub fn register_proto_files<'a>(
        &mut self,
        files: impl IntoIterator<Item = &'a [u8]>,
    ) -> ResultOf<()> {
        let mut routines = self.routines.clone();
        let mut bytes = routines.files.iter().map(|f| f.len()).sum::<usize>();
        for file in files {
            bytes = bytes.saturating_add(file.len());
            if file.is_empty() || bytes > 1 << 20 || routines.files.len() >= 256 {
                return Err("protocol descriptor budget exceeded".into());
            }
            routines.files.push(Rc::from(file));
        }
        let analyzer = Analyzer::with_routines(&self.tables, &self.rules, &routines)?;
        self.analyzer = analyzer;
        self.routines = routines;
        Ok(())
    }
}
impl Analyzer {
    pub(super) fn install_files(&mut self, files: &[Rc<[u8]>]) -> ResultOf<()> {
        if files.is_empty() {
            return Ok(());
        }
        let mut descriptors = DescriptorPool::new();
        let pool = register(&mut self.vm, "w_2_0", &[])?;
        for data in files {
            descriptors
                .decode_file_descriptor_proto(data.as_ref())
                .map_err(|e| format!("invalid file descriptor: {e}"))?;
            let proto = register(&mut self.vm, "w_7_0", &[])?;
            let mut req = encode(10, &proto);
            req.extend(encode(18, data));
            if self.num("w_10_16", &req)? == 0 {
                return Err("invalid descriptor encoding".into());
            }
            let mut req = encode(10, &pool);
            req.extend(encode(18, &proto));
            if self.read("w_2_4", &req)?.is_empty() {
                return Err("guest rejected descriptor".into());
            }
        }
        let mut req = encode(10, &self.catalog);
        req.extend(encode(18, &pool));
        self.read("w_1482_101", &req)?;
        self.descriptors = descriptors;
        Ok(())
    }
    pub(super) fn message_type(&mut self, ty: &[u8]) -> ResultOf<MessageDescriptor> {
        let proto = self.read("w_1559_9", ty)?;
        let desc = self.read("w_778_20", &proto)?;
        let name = string(&self.read("w_1_24", &desc)?)?;
        self.descriptors
            .get_message_by_name(&name)
            .ok_or_else(|| format!("unregistered protocol type {name}"))
    }
    pub(super) fn message_constructor(&mut self, node: &[u8]) -> ResultOf<Expr> {
        let ty = self.read("w_1075_10", node)?;
        let desc = self.message_type(&ty)?;
        let mut fields = vec![];
        for assignment in self.list("w_1259_9", node)? {
            let field = self.read("w_1260_10", &assignment)?;
            let name = string(&self.read("w_5_38", &field)?)?;
            let field = desc
                .get_field_by_name(&name)
                .ok_or("unknown protocol field")?;
            let expr = self.read("w_1260_8", &assignment)?;
            fields.push((field, self.expr(&expr)?));
        }
        Ok(Expr::Dynamic(Box::new(Action::Build(desc, fields))))
    }
    pub(super) fn proto_map_call(
        &mut self,
        node: &[u8],
        name: String,
        args: Vec<Expr>,
        safe: bool,
    ) -> ResultOf<Expr> {
        let input = self
            .list("w_1102_12", node)?
            .into_iter()
            .next()
            .ok_or("missing map argument")?;
        let ty = self.read("w_1075_10", &input)?;
        let array = self.read("w_1559_1", &ty)?;
        let item = self.read("w_651_14", &array)?;
        let entry = self.message_type(&item)?;
        Ok(Expr::Dynamic(Box::new(Action::Map(
            entry, name, args, safe,
        ))))
    }
}
pub(in super::super) enum Action {
    Cast(MessageDescriptor, Expr, bool),
    Build(MessageDescriptor, Vec<(FieldDescriptor, Expr)>),
    Field(FieldDescriptor, Expr, bool, bool),
    Map(MessageDescriptor, String, Vec<Expr>, bool),
}
fn decode(desc: &MessageDescriptor, b: &[u8]) -> ResultOf<DynamicMessage> {
    DynamicMessage::decode(desc.clone(), b).map_err(|_| "invalid protocol message".into())
}
fn pair(desc: &MessageDescriptor, key: Value, value: Value) -> ResultOf<Value> {
    let mut message = DynamicMessage::new(desc.clone());
    for (name, v) in [("key", key), ("value", value)] {
        let field = desc
            .get_field_by_name(name)
            .ok_or("expected proto map entry")?;
        assign(&mut message, &field, v)?;
    }
    Ok(Value::Message(message.encode_to_vec()))
}
fn from_wire(value: Wire, kind: &Kind) -> ResultOf<Value> {
    Ok(match value {
        Wire::Bool(v) => Bool(v),
        Wire::I32(v) => Int32(v),
        Wire::I64(v) => Int(v),
        Wire::U32(v) => Uint32(v),
        Wire::U64(v) => Uint64(v),
        Wire::F32(v) => widths::float(v),
        Wire::F64(v) => ieee(v),
        Wire::Bytes(v) => Bytes(v.to_vec()),
        Wire::String(v) => Text(v),
        Wire::Message(v) => Value::Message(v.encode_to_vec()),
        Wire::EnumNumber(n) => {
            let Kind::Enum(desc) = kind else {
                return Err("invalid enum descriptor".into());
            };
            Enum {
                number: i64::from(n),
                name: desc
                    .get_value(n)
                    .map_or_else(|| n.to_string(), |v| v.name().into()),
            }
        }
        Wire::List(v) => Array(
            v.into_iter()
                .map(|x| from_wire(x, kind))
                .collect::<ResultOf<_>>()?,
        ),
        Wire::Map(entries) => {
            let Kind::Message(desc) = kind else {
                return Err("invalid proto map".into());
            };
            let k = desc
                .get_field_by_name("key")
                .ok_or("missing map key")?
                .kind();
            let v = desc
                .get_field_by_name("value")
                .ok_or("missing map value")?
                .kind();
            let mut entries = entries.into_iter().collect::<Vec<_>>();
            entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            Array(
                entries
                    .into_iter()
                    .map(|(key, value)| {
                        pair(desc, from_wire(key.into(), &k)?, from_wire(value, &v)?)
                    })
                    .collect::<ResultOf<_>>()?,
            )
        }
    })
}
fn to_wire(value: Value, kind: &Kind) -> ResultOf<Wire> {
    Ok(match value {
        Bool(v) => Wire::Bool(v),
        Int32(v) => Wire::I32(v),
        Int(v) => Wire::I64(v),
        Uint32(v) => Wire::U32(v),
        Uint64(v) => Wire::U64(v),
        Float32(v) => Wire::F32(v.get() as f32),
        Double(v) => Wire::F64(v.get()),
        Text(v) => Wire::String(v),
        Bytes(v) => Wire::Bytes(v.into()),
        Enum { number, .. } => {
            Wire::EnumNumber(number.try_into().map_err(|_| "invalid enum number")?)
        }
        Value::Message(b) => {
            let Kind::Message(desc) = kind else {
                return Err("expected message descriptor".into());
            };
            Wire::Message(decode(desc, &b)?)
        }
        Array(entries) => Wire::List(
            entries
                .into_iter()
                .map(|x| to_wire(x, kind))
                .collect::<ResultOf<_>>()?,
        ),
        _ => return Err("invalid protocol field value".into()),
    })
}
fn assign(message: &mut DynamicMessage, field: &FieldDescriptor, v: Value) -> ResultOf<()> {
    if v == Null {
        if field.cardinality() == prost_reflect::Cardinality::Required {
            return Err("NULL required protocol field".into());
        }
        return Ok(());
    }
    let value = if field.is_map() {
        let (Kind::Message(entry), Array(entries)) = (field.kind(), v) else {
            return Err("expected map entries".into());
        };
        let mut out = std::collections::HashMap::new();
        for item in entries {
            let Value::Message(b) = item else {
                return Err("invalid map entry".into());
            };
            let item = decode(&entry, &b)?;
            use prost_reflect::MapKey;
            let key = match item
                .get_field_by_name("key")
                .ok_or("missing key")?
                .into_owned()
            {
                Wire::Bool(x) => MapKey::Bool(x),
                Wire::String(x) => MapKey::String(x),
                Wire::I32(x) => MapKey::I32(x),
                Wire::I64(x) => MapKey::I64(x),
                Wire::U32(x) => MapKey::U32(x),
                Wire::U64(x) => MapKey::U64(x),
                _ => return Err("invalid map key".into()),
            };
            let value = item
                .get_field_by_name("value")
                .ok_or("missing value")?
                .into_owned();
            out.insert(key, value);
        }
        Wire::Map(out)
    } else {
        to_wire(v, &field.kind())?
    };
    message
        .try_set_field(field, value)
        .map_err(|_| "invalid protocol field type".into())
}
fn read_field(m: &DynamicMessage, field: &FieldDescriptor) -> ResultOf<Value> {
    if field.supports_presence() && !m.has_field(field) {
        return Ok(Null);
    }
    from_wire(m.get_field(field).into_owned(), &field.kind())
}
impl Action {
    pub(in super::super) fn eval(&self, row: &Row, db: &Execution<'_>) -> ResultOf<Value> {
        match self {
            Self::Cast(desc, expr, safe) => {
                let v = expr.eval(row, db)?;
                match v {
                    Null => Ok(Null),
                    Bytes(b) | Value::Message(b) => {
                        db.work(b.len())?;
                        Expr::call_result(decode(desc, &b).map(|_| Value::Message(b)), *safe)
                    }
                    _ => Err("expected serialized protocol message".into()),
                }
            }
            Self::Build(desc, fields) => {
                let mut message = DynamicMessage::new(desc.clone());
                for (field, expr) in fields {
                    assign(&mut message, field, expr.eval(row, db)?)?
                }
                Ok(Value::Message(message.encode_to_vec()))
            }
            Self::Field(field, expr, has, default_when_null) => match expr.eval(row, db)? {
                Null if *default_when_null => from_wire(
                    DynamicMessage::new(field.parent_message().clone())
                        .get_field(field)
                        .into_owned(),
                    &field.kind(),
                ),
                Null => Ok(Null),
                Value::Message(b) => {
                    db.work(b.len())?;
                    let m = decode(field.parent_message(), &b)?;
                    if *has {
                        Ok(Bool(m.has_field(field)))
                    } else if *default_when_null {
                        from_wire(m.get_field(field).into_owned(), &field.kind())
                    } else {
                        read_field(&m, field)
                    }
                }
                _ => Err("expected protocol message".into()),
            },
            Self::Map(entry, name, args, safe) => {
                let values = args
                    .iter()
                    .map(|e| e.eval(row, db))
                    .collect::<ResultOf<Vec<_>>>()?;
                Expr::call_result(map(entry, name, &values, db), *safe)
            }
        }
    }
}
fn map(
    desc: &MessageDescriptor,
    name: &str,
    values: &[Value],
    db: &Execution<'_>,
) -> ResultOf<Value> {
    let Some((a, tail)) = values.split_first() else {
        return Err("missing map".into());
    };
    if *a == Null {
        return Ok(Null);
    }
    let Array(items) = a else {
        return Err("expected repeated map entries".into());
    };
    db.work(items.len().saturating_add(tail.len()))?;
    let key_field = desc.get_field_by_name("key").ok_or("missing map key")?;
    let value_field = desc.get_field_by_name("value").ok_or("missing map value")?;
    let mut entries = BTreeMap::new();
    for item in items {
        let Value::Message(b) = item else {
            return Err("invalid map entry".into());
        };
        let m = decode(desc, b)?;
        entries.insert(read_field(&m, &key_field)?, read_field(&m, &value_field)?);
    }
    if name == "proto_modify_map" {
        let mut seen = BTreeSet::new();
        for kv in tail.chunks(2) {
            let [key, value] = kv else {
                return Err("expected map key and value".into());
            };
            if *key == Null || !seen.insert(key) {
                return Err("null or repeated map modification key".into());
            }
            if *value == Null {
                entries.remove(key);
            } else {
                entries.insert(key.clone(), value.clone());
            }
        }
        return Ok(Array(
            entries
                .into_iter()
                .map(|(k, v)| pair(desc, k, v))
                .collect::<ResultOf<_>>()?,
        ));
    }
    let [key] = tail else {
        return Err("expected map key".into());
    };
    if *key == Null {
        return Ok(Null);
    }
    if name == "proto_map_contains_key" {
        return Ok(Bool(entries.contains_key(key)));
    }
    match entries.remove(key) {
        Some(v) => Ok(v),
        None if name == "$safe_proto_map_at_key" => Ok(Null),
        _ => Err("proto map key not found".into()),
    }
}

#[cfg(test)]
fn event_schema() -> Vec<u8> {
    // syntax = "proto3"; message Event { map<string,int64> tags = 1; }
    fn field(name: &str, no: u8, kind: u8) -> Vec<u8> {
        [encode(10, name.as_bytes()), vec![24, no, 32, 1, 40, kind]].concat()
    }
    let nested = [
        encode(10, b"TagsEntry"),
        encode(18, &field("key", 1, 9)),
        encode(18, &field("value", 2, 3)),
        encode(58, &[56, 1]),
    ]
    .concat();
    let tags = [
        encode(10, b"tags"),
        vec![24, 1, 32, 3, 40, 11],
        encode(50, b".Event.TagsEntry"),
    ]
    .concat();
    let message = [encode(10, b"Event"), encode(18, &tags), encode(26, &nested)].concat();
    [
        encode(10, b"event.proto"),
        encode(34, &message),
        encode(98, b"proto3"),
    ]
    .concat()
}
#[test]
fn dynamic_proto_map_access() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.register_proto_file(&event_schema())?;
    let p = Parameter::named("event", Type::Bytes, Bytes(vec![10, 5, 10, 1, b'a', 16, 7]));
    let r=db.query_with("WITH d AS (SELECT CAST(@event AS Event).tags AS tags) SELECT tags[KEY('a')],tags[SAFE_KEY('missing')],PROTO_MAP_CONTAINS_KEY(tags,'a'),PROTO_MAP_CONTAINS_KEY(tags,'b') FROM d",&[p])?;
    assert_eq!(r.rows, [vec![Int(7), Null, Bool(true), Bool(false)]]);
    assert!(
        db.query("SELECT CAST(b'' AS Event).tags[KEY('missing')]")
            .is_err()
    );
    Ok(())
}
#[test]
fn dynamic_proto_map_changes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.register_proto_file(&event_schema())?;
    assert!(db.register_proto_file(&[255]).is_err());
    db.execute("CREATE TABLE persisted(x INT64)")?;
    let r=db.query("WITH d AS (SELECT PROTO_MODIFY_MAP((NEW Event()).tags,'a',5,'b',9) AS tags) SELECT tags[KEY('a')],PROTO_MODIFY_MAP(tags,'b',1)[KEY('b')],PROTO_MAP_CONTAINS_KEY(PROTO_MODIFY_MAP(tags,'b',NULL),'b') FROM d")?;
    assert_eq!(r.rows, [vec![Int(5), Int(1), Bool(false)]]);
    let r = db.query(
        "SELECT (NEW Event(PROTO_MODIFY_MAP((NEW Event()).tags,'x',123) AS tags)).tags[KEY('x')]",
    )?;
    assert_eq!(r.rows, [vec![Int(123)]]);
    Ok(())
}
