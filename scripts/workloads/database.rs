//! Small, hand-written safe adapter for the pinned SQLite guest.
use igata_guest::{Host, Instance, Limits, Trap, wasi::Wasi};

#[derive(Default)]
struct Environment(Wasi);

impl Host for Environment {
    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        self.0.validate_import(module, name, params, results)
    }
    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        match (module, name, args.len()) {
            // There is no host filesystem. SQLite probes for an entropy source.
            ("env", "__syscall_openat", 4) => Ok(vec![(-2i32) as u32 as u64]),
            ("env", "emscripten_date_now", 0) => Ok(vec![0f64.to_bits()]),
            _ => self.0.call(module, name, args, memory),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Error {
    Guest(Trap),
    Sqlite(i32, String),
    InvalidInput,
    Allocation,
}
impl From<Trap> for Error {
    fn from(t: Trap) -> Self {
        Self::Guest(t)
    }
}

type ResultSQL<T> = Result<T, Error>;
pub struct Database {
    vm: Instance<Environment>,
    handle: i32,
}

impl Database {
    pub fn in_memory() -> ResultSQL<Self> {
        let mut vm = Instance::new(Environment::default(), Limits::default())?;
        vm.export___wasm_call_ctors()?;
        let mut db = Self { vm, handle: 0 };
        let code = db.vm.export_sqlite3_initialize()?;
        db.check(code)?;
        db.argument(":memory:", |db, ptr| {
            let code = db.vm.export_sqlite3_open(ptr + 8, ptr)?;
            db.handle = db.read_ptr(ptr)?;
            db.check(code)
        })?;
        Ok(db)
    }
    fn check(&mut self, code: i32) -> ResultSQL<()> {
        if code == 0 {
            return Ok(());
        }
        let ptr = self.vm.export_sqlite3_errmsg(self.handle)? as u32 as usize;
        let message = self
            .vm
            .rt
            .memory
            .get(ptr..)
            .and_then(|buf| std::ffi::CStr::from_bytes_until_nul(buf).ok())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Err(Error::Sqlite(code, message))
    }
    fn read_ptr(&self, p: i32) -> ResultSQL<i32> {
        let bytes = self
            .vm
            .rt
            .memory
            .get(p as usize..)
            .and_then(|m| m.first_chunk())
            .ok_or(Error::Allocation)?;
        Ok(i32::from_le_bytes(*bytes))
    }
    fn argument<T>(
        &mut self,
        text: &str,
        call: impl FnOnce(&mut Self, i32) -> ResultSQL<T>,
    ) -> ResultSQL<T> {
        let text = std::ffi::CString::new(text).map_err(|_| Error::InvalidInput)?;
        let bytes = text.as_bytes_with_nul();
        let size = i32::try_from(bytes.len() + 8).map_err(|_| Error::InvalidInput)?;
        let ptr = self.vm.export_sqlite3_malloc(size)?;
        if ptr == 0 {
            return Err(Error::Allocation);
        }
        let result = (|| {
            let buf = self
                .vm
                .rt
                .memory
                .get_mut(ptr as usize..)
                .and_then(|m| m.get_mut(..size as usize))
                .ok_or(Error::Allocation)?;
            buf[..8].fill(0);
            buf[8..].copy_from_slice(bytes);
            call(self, ptr)
        })();
        self.vm.export_sqlite3_free(ptr)?;
        result
    }
    pub fn execute(&mut self, sql: &str) -> ResultSQL<()> {
        self.argument(sql, |db, p| {
            let code = db.vm.export_sqlite3_exec(db.handle, p + 8, 0, 0, 0)?;
            db.check(code)
        })
    }
    /// Returns the first column of each row of the first SQL statement as an integer.
    pub fn query_i64(&mut self, sql: &str) -> ResultSQL<Vec<i64>> {
        self.query_rows(sql, |vm, stmt| Ok(vm.export_sqlite3_column_int64(stmt, 0)?))
    }

    fn query_rows<T>(
        &mut self,
        sql: &str,
        mut row: impl FnMut(&mut Instance<Environment>, i32) -> ResultSQL<T>,
    ) -> ResultSQL<Vec<T>> {
        let stmt = self.argument(sql, |db, p| {
            let code = db
                .vm
                .export_sqlite3_prepare_v2(db.handle, p + 8, -1, p, 0)?;
            db.check(code)?;
            db.read_ptr(p)
        })?;
        if stmt == 0 {
            return Err(Error::InvalidInput);
        }
        let result = (|| {
            let mut rows = Vec::new();
            loop {
                match self.vm.export_sqlite3_step(stmt)? {
                    100 => rows.push(row(&mut self.vm, stmt)?),
                    101 => return Ok(rows),
                    0 => return Err(Error::InvalidInput),
                    code => self.check(code)?,
                }
            }
        })();
        let code = self.vm.export_sqlite3_finalize(stmt)?;
        self.check(code)?;
        result
    }
}
impl Drop for Database {
    fn drop(&mut self) {
        if self.handle != 0 {
            let _ = self.vm.export_sqlite3_close_v2(self.handle);
        }
    }
}

#[test]
fn transaction_and_error_recovery() {
    let mut db = Database::in_memory().unwrap();
    db.execute("CREATE TABLE t(i INTEGER PRIMARY KEY); INSERT INTO t VALUES (3),(4);")
        .unwrap();
    assert_eq!(db.query_i64("SELECT sum(i) FROM t"), Ok(vec![7]));
    db.execute("BEGIN; INSERT INTO t VALUES (-1); ROLLBACK;")
        .unwrap();
    assert_eq!(
        db.query_i64("SELECT i FROM t ORDER BY i DESC"),
        Ok(vec![4, 3])
    );
    assert!(matches!(
        db.execute("INSERT INTO t VALUES (4)"),
        Err(Error::Sqlite(19, _))
    ));
    assert!(matches!(
        db.query_i64("SELECT * FROM missing"),
        Err(Error::Sqlite(1, _))
    ));
    assert_eq!(db.execute("DROP TABLE t;\0"), Err(Error::InvalidInput));
    assert_eq!(db.query_i64("SELECT count(*) FROM t"), Ok(vec![2]));
    assert_eq!(
        db.query_i64("SELECT -9223372036854775807"),
        Ok(vec![-9223372036854775807])
    );
}

// Inputs prepared by sqlite_cases.py contain no NULLs or spaces inside values.
// Preserve the row order specified by each original test.
fn run_cases(records: &str, count: usize) {
    let mut db = Database::in_memory().unwrap();
    let mut executed = 0;
    for line in records.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let &[label, kind, sql, expected] = fields.as_slice() else {
            panic!("invalid case record")
        };
        // Keep a finite per-statement budget on long suites.
        db.vm.rt.limits.fuel = 100_000_000;
        match kind {
            "execute" => db.execute(sql).unwrap(),
            "error" => assert_eq!(
                db.execute(sql),
                Err(Error::Sqlite(1, expected.to_owned())),
                "{label}"
            ),
            "query" => {
                let rows = db
                    .query_rows(sql, |vm, stmt| {
                        let columns = vm.export_sqlite3_column_count(stmt)?;
                        let mut row = Vec::new();
                        for col in 0..columns {
                            let ptr = vm.export_sqlite3_column_text(stmt, col)? as u32 as usize;
                            let n = vm.export_sqlite3_column_bytes(stmt, col)? as u32 as usize;
                            if ptr == 0 {
                                return Err(Error::InvalidInput);
                            }
                            let bytes = vm
                                .rt
                                .memory
                                .get(ptr..)
                                .and_then(|s| s.get(..n))
                                .ok_or(Error::InvalidInput)?;
                            row.push(
                                std::str::from_utf8(bytes)
                                    .map_err(|_| Error::InvalidInput)?
                                    .to_owned(),
                            );
                        }
                        Ok(row.join(" "))
                    })
                    .unwrap_or_else(|err| panic!("{label}: {err:?}"));
                assert_eq!(rows.join(" "), expected, "{label}: {sql}");
            }
            _ => panic!("unknown test kind"),
        }
        executed += 1;
    }
    assert_eq!(executed, count);
}

#[test]
fn upstream_sqlite_select1_section_one() {
    run_cases(include_str!("select1.tsv"), 24)
}

#[test]
fn sql_logic_test_select1() {
    run_cases(include_str!("logic.tsv"), 1031)
}
