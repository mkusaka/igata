use igata_sqlite_memory::{
    Instance, Limits,
    api::{Database, DatabaseError},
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
