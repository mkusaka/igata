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
"${IGATA_BIN:-target/debug/igata}" compile "$work/googlesql.wasm" -o "$out/guest" --split-crates 256 --split 24 --jobs 2 \
    --entry _initialize --entry wasm_init --entry wasm_alloc --entry wasm_free \
    --entry w_0_0 --entry w_615_7 --entry w_1247_17 --entry w_1570_158 --entry w_1570_140 \
    --entry w_1570_137 --entry w_1570_155 --entry w_1570_121 --entry w_1570_118 \
    --entry w_0_2 --entry w_611_0 --entry w_611_87 --entry w_615_9 --entry w_615_12 --entry w_1293_23 \
    --entry w_1482_0 --entry w_1482_129 --entry w_1561_0 --entry w_1561_69 \
    --entry w_1482_3 --entry w_1482_79 --entry w_1561_34 --entry w_1485_0 --entry w_1520_0 --entry w_1520_4 --entry w_1520_30 \
    --entry w_1335_13 --entry w_1335_17 --entry w_1307_8 --entry w_1307_6 --entry w_915_8 --entry w_1375_13 \
    --entry w_1421_12 --entry w_1421_40 --entry w_1333_9 --entry w_1333_13 --entry w_929_8 --entry w_929_10 \
    --entry w_1087_8 --entry w_1087_10 --entry w_925_6 --entry w_1102_22 --entry w_1102_12 --entry w_700_31 \
    --entry w_802_22 --entry w_802_14 --entry w_802_34 --entry w_1295_8 --entry w_797_28 --entry w_797_30 --entry w_797_34 \
    --entry w_1245_8 --entry w_1245_10 --entry w_1245_14 --entry w_1305_9 --entry w_1305_13 \
    --entry w_1303_12 --entry w_1303_14 --entry w_1303_18 --entry w_1243_13 --entry w_1243_15 --entry w_1243_17 --entry w_1243_29 \
    --entry w_1075_10 --entry w_1102_20 --entry w_1295_16 --entry w_1385_12 --entry w_1385_18 --entry w_1387_13 \
    --entry w_1387_19 --entry w_1413_16 --entry w_1413_34 --entry w_1413_35 --entry w_1457_13 --entry w_1457_15 \
    --entry w_1463_8 --entry w_1465_11 --entry w_1465_20 --entry w_1559_96 --entry w_797_22 \
    --entry w_802_30 --entry w_905_20 --entry w_905_8 \
    --entry w_1449_11 --entry w_1449_20 --entry w_1449_9 --entry w_1450_9 --entry w_1453_16 --entry w_1455_22 \
    --entry w_1570_123 --entry w_1570_128 --entry w_611_47 --entry w_742_6 --entry w_865_12 --entry w_867_15 \
    --entry w_867_17 --entry w_867_9 --entry w_869_13 --entry w_869_9 \
    --entry w_1311_11 --entry w_1311_7 --entry w_611_21 --entry w_611_22 --entry w_611_3 --entry w_611_4 \
    --entry w_611_77 \
    --entry w_1561_12 --entry w_1570_124 --entry w_1570_147 --entry w_885_11 --entry w_885_15 --entry w_885_20 \
    --entry w_885_24 --entry w_885_26 --entry w_885_28 --entry w_922_6 \
    --entry w_1125_12 --entry w_1125_8 --entry w_1263_9 --entry w_1343_10 --entry w_1343_12 --entry w_1343_14 \
    --entry w_1343_16 --entry w_1528_17 --entry w_1559_13 --entry w_1561_35 --entry w_1570_130 --entry w_1570_157 \
    --entry w_611_31 --entry w_885_17 \
    --entry w_1450_11 --entry w_1559_89 \
    --entry w_1215_12 --entry w_1215_8 --entry w_1217_9 --entry w_802_26 \
    --entry w_1295_10 --entry w_1570_67 \
    --entry w_1001_10 --entry w_1001_12 --entry w_1001_16 --entry w_1001_20 --entry w_1002_13 --entry w_1002_17 \
    --entry w_1002_19 --entry w_1002_23 --entry w_1002_24 --entry w_1002_26 --entry w_1002_30 --entry w_1002_32 \
    --entry w_1002_35 --entry w_1002_39 --entry w_1015_12 --entry w_1023_11 --entry w_1023_28 --entry w_1023_38 \
    --entry w_1023_42 --entry w_1023_44 --entry w_1051_11 --entry w_1051_17 --entry w_1051_6 --entry w_1051_8 \
    --entry w_1237_13 --entry w_1241_100 --entry w_1241_102 --entry w_1241_18 --entry w_1241_28 --entry w_1241_32 \
    --entry w_1241_36 --entry w_1241_49 --entry w_1241_51 --entry w_1241_52 --entry w_1241_77 --entry w_1241_79 \
    --entry w_1425_14 --entry w_1425_16 --entry w_1441_38 --entry w_1441_40 --entry w_1447_14 --entry w_1447_20 \
    --entry w_1447_42 --entry w_1447_56 --entry w_1447_58 --entry w_1447_66 --entry w_1447_70 --entry w_1559_1 \
    --entry w_651_14 --entry w_742_20 --entry w_915_9 --entry w_920_13 --entry w_920_15 --entry w_920_17 \
    --entry w_920_19 --entry w_920_33 --entry w_920_9 --entry w_993_11 --entry w_993_6 --entry w_993_8 \
    --entry w_996_11 --entry w_996_15 --entry w_996_19 --entry w_996_23 \
    --entry w_1033_5 --entry w_1033_7 --entry w_1283_14 --entry w_1283_16 --entry w_1283_31 --entry w_1283_33 \
    --entry w_1285_12 --entry w_1285_16 --entry w_1285_18 --entry w_1285_20 --entry w_1285_35 --entry w_1285_8 \
    --entry w_1349_5 --entry w_1349_7 --entry w_1349_9 --entry w_1353_7 --entry w_785_10 --entry w_785_8 \
    --entry w_815_5 --entry w_815_7 --entry w_825_14 --entry w_825_16 --entry w_825_17 --entry w_847_10 \
    --entry w_847_14 --entry w_847_17 \
    --entry w_1566_6 \
    --entry w_827_8 --entry w_916_11 --entry w_916_15 --entry w_916_19 --entry w_916_21 --entry w_916_33 \
    --entry w_918_8 \
    --entry w_1361_12 --entry w_1361_18 --entry w_1361_8 \
    --entry w_1035_5 --entry w_1035_7 --entry w_1043_5 --entry w_1097_12 --entry w_1097_14 --entry w_1097_16 \
    --entry w_1097_18 --entry w_1097_25 --entry w_1097_29 --entry w_1097_33 --entry w_1097_35 --entry w_1097_57 \
    --entry w_1329_11 --entry w_1329_19 --entry w_1329_25 --entry w_1329_37 --entry w_789_10 --entry w_789_8 \
    --entry w_909_11 --entry w_909_13 --entry w_909_17 --entry w_909_9 --entry w_920_11 \
    --entry w_1115_10 --entry w_1115_12 --entry w_1115_22 --entry w_1115_8 \
    --entry w_0_10 --entry w_1482_8 --entry w_1489_0 --entry w_1570_22 --entry w_188_0 --entry w_188_1 \
    --entry w_323_1 --entry w_330_0 --entry w_330_1 --entry w_330_2 --entry w_330_3 --entry w_363_1 \
    --entry w_363_2 --entry w_380_19 --entry w_380_26 --entry w_380_32 --entry w_380_7 --entry w_380_8 \
    --entry w_492_0 --entry w_514_0 --entry w_514_1 --entry w_529_2 --entry w_562_0 --entry w_585_0 \
    --entry w_585_1 --entry w_585_2 --entry w_589_0 --entry w_663_5 --entry w_68_0 --entry w_68_1 \
    --entry w_74_0 --entry w_74_2 --entry w_74_3 --entry w_758_4 --entry w_759_13 --entry w_759_8 \
    --entry w_75_0 --entry w_765_11 --entry w_766_5 --entry w_88_2 --entry w_941_5 \
    --entry w_1023_9 --entry w_1441_12 --entry w_1441_16 --entry w_1441_18 --entry w_1441_42 --entry w_1441_46 \
    --entry w_1442_15 --entry w_1442_17 --entry w_1442_18 --entry w_1447_12 \
    --entry w_887_11 \
    --entry w_1415_7 --entry w_192_0 --entry w_194_0 --entry w_194_1 --entry w_194_2 --entry w_195_0 \
    --entry w_196_0 --entry w_196_1 --entry w_20_1 --entry w_460_1 --entry w_470_0 --entry w_578_0 \
    --entry w_586_0 --entry w_586_2 --entry w_611_5 --entry w_69_0 --entry w_69_1 --entry w_94_0 \
    --entry w_94_1 --entry w_94_2 \
    --entry w_212_0 --entry w_212_1 --entry w_915_13 \
    --entry w_354_0 \
    --entry w_1339_12 --entry w_1339_20 --entry w_1339_8 --entry w_799_11 --entry w_799_9 \
    --entry w_1037_11 --entry w_1037_14 --entry w_1037_27 --entry w_1037_9 --entry w_1482_12 --entry w_700_1 \
    --entry w_881_7 --entry w_961_11 --entry w_961_15 --entry w_961_26 --entry w_961_30 --entry w_961_32 \
    --entry w_961_34 --entry w_961_39 --entry w_961_64 \
    --entry w_1325_10 --entry w_1325_12 --entry w_1325_6 --entry w_1327_12 --entry w_1327_14 --entry w_1327_18 \
    --entry w_1327_22 --entry w_1327_26 --entry w_1327_32 --entry w_1431_9 --entry w_1433_12 --entry w_1433_14 \
    --entry w_1433_16 --entry w_1433_18 --entry w_1433_25 --entry w_1433_41 --entry w_1433_45 --entry w_742_9 \
    --entry w_797_14 \
    --entry w_1099_11 --entry w_1099_22 --entry w_1099_28 --entry w_1102_24 --entry w_1233_10 --entry w_1233_14 \
    --entry w_1570_119 \
    --entry w_1570_117 --entry w_1570_150 --entry w_653_37 --entry w_756_36 \
    --entry w_1117_10 --entry w_1117_8 --entry w_1570_144 \
    --entry w_1570_108 --entry w_1570_109 --entry w_1570_113 \
    --entry w_137_11 --entry w_137_3 --entry w_137_6 --entry w_137_7 --entry w_137_8 --entry w_137_9 \
    --entry w_146_3 --entry w_146_4 --entry w_181_3 --entry w_181_4 --entry w_181_5 --entry w_223_12 \
    --entry w_223_4 --entry w_223_6 --entry w_223_7 --entry w_92_1 \
    --entry w_1057_6 --entry w_1057_9 --entry w_1099_13 --entry w_1099_54 --entry w_1345_7 --entry w_1417_12 \
    --entry w_1417_16 --entry w_1417_35 --entry w_1476_0 --entry w_1482_84 --entry w_1551_15 --entry w_999_11 \
    --entry w_999_17 --entry w_999_24 --entry w_999_29 --entry w_999_33 --entry w_999_37 \
    --entry w_701_48 --entry w_702_16 --entry w_708_38 \
    --entry w_1005_17 --entry w_1005_19 --entry w_1005_23 --entry w_1005_27 --entry w_1005_29 \
    --entry w_1243_11 \
    --entry w_1299_11 --entry w_1299_13 --entry w_1299_17 --entry w_1299_32 --entry w_1299_34 --entry w_1299_38 \
    --entry w_1373_11 --entry w_1373_15 --entry w_1373_24 --entry w_1373_33 --entry w_1373_35 --entry w_1373_37 \
    --entry w_1373_9 \
    --entry w_1566_16 \
    --entry w_1520_29 \
    --entry w_221_0 --entry w_221_7 --entry w_377_0 --entry w_377_1 --entry w_399_3 \
    --entry w_399_6 --entry w_701_39 --entry w_701_54 --entry w_961_19 --entry w_961_28 --entry w_961_48 \
    --entry w_1482_115 --entry w_700_57 --entry w_708_8 \
    --entry w_1255_9 --entry w_1256_16 --entry w_1256_8 --entry w_1559_10 --entry w_1559_7 --entry w_1561_24 \
    --entry w_1561_31 --entry w_1570_102 --entry w_1570_127 --entry w_1570_138 --entry w_1570_154 --entry w_1572_0 \
    --entry w_1572_108 --entry w_1572_109 --entry w_1572_11 --entry w_1572_12 --entry w_1572_13 --entry w_1572_14 \
    --entry w_1572_158 --entry w_1572_159 --entry w_1572_160 --entry w_1572_183 --entry w_1572_2 --entry w_1572_48 \
    --entry w_1572_49 --entry w_1572_50 --entry w_1572_86 --entry w_1572_87 --entry w_1572_88 --entry w_1572_89 \
    --entry w_1573_12 --entry w_1573_13 --entry w_1575_10 --entry w_1575_15 --entry w_1576_12 --entry w_1576_13 \
    --entry w_1577_14 --entry w_1577_25 --entry w_1578_12 --entry w_1578_21 --entry w_1579_12 --entry w_1579_13 \
    --entry w_737_15 --entry w_737_16 --entry w_737_17 --entry w_737_18 --entry w_746_12 --entry w_746_14 \
    --entry w_780_7 \
    --entry w_1119_10 --entry w_1119_12 --entry w_1119_14 --entry w_1569_7 --entry w_1570_161 --entry w_1572_182 \
    --entry w_5_38 \
    --entry w_1570_132 --entry w_1570_136 --entry w_1570_159 --entry w_1570_160 --entry w_1572_164 --entry w_1572_165 \
    --entry w_1572_52 --entry w_1572_85 \
    --entry w_1265_5 --entry w_1271_11 --entry w_1271_13 --entry w_1273_10 --entry w_1273_14 --entry w_1273_23 \
    --entry w_1273_8 --entry w_1275_5 --entry w_1277_12 --entry w_1277_14 --entry w_1277_18 --entry w_1277_20 \
    --entry w_1277_22 --entry w_1277_24 --entry w_1277_26 --entry w_1277_32 --entry w_1277_36 --entry w_1277_37 \
    --entry w_1277_38 --entry w_1277_40 --entry w_1279_12 --entry w_1279_8 --entry w_1281_15 --entry w_1281_9 \
    --entry w_1301_10 --entry w_1301_21 \
    --entry w_10_16 --entry w_1259_9 --entry w_1260_10 --entry w_1260_8 --entry w_1482_101 --entry w_1559_9 \
    --entry w_1_24 --entry w_2_0 --entry w_2_4 --entry w_5_22 --entry w_778_20 --entry w_7_0 \
    --entry w_1559_3 --entry w_3_15 --entry w_3_16 --entry w_4_4 --entry w_4_5 --entry w_681_18 \
    --entry w_905_12 --entry w_905_29 \
    --entry w_1083_11 --entry w_1083_9 --entry w_1084_10 --entry w_1084_6 --entry w_1121_12 --entry w_1121_8 \
    --entry w_11_5 --entry w_1355_15 --entry w_1355_9 --entry w_1356_10 --entry w_1356_16 --entry w_1356_26 \
    --entry w_1561_27 --entry w_2_21 \
    --entry w_1009_12 --entry w_1091_8 --entry w_1251_12 --entry w_1251_20 --entry w_1251_8 --entry w_1291_13 \
    --entry w_1309_13 --entry w_1403_10 --entry w_1403_8 --entry w_1407_11 --entry w_1423_10 --entry w_889_10 \
    --entry w_889_12 --entry w_889_8 \
    --entry w_1561_19 --entry w_1572_51 --entry w_2_13 --entry w_3_7 \
    --entry w_1093_11 --entry w_1093_13 --entry w_1093_9 --entry w_1459_13 --entry w_1459_9 \
    --entry w_1213_9 \
    --entry w_1482_20 \
    --entry w_1127_10 --entry w_1127_8 --entry w_611_73 \
    --entry w_1102_16 --entry w_1303_8 --entry w_1455_11 --entry w_802_18 --entry w_913_2 --entry w_913_4 \
    --entry w_1017_10 --entry w_1017_18 --entry w_1017_8 --entry w_742_4 \
    --entry w_805_11 \
    --entry w_1031_13 --entry w_1031_9 --entry w_873_13 --entry w_873_9 \
    --entry w_1119_19 --entry w_10_19 --entry w_0_5 --entry w_0_11 --entry w_765_0 --entry w_765_16 --entry w_766_6 --entry w_766_9 --entry w_380_31
