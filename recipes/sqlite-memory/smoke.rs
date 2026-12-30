use igata_sqlite_memory::{
    Instance, Limits,
    api::{Database, DatabaseError, Value},
    bindings::{Error, Handle_db_open, call_db_close},
    wasi::Wasi,
};

#[test]
fn isolated_in_memory_query() {
    let mut vm = Instance::new(
        Wasi::default(),
        Limits {
            fuel: 1_000_000_000,
            ..Limits::default()
        },
    )
    .unwrap();
    vm.export__initialize().unwrap();
    {
        let mut db = Database::open(&mut vm).unwrap();
        db.execute("CREATE TABLE numbers(n INTEGER); INSERT INTO numbers VALUES (10), (11), (21);")
            .unwrap();
        assert_eq!(db.query_i64("SELECT SUM(n) FROM numbers").unwrap(), 42);
        db.execute("BEGIN; DELETE FROM numbers; ROLLBACK;").unwrap();
        assert_eq!(db.query_i64("SELECT COUNT(*) FROM numbers").unwrap(), 3);
        assert_eq!(db.query_i64("SELECT -9876543210").unwrap(), -9_876_543_210);
        assert!(matches!(
            db.query_i64("SELECT 'text'"),
            Err(DatabaseError::Guest(Error::Status(20)))
        ));
        assert!(matches!(
            db.query_i64("SELECT 1\0"),
            Err(DatabaseError::Input)
        ));
        assert!(matches!(
            db.execute(&" ".repeat(4096)),
            Err(DatabaseError::Input)
        ));
    }
    let mut fresh = Database::open(&mut vm).unwrap();
    assert!(fresh.query_i64("SELECT n FROM numbers").is_err());
}

#[test]
fn sqlite_guard_drop_matches_explicit_close_after_query_error() {
    let limits = Limits {
        fuel: 1_000_000_000,
        ..Limits::default()
    };
    let mut vm = Instance::new(Wasi::default(), limits).unwrap();
    vm.export__initialize().unwrap();

    let mut db = Handle_db_open::new(&mut vm).unwrap().unwrap();
    let buffer = db.call_db_buffer().unwrap();
    db.with(|vm, _| buffer.write(&mut vm.rt.memory, b"SELECT 'text'\0").unwrap());
    assert!(matches!(db.call_db_query(), Err(Error::Status(20))));
    db.with(|vm, _| buffer.write(&mut vm.rt.memory, b"SELECT 42\0").unwrap());
    db.call_db_query().unwrap();
    assert_eq!(db.call_db_value().unwrap(), 42);

    // The fork copies this guest's private memory, including the live SQLite
    // connection at the same offset. Close each copy exactly once.
    let (mut explicit, offset) = db.with(|vm, offset| (vm.fork(), offset));
    call_db_close(&mut explicit, offset).unwrap();
    db.with(|live, _| {
        assert!(explicit.rt.limits.fuel < live.rt.limits.fuel);
        assert!(explicit.rt.memory != live.rt.memory);
    });

    drop(db);
    assert_eq!(vm.rt.limits.fuel, explicit.rt.limits.fuel);
    assert!(vm.rt.memory == explicit.rt.memory);
    assert_eq!(vm.rt.globals, explicit.rt.globals);
}

#[test]
fn typed_rows_preserve_values_and_recover_from_errors() {
    let limits = Limits {
        fuel: 1_000_000_000,
        ..Limits::default()
    };
    let mut vm = Instance::new(Wasi::default(), limits).unwrap();
    vm.export__initialize().unwrap();
    let mut db = Database::open(&mut vm).unwrap();

    assert!(db.query("SELECT 1 WHERE 0").unwrap().is_empty());
    assert_eq!(
        db.query(
            "SELECT -9876543210, 1.25, char(65, 0, 66), x'00ff', NULL \
             UNION ALL SELECT 7, -2.5, '', x'', NULL"
        )
        .unwrap(),
        vec![
            vec![
                Value::Integer(-9_876_543_210),
                Value::Real(1.25),
                Value::Text("A\0B".into()),
                Value::Blob(vec![0, 255]),
                Value::Null,
            ],
            vec![
                Value::Integer(7),
                Value::Real(-2.5),
                Value::Text(String::new()),
                Value::Blob(Vec::new()),
                Value::Null,
            ],
        ]
    );

    assert!(matches!(
        db.query("SELECT missing_column"),
        Err(DatabaseError::Guest(Error::Status(1)))
    ));
    assert!(matches!(
        db.query("SELECT zeroblob(4096)"),
        Err(DatabaseError::Guest(Error::Status(18)))
    ));
    assert!(matches!(
        db.query("SELECT 1; SELECT 2"),
        Err(DatabaseError::Guest(Error::Status(21)))
    ));
    assert!(matches!(
        db.query("CREATE TABLE unexpected(i INTEGER)"),
        Err(DatabaseError::Guest(Error::Status(23)))
    ));
    assert!(matches!(
        db.query("SELECT CAST(x'ff' AS TEXT)"),
        Err(DatabaseError::Guest(Error::Signature))
    ));
    assert!(matches!(
        db.query("SELECT 1\0"),
        Err(DatabaseError::Input)
    ));
    assert_eq!(
        db.query("SELECT 42").unwrap(),
        vec![vec![Value::Integer(42)]]
    );
    assert_eq!(db.query_i64("SELECT 43").unwrap(), 43);
}

#[test]
fn typed_query_reads_stored_rows_at_the_buffer_limit() {
    let limits = Limits {
        fuel: 1_000_000_000,
        ..Limits::default()
    };
    let mut vm = Instance::new(Wasi::default(), limits).unwrap();
    vm.export__initialize().unwrap();
    let mut db = Database::open(&mut vm).unwrap();
    db.execute(
        "CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT); \
         INSERT INTO items VALUES (2, 'second'), (1, 'first'); \
         PRAGMA user_version = 7;",
    )
    .unwrap();

    // The result has an 8-byte header, a one-byte blob tag and a four-byte length.
    assert_eq!(
        db.query("SELECT zeroblob(4083)").unwrap(),
        vec![vec![Value::Blob(vec![0; 4083])]]
    );
    assert!(matches!(
        db.query("SELECT zeroblob(4084)"),
        Err(DatabaseError::Guest(Error::Status(18)))
    ));
    assert!(matches!(
        db.query("PRAGMA user_version = 9"),
        Err(DatabaseError::Guest(Error::Status(23)))
    ));
    assert_eq!(db.query_i64("PRAGMA user_version").unwrap(), 7);
    assert_eq!(
        db.query("SELECT id, name FROM items ORDER BY id DESC")
            .unwrap(),
        vec![
            vec![Value::Integer(2), Value::Text("second".into())],
            vec![Value::Integer(1), Value::Text("first".into())],
        ]
    );
}
