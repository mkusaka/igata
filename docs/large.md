# Large guest verification

Each script uses the same compiler, a pinned binary or source archive with
a SHA-256 digest, and a generated guest built with offline Cargo. Temporary
guest code, standard library sources and upstream test fixtures stay outside
the repository. Run these commands from the checkout after installing
Rust, mold on GNU/Linux, curl, unzip, sha256sum, Node.js and Python 3 with
the standard sqlite3 module.

```sh
export RUSTUP_TOOLCHAIN=ohm
bash scripts/cpython.sh
bash scripts/googlesql.sh
bash scripts/graphviz.sh
bash scripts/workloads.sh database
```

The first three scripts default to one downstream build job. Set
`IGATA_LARGE_JOBS=2` on a machine with enough memory. The Ohm builds select
one rustc worker and disable MIR optimizations for these large debug
builds. CI uses upstream Cargo. These runs verify correctness. They do
not measure optimized guest throughput.

## CPython with the standard library

The [CPython 3.15.3 build](https://github.com/brettcannon/cpython-wasi-build/releases/tag/v3.15.3)
uses WASI SDK 33. For offline testing set `IGATA_CPYTHON_ZIP` to the original
`python-3.15.3-wasi_sdk-33.zip` archive. Igata translates the Python command
and its dependencies from a 10,710-function module. The command executes
[program.py](../scripts/workloads/program.py) with site imports and bytecode
cache writes disabled. The guest sees a private read-only standard library
subset with the encoding modules and the Python sources needed by json.
The program verifies the interpreter identity and version, arbitrary precision
factorial, generator expressions, exceptions from invalid JSON and iteration
over a user-defined class. It also evaluates the fixed expression
`sum(range(1000))` and checks for `499500` in the JSON output. Run
`bash scripts/cpython.sh` to exercise this in the translated sandbox.
The harness checks the complete JSON output, exit status and empty stderr.

The same workload has a [Rust eval example](../scripts/workloads/cpython_wasi.rs)
using its [local adapter](../scripts/workloads/python-sandbox.rs):

```rust
let python = Python::sandboxed()
    .memory_limit(128 * 1024 * 1024)
    .fuel(10_000_000_000)
    .build()?;
assert_eq!(python.eval("sum(range(1000))")?, "499500");
```

Each call starts a fresh WASI guest with the same read-only library subset.
The expression travels over stdin to a fixed driver, which exposes only
`sum` and `range` as Python builtins. The adapter returns the result's
textual representation. The WASI host and runtime limits provide isolation.

The generated Rust interpreter [passed on InstaBox](https://github.com/mkusaka/igata/actions/runs/52591317105/job/162733477881).
The 256 code groups and harness built in 3 minutes 25 seconds. The debug
test took 25.51 seconds and produced the expected JSON with no stderr.
This measurement predates the added expression check.

The original guest ran under V8. A separate preflight ran it under Wasmtime
with Igata's WASI host and produced the same result. This exposed a file
rights issue. The WASI C library requests the parent directory's combined
rights before knowing the type of a file descriptor. Igata verifies the
complete request against the parent capability and then intersects the
rights with the operations available on the actual object. Tests verify
that a directory has no file read right, a file has no path operations,
and neither request can add write permission.

## GoogleSQL parser, analyzer and query execution

The [v0.5.0 guest](https://github.com/goccy/googlesql-wasm/releases/tag/v0.5.0)
uses the wasmify protobuf ABI. The test calls reactor initialization, creates
parser options, formats SQL, parses statements, checks the returned AST node
kind and releases parser output before options. Three queries cover a literal,
a projection with a filter, and an aggregate with GROUP BY. A malformed
query in the middle must yield a syntax error from both interfaces.
The subsequent valid statement tests recovery. The formatter output is
compared byte for byte with the reference from V8.

Set `IGATA_SQL_PARSER_TIMINGS=1` when running `scripts/googlesql.sh` to
measure the translated parser on the same generated guest and Cargo profile.
For a manual CI run, select **Measure GoogleSQL initialization and parser latency**.
The ignored test runs after the CLI checks. It creates and drops 101 instances
sequentially, and reports initialization time (including WASI setup) and
elapsed time from the start of initialization to the first raw parse response.
It also measures 201 raw parser calls after warming up one instance, using the
same three valid SQL statements and reusing parser options. Warm latency
includes the ABI request and response transfer. Steady throughput includes
checking each AST kind and releasing its parser output. The timings exclude
formatting. The report gives nearest-rank p50, p95 and p99 in nanoseconds
and steady throughput in parses per second. It also reports remaining guest
fuel immediately before and after the measured steady batch. The same
budget covers initialization, warm-up and the measured calls. These are
process-local timings.

The binding handles the protobuf field tags used by the selected calls and
variable-length payloads. Method numbers and AST kinds are specific to the
pinned release.

The semantic test constructs AnalyzerOptions, a TypeFactory and an empty
SimpleCatalog. It verifies the resolved query node for integer and string
literals, the unknown-table error and its exact source position, and a
successful analysis after that error. It then releases the catalog before
the type factory. V8 produced the expected resolved node kind 39. The
analyzer's default timezone requires the Los Angeles zoneinfo record. The
script verifies the [tzdata 2025.2](https://pypi.org/project/tzdata/2025.2/)
wheel. A [build step](../scripts/workloads/googlesql_tz.py) uses Python
3.9 or newer to package all 598 TZif records and a searchable transition
index. No package is installed. A private read-only mount supplies these records. Supply `googlesql.wasm` and `tzdata.whl` under
`IGATA_WORKLOAD_DIR` for offline testing.

The expression cases use AnalyzeExpression and read typed values from
ResolvedLiteral. They check integer, string, Boolean and leap-day date
conversions, a typed NULL from SAFE_CAST, an invalid DATE diagnostic, and
a failed regular cast that remains a ResolvedCast. Wasmtime with the
Igata WASI host supplied the reference bytes. The public binding has no
PreparedExpression or PreparedQuery API. ConstantEvaluator wraps a host
callback. These cases only exercise the analyzer's own constant folding.

### Build a local GoogleSQL CLI and library

Pass a new directory to keep a standalone Rust package and the translated
guest. Without this option the script removes its test workspace on exit.
Only the GoogleSQL host package adds registry dependencies. Cargo uses
[checksummed versions](../scripts/workloads/googlesql_deps.lock) of regex,
binary codecs, hash, random, geospatial and geometry libraries.
The script prefetches these before offline builds.
When IGATA_WORKLOAD_DIR is set, Cargo must already have them cached.

```sh
export RUSTUP_TOOLCHAIN=ohm
mkdir -p target
bash scripts/googlesql.sh --output target/sql
printf 'item:STRING\tqty:INT64\napple\t3\nbread\t2\napple\t4\n' > target/sales.tsv
target/sql/target/debug/igata-googlesql --table sales=target/sales.tsv \
  'SELECT item, SUM(qty) AS total FROM sales GROUP BY item ORDER BY total DESC'
```

The output has columns `item` and `total` with rows `apple`, 7 and `bread`, 2.
Repeat `--table NAME=FILE` to supply more tables. Use a tab-separated header
of `name:TYPE` fields with types `INTERVAL`, `TIME`, `DATETIME`, `TIMESTAMP`, `INT64`, `JSON`, `NUMERIC`, `BIGNUMERIC`, `STRING`, `BYTES`, `BOOL`, `DOUBLE` or
`DATE` (YYYY-MM-DD). A one-dimensional `ARRAY<T>` of these types uses a
JSON array in a single field. Use JSON null for a missing element and
`\N` for a missing array. String and date elements use JSON double quotes.
Array output uses the same JSON representation. STRUCT results use JSON
objects in field order. Prefer named, unique fields for JSON consumers,
since duplicate names may collapse when parsed. The Rust API preserves
anonymous and repeated field names. Each UTF-8 row
must have the same number of fields as the header. Use `\N` for SQL NULL.
Escape a backslash, tab, newline or carriage return as `\\`, `\t`, `\n`
or `\r`. Output includes the column names on its first line. The CLI reads
only the named files. The guest receives column metadata and SQL, with a
private timezone mount and a bounded diagnostic buffer for Abseil.

Use repeated `--param NAME:TYPE=VALUE` entries for named parameters
or `--param TYPE=VALUE` for positional parameters. Keep one mode per query.
[Time values](../scripts/workloads/googlesql_temporal.rs) use integer
microseconds. TIME and DATETIME represent civil time. TIMESTAMP represents
an instant and prints in UTC. Unqualified local timestamps follow the
analyzer default of America/Los_Angeles. An explicit offset or pinned zone
name can override that default. Ambiguous local times select the earlier
instant. A skipped time advances by the size of the clock change.
The Python build step uses the pinned zone data rather than machine defaults
and projects the final recurring rules through a 400-year Gregorian cycle.
Tests cover the pre-epoch rounding of UNIX_SECONDS, calendar boundaries,
TIMESTAMP_TRUNC across daylight saving, signed intervals, typed inputs and
GENERATE_TIMESTAMP_ARRAY. CURRENT_TIMESTAMP and its civil equivalents read
a single clock value per execution context.
TIME_SUB wraps within the day, including for the minimum INT64 interval.

[Temporal ranges](../scripts/workloads/googlesql_range.rs) accept DATE,
DATETIME and TIMESTAMP endpoints. RANGE constructs a half-open interval.
Unbounded endpoints are distinct from a NULL range. The CLI accepts a
type such as RANGE<DATE> and a value such as `[2020-01-01, UNBOUNDED)`.
RANGE_INTERSECT requires overlap. GENERATE_RANGE_ARRAY can omit the
last partial range.

[Intervals](../scripts/workloads/googlesql_interval.rs) store signed months,
days and microseconds separately. The CLI accepts YEAR-MONTH DAY HOUR:MINUTE:SECOND
values such as `1-2 3 4:5:6.770`. Comparisons and fractional arithmetic
use 30 days per month. Calendar addition clamps the day to the new month.
DATE and DATETIME interval shifts validate the calendar result after the
month component and again after the day component, before applying the
clock component.
Operations include interval literals, MAKE_INTERVAL, extraction, JUSTIFY
functions, SUM and AVG, and subtraction of temporal values. ADD_MONTHS
preserves month ends. MONTHS_BETWEEN, NEXT_DAY and TIMESTAMP_FROM_UNIX
aliases are supported.

Bucket widths use one positive interval field. DATE_BUCKET accepts months
or days. DATETIME_BUCKET also accepts microseconds, and TIMESTAMP_BUCKET
accepts days or microseconds. Monthly buckets use the origin day and time
to choose the boundary before clamping its day to the target month.
When the input and origin are both month ends, their days compare as equal.
The default bucket origin is 1950-01-01.

[Temporal formatting](../scripts/workloads/googlesql_format.rs) supports
PARSE_DATE, PARSE_TIME, PARSE_DATETIME and PARSE_TIMESTAMP and their
FORMAT counterparts. Tests cover weekday and month names, Gregorian weeks
starting on Sunday or Monday, ISO week dates and ISO ordinal days,
AM and PM, fixed and variable fractional seconds, numeric offsets and SAFE
conversion. Unsupported format directives return an error.

[Maps](../scripts/workloads/googlesql_maps.rs) accept guest map literals,
MAP_FROM_ARRAY, typed catalog columns and Rust parameters. The CLI prints
arrays of key/value records to preserve key types. Operations include
lookup, membership, sorted keys, values and entries, filtering, immutable
insertion, replacement with a lambda and deletion. Folded literals use
a reusable guest ValueProto. Timestamp keys and nested values use serialized seconds and nanoseconds. MAP_FROM_ARRAY can construct timestamp maps
through ordinary expression evaluation.

[Row pattern matching](../scripts/workloads/googlesql_recognize.rs) uses
the guest MATCH_RECOGNIZE plan. A prioritized instruction sequence handles
anchors, concatenation, alternatives, reluctant and greedy repetition.
The executor supports PARTITION BY, ORDER BY, DEFINE with PREV and NEXT,
named and unqualified aggregate measures, FIRST, LAST, MATCH_NUMBER,
MATCH_ROW_NUMBER, CLASSIFIER, AFTER MATCH SKIP and use_longest_match.
It deduplicates instruction and row pairs during each search and bounds
the compiled program to 65,536 instructions. IS_FIRST and IS_LAST work
as analytic functions with OVER.

`Database::with_context(tables, user, attributes)` supplies SESSION_USER()
and SECURE_CONTEXT(key) without consulting the host environment.
An absent attribute returns NULL. Prepared plans retain their context.

[Data protection](../scripts/workloads/googlesql_protection.rs) accepts
a serialized Tink keyset as a BYTES parameter for deterministic encryption
and authenticated decryption. Supply ephemeral test material via the Rust
parameter API. Avoid embedding keys in SQL, command lines or logs.
The host reads no credentials and contacts no external services.
Wrapped keysets and format-preserving operations require an explicit
`Database::set_key_provider` callback. An absent provider rejects those
operations. Prepared plans retain the provider selected at analysis time.

[Additional numeric widths](../scripts/workloads/googlesql_widths.rs)
retain INT32, UINT32, UINT64 and FLOAT in literal decoding, table schemas,
CLI input and output, bit casts, JSON scalar and array conversions.
Unsigned integer sums use a wider accumulator and check the final range.
Bitwise SQL aggregates support INT32, UINT32 and UINT64, plus BYTES with
STRICT or PAD mode. Indexed window reductions use the same operators as
grouped queries. MIN, MAX, ARRAY_MIN and ARRAY_MAX preserve FLOAT and DOUBLE
input widths, including when returning NaN. Vector metrics and elementwise
sums widen FLOAT inputs to DOUBLE.

[The overload matrix](../scripts/workloads/googlesql_overloads.tsv)
contains 995 distinct SQL queries and expected result categories. The
typed_overload_matrix test submits each through the translated analyzer
and requires a non-NULL result. It checks concrete native result types.
Generic and nested type parameters have separate value assertions in the
focused tests. This is a dispatch regression check, not a semantic oracle.

Decimal variances and covariance use signed coefficient products with
wide accumulation. Subtraction precedes conversion to floating point to
preserve small differences between large values. Decimal percentiles
compute ranks and interpolation weights with fixed-point arithmetic.
Undefined correlations return IEEE NaN.

[Protocol buffer conversions](../scripts/workloads/googlesql_proto.rs)
support TO_PROTO and FROM_PROTO on scalar wrappers and well-known date,
time, timestamp and duration messages. Resolved field reads and BYTES
casts use the wrapped SQL value. An interval with calendar months cannot
be represented by a protobuf Duration. ENUM_VALUE_DESCRIPTOR_PROTO exposes
name, number and the serialized descriptor. UUID values support generated and
cast inputs, canonical string output and UUID table columns.

[Dynamic messages](../scripts/workloads/googlesql_dynamic.rs) use
`Database::register_proto_file`, `Database::register_proto_files` or
repeated `--proto-file FILE.pb` options. Supply binary FileDescriptorProto
messages in dependency order, up to 256 files and 1 MiB combined. The
guest validates registered types while the Rust plan owns the descriptors.
Registration is atomic, including reanalysis of existing definitions.
Use CAST from BYTES or a NEW constructor to build a message. Field access,
KEY and SAFE_KEY, PROTO_MAP_CONTAINS_KEY and PROTO_MODIFY_MAP operate on
typed fields. Casting back to BYTES or printing a message uses the encoded
wire form, with base64 for CLI output. SQL tables can declare registered
message types directly. Bind Rust parameters with Type::Message and
Value::Message after registering a descriptor. The pool accepts at most
4,096 message and enum types per catalog. Type::Enum parameters must
carry a Value::Enum whose label agrees with the registered number. Descriptor registration precedes table
construction, preserving typed columns across schema refreshes.
EXTRACT(ONEOF_CASE(...)), REPLACE_FIELDS and FILTER_FIELDS resolve field
paths against these descriptors. REPLACE_FIELDS can also update nested
STRUCT fields. CLI input schemas can pass serialized BYTES and use CAST.

[Property graphs](../scripts/workloads/googlesql_graph.rs) retain
CREATE PROPERTY GRAPH definitions in the transactional catalog. GRAPH
MATCH and GRAPH_TABLE use the guest's query AST to turn directed paths
into joins, then analyze those joins in the same catalog. The executor
supports fixed-length patterns, bounded edge repetition, compound labels,
inline property
filters, derived properties, scalar WHERE clauses, endpoint and label
predicates, explicit PATH construction, concatenation, length and identity
tests. Public projections exclude the internal endpoint key fields.
Identifiers are derived from table aliases and JSON-encoded keys.
DYNAMIC LABEL and DYNAMIC PROPERTIES read labels and JSON objects from
the source table. Graph property declarations can use MEASURE expressions.
AGG evaluates the declared measure over matching rows. Dynamic equality
filters compare the JSON representation of the property and operand.
Named nodes can match more than one source table. The executor expands
finite label choices and bounded edge quantifiers into UNION ALL inputs
before the final aggregate and ordering step. Each query permits up to 64
branches and at most 12 repetitions per quantified edge. Intermediate
anonymous nodes require one compatible table. A repeated edge on a single
node table can use recursive TRAIL, SIMPLE and ACYCLIC frontiers. ANY
SHORTEST, ALL SHORTEST, ANY CHEAPEST, ALL CHEAPEST and counted searches
rank paths within each endpoint pair. Nonnegative finite edge costs are
required. Unbounded walks without a search prefix or uniqueness constraint
are rejected. Normal recursion and row budgets bound path enumeration.

A non-returning graph INSERT, SET, REMOVE or DELETE lowers to a SQL write
against a single source table. Insert a node by label or a directed edge
between matched endpoints. Writable properties map directly to columns.
Derived properties and multi-table DETACH DELETE are excluded. These
writes share the SQL transaction, constraint and rollback machinery.

Directed path endpoints project scalar join keys into the innermost
available JOIN. Equality conditions can use an ordered index even with
residual predicates, which are checked against each surviving row.
The indexed path test counts matches on a 300-node chain. Its unfiltered
three-way Cartesian product would exceed the native row budget.

The [JSON implementation](../scripts/workloads/googlesql_json.rs) accepts
typed JSON columns, parameters and literals. JSON_EXISTS_ANY and
JSON_EXISTS_ALL test lists of paths. SAFE_TO_JSON handles wide numbers. A JSON null differs from a
missing field (SQL NULL). Arrays declared as ARRAY<JSON> interpret each
element as JSON, including null. SQL constructors, scalar and array
conversions, JSON_VALUE, JSON_QUERY, JSON_EXTRACT, JSON_KEYS, JSON_EXISTS,
VARIANT preserves native scalar and nested values through explicit casts,
fields, array offsets, object subscripts and VARIANT_QUERY. A missing key
yields SQL NULL. An existing null field satisfies IS_VARIANT_NULL.
VARIANT_QUERY treats a parsed bracket index outside the INT64 key range
as a missing key.
VARIANT_QUERY_STRING extracts scalar text. VARIANT_TYPE and SCHEMA_OF_VARIANT
inspect the runtime value. SCHEMA_OF_VARIANT_AGG keeps identical schemas
and falls back to VARIANT for differing schemas. The guest cannot serialize
a folded non-null VARIANT, so statements mentioning VARIANT keep their
literal CAST nodes. CLI inputs use JSON.

JSON_CONTAINS, JSON_FLATTEN and mutations use an ordered tree. JSON comparisons order numbers by value, compare arrays in sequence and
ignore object member order. Serialization retains member order. The parser
retains the first duplicate key and checks escapes and numeric precision.
It limits depth to 64 and input nodes to one million. JSONPath supports
field names, quoted keys and indexes. Read paths also accept object
and array wildcards and recursive descendant selectors. Multi-match
queries return a JSON array in traversal order. Scalar extraction requires
exactly one hit. Mutation paths remain single-target. Lax traversal is available for
JSON_QUERY on typed JSON. String input to extractors must parse as a
complete document.

The [fixed-point decimal implementation](../scripts/workloads/googlesql_decimal.rs)
accepts NUMERIC and BIGNUMERIC literals, typed columns, parameters and arrays.
The host reads literal digits through the guest decimal accessors. Arithmetic,
casts, rounding and aggregates preserve the declared scale of 9 or 38 places.
SUM and AVG use a wider accumulator, including in windows, and range-check
the final value. The CLI writes plain decimal text.

The [BYTES implementation](../scripts/workloads/googlesql_bytes.rs)
stores binary payloads independently of UTF-8. TSV fields, array elements
and parameters use base64. SQL literals use the guest syntax. Binary casts,
bitwise operations, byte indexing through SUBSTR, STRING_AGG and codecs
are covered by tests using zero and non-UTF-8 bytes.
BYTES shifts preserve the input width. Negative counts produce errors, and
counts at or above the input bit length yield all-zero bytes.
[Additional binary functions](../scripts/workloads/googlesql_binary_functions.rs)
include MD5, SHA1, SHA256, SHA512, FARM_FINGERPRINT, 64-bit bit casts and
Zstandard compression. Streaming decompression bounds output to the
requested size and remaining query payload budget. RAND and GENERATE_UUID
use fresh system randomness on every call. APPLY resolves a scalar lambda
against the current row, including NULL inputs.

Quote SQL in the shell. The CLI passes types to GoogleSQL and binds values
to resolved parameter slots without interpolating them into SQL.
`--expr` selects AnalyzeExpression and returns one field named `value`.

```sh
target/sql/target/debug/igata-googlesql --table sales=target/sales.tsv \
  --param min:INT64=2 'SELECT item FROM sales WHERE qty > @min ORDER BY item'
target/sql/target/debug/igata-googlesql --param INT64=7 --param INT64=2 --expr '? * ?'
target/sql/target/debug/igata-googlesql --param 'ids:ARRAY<INT64>=[3,1,null]' \
  'SELECT n, i FROM UNNEST(@ids) n WITH OFFSET i ORDER BY i'
```

For Rust callers, use the generated directory as a Cargo path dependency
named `igata-googlesql`. This example prepares a query, releases the guest,
then applies the owned Rust plan to a new batch of rows.

```rust
use igata_googlesql::{Database, Table, Type, Value};

fn main() -> Result<(), String> {
    let mut sales = Table {
        name: "sales".into(),
        columns: vec![("qty".into(), Type::Int64)],
        rows: vec![vec![Value::Int(3)]],
    };
    let mut db = Database::new(vec![sales.clone()])?;
    let result = db.query("SELECT qty FROM sales")?;
    assert_eq!(result.columns, ["qty"]);
    let query = db.prepare("SELECT SUM(qty) AS n FROM sales")?;
    drop(db);
    sales.rows.push(vec![Value::Int(4)]);
    assert_eq!(query.execute(&[sales])?.rows, [vec![Value::Int(7)]]);
    Ok(())
}
```

Pass a slice of `Parameter::named(name, ty, value)` or
`Parameter::positional(ty, value)` to `Database::query_with`,
`Database::prepare_with` or `Database::evaluate`. The latter accepts an
expression. Use `Query::execute_with(tables, values)` to replace parameter
values in declaration order while retaining the prepared types. For array
columns and parameters, use `Type::Array(&Type::Int64)` with values such as
`Value::Array(vec![Value::Int(1), Value::Null])`. The Rust API also accepts
`Type::Struct(&[("id", Type::Int64)])` with ordered fields such as
`Value::Struct(vec![("id".into(), Value::Int(7))])`. The names, types
and order must match the declaration. Input schemas may nest up to 32
levels, including arrays of structs.

### In-memory DDL, DML and transactions

Pass each write as one `--execute` argument. Options bind in command-line
order. Each statement consumes the parameters immediately preceding it.
After all writes, the CLI runs the optional final query or expression.
Without a final query it prints the last statement’s THEN RETURN result
or one `affected_rows` field if the statement has no such clause. The CLI keeps changes in memory and leaves TSV files untouched.
It prints no result if any statement fails.

```sh
target/sql/target/debug/igata-googlesql \
  --execute 'CREATE TABLE cart(item STRING, qty INT64)' \
  --execute "INSERT INTO cart VALUES ('apple',3),('bread',2)" \
  --param extra:INT64=4 \
  --execute "UPDATE cart SET qty=qty+@extra WHERE item='apple'" \
  --execute 'CREATE TABLE large_orders AS SELECT * FROM cart WHERE qty>5' \
  'SELECT item,qty FROM large_orders'
```

This returns `apple` and `7`. The library also supports transactions
spanning multiple DDL and DML statements.

```rust
use igata_googlesql::{Database, Value};

fn main() -> Result<(), String> {
    let mut db = Database::new(vec![])?;
    db.transaction(|tx| {
        tx.execute("CREATE TABLE inventory(id INT64, qty INT64)")?;
        tx.execute("INSERT inventory VALUES (1,10),(2,5)")?;
        tx.execute("DELETE inventory WHERE id=2")?;
        Ok(())
    })?;
    assert_eq!(db.query("SELECT qty FROM inventory")?.rows, [vec![Value::Int(10)]]);
    Ok(())
}
```

`Database::execute_with` accepts the same typed parameters as `query_with`.
`Database::tables()` exposes an immutable catalog snapshot view. Each
statement resolves through the translated guest. The [mutation executor](../scripts/workloads/googlesql_mutation.rs)
evaluates target column IDs, predicates and expressions against the old
rows, then validates and replaces the result. This permits self-inserts
and simultaneous assignments. A failed statement changes no rows.
CREATE TABLE AS SELECT and views preserve SELECT AS VALUE and SELECT AS
STRUCT column lookup. Declared STRUCT fields may contain arrays of structs.
The borrowed Type API shares unique runtime field lists across sessions.
The process keeps up to 4,096 shapes and 8 MiB of field descriptors and
names, with a nesting depth limit of 32. New shapes exceeding these limits
fail before publication. The schema cache contains no rows or query text.

DDL rebuilds the analyzer catalog. A transaction clones the in-memory
database and commits only if its closure returns `Ok`. Propagate errors
with `?` to roll back the entire transaction. Copies can temporarily
multiply memory use. There is no persistent storage or concurrent access
protocol.

Supported statements include CREATE TABLE with scalar or one-dimensional
scalar array columns, CREATE TABLE AS SELECT, IF NOT EXISTS, OR REPLACE,
INSERT VALUES and INSERT SELECT with optional target columns, UPDATE,
DELETE, TRUNCATE TABLE and DROP TABLE with optional IF EXISTS. An omitted
INSERT column receives its DEFAULT or NULL. CREATE AS SELECT reports the number of rows
created. TRUNCATE reports the number removed. Other schema changes report
zero. Use one unqualified table name. The lifetime of a TEMP table is the owning
in-memory database, like any other table in this catalog. TEMP and
ordinary tables share one namespace. PARTITION BY and CLUSTER BY evaluate guest-resolved keys. Writes group rows by partition key and sort within each group. This in-memory layout does not perform partition pruning.

[Nested DML](../scripts/workloads/googlesql_nested.rs) covers struct
fields, array elements addressed by OFFSET, nested DELETE and UPDATE
with optional offsets, and nested INSERT VALUES or INSERT SELECT. Read
expressions see the original row. Nested updates use the original offsets
even when deletes remove earlier elements. Null containers, out-of-range
or duplicate offsets and multiple updates matching the same element
abort the statement. ASSERT_ROWS_MODIFIED applies before publication
and counts each nested clause separately per target array.

CREATE TABLE and ADD COLUMN accept NOT NULL and typed DEFAULT expressions
from the deterministic scalar subset. Place DEFAULT before NOT NULL.
The host evaluates defaults at definition time. Existing rows receive
the default on ADD COLUMN. SET DEFAULT affects future writes only.
Use DEFAULT in INSERT VALUES or UPDATE assignments to reset a column.
Explicit NULL never means DEFAULT. A NOT NULL violation rolls back the
statement. Rules belong to the live database and participate in transactions.
Exporting rows or constructing another database from tables alone does
not preserve these rules.

ALTER TABLE supports ADD COLUMN, DROP COLUMN, ALTER COLUMN SET DEFAULT,
DROP DEFAULT and DROP NOT NULL (SET NOT NULL is unavailable),
RENAME COLUMN, RENAME TO and ALTER COLUMN SET DATA TYPE for widening
INT64 to NUMERIC, BIGNUMERIC or DOUBLE, NUMERIC to BIGNUMERIC or DOUBLE,
and BIGNUMERIC to DOUBLE. Conversion to DOUBLE uses floating-point rounding, so large
integers may lose precision. Column positions track renames and drops.
A prepared query rejects a changed schema. A failed change leaves the
prior catalog intact.

CREATE TABLE accepts single or composite PRIMARY KEY and FOREIGN KEY
constraints and table-level CHECK expressions. Enforced primary keys
reject NULLs and duplicate tuples. CHECK rejects FALSE and accepts SQL
NULL. A foreign key requires a matching referenced tuple. The referenced
columns need not be a declared primary key. MATCH SIMPLE skips tuples
with any NULL. MATCH FULL skips only all-NULL tuples and rejects partial
NULLs. Only NO ACTION is supported. NOT ENFORCED keeps the metadata
without restricting row values. Non-scalar keys are unsupported.

ALTER TABLE supports ADD PRIMARY KEY, ADD FOREIGN KEY, DROP PRIMARY KEY
and DROP CONSTRAINT by name. The host validates existing rows on ADD,
tracks renamed columns and tables, and rejects missing or incompatible
references after schema changes. Drop dependent CHECK constraints before
dropping a column or changing its type. The analyzer rejects inline CHECK, ALTER
TABLE ADD CHECK and UNIQUE. All enforced constraints apply to the
statement’s final state, including parent deletes, TRUNCATE and MERGE.
Validation scans affected tables and builds temporary key sets within
a separate execution budget. The database keeps constraint metadata
outside the guest’s column catalog and does not use keys for planning.

CREATE TABLE supports deterministic GENERATED ALWAYS AS expressions
with optional STORED. The guest marks generated columns read-only and
skips them in implicit INSERT lists. The host evaluates expressions in
dependency order after assignments and before constraint checks and
THEN RETURN. It materializes both storage modes in memory. Column renames
preserve dependencies. Drop dependent expressions before removing or
retyping an input. CTAS with a declared column list recomputes generated
columns. ALTER TABLE ADD COLUMN also backfills generated values. ALTER
COLUMN DROP GENERATED retains the last computed values. STORED VOLATILE expressions run on row writes. Adding an unrelated
column preserves existing volatile values. GENERATED BY DEFAULT distinguishes
omitted columns and DEFAULT from explicit values, including NULL. Generated
dependencies see each override before evaluating downstream expressions.

IDENTITY columns allocate integer values during row construction, including
INSERT SELECT. The cursor belongs to the catalog snapshot. A failed statement
or transaction discards issued values. Both directions of INCREMENT BY,
bounds, exhaustion and CYCLE are covered by the [catalog tests](../scripts/workloads/googlesql_constraints.rs).
CREATE TABLE COPY and CLONE materialize independent snapshots of source
rows and rules, including identity cursors. A WHERE filter can restrict
a clone. CLONE DATA INTO appends selected rows using target validation.
CREATE TABLE LIKE copies the schema with a fresh identity cursor and no
source rows. ALTER COLUMN SET GENERATED AS IDENTITY only affects future
inserts. DROP GENERATED preserves previously committed values.

Parameterized STRING and BYTES columns enforce character and byte lengths,
respectively. NUMERIC(p,s) and BIGNUMERIC(p,s) round to the declared scale
before checking precision. This normalization runs before generated expressions
read their inputs. ALTER COLUMN SET DATA TYPE revalidates existing rows.

UPDATE FROM and DELETE USING read a snapshot of their source. A duplicate
source match fails an update. A joined delete removes each matching target
once. Equality predicates share an indexed lookup with MERGE. INSERT, UPDATE and DELETE accept
GoogleSQL THEN RETURN, including computed expressions and WITH ACTION.
UPDATE FROM can also project source columns. Qualify overlapping names
with the target or source alias. INSERT and UPDATE return the new target
values. DELETE returns the previous ones. A projection error cancels the
write. The pinned analyzer rejects PostgreSQL RETURNING syntax.
`Database::execute_returning_with(sql, parameters)` returns the affected
count and an optional `ResultSet`. The count-only APIs still evaluate
the projection. With no matches the result retains its column names.

```sh
target/sql/target/debug/igata-googlesql \
  --execute "CREATE TABLE cart AS SELECT 'apple' AS item,3 AS qty" \
  --execute "UPDATE cart t SET qty=t.qty+s.n
             FROM (SELECT 'apple' AS item,2 AS n) s WHERE t.item=s.item
             THEN RETURN WITH ACTION AS op item,qty"
```

MERGE accepts a table or resolved query as its source. Each target row
uses the first applicable WHEN MATCHED or WHEN NOT MATCHED BY SOURCE
clause to update or delete. Unmatched source rows can insert named
columns or INSERT ROW. The executor reads both sides before writing any
changes. Direct equality predicates use an index and skip NULL keys.
Other predicates use a bounded nested loop. A target row selected for
modification by multiple matching source rows causes a statement error.
The affected count includes all inserted, updated and deleted rows.

```sh
target/sql/target/debug/igata-googlesql --table sales=target/sales.tsv \
  --execute 'ALTER TABLE sales RENAME COLUMN qty TO units' \
  --execute "MERGE sales t USING (SELECT 'apple' AS item,1 AS units UNION ALL SELECT 'pear',4) s
             ON s.item=t.item
             WHEN MATCHED THEN UPDATE SET units=t.units+s.units
             WHEN NOT MATCHED THEN INSERT ROW
             WHEN NOT MATCHED BY SOURCE THEN DELETE" \
  'SELECT item,units FROM sales ORDER BY item,units'
```

For the sales fixture, both apple rows gain one unit, the bread row is
removed and the pear row is inserted. The output rows are apple 4,
apple 5 and pear 4.

### Insert conflicts

[Conflict handling](../scripts/workloads/googlesql_conflict.rs) indexes
enforced primary keys, including composite keys. INSERT OR IGNORE skips
existing keys. INSERT OR UPDATE preserves omitted columns and INSERT OR
REPLACE applies defaults for omitted columns. ON CONFLICT accepts DO NOTHING
or DO UPDATE SET with an optional WHERE predicate, with separate bindings
for the target and excluded row. Each action observes earlier changes in
the same input. Generated columns are recomputed and errors discard the
candidate table. Skipped rows do not count towards ASSERT_ROWS_MODIFIED.

### Query composition

The guest resolves pipe query operators into scans. The executor supports
projection with SELECT * EXCEPT and REPLACE, name-based and CORRESPONDING
set operations, explicit NULLS FIRST and NULLS LAST, IS DISTINCT FROM,
IS NOT DISTINCT FROM, LIMIT expressions and LIMIT ALL. INNER and LEFT
LATERAL joins run the right input with bindings from the current left row.
An unmatched LEFT LATERAL input produces one row with NULL right columns.

Pipe CALL supplies the input relation as the first TVF argument. Pipe
CREATE TABLE and INSERT INTO use the same target validation and transaction
rules as their ordinary statement forms.

Top-level TABLE statements and pipe IF, ASSERT, LOG, STATIC_DESCRIBE,
DESCRIBE, FORK, TEE and FINISH use the same planner. The guest resolves
constant IF branches before execution. FORK and TEE materialize shared
input once, so each branch sees the same values of volatile expressions.
Use Database::query_results or Query::execute_results to collect multiple
results in execution order. LOG and STATIC_DESCRIBE append result sets
without sending data to process logs. The single-result methods return
the final query result. FINISH consumes its input without emitting rows.

```sql
FROM sales
|> WHERE qty >= 3
|> AGGREGATE SUM(qty) AS total GROUP BY item
|> ORDER BY item
```

[TABLESAMPLE](../scripts/workloads/googlesql_sample.rs) supports RESERVOIR
with optional PARTITION BY, independent BERNOULLI row selection and SYSTEM
sampling on blocks of 1,024 materialized rows. WITH WEIGHT reports inverse
inclusion probabilities. REPEATABLE uses a stable seeded stream in this
executor. Different SQL engines can choose different rows for the same seed.

### SQL views

CREATE VIEW and CREATE TEMP VIEW register read-only columns in the guest
catalog. Each scan executes the stored query on current table data. Views
can refer to earlier views and functions. OR REPLACE and DROP VIEW rebuild
the catalog in declaration order and preserve existing definitions if a
dependency would become invalid. Transaction rollback restores the prior
definitions. Views accept explicit column lists. Recursive views use the same iteration and row limits as recursive common table expressions.

### SQL functions

`CREATE [TEMP] FUNCTION` declares a scalar SQL expression with named,
typed arguments in the in-memory database. The [routine catalog](../scripts/workloads/googlesql_routines.rs)
registers each resolved signature with the guest, which checks argument
types at call sites. Calls evaluate arguments once. SAFE calls suppress
function body errors while preserving argument failures and resource
limits. Prepared plans retain
the function body they were prepared against, even if the database later
replaces or drops a definition.

```sh
target/sql/target/debug/igata-googlesql \
  --execute 'CREATE TEMP FUNCTION plus_two(x INT64) AS (x+2)' \
  'SELECT plus_two(5) AS answer'
```

A function can refer to earlier declarations. OR REPLACE and DROP FUNCTION
rebuild the catalog before committing the change, so unresolved dependencies
leave the previous definitions in place. Transaction rollback restores
functions alongside tables. Adding a new definition to a catalog without
script bindings registers just that definition in the existing guest. A
failed registration restores the previous catalog. Functions have a
single signature per name and allow 48 nested expression evaluations.
[Templated scalar SQL functions](../scripts/workloads/googlesql_template.rs)
accept ANY TYPE alongside declared types, including mixed positional and
named arguments. Optional scalar arguments can use DEFAULT expressions
in typed functions, templates and table functions. STRUCT values support
braced constructors and positional OFFSET and ORDINAL access.
For example, `CREATE TEMP FUNCTION twice(x ANY TYPE) AS
(x+x)` resolves INT64 or DOUBLE according to its input. The guest exposes
template declarations but lacks a scalar template constructor. The host
uses guest AST spans to bind each argument once in a one-row subquery,
then asks the guest to analyze the resulting SQL. Bound values stay in
the parameter list. Each statement allows 16 expansion rounds and 1 MiB
of expanded text. Fixed types use CAST. Template dependencies are checked
at call time, and free names can resolve in caller scope.

Templated SQL aggregates expand argument references into the aggregate
expression at the call site, preserving the caller's grouping and empty
groups. A repeated reference can evaluate the input expression more than
once. Prefer named parameters in these expressions. Remote functions are
unsupported.

CREATE AGGREGATE FUNCTION accepts SQL aggregate expressions with
typed arguments, including NOT AGGREGATE constants. The analyzer separates
each inner aggregate from the final expression. The executor streams each
row through those accumulators and evaluates the result expression once
per group, including empty input. Aggregate definitions may reference
earlier declarations up to 16 dependency levels.

SQL table functions support scalar arguments and declared TABLE schemas.
The guest resolves the return schema and validates argument types. Each
invocation evaluates its scalar and relational inputs once, remaps columns
by resolved identity and gives nested calls their own argument scope.
A previously prepared query keeps its table function body after replacement
or DROP TABLE FUNCTION.

[Table templates and builtin relations](../scripts/workloads/googlesql_tvfs.rs)
use parsed query spans for ANY TABLE and ANY TYPE arguments. Rebinding
occurs in a local WITH scope. LOOKUPTABLE accepts a literal catalog name.
VECTOR_SEARCH ranks exact Euclidean, cosine or negative dot product
distances against a query relation or a single query vector. It supports
top_k and max_distance, including a positional fourth query column.
A negative top_k keeps every candidate. Approximate index options and lexical search are
outside this implementation.

The pinned catalog also exposes KMEANS. Its guest resolver requires a
constant evaluator that the standalone guest does not configure. A typed
table signature validates the vector projection before a native operator
runs deterministic farthest-first initialization and up to 100 Lloyd
iterations by default. A NEW googlesql.KMeansOptions constructor can
set num_iterations, num_restarts, min_relative_progress, init_method,
distance_type and fail_on_invalid_vector. Euclidean distance is the
supported metric. RANDOM and KMEANSPP sample reproducible seeds, and the
restart with the least inertia wins. Input vectors must be finite DOUBLE
arrays of equal dimension. Non-strict mode skips invalid vectors.
Cluster identifiers start at zero. The work limit applies to distance
calculations and the row limit applies to cluster output.

RANGE_SESSIONIZE uses a running maximum of earlier upper bounds within
each partition. MEETS joins adjacent ranges. OVERLAPS keeps adjacent
ranges separate. TUMBLE and HOP produce fixed timestamp windows from
a descriptor and positive intervals. GAP_FILL uses a per-partition
timestamp grid, LOCF, linear interpolation, and NULL padding. It accepts
an optional bucket origin and an explicit input NULL policy. Integer
interpolation uses fixed-point intermediates. These relation rewrites are
extensions to the three builtins of the pinned guest.

```sql
CREATE TABLE FUNCTION bump(src TABLE<id INT64>, step INT64)
AS (SELECT id + step AS id FROM src);
SELECT * FROM bump((SELECT 3 AS id), 4);
```

DATE and DATETIME grids use the declared table time column to select the
bucket function. Table templates project declared input schemas and
coerce their columns before expanding references to generic parameters.

CAST and SAFE_CAST use guest enum descriptors, including signed enum
numbers. Array and struct conversions recurse through declared types.
FORMAT supports byte encodings, temporal models (including AT TIME ZONE)
and numeric masks. The native model parser supports the common calendar,
clock, grouping, precision, exponent and sign directives. Unrecognized
models return errors or NULL under SAFE_CAST.

Moving sums and averages use prefix differences for integer, fixed-point
and interval inputs. Decimal RANGE bounds compare fixed-point values
without converting them to binary floats. Unsigned order keys retain
their full width across PRECEDING and FOLLOWING frame calculations.

### Stored SQL procedures

[Stored procedures](../scripts/workloads/googlesql_procedures.rs) retain
a parsed signature and SQL body until DROP PROCEDURE. CREATE OR REPLACE
and conditional DDL follow the session catalog. CALL accepts positional
arguments and trailing named arguments. IN, OUT and INOUT use typed scalar
or array values. Output arguments require distinct writable variables and
are copied back together only after successful return.

```sh
target/sql/target/debug/igata-googlesql \
  --execute 'CREATE PROCEDURE inc(INOUT i INT64) BEGIN SET i=i+1; END' \
  --script 'DECLARE x INT64 DEFAULT 8; CALL inc(x); SELECT x;'
```

Each call creates its own variable scope and shares the caller's tables,
transaction and statement budget. The guest resolves SQL against the catalog
visible at execution. A call chain may contain up to 16 active procedures.
Tests cover nested calls, returning values by name, caller scope restoration,
read-write transactions and failure inside an exception handler.

### Scripts and transaction control

Use `Database::script`, `Database::script_with` or `--script` for a batch.
The result is the last executed query, THEN RETURN projection or affected
row count. Parameters must be named and apply to the entire script.

```sh
target/sql/target/debug/igata-googlesql --param start:INT64=3 --script '
  DECLARE n DEFAULT @start;
  CREATE TABLE items(id INT64 PRIMARY KEY);
  BEGIN TRANSACTION;
  WHILE n > 0 DO
    INSERT items VALUES(n);
    SET n = n - 1;
  END WHILE;
  COMMIT;
  SELECT SUM(id) AS total FROM items;'
```

The [script executor](../scripts/workloads/googlesql_script.rs) uses the
guest ParseScript AST and byte ranges. This preserves semicolons in strings
and comments, even when a schema change replaces the guest. It resolves
each executed statement with the current catalog. Typed catalog constants
provide block-local variables, so a column shadows a variable of the same
name. DECLARE supports explicit types and inferred defaults. SET requires a
compatible value. Tuple assignment checks all targets before changing any.
Control flow includes BEGIN … END, IF / ELSEIF / ELSE, both forms of CASE,
WHILE, LOOP, REPEAT, FOR IN, BREAK, CONTINUE, RETURN and ASSERT. FOR IN
reads its input once and exposes each result as a read-only record.
Label targets are checked before execution. EXCEPTION WHEN ERROR handlers
receive `@@error.message`. RAISE propagates the current error or a string
supplied with USING MESSAGE. The interpreter allows 32 levels of blocks,
10,000 execution steps including loop iterations and a 256 MiB payload
budget for declared values, assignments, loop records and procedure arguments.
Procedure parameter types with identical SQL text are resolved once per
declaration.

EXECUTE IMMEDIATE parses and analyzes one SQL statement without access
to script-local variables. Pass data with positional or named USING
arguments. INTO assigns at most one result row to declared variables.
An empty result sets all targets to NULL. Nested dynamic commands and
multi-statement strings are rejected. Dynamic SQL can write to the same
catalog, subject to the current transaction's access mode.

Parsing precedes all writes. Once execution starts, earlier autocommitted
statements and explicit commits survive a later error. BEGIN TRANSACTION
accepts READ ONLY or READ WRITE, with writes allowed by default. ROLLBACK,
an uncaught failure during a transaction or a missing COMMIT restores the saved
catalog and rows. Nesting SQL transactions is an error. For all-or-nothing
execution of the entire script, call `script` inside `Database::transaction`
and propagate the result.

### Execution model and limits

The translated guest registers builtin functions and creates a SimpleTable
for each schema. AnalyzeStatement resolves the column identities, types,
function overloads, filters, aggregate expressions and scan tree.
[Plan decoding](../scripts/workloads/googlesql_plan.rs) copies those nodes
before releasing AnalyzerOutput. The [Rust executor](../scripts/workloads/googlesql_execute.rs)
reads values by resolved column ID. Prepared queries check table order,
names, types and row shape on reuse. The executor never parses SQL.

The [builtin inventory](googlesql-functions.md) separates dispatch entries,
guest rewrites and graph-specific lowering. The configured catalog exposes 626
function entries and 1,221 signatures,
including internal operations, aliases and types that the executor cannot
yet run. There are 600 distinct names and 1,174 distinct name/signature
pairs. Inspect the actual guest declarations in sorted order with

```sh
cargo test --manifest-path target/sql/Cargo.toml --offline --lib builtin_inventory -- --ignored --nocapture
```

[Regular expressions](../scripts/workloads/googlesql_regex.rs) support
REGEXP_CONTAINS, REGEXP_MATCH, REGEXP_INSTR, REGEXP_EXTRACT,
REGEXP_EXTRACT_ALL, REGEXP_EXTRACT_GROUPS and REGEXP_REPLACE for STRING
and BYTES. STRING positions count Unicode characters. BYTES positions
count bytes. Replacement text uses backslash-number capture references.
Each thread retains eight compiled patterns. Patterns use Rust regex
syntax and Unicode classes, which can differ from RE2.

[FORMAT](../scripts/workloads/googlesql_printer.rs) supports printf
flags, dynamic widths, precision, integers, floating-point values,
strings, JSON and typed value descriptions. Decimal fixed-point
formatting rounds in decimal. Scientific and general decimal formatting
convert through DOUBLE. The output limit is 1 MiB and the maximum
precision is 16,384.

[String operations](../scripts/workloads/googlesql_strings.rs) include
SOUNDEX, UNICODE, SPLIT_SUBSTR, bounded Levenshtein distance and
Jaro-Winkler similarity. NORMALIZE and NORMALIZE_AND_CASEFOLD use
NFC, NFD, NFKC or NFKD. The [build step](../scripts/workloads/googlesql_unicode.py)
packs the Python standard library's Unicode tables and reports their version.
The runtime has no locale or Python dependency. The test suite verifies
canonical round trips for every composition pair, including Hangul. Decimal square and cube roots use integer Newton
iteration on the scaled coefficient and round at the exact midpoint.
[Decimal powers and logarithms](../scripts/workloads/googlesql_decimal_math.rs)
use 128 fractional decimal digits for EXP, LN, LOG, LOG10 and POW.
Integer powers use repeated squaring. General exponents use reduced
arguments and convergent series. Final NUMERIC and BIGNUMERIC results
round to 9 or 38 fractional places. Intermediate rounding can affect
values extremely close to a halfway boundary.
Reciprocal trigonometric functions, typed PI constants, NULLIFZERO and
ZEROIFNULL complement the scalar math operators. IFERROR, ISERROR and
NULLIFERROR evaluate only the selected fallback and propagate resource
limits.

Quantified comparisons and LIKE with ANY, SOME and ALL accept lists,
UNNEST and subqueries. The analyzer rewrites these and TYPEOF to ordinary
expressions and scans. Chained calls resolve with the same catalog.

[Distribution aggregates](../scripts/workloads/googlesql_distribution.rs)
use the bounded in-memory input directly. APPROX_COUNT_DISTINCT uses an
exact set. APPROX_QUANTILES selects rounded ranks from ordered counts.
APPROX_TOP_COUNT and APPROX_TOP_SUM keep one total per key and partially
sort the winning keys, using ascending keys to break ties. These results
may differ from approximate sketches. ELEMENTWISE_SUM and ELEMENTWISE_AVG
keep independent accumulators for each position of equal-length arrays.

[Vector functions](../scripts/workloads/googlesql_vectors.rs) include L1
and L2 norms, dot product, Manhattan, cosine and Euclidean distance.
VECTOR values use finite, nonempty FLOAT32 coordinates. ENCODE_VECTOR
checks dimensions and encoding. DECODE_VECTOR returns ARRAY<FLOAT>.
VECTOR_DIMENSION_COUNT and VECTOR_ENCODING read the stored shape. Column
and parameter types use a descriptor resolved from CAST(NULL AS VECTOR)
because VECTOR is outside the guest's simple type factory.

Dense inputs stream through the evaluator. Sparse cosine and Euclidean
inputs use key unions and reject duplicate dimensions. Cosine accumulation
rescales each axis to avoid overflowing or underflowing the dot product.
Rounded finite cosine distances stay in the interval from 0 to 2.
The APPROX variants compute exact distances and products, ignoring tuning
options. Arrays support ARRAY_FIRST_N, ARRAY_LAST_N and their REMOVE
variants with explicit negative-length diagnostics.

The regression suite covers integer and floating-point calculations,
calendar dates, UTF-8 string operations, LIKE, three-valued Boolean
logic, projection, filtering, inner and outer joins, grouping, HAVING,
COUNT, COUNTIF, SUM, AVG, MIN, MAX, DISTINCT, ORDER BY, LIMIT and OFFSET.
It also exercises nonrecursive CTEs, UNION, INTERSECT and EXCEPT with
DISTINCT semantics, correlated NOT EXISTS,
IN and scalar subqueries, conditional expressions, string functions and
casts. It checks empty inputs, duplicate rows, NULLs, unknown names,
unsupported functions and a scalar subquery that returns multiple rows.
Additional cases join multiple references to one CTE, use JOIN USING,
check ORDER BY aliases against conflicting input names, preserve duplicate
output names and reject ambiguous input references. The analyzer keeps
named and positional parameters in separate collections. Clearing both
before each analysis prevents stale bindings when switching modes.

[Additional scalar functions](../scripts/workloads/googlesql_scalars.rs)
include SAFE arithmetic, logarithms, trigonometric functions, shifts,
RANGE_BUCKET, character-based padding and search, Unicode code point
conversion and translation. SAFE. suppresses value-domain errors in
the called scalar itself. Errors in arguments and work or allocation
limits still propagate. DOUBLE accepts NaN and infinities. IEEE_DIVIDE
can produce them even for finite arguments. Ordinary division by zero and
finite arithmetic overflow remain errors. Comparisons with NaN use IEEE
predicates. ORDER BY groups NaNs before negative infinity, and grouping
coalesces NaNs and signed zeroes. JSON represents non-finite values as strings.

DATE arithmetic clips to the last valid day of the target month.
DATE_DIFF counts boundaries, including custom week starts and ISO years.
GENERATE_DATE_ARRAY accepts positive and negative intervals. The date
tests cover leap days, ISO week 53 and year transitions.

COLLATE and ORDER BY COLLATE support literal und:ci through ICU root
collation at secondary strength. String comparisons, equality grouping,
DISTINCT aggregates, window partitions and ranking peers use the same
comparison and preserve original text. Nested and locale-specific
collations remain outside these scalar string paths. Enabling annotations
also lets the analyzer reject unknown literal VECTOR encodings.

SELECT WITH AGGREGATION_THRESHOLD accepts a positive threshold and a
privacy-unit column, with one optional positive row or group contribution
bound per unit. The executor drops null units, samples excess contributions
uniformly, and releases exact aggregates only for groups meeting the distinct
unit threshold. This is not differential privacy. Grouping sets and
anonymization or differential-privacy releases are not supported by this path.

On Linux x86-64 at revision `1b8ec12f`, Rust 1.101.0 and mold 3.1.0
built the compiler, followed by the regular GoogleSQL workload script
with one Cargo job for the generated guest. All 256 generated group
crates and the SQL library compiled. The library suite passed 277 tests,
including the collation, aggregation threshold, builtin inventory and
existing aggregate-routine checks; four tests were ignored. The CLI then
built and
the script's query and error assertions passed. Optional timing tests
were not run. This is local generated-Rust execution evidence, not a
claim of differential privacy or a new performance measurement.

Ordinary query preparation can preserve deferred aggregate side effects in
conditional branches. Only recognized value-domain errors are materialized
as deferred tokens; resource-limit and unknown failures are propagated.
The guest's conditional-evaluation option is scoped to registered catalog
signatures and query analysis and is restored before UDA definition analysis.
Window aggregates retain the pinned guest's ordinary analytical lowering
when it rejects deferred analytic calls, and do not implement deferred
window errors.

At `8fb1a9a8`, the host evaluator compiled in an isolated native Rust
harness using the pinned official Wasm analyzer through V8 instead of a
translated guest. Six focused tests passed, including deferred errors,
existing aggregate routines, the catalog inventory, collation, threshold
contributions and VECTOR behavior. The configured guest inventory reported
596 function entries, 1,167 signatures and 1,120 distinct name/signature
pairs. This is reference-analyzer and host-evaluator evidence only.

The subsequent generated-guest check at `f76b9e9` selected the four
additional Wasm methods. Of 2,708 generated files, 2,707 were identical
to the earlier verified guest; only the root `src/lib.rs` changed. All
256 group crates and their included parts were byte-identical. A separate
copy preserving the original relative source layout and timestamps allowed
Cargo to reuse those crates through its ordinary freshness checks. Rust
1.101.0 built the changed root guest and an independent host test package
from the exact workload sources. The same six focused tests passed against
the generated Rust guest in 24.70 seconds after a 32.35-second incremental
build. No group crate recompiled. The complete library suite and CLI were
not rerun for this later revision; the earlier full-script result applies
to `1b8ec12f`.

Private aggregation has an explicit host-provider boundary. A caller may
attach a trusted `PrivacyProvider` to analyze ANONYMIZATION and basic
DIFFERENTIAL_PRIVACY statements. The provider receives one request with
resolved aggregate names, types, groups, options, units and arguments,
and may refuse the release. Without a provider, on refusal, or upon an
invalid width, type or resource limit, the query fails; it never falls
back to a normal exact aggregate. The provider itself is trusted host code,
not subject to the guest's resource sandbox. The SQL engine does not
provide a privacy, composition or release-policy guarantee by this API.
Prepared plans retain the provider selected when they were analyzed;
clearing or changing the provider affects only future plans, and callers
requiring revocation must discard earlier prepared plans. Rewritten private
aggregation, grouping sets, collated private grouping, unsupported aggregate
modifiers, public groups, nested differential privacy, reports and
per-aggregation budgets are not implemented by this boundary.

A default-feature native host harness using the pinned official Wasm
analyzer through V8 passed five focused tests: provider refusal, result
width and type, prepared-plan authority, input/output quotas, existing UDA
and deferred aggregation, and exact catalog reconciliation. The catalog
contains 626 entries, 1,221 signatures, 600 names and 1,174 distinct
name/signature pairs; registered report and rewrite-internal names are
not ordinary native dispatch. This is reference-analyzer and host-side
evidence. The four new private-aggregation exports still require actual
generated-Rust verification.

The optional `opendp` Cargo feature is disabled by default. The independent
`OpenDpCount` adapter is experimental and limited to one ungrouped,
non-DISTINCT differential-privacy COUNT(*) release with a caller-selected
positive epsilon ceiling and bounded per-unit row contribution. It refuses
unsupported modes, groups, result types, options, missing or invalid units,
and subsequent releases. A request refused during validation does not
consume the release. Once mechanism invocation is attempted, that
provider instance cannot release again, even if invocation fails.
It uses OpenDP's Laplace measurement and its local privacy-map check, not a
proof or policy guarantee for the SQL engine, the source data, multiple
providers or queries, or a production privacy budget. Prepared plans retain
the same one-shot provider instance and therefore share that authority.

Use `OPENSSL_NO_VENDOR=1 IGATA_SQL_OPENDP=1 bash scripts/googlesql.sh` to
opt into the feature tests; this requires the system OpenSSL development
library and pkg-config. The ordinary workload invocation leaves the feature
off. Registry package versions and checksums are fixed in the seed lock;
local generated guest packages are resolved separately, and changes to the
registry package set are rejected before testing.

The earlier default-only provider boundary passed five focused host and
reference-analyzer tests at `d02fd327`. At `ad5d244f`, the optional seed
lock resolved with `cargo fetch --locked` on Linux x86-64. All 233 registry
source/version/checksum entries matched the seed (47 additions; the 186
previous versions and checksums were unchanged). A separate metadata-only
resolution using the generated-package layout added 259 local packages,
preserved the entire registry set and passed locked, offline metadata
resolution. The default dependency graph contained no OpenDP packages;
with the same optional-feature manifest and `--no-default-features`, the
five focused provider, quota, catalog and UDA/deferred reference tests
passed again. Opting in included OpenDP 0.15.1 and its derive crate. With
Rust 1.101.0 and system OpenSSL 3.5.10, the reference harness passed `cargo check --locked --offline --features opendp --tests`,
built its test executable, and passed seven focused tests with zero failures.
The tests exercised the actual optional OpenDP library, a prepared-plan
one-shot release, rejection of unsupported requests, provider result and
resource boundaries, UDA/deferred regression and catalog consistency.
The SQL analyzer in this harness was the pinned official Wasm through V8,
not Igata-generated Rust. These reference-host results are not an
independent differential-privacy proof.

Generation-only for the new private-provider binding inventory completed
in 8.903 s, exit 0, with 651 bindings and 169,945,315 emitted bytes. The
compiler, from `1b8ec12`, had SHA-256
`8962ffb6bd65d1839691667d969890087b391f4407a8d61860117eb4c5978632`,
and the same pinned Wasm SHA-256
`f2a0035e6937f7553ebc5924827272b54eb054d923f75ffb6099965ba9ac307c`
used by the earlier actual tests. The new four exports, `w_1031_9`,
`w_1031_13`, `w_873_9`, `w_873_13`, changed only the root `src/lib.rs`
(SHA-256 `7c420421f51aef174a09a6f85332e8e6b3ba1f16ea64056bf192b58d7ea2eee9`).
2,707 of 2,708 files were byte-identical, including all 256 group sources
and support. The independent test workspace retained the original
relative package paths and timestamps of the identical files. Ordinary
Cargo freshness checks reused all group crates, and the locked Linux
x86-64 dependency graph retained the 233 registry entries (actual lock
SHA-256 `e3dff6cb8059cc81751ca0843dba89484d4ab287a2804a4519a9ea9845933a3a`).

With `--no-default-features --features opendp`, the newly generated Rust
root and host linked in 33.31 s with Rust 1.101.0 and system OpenSSL
3.5.10, without recompiling any group crate. The actual native OpenDP
0.15.1 test executable passed seven focused cases in 19.58 s, zero failures,
zero ignored, 279 filtered, including the explicit private provider,
one-shot COUNT(*) release, unsupported requests, output/resource policy,
UDA/deferred regression and catalog reconciliation. The run log SHA-256
is `0b5c6ac624056cec825bcedd22e2cd15da76867265b01cc448696a7132860887`.
This is focused actual generated Rust execution (receipt at 3108cdff),
not just V8 or source emission. The same generated root and same resolved
lock were then used with `--no-default-features` (without OpenDP). Only
the host test package recompiled (21.75 s); guest, support and all 256
crate groups were reused. Five actual focused tests passed in 16.91 s,
zero failures, zero ignored, 279 filtered. They cover provider refusal,
quotas, catalog and the existing UDA/deferred behavior. The raw log
SHA-256 is `de5b0ee20ef7550216d6b7f0a8954e259fecdc20d1bf536441178c2ff805d0e1`
(receipt 993f29ad). At these focused-run milestones the updated complete translated library/CLI and combined compiler were not yet verified. The results are neither an independent DP proof nor general SQL or production privacy-budget guarantee.

Later independent Hosted runs completed the [full default-feature generated library and CLI](large-workloads-hosted-evidence.json) (280 passing, 0 failed, four ignored, separately gated timings/CLI), and the [full explicit opt-in OpenDP generated library and CLI](googlesql-opendp-full-hosted-evidence.json) at cc461dcc, run 53005180013/job 164120947070. The latter used Rust1.101.0, OpenSSL3.5.5 (no vendor), the pinned registry lock and two jobs; 286 library tests comprised 282 passes, zero failures, four ignored (1,040.50s). Two downstream timing tests passed separately (3.66s / 4.29s). The exact fail-closed script CLI checks passed before the observed timings and terminal success; detailed raw CLI stdout was not emitted. This separate opt-in proof is not default behavior, does not certify privacy, and does not count the ignored or disabled parser timing cases.

GROUP ROWS exposes the current group to scalar, ARRAY and EXISTS
subqueries. A WITH alias() AS GROUP ROWS clause can read the same input
more than once. Only aggregates that request group rows buffer their
input for these scans.

The guest resolves GROUP BY ALL and expands ROLLUP, CUBE and combined
GROUPING SETS into explicit sets of column IDs. The executor computes
each grouping key once per input row and keeps independent accumulators
for each set occurrence. Repeated sets therefore preserve duplicate rows.
GROUPING returns 1 when a set omitted the key and 0 for a retained key,
even when the original value was NULL. Empty grouping sets produce a
grand total on empty input. Tests compare a two-key cube with four
ordinary aggregates and check HAVING, COUNT DISTINCT and NULL subtotals.

```sh
target/sql/target/debug/igata-googlesql --table sales=target/sales.tsv \
  'SELECT item, GROUPING(item) AS subtotal, SUM(qty) AS total
   FROM sales GROUP BY ROLLUP(item) ORDER BY subtotal, item'
```

Array cases exercise constant and computed elements, typed table columns,
typed parameters, scalar array subqueries and correlated LEFT JOIN UNNEST
with offsets. An empty array or a NULL array yields no elements. A left
join still returns an unmatched input row. ARRAY_AGG, ARRAY_LENGTH,
ARRAY_TO_STRING, SPLIT, ARRAY_CONCAT and ARRAY_REVERSE work on supported
elements. [Native array calls](../scripts/workloads/googlesql_arrays.rs)
support FIRST, LAST, SLICE, MIN, MAX, SUM, AVG, DISTINCT, IS_DISTINCT,
INCLUDES, INCLUDES_ANY, INCLUDES_ALL, FIND, FIND_ALL, OFFSET and OFFSETS
with the ARRAY_ prefix. ARRAY_REDUCE accepts a seed, indexed or binary
lambda, optional finisher and IGNORE_NULLS. Skipping NULL elements
preserves original zero-based offsets. An empty reduction without a seed
returns NULL without evaluating the finisher. The guest also resolves
NULLIF predicates, BYTES edit distance, lateral references in projections,
adjacent string literals and DECIMAL as an alias for NUMERIC. RADIANS
and DEGREES operate directly on scaled decimal coefficients and round once.

ARRAY_FILTER, ARRAY_TRANSFORM and ARRAY_ZIP accept
inline lambdas. Lambda arguments use guest column IDs and preserve references
to enclosing rows. ZIP accepts field aliases and a named mode argument.
The host disables the builtin inliner to consume the resolved call directly
and avoid per-element scans. OFFSET and ORDINAL reject invalid indices. Their SAFE variants
return NULL. GENERATE_ARRAY accepts an integer step and caps each generated
array at one million elements. Multi-array UNNEST accepts the
modes PAD (default), TRUNCATE and STRICT. The executor pads missing values
with NULL, stops at the shortest array or rejects unequal lengths,
respectively. The analyzer keeps these array scans intact by disabling
the multiway UNNEST rewrite. A STRING parameter or input column can
choose the mode dynamically. Use `mode => CAST(@zip AS ARRAY_ZIP_MODE)`
with an uppercase mode name. The expression runs once per input row.
NULL and invalid modes produce errors. Resolved enum values preserve
both the ordinal and display name in `Value::Enum`. For example, casting
the PAD mode to STRING returns `PAD`, while INT64 returns `1`. The CLI
uses names for enum output, including elements inside JSON arrays.

ARRAY_AGG, ARRAY_CONCAT_AGG and STRING_AGG accept an internal ORDER BY and a nonnegative
LIMIT, including parameterized limits. STRING_AGG rejects an explicit NULL
separator, including in an empty global aggregate or empty window frame.
Ordered aggregates buffer shared rows per group and sort by their own
keys. Unordered aggregates retain
the streaming path. ARRAY_AGG supports both IGNORE NULLS and RESPECT
NULLS. Its limit applies to accepted values after duplicate and NULL
handling. An empty array aggregate returns NULL. HAVING MIN and HAVING MAX
filter the input to a single aggregate, preserving ties before applying
DISTINCT, ORDER BY or LIMIT. ANY_VALUE chooses the first eligible non-null
value.

The [reshaping operators](../scripts/workloads/googlesql_reshape.rs)
preserve the column identities and labels resolved by the guest. PIVOT uses
one accumulator for each aggregate and matching pivot value, including NULL.
UNPIVOT supports tuples and excludes a tuple only if every field is NULL,
unless the query specifies INCLUDE NULLS. Group keys can include arrays
and structs. Aggregate WHERE filters and nested GROUP BY expressions run
independently for each aggregate. QUALIFY filters rows after window evaluation.

[Statistics](../scripts/workloads/googlesql_statistics.rs) include sample and
population variance, standard deviation, covariance and Pearson correlation.
The accumulator updates centered sums in one pass and ignores null pairs.
The finite DOUBLE model rejects undefined correlation for a constant series.
PERCENTILE_DISC and PERCENTILE_CONT select the required order statistics
once per window partition. IGNORE NULLS is the default.

```sh
target/sql/target/debug/igata-googlesql --param n:INT64=2 \
  'SELECT ARRAY_AGG(DISTINCT x IGNORE NULLS ORDER BY x DESC LIMIT @n)
   FROM UNNEST([2,1,3,3,NULL]) x'
```

Struct tests cover SELECT AS STRUCT, nested field access, arrays of
structs and positional comparisons with NULL fields. Recursive CTEs
process each generation separately. WITH DEPTH adds a zero-based output
column. Inclusive BETWEEN bounds accept literals, parameters and UNBOUNDED.
The lower bound filters output while the upper bound prevents another step. The Fibonacci query binds its
termination condition as a parameter. A nonterminating CTE exercises
the guard of 500 recursive steps or one million accumulated rows per
recursive scan. The guard runs between steps, so a single step can
still allocate a large result.

Separate processes check the CLI's complete TSV output and require nonzero
status, empty stdout and a diagnostic for 54 invalid inputs. These include
bad dates, non-finite numbers, duplicate schemas, mismatched TSV rows,
invalid parameter declarations, malformed arrays and malformed SQL. Fifteen
cases also require specific diagnostics for invalid mode names, negative
window offsets, unknown columns, excessive cross joins, ambiguous MERGE
and UPDATE FROM matches, NOT NULL, PRIMARY KEY, CHECK and FOREIGN KEY
failures, failed assertions, row count mismatches, dynamic script rejection, duplicate functions and negative aggregate limits.
Forty valid calls compare exact TSV, including the signed hexadecimal INT64 minimum.

Enabling the analyzer's analytic functions feature makes window plans
available. Tests cover ROW_NUMBER, RANK, DENSE_RANK, PERCENT_RANK,
CUME_DIST, NTILE, LAG, LEAD, FIRST_VALUE, LAST_VALUE and NTH_VALUE. ROWS
uses physical positions. RANGE uses peer groups and binary searches a
single sorted numeric key for offset bounds. Both units handle preceding,
following, current and unbounded endpoints, including empty frames.
Integer RANGE calculations use wider intermediate values at INT64 limits.
Offset parameters are checked during execution.

FIRST_VALUE, LAST_VALUE and NTH_VALUE respect NULLs by default. Each also
accepts explicit RESPECT NULLS or IGNORE NULLS. For IGNORE NULLS the
executor indexes non-NULL positions once per call and sorted partition.
Two binary searches restrict that index to the current frame. Navigation
therefore skips missing values without extending the frame. An empty frame
or an unavailable Nth value returns NULL.

Prefix windows consume each input row once. For bounded COUNT, COUNTIF,
integer SUM and integer AVG, the executor stores cumulative counts and
sums for each partition. A frame result needs two lookups after locating
the endpoints. DISTINCT and other aggregates rescan each bounded frame,
which can require quadratic work. This also preserves the accumulation
order of floating-point sums.

A [Python oracle](../scripts/workloads/googlesql_oracle.py) independently
runs 136 queries in the SQLite and GoogleSQL common subset. The Rust tests
compare all 5,402 fields across 2,462 ordered rows, including NULLs, ties,
missing join matches, group keys, empty results and three-valued NOT IN
predicates. SQLite is a test-only dependency and is never called by the
generated library or CLI.

The [initial translated library run](https://github.com/mkusaka/igata/actions/runs/52600245251/job/162764146890)
built the generated packages in 7 minutes 40 seconds. Its three Rust tests
took 3.22 seconds and the CLI output also matched. These measurements
precede the window and differential tests.

This is an in-memory subset. Table identifiers and packed column offsets
use protobuf varints. The wide catalog test projects column 129 of table
128, adds another column, then checks a foreign key targeting column 129.
The analyzer and guest memory still limit schema size. Nested arrays
can occur in queries. The pinned guest rejects direct ARRAY<ARRAY<T>>
declarations in CREATE TABLE.
String operations use Rust's Unicode behavior. Intermediate rows are
materialized and can be large. The generated CLI links the generated
guest crates and the host libraries. The guest has a 128 MiB
linear memory limit and a 20 billion instruction fuel budget per instance.
Earlier query tests used Wasmtime with the same Rust host. The mutation
tests were also run with the pinned GoogleSQL guest on V8. The generated
Rust workload script checks 46 successful CLI invocations, plus one on
64-bit hosts, and 55 invocations expected to exit with status 1. The CLI
and library use the generated Rust guest and do not require Wasmtime.

SAFE aggregate and analytic calls handle function-domain errors at the
output row. An overflowing prefix sum can return NULL and later recover
when a negative value brings it back into range. Errors evaluating input
expressions still propagate. Window parameters are checked separately
from analysis-time errors and execution limits.

### Query resource limits

Native row processing runs outside guest fuel accounting. Use trusted
queries and bounded inputs. The following limits reduce accidental
expansion. They do not bound total resident memory or elapsed time.

- The CLI reads up to 32 MiB of TSV across files, one million fields per
  table and one million elements per array input.
- SQL text is limited to 1 MiB. Decoding a resolved plan and following
  scan references each have a nesting limit of 32.
- Per execution, table scans, UNNEST, joins, groups from multi-set
  aggregations and set operation inputs share a budget of one million
  rows. A scan accepts up to 4,096 expanded grouping sets. A cross join
  checks its product before building the result. A separate 20 million
  unit work budget covers candidate pairs, array expansion, grouping set
  updates, aggregate rescans and LIKE matching. BYTES shifts charge one
  work unit per destination byte copied or combined. A wildcard pattern
  uses the product of the input byte lengths as a conservative estimate.
- A 256 MiB logical budget charges copied text and nested values, output
  cells and selected intermediate payloads. Repeated expressions can charge
  the same value several times. Immutable cells are shared across copied
  rows so UNNEST over a parameter avoids cloning its entire array per row.
  REPLACE and ARRAY_TO_STRING check growth before allocating large output.

Tests reject a cross product of two 1,001-row inputs, a 400 MB replacement
result, oversized SQL and excessive nesting. They also unnest 10,000 bound
integers and reuse the analyzer after failures.

### Prepared query measurements

For an equality between two resolved column references on opposite sides
of a join, an ordered index stores matching right-hand row positions. It
skips NULL keys and preserves duplicate matches. Other predicates still
use nested loops. Groups accumulate as rows arrive. Prefix windows update
one accumulator per expression and partition, sharing a result across
peers for RANGE frames.

A local Ohm experiment used optimization level 2 on the Rust executor.
Wasmtime supplied the guest analysis before timing started. Each sample
executed an already prepared plan three times against 800 integer rows.
The table shows medians of seven samples per implementation, alternating
the order of the two builds. These small cases isolate native row processing.
They exclude SQL preparation, compilation and CLI startup.

| Operation | Before | After |
| --- | ---: | ---: |
| LEFT JOIN on unique keys | 407.560 ms | 1.584 ms |
| SUM from the start through each row | 21.561 ms | 0.664 ms |

The generated library includes the same workloads as an opt-in test.
Run it under the desired build profile. Timing is informational.
The hosted GoogleSQL job sets `IGATA_SQL_TIMINGS=1` to run both timing
tests after the CLI checks, using the same guest and development profile.
Each prepared plan reports the total microseconds for three executions.
Validation checks every row after timing, in query order for the running
sum and as a multiset for the unordered join.

```sh
cargo +ohm test --manifest-path target/sql/Cargo.toml --offline --lib time_prepared_plans -- --ignored --nocapture
```

### Native expression projections

The planner keeps WITH expression bindings, array lambdas and FLATTEN
projections in the resolved tree. WITH evaluates each binding once and
exposes it only to later bindings and the body. FLATTEN moves repeated field
values directly into its result. This avoids building a nested relation per
input row. The ignored `time_native_projections` test measures the prepared
executor over 800 rows. After one warm-up and nine measured executions,
the test checks every output row in each result, allowing for unordered
input. The log reports the median and range in nanoseconds.

[CI comparison](https://github.com/mkusaka/igata/actions/runs/52767725867)
on a single Instabox medium runner, with the workload crate at optimization
level 3 and the guest in the development profile, used one warm-up and nine
timed executions per expression. The control restored guest rewrites 2, 5,
8 and 10. Medians exclude preparation.

| Expression | Guest rewrites | Native |
| --- | ---: | ---: |
| WITH | 623 µs | 563 µs |
| ARRAY_FILTER | 1,125 µs | 1,132 µs |
| ARRAY_INCLUDES | 931 µs | 938 µs |
| FLATTEN | 2,614 µs | 1,059 µs |

FLATTEN was 2.47 times faster on this input. ARRAY_FILTER and ARRAY_INCLUDES
showed less than 1% difference with overlapping ranges.

## Graphviz layout and rendering

The pinned [Graphviz guest](https://github.com/goccy/go-graphviz/tree/76e04975df88d41930377420c9a3170ef0031379)
reports Graphviz 12.1.2. The experiment installs the DOT layout and core
output plugins directly from its static descriptors. V8 checks the descriptor
addresses and generates fresh SVG reference bytes for a directed chain,
a cycle with escaped label text, and an undirected clustered graph.
The Rust harness parses each DOT input, computes the layout, renders to a
guest buffer and checks every byte. It then frees the rendering, layout,
graph, context and inputs. The V8 outputs measured 1,817, 1,779 and 1,883
bytes on the development host. All three SVG files matched byte for byte
on the generated Rust guest with Ohm and mold. Supply `graphviz.wasm` in `IGATA_WORKLOAD_DIR`
for offline testing.

## SQLite upstream checks

The database lane preserves the [transaction and recovery tests](../scripts/workloads/database.rs).
It also reads these two upstream test files without running a Tcl interpreter.

- [SQLite select1.test](https://github.com/sqlite/sqlite/blob/3cd92ce875fd4e5601e535c35fef33494a6684e3/test/select1.test).
  The adapter extracts the exact literal SQL and expected values in section
  `select1-1`. It replays four setup statements and 20 assertions, including
  three expected error messages, aliases, multiple columns, text, floating
  point values and joins.
- [SQLLogicTest select1.test](https://github.com/duckdb/sqllogictest/blob/42dfb23fd8476aa2c04a0fa1cdf15114ac83320b/test/select1.test).
  All 31 setup statements and 1,000 ordered integer queries are selected.
  The preparation step uses Python's sqlite3 to expand the expected output.
  Every row must agree with the upstream literal results or historical MD5
  test checksum before the guest runs. The Rust test compares the guest's
  78,819 values directly with the expanded expectations. The input fixture
  itself is verified with SHA-256.

For offline runs put the two files in `IGATA_SQLITE_CASES` as `select1.test`
and `logic.test` respectively. Supply the matching `sqlite3.wasm` in
`IGATA_WORKLOAD_DIR`. The extraction code intentionally accepts only these
two fixture formats. It does not implement general Tcl or SQLLogicTest.
The generated guest passed the three database tests locally in 33.92
seconds with Ohm and mold, including all 1,000 SQLLogicTest queries.

## Sharding experiment

A single CPython crate group containing 2,454,389 bytes of generated
function source exhausted memory locally, even with one rustc worker.
The largest GoogleSQL function alone produced 9,089,396 bytes. Splitting
a function into Rust helpers within one package still leaves that package
responsible for compiling all of them.

With multiple code crates enabled, very large functions now emit a dispatcher
in the root crate and distribute their basic-block helpers among the
independent groups. The compiler schedules the longest source files first,
placing each on the lightest group so far. Deterministic tie breaking keeps
worker scheduling out of the generated files. The following sizes count
the Rust body files included in one code group. They exclude the dispatcher,
shared runtime, static data and manifests.

| Guest | Previous largest group | New smallest group | New largest group |
|---|---:|---:|---:|
| CPython | 2,454,389 | 204,757 | 471,415 |
| GoogleSQL | 9,773,416 | 790,563 | 800,158 |

Both experiments used 256 groups. The CPython runs used 32 functions per
input batch. For GoogleSQL the second run also reduced the batch from 48
to 24 functions and added the AST accessor and cleanup exports.
These are source sizes, not measurements of peak process memory.
`cargo test --test sharding` exercises a single guest body across two
crates, direct calls, signed arithmetic, branches and a fuel trap.


### Geographic queries

The generated library and CLI accept GEOGRAPHY columns as WKT. The guest
analyzer resolves the function signatures. The [geographic evaluator](../scripts/workloads/googlesql_geography.rs)
covers 74 distinct names. The [eleven guest tests](https://github.com/mkusaka/igata/actions/runs/52733428857)
use the same pinned analyzer in V8 and include at least one call to each
name. The [translated guest run](https://github.com/mkusaka/igata/actions/runs/52732150550)
covers the initial seven cases. Tests include antimeridian topology,
binary round trips, centroid identity, group reductions, density clusters
and nearest neighbors.

Name coverage does not certify every overload. Coordinates are longitude
and latitude in degrees. Distances use meters and default to a sphere.
The spheroidal distance option operates on points. ST_CLOSESTPOINT uses
spherical distance and returns SQL NULL if either geography is empty.
For a point as the second argument, the first argument can be a point,
line, polygon or collection. The search considers interior-ring
boundaries and skips empty collection members. A POINT first argument also
supports other nonempty target shapes.
Topology uses a gnomonic projection and requires a common open hemisphere.
The covering uses a bounding cap. It can include excess cells.
Point buffers use spherical destinations. Lines, polygons and collections
use a local gnomonic projection, so distances become approximate away from
the projection center. Negative distances erode polygons. KML input accepts
nested MultiGeometry collections with a depth limit of 32. Planar WKT and GeoJSON edges use adaptive
subdivision with a nine-metre midpoint criterion and bounded recursion.
The make_valid option polygonizes crossing rings with an even-odd fill.
The same options apply to binary and hexadecimal WKB inputs. Mixed overlays
handle point membership and clip lines against polygons in the local projection.
Oriented WKT and WKB preserve clockwise exterior rings for large interiors.
Signed spherical triangles determine area. Point membership uses the winding
of bearings and distinguishes the antipode. Bounding boxes can cross 180 degrees.
KML inputs are geometry fragments. Namespace-aware XML parsing rejects
document type declarations and enforces limits on nodes and nesting.
Directional line buffers build one strip per segment, join the outside
of turns and combine the strips in a balanced union. Flat and round ends
are covered. The projection limits still apply to long arcs. Serialized MAP values require ordinary geography
constructors. Spatial workloads retain the query work and memory limits.

### Sliding frames

Bounded MIN, MAX, BIT_AND, BIT_OR, BIT_XOR, LOGICAL_AND and LOGICAL_OR
over plain columns or constants use two stacks of partial reductions.
Each row moves between stacks at most once for monotone frame endpoints.
The implementation resets the stacks on a backward boundary. It charges
the query for retained values and preserves NULL on empty frames.
The [window regression](../scripts/workloads/googlesql_execute.rs) checks
10,000 ordered rows with up to 4,021 inputs per output and compares
the transition points with independent integer reductions.
