const assert = require('node:assert/strict');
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
