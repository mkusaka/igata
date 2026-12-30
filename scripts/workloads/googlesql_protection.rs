//! SQL data protection adapters. The host never reads an ambient key,
//! contacts a key service, or reports keyset bytes on an error.
use super::*;

/// Explicit, borrowed SQL key arguments. Wrapped keysets require a host.
pub enum KeyInput<'a> {
    Serialized(&'a [u8]),
    Wrapped {
        resource: &'a str,
        first: &'a [u8],
        second: &'a [u8],
    },
}
/// Host integrations choose their own key service and FPE implementation.
/// Returning None rejects the request without exposing backend diagnostics.
pub trait KeyProvider {
    fn deterministic(&self, _key: KeyInput<'_>) -> Option<Box<dyn tink_core::DeterministicAead>> {
        None
    }
    fn format_preserving(
        &self,
        _key: KeyInput<'_>,
        _decrypt: bool,
        _digits: &[i64],
        _tweak: &[u8],
    ) -> Option<Vec<i64>> {
        None
    }
}
impl Database {
    /// Prepared plans retain the provider bound at analysis time.
    pub fn set_key_provider(&mut self, provider: Option<Rc<dyn KeyProvider>>) {
        Rc::make_mut(&mut self.routines.session).provider = provider;
        self.analyzer.session = self.routines.session.clone();
    }
}
pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "deterministic_encrypt"
            | "deterministic_decrypt_string"
            | "deterministic_decrypt_bytes"
            | "fpe_encrypt"
            | "fpe_decrypt"
    )
}
fn input(v: &Value) -> ResultOf<KeyInput<'_>> {
    match v {
        Bytes(b) => Ok(KeyInput::Serialized(b)),
        Struct(fields) => match fields.as_slice() {
            [(_, Text(resource)), (_, Bytes(first)), (_, Bytes(second))] => Ok(KeyInput::Wrapped {
                resource,
                first,
                second,
            }),
            _ => Err("invalid wrapped keyset".into()),
        },
        _ => Err("invalid key argument".into()),
    }
}
fn data(v: &Value) -> ResultOf<&[u8]> {
    match v {
        Bytes(b) => Ok(b),
        Text(s) => Ok(s.as_bytes()),
        _ => Err("expected STRING or BYTES".into()),
    }
}
pub(super) fn eval(
    session: &Session,
    name: &str,
    args: &[Value],
    db: &Execution<'_>,
) -> ResultOf<Value> {
    if args.contains(&Null) {
        return Ok(Null);
    }
    let (key, tail) = args.split_first().ok_or("missing key argument")?;
    let key = input(key)?;
    let failed = "data protection operation failed";
    if name.starts_with("fpe_") {
        let [Array(values), rest @ ..] = tail else {
            return Err("expected digit array".into());
        };
        db.work(values.len())?;
        let values = values
            .iter()
            .map(|v| match v {
                Int(n) if *n >= 0 => Ok(*n),
                _ => Err("invalid digit"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let tweak = match rest {
            [] => &[][..],
            [Bytes(b)] => b.as_slice(),
            _ => return Err("invalid FPE tweak".into()),
        };
        let result = session
            .provider
            .as_ref()
            .ok_or("FPE requires a configured provider")?
            .format_preserving(key, name == "fpe_decrypt", &values, tweak)
            .ok_or(failed)?;
        if result.len() != values.len() || result.iter().any(|n| *n < 0) {
            return Err(failed.into());
        }
        return Ok(Array(result.into_iter().map(Int).collect()));
    }
    let [plaintext, aad] = tail else {
        return Err("invalid argument count".into());
    };
    let (message, aad) = (data(plaintext)?, data(aad)?);
    db.work(message.len().saturating_add(aad.len()))?;
    let primitive = match key {
        KeyInput::Serialized(bytes) => {
            // The BYTES signature explicitly supplies a serialized Tink
            // keyset. Never obtain key material from a path or environment.
            tink_daead::init();
            let mut reader = tink_core::keyset::BinaryReader::new(bytes);
            let handle = tink_core::keyset::insecure::read(&mut reader).map_err(|_| failed)?;
            tink_daead::new(&handle).map_err(|_| failed)?
        }
        wrapped => session
            .provider
            .as_ref()
            .ok_or("wrapped keyset requires a configured provider")?
            .deterministic(wrapped)
            .ok_or(failed)?,
    };
    let result = if name == "deterministic_encrypt" {
        primitive.encrypt_deterministically(message, aad)
    } else {
        primitive.decrypt_deterministically(message, aad)
    }
    .map_err(|_| failed)?;
    db.bytes(result.len())?;
    if name == "deterministic_decrypt_string" {
        String::from_utf8(result)
            .map(Text)
            .map_err(|_| failed.into())
    } else {
        Ok(Bytes(result))
    }
}

#[cfg(test)]
fn ephemeral() -> ResultOf<Vec<u8>> {
    tink_daead::init();
    let key = tink_core::keyset::Handle::new(&tink_daead::aes_siv_key_template())
        .map_err(|_| "key generation failed")?;
    let mut data = vec![];
    let mut w = tink_core::keyset::BinaryWriter::new(&mut data);
    tink_core::keyset::insecure::write(&key, &mut w).map_err(|_| "key encoding failed")?;
    Ok(data)
}
#[test]
fn sql_deterministic_keyset_round_trip() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let key = Parameter::named("key", Type::Bytes, Bytes(ephemeral()?));
    let p = std::slice::from_ref(&key);
    let r=db.query_with("SELECT DETERMINISTIC_DECRYPT_STRING(@key,DETERMINISTIC_ENCRYPT(@key,'hello','context'),'context'),DETERMINISTIC_DECRYPT_BYTES(@key,DETERMINISTIC_ENCRYPT(@key,b'abc',b''),b'')",p)?;
    assert_eq!(r.rows, [vec![Text("hello".into()), Bytes(b"abc".to_vec())]]);
    let err=db.query_with("SELECT DETERMINISTIC_DECRYPT_STRING(@key,DETERMINISTIC_ENCRYPT(@key,'hello','one'),'two')",p).unwrap_err();
    assert!(err.contains("data protection operation failed"));
    Ok(())
}
#[test]
fn sql_provider_consent() -> ResultOf<()> {
    struct Refuse(Rc<Cell<usize>>);
    impl KeyProvider for Refuse {
        fn format_preserving(
            &self,
            _: KeyInput<'_>,
            _: bool,
            _: &[i64],
            _: &[u8],
        ) -> Option<Vec<i64>> {
            self.0.set(self.0.get() + 1);
            None
        }
    }
    let mut db = Database::new(vec![])?;
    let key = Parameter::named("key", Type::Bytes, Bytes(ephemeral()?));
    let p = std::slice::from_ref(&key);
    let called = Rc::new(Cell::new(0));
    db.set_key_provider(Some(Rc::new(Refuse(called.clone()))));
    for sql in [
        "SELECT FPE_ENCRYPT(@key,[1,2,3])",
        "SELECT FPE_DECRYPT(@key,[1,2,3])",
    ] {
        assert!(db.query_with(sql, p).is_err())
    }
    assert_eq!(called.get(), 2);
    Ok(())
}
