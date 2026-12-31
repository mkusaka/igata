#!/usr/bin/env bash
# Build and exercise the GoogleSQL library and CLI. Use --output DIR to keep them.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ $# == 0 ]]; then
    out="$work/project"
elif [[ $# == 2 && $1 == --output ]]; then
    out=$2
else
    echo "usage: $0 [--output NEW_DIRECTORY]" >&2
    exit 2
fi
mkdir -p -- "$(dirname -- "$out")"
mkdir -- "$out"
out=$(cd -- "$out" && pwd)
cd "$(dirname "$0")/.."
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/tzdata.whl" "$work/tzdata.whl"
    cp "$IGATA_WORKLOAD_DIR/googlesql.wasm" "$work/googlesql.wasm"
else
    curl -fsSL --retry 3 https://files.pythonhosted.org/packages/5c/23/c7abc0ca0a1526a0774eca151daeb8de62ec457e77262b66b359c3c7679e/tzdata-2025.2-py2.py3-none-any.whl -o "$work/tzdata.whl"
    curl -fsSL --retry 3 https://github.com/goccy/googlesql-wasm/releases/download/v0.5.0/googlesql.wasm -o "$work/googlesql.wasm"
fi
printf '%s  %s\n' f2a0035e6937f7553ebc5924827272b54eb054d923f75ffb6099965ba9ac307c "$work/googlesql.wasm" | sha256sum --check --status
printf '%s  %s\n' 1a403fada01ff9221ca8044d701868fa132215d84beb92242d9acd2147f667a8 "$work/tzdata.whl" | sha256sum --check --status
unzip -p "$work/tzdata.whl" tzdata/zoneinfo/America/Los_Angeles > "$work/Los_Angeles"
printf '%s  %s\n' 200d05754f6d83a371cf408d7085125797657b3b0bebeba1e508cffe86a3e5c8 "$work/Los_Angeles" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
# Keep the translated guest in sync with all host-side method references.
# Emit one binding per line so the compiler receives no shell-expanded text.
python3 scripts/workloads/googlesql_entries.py > "$work/entries"
entries=()
while IFS= read -r method; do
    entries+=(--entry "$method")
done < "$work/entries"
"${IGATA_BIN:-target/debug/igata}" compile "$work/googlesql.wasm" -o "$out/guest" --split-crates 256 --split 24 --jobs 2 \
    --entry _initialize --entry wasm_init --entry wasm_alloc --entry wasm_free \
    "${entries[@]}"
mkdir "$out/src"
python3 scripts/workloads/googlesql_tz.py "$work/tzdata.whl" "$out/src"
python3 scripts/workloads/googlesql_unicode.py "$out/src"
cp scripts/workloads/googlesql_*.rs "$out/src/"
python3 scripts/workloads/googlesql_oracle.py > "$out/src/oracle.tsv"
cp scripts/workloads/googlesql_overloads.tsv "$out/src/overloads.tsv"
cp docs/googlesql-functions.md "$out/src/builtin_inventory.md"
cp scripts/workloads/googlesql_parser.rs "$out/src/lib.rs"
cp scripts/workloads/googlesql_cli.rs "$out/src/main.rs"
cat > "$out/Cargo.toml" <<'TOML'
[package]
name = "igata-googlesql"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
igata-guest = { path = "guest" }
regex = "=1.13.2"
roxmltree = "=0.20.0"
icu_collator = "=2.1.1"
md-5 = "=0.10.6"
sha1 = "=0.10.6"
sha2 = "=0.10.9"
farmhash = "=1.1.5"
getrandom = "=0.3.4"
zstd = "=0.13.3"
geo = { version = "=0.31.0", default-features = false }
wkt = "=0.14.0"
geojson = { version = "=0.24.2", features = ["geo-types"] }
s2 = "=0.0.13"
tink-core = { version = "=0.3.0", features = ["insecure"] }
tink-daead = "=0.3.0"
prost-reflect = "=0.16.2"
prost = "=0.14.1"
opendp = { version = "=0.15.1", default-features = false, features = ["use-openssl", "contrib"], optional = true }

[features]
default = []
opendp = ["dep:opendp"]

[workspace]
exclude = ["guest"]
TOML
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -Zfunction-sections=no -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
# Seed Cargo with checksummed registry packages. Local guest crates
# depend on the selected shard count and are added during resolution.
cp scripts/workloads/googlesql_deps.lock "$out/Cargo.lock"
if [[ -z ${IGATA_WORKLOAD_DIR:-} ]]; then
    cargo "${flags[@]}" fetch --quiet --manifest-path "$out/Cargo.toml"
else
    cargo "${flags[@]}" metadata --offline --format-version 1 --manifest-path "$out/Cargo.toml" > /dev/null
fi
# Resolve the generated local guest crates, but never change a locked
# registry package's name, version or checksum as a side effect.
python3 - scripts/workloads/googlesql_deps.lock "$out/Cargo.lock" <<'PYLOCK'
import sys, tomllib
from pathlib import Path

def registry(path):
    entries = tomllib.loads(Path(path).read_text())["package"]
    if any("source" in p and (not p["source"].startswith("registry+") or "checksum" not in p) for p in entries):
        sys.exit("GoogleSQL lock contains an unexpected source or missing checksum")
    return {(p["name"], p["version"], p["source"], p["checksum"]) for p in entries if "source" in p}

expected, actual = map(registry, sys.argv[1:])
if actual != expected:
    sys.exit(f"GoogleSQL registry lock changed: added {sorted(actual-expected)}, removed {sorted(expected-actual)}")
PYLOCK
cargo_args=(--quiet --locked --offline -j"${IGATA_LARGE_JOBS:-1}" --manifest-path "$out/Cargo.toml" --target-dir "$out/target")
if [[ ${IGATA_SQL_OPENDP:-0} == 1 ]]; then
    cargo_args+=(--features opendp)
fi
cargo "${flags[@]}" test "${cargo_args[@]}" --lib -- --test-threads=2
cargo "${flags[@]}" build "${cargo_args[@]}" --bin igata-googlesql
printf 'item:STRING\tqty:INT64\napple\t3\nbread\t2\napple\t4\n' > "$work/sales.tsv"
"$out/target/debug/igata-googlesql" --table "sales=$work/sales.tsv" \
    'SELECT item, SUM(qty) AS total FROM sales GROUP BY item ORDER BY total DESC' > "$work/out.tsv"
printf 'item\ttotal\napple\t7\nbread\t2\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
cli="$out/target/debug/igata-googlesql"
"$cli" --param min:INT64=2 --param your_name:STRING=visitor \
    --expr "IF(@min > 1, CONCAT('hello ', @your_name), '')" > "$work/out.tsv"
printf 'value\nhello visitor\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param INT64=7 --param INT64=2 --expr '? * ?' > "$work/out.tsv"
printf 'value\n14\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error() {
    local status
    if "$cli" "$@" > "$work/out.tsv" 2> "$work/err"; then
        echo "invalid CLI input unexpectedly succeeded" >&2
        exit 1
    else
        status=$?
    fi
    if [[ $status != 1 ]]; then
        printf 'invalid CLI input exited with status %s instead of 1\n' "$status" >&2
        exit 1
    fi
    [[ ! -s $work/out.tsv && -s $work/err ]]
    if grep -Eq 'panicked|stack backtrace|GOOGLESQL_RET_CHECK' "$work/err"; then
        echo "unexpected internal error" >&2
        exit 1
    fi
}
printf 'x:INT64\tflag:BOOL\n1\n' > "$work/bad.tsv"
expect_error --table "bad=$work/bad.tsv" 'SELECT * FROM bad'
expect_error --table "x=$work/sales.tsv" --table "X=$work/sales.tsv" 'SELECT * FROM x'
expect_error --param DATE=2025-02-29 --expr '?'
expect_error --param DOUBLE=not-a-number --expr '?'
expect_error --param id:INT64=not-a-number --expr '@id'
expect_error --param INT64=1 --param id:INT64=2 --expr '@id'
expect_error --expr '@missing'
expect_error 'SELECT * FROM missing'
expect_error 'SELECT FROM'
expect_error --unknown
"$cli" --param 'ids:ARRAY<INT64>=[1,null,3]' 'SELECT n FROM UNNEST(@ids) n ORDER BY n' > "$work/out.tsv"
printf 'n\n\\N\n1\n3\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param 'ARRAY<STRING>=["a,b","z","\u03b1"]' --expr 'ARRAY_REVERSE(?)' > "$work/out.tsv"
printf 'value\n["α","z","a,b"]\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param 'ARRAY<BOOL>=[true,3]' --expr '?'
expect_error --param 'ARRAY<INT64>=[1,]' --expr '?'
expect_error --param 'ARRAY<STRING>=["\ud800"]' --expr '?'
"$cli" 'SELECT STRUCT(x AS n,y AS label) AS pair FROM UNNEST([1,2] AS x,["a"] AS y) ORDER BY x' > "$work/out.tsv"
printf 'pair\n{"n":1,"label":"a"}\n{"n":2,"label":null}\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" 'WITH RECURSIVE seq AS (SELECT 1 AS n UNION ALL SELECT n+1 FROM seq WHERE n<5) SELECT SUM(n) AS total FROM seq' > "$work/out.tsv"
printf 'total\n15\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error "SELECT * FROM UNNEST([1] AS x,[2,3] AS y,mode=>'STRICT')"
expect_error 'WITH RECURSIVE seq AS (SELECT 1 AS n UNION ALL SELECT n FROM seq) SELECT n FROM seq'
"$cli" --param zip:STRING=TRUNCATE 'SELECT x,y FROM UNNEST([1] AS x,[2,3] AS y,mode=>CAST(@zip AS ARRAY_ZIP_MODE))' > "$work/out.tsv"
printf 'x\ty\n1\t2\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param width:INT64=1 'SELECT x,SUM(x) OVER(ORDER BY x ROWS BETWEEN @width PRECEDING AND 1 FOLLOWING) AS total FROM UNNEST([4,1,2]) x ORDER BY x' > "$work/out.tsv"
printf 'x\ttotal\n1\t3\n2\t7\n4\t6\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param zip:STRING=UNKNOWN 'SELECT x FROM UNNEST([1] AS x,[2] AS y,mode=>CAST(@zip AS ARRAY_ZIP_MODE))'
grep -Fq 'ARRAY_ZIP_MODE' "$work/err"
expect_error --param width:INT64=-1 'SELECT SUM(x) OVER(ORDER BY x ROWS @width PRECEDING) FROM UNNEST([1]) x'
grep -Fq 'offset' "$work/err"
expect_error 'SELECT no_such_column'
grep -Fq 'no_such_column' "$work/err"
"$cli" --param x:STRING=-0X8000000000000000 --expr 'CAST(@x AS INT64)' > "$work/out.tsv"
printf 'value\n-9223372036854775808\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param 'ARRAY<DOUBLE>=[1e400]' --expr '?'
expect_error --param 'ARRAY<INT64>=[01]' --expr '?'
expect_error --param 'ARRAY<STRING>=["a" "b"]' --expr '?'
expect_error --param 'STRING=0x8000000000000000' --expr 'CAST(? AS INT64)'
expect_error 'WITH t AS (SELECT i FROM UNNEST(GENERATE_ARRAY(1,1001)) i) SELECT COUNT(*) FROM t a CROSS JOIN t b'
grep -Fq 'native query limit' "$work/err"
"$cli" --table "sales=$work/sales.tsv" 'SELECT item,GROUPING(item) AS subtotal,SUM(qty) AS total FROM sales GROUP BY ROLLUP(item) ORDER BY subtotal,item' > "$work/out.tsv"
printf 'item\tsubtotal\ttotal\napple\t0\t7\nbread\t0\t2\n\\N\t1\t9\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --table "sales=$work/sales.tsv" 'SELECT GROUPING(qty) FROM sales GROUP BY ROLLUP(item)'
"$cli" --param zip:STRING=PAD 'SELECT CAST(@zip AS ARRAY_ZIP_MODE) AS mode, CAST(CAST(@zip AS ARRAY_ZIP_MODE) AS STRING) AS label, CAST(CAST(@zip AS ARRAY_ZIP_MODE) AS INT64) AS code' > "$work/out.tsv"
printf 'mode\tlabel\tcode\nPAD\tPAD\t1\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param n:INT64=2 'SELECT ARRAY_AGG(DISTINCT x IGNORE NULLS ORDER BY x DESC LIMIT @n) AS top FROM UNNEST([2,1,3,3,NULL]) x' > "$work/out.tsv"
printf 'top\n[3,2]\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param n:INT64=-1 'SELECT ARRAY_AGG(x ORDER BY x LIMIT @n) FROM UNNEST([1,2]) x'
grep -Fq 'aggregate LIMIT' "$work/err"
"$cli" --execute 'CREATE TABLE pairs(a INT64, b INT64)' \
    --execute 'INSERT pairs VALUES (1,2),(3,4)' \
    --execute 'UPDATE pairs SET a=b,b=a WHERE a=3' \
    --execute 'DELETE pairs WHERE a=1' \
    --execute 'CREATE TABLE snapshot AS SELECT * FROM pairs' \
    --execute 'DROP TABLE pairs' 'SELECT * FROM snapshot' > "$work/out.tsv"
printf 'a\tb\n4\t3\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TABLE t(x INT64)' --execute "INSERT t VALUES ('abc')" 'SELECT * FROM t'
expect_error --execute 'DROP TABLE missing' 'SELECT 1'
"$cli" --table "sales=$work/sales.tsv" --param min:INT64=3 \
    --execute 'DELETE sales WHERE qty>=@min' > "$work/out.tsv"
printf 'affected_rows\n2\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
printf 'item:STRING\tqty:INT64\napple\t3\nbread\t2\napple\t4\n' | cmp - "$work/sales.tsv"
"$cli" --table "sales=$work/sales.tsv" \
    --execute 'ALTER TABLE sales RENAME COLUMN qty TO units' \
    --execute "MERGE sales t USING (SELECT 'apple' AS item,1 AS units UNION ALL SELECT 'pear',4) s ON s.item=t.item WHEN MATCHED THEN UPDATE SET units=t.units+s.units WHEN NOT MATCHED THEN INSERT ROW WHEN NOT MATCHED BY SOURCE THEN DELETE" \
    'SELECT item,units FROM sales ORDER BY item,units' > "$work/out.tsv"
printf 'item\tunits\napple\t4\napple\t5\npear\t4\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --table "sales=$work/sales.tsv" --execute 'MERGE sales t USING sales s ON s.item=t.item WHEN MATCHED THEN UPDATE SET qty=s.qty'
grep -Fq 'multiple source rows' "$work/err"
expect_error --table "sales=$work/sales.tsv" --execute 'ALTER TABLE sales RENAME COLUMN item TO qty'
"$cli" --execute 'CREATE TABLE stock(id INT64 NOT NULL,qty INT64 DEFAULT 7)' \
    --execute 'INSERT stock(id) VALUES (1),(2)' \
    --execute 'ALTER TABLE stock ALTER COLUMN qty SET DEFAULT 9' \
    --execute 'UPDATE stock SET qty=DEFAULT WHERE id=1' \
    'SELECT * FROM stock ORDER BY id' > "$work/out.tsv"
printf 'id\tqty\n1\t9\n2\t7\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TABLE t(x INT64 NOT NULL)' --execute 'INSERT t VALUES (NULL)'
grep -Fq 'NOT NULL' "$work/err"
"$cli" --table "sales=$work/sales.tsv" \
    --execute "UPDATE sales t SET qty=s.n+t.qty FROM (SELECT 'apple' item,7 n) s WHERE t.item=s.item THEN RETURN WITH ACTION AS act t.item,t.qty,t.qty+1 AS x" > "$work/out.tsv"
printf 'item\tqty\tx\tact\napple\t10\t11\tUPDATE\napple\t11\t12\tUPDATE\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --table "sales=$work/sales.tsv" --execute 'UPDATE sales t SET qty=s.qty FROM sales s WHERE t.item=s.item'
grep -Fq 'multiple source rows' "$work/err"
"$cli" --execute 'CREATE TABLE items(id INT64 PRIMARY KEY,qty INT64, CHECK(qty>0))' \
    --execute 'CREATE TABLE cart(id INT64, FOREIGN KEY (id) REFERENCES items(id))' \
    --execute 'INSERT items VALUES (1,5)' --execute 'INSERT cart VALUES (1)' \
    'SELECT id,qty FROM cart JOIN items USING(id)' > "$work/out.tsv"
printf 'id\tqty\n1\t5\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TABLE t(x INT64 PRIMARY KEY)' --execute 'INSERT t VALUES (1),(1)'
grep -Fq 'PRIMARY KEY' "$work/err"
expect_error --execute 'CREATE TABLE t(x INT64, CHECK(x>0))' --execute 'INSERT t VALUES (0)'
grep -Fq 'CHECK' "$work/err"
expect_error --execute 'CREATE TABLE p(id INT64 PRIMARY KEY)' \
    --execute 'CREATE TABLE c(id INT64, FOREIGN KEY(id) REFERENCES p(id))' --execute 'INSERT c VALUES (7)'
grep -Fq 'FOREIGN KEY' "$work/err"
"$cli" --execute 'CREATE TABLE t(x INT64,z INT64 AS(y+1),y INT64 AS(x+1) STORED)' \
    --execute 'INSERT t VALUES(8),(9) THEN RETURN *' > "$work/out.tsv"
printf 'x\tz\ty\n8\t10\t9\n9\t11\t10\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TABLE t(x INT64,y INT64 AS(x+1))' --execute 'UPDATE t SET y=0 WHERE TRUE'
"$cli" --param n:INT64=2 --script "DECLARE a DEFAULT @n; CREATE TABLE t(x INT64,s STRING); BEGIN TRANSACTION; INSERT t VALUES(a,'a;b'); COMMIT; BEGIN TRANSACTION; DELETE t WHERE TRUE; ROLLBACK; SELECT * FROM t;" > "$work/out.tsv"
printf 'x\ts\n2\ta;b\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script "SELECT 2; BEGIN TRANSACTION; ASSERT FALSE AS 'rollback requested'; COMMIT;"
grep -Fq 'rollback requested' "$work/err"
"$cli" --script 'CREATE TEMP TABLE t(a ARRAY<INT64>); INSERT t VALUES([4,-1,5]); UPDATE t SET (DELETE a AS x WHERE x<0), (UPDATE a AS x WITH OFFSET AS i SET x=x+i WHERE TRUE), (INSERT a VALUES (9)) WHERE TRUE ASSERT_ROWS_MODIFIED 1; SELECT a FROM t;' > "$work/out.tsv"
printf 'a\n[4,7,9]\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script 'CREATE TEMP TABLE t(x INT64); INSERT t VALUES(1) ASSERT_ROWS_MODIFIED 2;'
grep -Fq 'ASSERT_ROWS_MODIFIED failed' "$work/err"
"$cli" --script "DECLARE n INT64; EXECUTE IMMEDIATE 'SELECT @a+2' INTO n USING 4 AS a; BEGIN ASSERT n=5 AS 'caught'; EXCEPTION WHEN ERROR THEN SELECT @@error.message AS reason,n; END;" > "$work/out.tsv"
printf 'reason\tn\ncaught\t6\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script "EXECUTE IMMEDIATE 'SELECT 1; SELECT 2';"
grep -Fq 'requires one SQL statement' "$work/err"
"$cli" 'WITH RECURSIVE r AS (SELECT 2 n UNION ALL SELECT n+2 FROM r) WITH DEPTH AS d BETWEEN 1 AND 3 SELECT d,n,PERCENTILE_CONT(n,0.5) OVER() AS median FROM r ORDER BY d' > "$work/out.tsv"
printf 'd\tn\tmedian\n1\t4\t6\n2\t6\t6\n3\t8\t6\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --execute 'CREATE TEMP FUNCTION plus_two(x INT64) AS (x+2)' 'SELECT plus_two(5) AS answer' > "$work/out.tsv"
printf 'answer\n7\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TEMP FUNCTION f(x INT64) AS(x+1)' --execute 'CREATE TEMP FUNCTION f(x INT64) AS(x+2)'
grep -Fq 'already exists' "$work/err"
"$cli" "SELECT DATE_ADD(DATE '2024-01-31',INTERVAL 1 MONTH) AS d,LPAD('λ',3,'é') AS padded,SAFE_DIVIDE(3,0) AS safe_ratio" > "$work/out.tsv"
printf 'd\tpadded\tsafe_ratio\n2024-02-29\tééλ\t\\N\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error "SELECT SAFE.SQRT(1/0)"
"$cli" "SELECT * FROM (SELECT 1 k,'a' label,2 v UNION ALL SELECT 1,'b',4 UNION ALL SELECT 1,'a',5) PIVOT (SUM(v) FOR label IN ('a' a,'b' b))" > "$work/out.tsv"
printf 'k\ta\tb\n1\t7\t4\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error 'SELECT * FROM (SELECT 1 a,TRUE b) UNPIVOT (v FOR label IN (a,b))'
"$cli" "SELECT ARRAY_TRANSFORM(ARRAY_FILTER([4,1,5],x->x>1),(v,i)->v+i) AS a,ARRAY_ZIP([1,2],[3],(x,y)->x+y,mode=>'PAD') AS z" > "$work/out.tsv"
printf 'a\tz\n[4,6]\t[4,null]\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error "SELECT ARRAY_FIRST(ARRAY<INT64>[])"
"$cli" --param data:BYTES=/wA= 'SELECT @data AS b,TO_HEX(@data) AS h,SAFE_CAST(@data AS STRING) AS s' > "$work/out.tsv"
printf 'b\th\ts\n/wA=\tff00\t\\N\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param data:BYTES=A 'SELECT @data'
"$cli" --param source:STRING=abc --param raw:BYTES=YWJj --param start:INT64=4 '
    SELECT REGEXP_EXTRACT(@source, "$", @start) AS text_match,
        REGEXP_INSTR(@source, "$", @start) AS text_position,
        REGEXP_EXTRACT(@raw, b"$", @start) AS byte_match,
        REGEXP_INSTR(@raw, b"$", @start) AS byte_position,
        REGEXP_INSTR(@source, "$", @start - 1) AS final_anchor
' > "$work/out.tsv"
printf 'text_match\ttext_position\tbyte_match\tbyte_position\tfinal_anchor\n\\N\t0\t\\N\t0\t4\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param source:STRING=abc --param joined:STRING=foobar --param 'spaced:STRING=foo bar' '
    SELECT REGEXP_EXTRACT(@source, "^b", 2) AS anchored,
        REGEXP_INSTR(@source, "^b", 2) AS anchor_position,
        REGEXP_EXTRACT(@joined, r"\bbar", 4) AS joined_word,
        REGEXP_INSTR(@spaced, r"\bbar", 5) AS word_position
' > "$work/out.tsv"
printf 'anchored\tanchor_position\tjoined_word\tword_position\n\\N\t0\t\\N\t5\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param data:BYTES=gAE= --param count:INT64=9 --param huge:INT64=4294967296 '
    SELECT TO_HEX(@data << @count) AS shifted_left, TO_HEX(@data >> @count) AS shifted_right,
        TO_HEX(@data << @huge) AS large_left, TO_HEX(@data >> @huge) AS large_right
' > "$work/out.tsv"
printf 'shifted_left\tshifted_right\tlarge_left\tlarge_right\n0200\t0040\t0000\t0000\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
"$cli" --param x:NUMERIC=0.1 --param b:BIGNUMERIC=1.00000000000000000000001 "SELECT @x+NUMERIC '0.2' AS n,@b*2 AS b" > "$work/out.tsv"
printf 'n\tb\n0.3\t2.00000000000000000000002\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param x:NUMERIC=1e30 'SELECT @x'
"$cli" --param 'doc:JSON={"a":[{"id":"42"},null]}' "SELECT LAX_INT64(@doc.a[0].id) AS n,JSON_TYPE(@doc.a[1]) AS kind,JSON_SET(@doc,'$.a[0].id',1) AS edited" > "$work/out.tsv"
printf 'n\tkind\tedited\n42\tnull\t{"a":[{"id":1},null]}\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param 'bad:JSON=[1,]' 'SELECT @bad'
"$cli" --param 'ts:TIMESTAMP=2024-01-01 00:00:00 Asia/Tokyo' "SELECT @ts AS utc,TIME(@ts,'Asia/Tokyo') AS local_time,UNIX_SECONDS(TIMESTAMP_MICROS(-1)) AS epoch" > "$work/out.tsv"
printf 'utc\tlocal_time\tepoch\n2023-12-31 15:00:00+00\t00:00:00\t-1\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param t:TIME=24:00:00 'SELECT @t'
bucket_query='SELECT DATETIME_BUCKET(@sample, @width) AS bucket'
bucket_sample='sample:DATETIME=2024-06-02 01:23:45.123456'
"$cli" --param "$bucket_sample" --param 'width:INTERVAL=0-0 1 0:0:0' "$bucket_query" > "$work/out.tsv"
printf 'bucket\n2024-06-02 00:00:00\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --param "$bucket_sample" --param 'width:INTERVAL=0-0 1 0:0:1' "$bucket_query"
grep -Fq 'invalid bucket width' "$work/err"
"$cli" --execute 'CREATE PROCEDURE inc(INOUT i INT64) BEGIN SET i=i+1; END' --script 'DECLARE x INT64 DEFAULT 8; CALL inc(x); SELECT x;' > "$work/out.tsv"
printf 'x\n9\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script 'CREATE PROCEDURE p(OUT x INT64) BEGIN SET x=1; END; CALL p(1);'
"$cli" --execute 'CREATE TABLE FUNCTION bump(src TABLE<id INT64>,step INT64) AS (SELECT id+step AS id FROM src)' 'SELECT * FROM bump((SELECT 3 AS id),4)' > "$work/out.tsv"
printf 'id\n7\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TEMP TABLE FUNCTION t(x INT64) AS (SELECT x AS n)' "SELECT * FROM t('abc')"
"$cli" --execute 'CREATE TEMP AGGREGATE FUNCTION span(x INT64) AS (MAX(x)-MIN(x))' 'SELECT span(x) AS width FROM UNNEST([1,4,6]) x' > "$work/out.tsv"
printf 'width\n5\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE TEMP AGGREGATE FUNCTION invalid(x INT64) AS (x+COUNT(*))'
"$cli" --script 'CREATE TABLE t(x INT64); CREATE TEMP VIEW v AS SELECT x+1 AS y FROM t; INSERT t VALUES(4); SELECT y FROM v;' > "$work/out.tsv"
printf 'y\n5\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --execute 'CREATE VIEW v AS SELECT 1 AS y' --execute 'DELETE v WHERE TRUE'
"$cli" --table "sales=$work/sales.tsv" 'FROM sales |> WHERE qty>=3 |> AGGREGATE SUM(qty) AS total GROUP BY item |> ORDER BY item' > "$work/out.tsv"
printf 'item\ttotal\napple\t7\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error 'SELECT 1 AS a UNION ALL BY NAME SELECT 2 AS b'
"$cli" --script 'CREATE TABLE t(id INT64 PRIMARY KEY,n INT64); INSERT t VALUES(1,2); INSERT t VALUES(1,3),(2,4) ON CONFLICT(id) DO UPDATE SET n=t.n+excluded.n; SELECT * FROM t ORDER BY id;' > "$work/out.tsv"
printf 'id\tn\n1\t5\n2\t4\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script 'CREATE TABLE t(id INT64 PRIMARY KEY,n INT64); INSERT t VALUES(1,2) ON CONFLICT(n) DO NOTHING;'
"$cli" --table "sales=$work/sales.tsv" 'SELECT item,w FROM sales TABLESAMPLE RESERVOIR(1 ROWS PARTITION BY item) WITH WEIGHT AS w REPEATABLE(9) ORDER BY item' > "$work/out.tsv"
printf 'item\tw\napple\t2\nbread\t1\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --table "sales=$work/sales.tsv" 'SELECT * FROM sales TABLESAMPLE BERNOULLI(101 PERCENT)'
"$cli" --script "CREATE TABLE t(a NUMERIC(4,2)); INSERT t VALUES(NUMERIC '1.235'); ALTER TABLE t ADD COLUMN b NUMERIC AS(a*2); SELECT a,b FROM t;" > "$work/out.tsv"
printf 'a\tb\n1.24\t2.48\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"
expect_error --script "CREATE TABLE t(a STRING(2)); INSERT t VALUES('abc');"

printf 'g:GEOGRAPHY\nMULTIPOINT((5 0),(2 0))\nGEOMETRYCOLLECTION EMPTY\n' > "$work/places.tsv"
"$cli" --table "places=$work/places.tsv" '
    SELECT ST_X(ST_CLOSESTPOINT(g, ST_GEOGPOINT(0,0))) AS nearest_x,
        ST_DISTANCE(g, ST_GEOGPOINT(0,0)) BETWEEN 222000 AND 223000 AS expected_distance
    FROM places ORDER BY ST_ISEMPTY(g)' > "$work/out.tsv"
printf 'nearest_x\texpected_distance\n2\ttrue\n\\N\t\\N\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"

"$cli" 'WITH t AS (SELECT [1.0,1.0,3.0] AS v)
    SELECT COSINE_DISTANCE(v,v) BETWEEN 0.0 AND 2.0 AS in_range FROM t' > "$work/out.tsv"
printf 'in_range\ntrue\n' > "$work/expected.tsv"
cmp "$work/expected.tsv" "$work/out.tsv"

# This index fits the path parser's usize only on a 64-bit host.
if [[ $(getconf LONG_BIT) == 64 ]]; then
    "$cli" --param low:INT64=-9223372036854775808 --param high:INT64=9223372036854775807 '
        WITH t AS (SELECT CAST(MAP{@low:7,@high:8} AS VARIANT) AS v)
        SELECT CAST(VARIANT_QUERY(v,"$[9223372036854775807]") AS INT64) AS last_key,
            VARIANT_QUERY(v,"$[9223372036854775808]") IS NULL AS missing_key
        FROM t' > "$work/out.tsv"
    printf 'last_key\tmissing_key\n8\ttrue\n' > "$work/expected.tsv"
    cmp "$work/expected.tsv" "$work/out.tsv"
fi

require_timing_line() {
    local prefix=$1 pattern=$2
    if [[ $(grep -Ec "$prefix" "$timing_log") != 1 || $(grep -Ec "$pattern" "$timing_log") != 1 ]]; then
        printf 'Malformed or missing GoogleSQL timing output for %s (%s)\n' "$timing_test" "$prefix" >&2
        return 1
    fi
}

if [[ ${IGATA_SQL_TIMINGS:-0} == 1 ]]; then
    echo 'GoogleSQL timings using the same generated guest and test profile'
    for timing_test in time_prepared_plans time_native_projections; do
        timing_log="$work/$timing_test.log"
        cargo "${flags[@]}" test "${cargo_args[@]}" --lib "$timing_test" -- --ignored --nocapture --test-threads=1 | tee "$timing_log"
        require_timing_line '^test result:' '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured;'
        if [[ $timing_test == time_prepared_plans ]]; then
            require_timing_line 'us SELECT l\.k FROM items l LEFT JOIN' \
                '(^|[[:space:]])[0-9]+ us SELECT l\.k FROM items l LEFT JOIN'
            require_timing_line 'us SELECT SUM\(k\) OVER' \
                '(^|[[:space:]])[0-9]+ us SELECT SUM\(k\) OVER'
        else
            for projection in bind filter includes flatten; do
                require_timing_line "projection $projection " \
                    "(^|[[:space:]])projection $projection median_ns [0-9]+ range_ns [0-9]+\.\.[0-9]+$"
            done
        fi
    done
fi

if [[ ${IGATA_SQL_PARSER_TIMINGS:-0} == 1 ]]; then
    echo 'GoogleSQL raw parser timings using the same generated guest and test profile'
    timing_test=time_raw_parser
    timing_log="$work/$timing_test.log"
    cargo "${flags[@]}" test "${cargo_args[@]}" --lib "$timing_test" -- --ignored --nocapture --test-threads=1 | tee "$timing_log"
    require_timing_line '^test result:' '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured;'
    for phase in initialization first_parse steady_parse; do
        samples=101
        if [[ $phase == steady_parse ]]; then
            samples=201
        fi
        require_timing_line "raw_parser $phase " \
            "(^|[[:space:]])raw_parser $phase samples $samples p50_ns [0-9]+ p95_ns [0-9]+ p99_ns [0-9]+$"
    done
    require_timing_line 'raw_parser steady_throughput ' \
        '(^|[[:space:]])raw_parser steady_throughput parses_per_s [0-9]+\.[0-9]{3}$'
    require_timing_line 'raw_parser steady_fuel ' \
        '(^|[[:space:]])raw_parser steady_fuel before [0-9]+ after [0-9]+$'
    read -r fuel_before fuel_after < <(sed -nE 's/.*raw_parser steady_fuel before ([0-9]+) after ([0-9]+)$/\1 \2/p' "$timing_log")
    if (( fuel_after >= fuel_before )); then
        printf 'Expected GoogleSQL fuel to decrease during the steady parser batch\n' >&2
        exit 1
    fi
fi
