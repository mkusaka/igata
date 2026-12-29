use igata_sqlite_memory::{
    Instance, Limits,
    api::{Database, DatabaseError},
    bindings::Error,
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