mkdir "$out/src"
python3 scripts/workloads/googlesql_tz.py "$work/tzdata.whl" "$out/src"
python3 scripts/workloads/googlesql_unicode.py "$out/src"
cp scripts/workloads/googlesql_{execute,plan,values,mutation,constraints,script,nested,statistics,routines,scalars,reshape,arrays,bytes,binary_functions,decimal,decimal_math,json,temporal,procedures,format,conflict,sample,schema,template,regex,vectors,strings,interval,range,maps,map_literal,distribution,printer,unicode,proto,graph,widths,recognize,protection,dynamic,tvfs,cluster,cast,pipeline,variant,collation,threshold,privacy}.rs "$out/src/"
python3 scripts/workloads/googlesql_oracle.py > "$out/src/oracle.tsv"
cp scripts/workloads/googlesql_overloads.tsv "$out/src/overloads.tsv"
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
roxmltree = "=0.20.0"
icu_collator = "=2.1.1"
opendp = { version = "=0.15.1", default-features = false, features = ["use-openssl", "contrib"], optional = true }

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
    cargo "${flags[@]}" fetch --manifest-path "$out/Cargo.toml"
fi
cargo_args=(--offline -j"${IGATA_LARGE_JOBS:-1}" --manifest-path "$out/Cargo.toml" --target-dir "$out/target")
cargo "${flags[@]}" test "${cargo_args[@]}" --lib -- --test-threads=1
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
    if "$cli" "$@" > "$work/out.tsv" 2> "$work/err"; then
        echo "invalid CLI input unexpectedly succeeded" >&2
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
