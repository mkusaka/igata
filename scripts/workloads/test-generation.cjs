const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const { join } = require('node:path');
const { splitReports } = require('./check-generation.cjs');

const names = ['mpy', 'qjs', 'graphviz', 'sqlite3', 'lua'];
const pairs = () => names.flatMap(workload => ['entry-filtered', 'full-module'].map(scope => ({
    workload, scope, arch: 'x86_64', os: 'Linux',
    compile_args: scope === 'entry-filtered' ? ['--entry', 'f'] : [],
    input_wasm_bytes: 1000000,
    input_wasm_sha256: 'a'.repeat(64),
    generated_rs_bytes: 12345678,
    rust_bytes_per_wasm_byte: 12.346,
    generate: {
        ms: 123.457,
        wasm_mb_per_s: 8.1,
        peak_kib: 10001,
        peak_rss_per_wasm_byte: 10.241,
    },
})));

const output = splitReports(pairs().reverse());
assert.deepEqual(output, splitReports(pairs()));
assert.deepEqual(output, splitReports(names.flatMap((_, i) => pairs().slice(i * 2, i * 2 + 2).reverse())));
assert.equal(output.length, 2);
for (const [suffix, rows] of output) {
    assert.equal(rows.length, names.length);
    for (const [i, line] of rows.entries()) {
        const row = JSON.parse(line);
        assert.equal(row.workload, names[i]);
        assert.equal('scope' in row, false);
        assert.equal(row.compile_args.includes('--entry'), suffix === '');
    }
}

// The rounded ms and MB/s come from 123456789 ns, so recomputing one
// directly from the other would incorrectly reject this report.
for (const change of [
    r => { delete r.generate; },
    r => { delete r.generated_rs_bytes; },
    r => { r.generated_rs_bytes = -1; },
    r => { r.rust_bytes_per_wasm_byte = 12.345; },
    r => { r.generate.ms = '123.457'; },
    r => { r.generate.ms = -1; },
    r => { r.generate.peak_kib = 10001.5; },
    r => { r.generate.peak_rss_per_wasm_byte = 10.242; },
    r => { r.generate.wasm_mb_per_s = 8.101; },
    r => { r.generate.wasm_mb_per_s = Infinity; },
    r => { r.arch = 'aarch64'; },
    r => { delete r.os; },
    r => { r.input_wasm_sha256 = 'b'.repeat(64); },
]) {
    for (const index of [8, 9]) {
        const rows = pairs();
        change(rows[index]);
        assert.throws(() => splitReports(rows), /lua:/);
    }
}
const missingEntry = pairs();
missingEntry[0].compile_args = ['--entry', '--split'];
assert.throws(() => splitReports(missingEntry), /invalid entry name/);

// Test the shell producer without downloading a guest, building the compiler,
// or relying on timings. File paths with spaces and non-entry options survive.
function invokePair(order, args, fail = false) {
    return spawnSync('bash', ['-c', `
set -euo pipefail
source "$1"
order=$2
fail=$3
shift 3
measure_generation() {
    printf '%s\\t' "$@"
    printf '\\n'
    if [[ $fail == yes ]]; then return 42; fi
}
measure_generation_pair "$order" 'guest' 'compiler path' 'input path' 'output path' "$@"
`, '_', join(__dirname, 'generation-pair.sh'), order, fail ? 'yes' : 'no', ...args], { encoding: 'utf8' });
}
const extraArgs = ['--split-crates', '12', '--entry', 'a', '--jobs', '2', '--entry', 'b'];
const base = ['guest', 'compiler path', 'input path'];
const expectedFiltered = [...base, 'output path', ...extraArgs];
const expectedFull = [...base, 'output path-full', '--split-crates', '12', '--jobs', '2'];
function calls(result) {
    return result.stdout.trimEnd().split('\n').map(line => line.trimEnd().split('\t'));
}
for (const [order, expected] of [['filtered-first', [expectedFiltered, expectedFull]], ['full-first', [expectedFull, expectedFiltered]]]) {
    const result = invokePair(order, extraArgs);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(calls(result), expected);
    const failed = invokePair(order, extraArgs, true);
    assert.equal(failed.status, 42);
    assert.deepEqual(calls(failed), [expected[0]]);
}
for (const [order, args] of [['bad-order', extraArgs], ['full-first', ['--entry']], ['filtered-first', ['--entry', '--jobs']], ['filtered-first', ['--jobs', '2']]]) {
    const result = invokePair(order, args);
    assert.equal(result.status, 2);
    assert.equal(result.stdout, '');
}
// An explicit order is only valid in paired mode. Preflight rejection must
// occur before using the compiler or acquiring any external fixtures.
for (const [generation, order] of [['paired', 'bad-order'], ['1', 'full-first'], ['paired', '']]) {
    const result = spawnSync('bash', [join(__dirname, '..', 'workloads.sh'), 'large'], {
        encoding: 'utf8', env: { ...process.env, IGATA_BIN: '/invalid/compiler', IGATA_WORKLOAD_GENERATION: generation, IGATA_WORKLOAD_GENERATION_ORDER: order },
    });
    assert.equal(result.status, 2, result.stderr);
    assert.equal(result.stdout, '');
}
