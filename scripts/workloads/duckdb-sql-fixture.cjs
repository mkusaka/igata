const assert = require('node:assert/strict');
const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');

const expected = new Map([
    ['duckdb_web_fs_get_default_data_protocol', 'invoke_i'],
    ['duckdb_web_test_platform_feature', 'invoke_ii'],
]);
const integer = n => Number.isSafeInteger(n) && n >= 0;

// The two typed callbacks are admitted solely for the observed normal
// OPEN/connection path. Never infer a callback from an exported symbol name
// or assign default return values to unobserved GOT entries.
function sqlCallbacks(got, report, initial, linked) {
    assert.ok(integer(initial) && integer(linked) && initial <= linked);
    const slots = new Map();
    for (const [slot, ...names] of got) {
        assert.ok(integer(slot) && slot >= initial && slot < linked && names.length > 0);
        assert.ok(!slots.has(slot), 'Duplicate GOT slot');
        slots.set(slot, names);
    }
    const result = [], seen = new Set();
    const explicitOpen = report.some(({ phase }) => phase === "open");
    const expectedPhase = explicitOpen ? "open" : "connect";
    for (const { phase, calls } of report) {
        assert.ok(Array.isArray(calls));
        for (const { name, slot, count } of calls) {
            assert.ok(integer(slot) && slot < linked && integer(count) && count > 0);
            if (slot < initial) continue;
            const aliases = slots.get(slot);
            assert.ok(aliases && aliases.length === 1, 'Unknown or ambiguous appended callback');
            const [symbol] = aliases;
            assert.equal(phase, expectedPhase, 'Callback outside normal OPEN/connection');
            assert.equal(expected.get(symbol), name, 'Unexpected callback signature');
            assert.equal(count, explicitOpen && symbol === 'duckdb_web_test_platform_feature' ? 2 : 1, 'Unexpected appended callback count');
            assert.ok(!seen.has(symbol), 'Duplicate callback');
            seen.add(symbol);
            result.push([slot, symbol, name]);
        }
    }
    assert.equal(seen.size, expected.size, 'Missing observed callbacks');
    return result.sort((a, b) => a[0] - b[0]);
}

module.exports = { sqlCallbacks };
if (require.main === module) {
    const [dir, ...extra] = process.argv.slice(2);
    assert.ok(dir && !extra.length, 'Usage: duckdb-sql-fixture.cjs CAPTURE_DIR');
    const read = name => JSON.parse(readFileSync(join(dir, name), 'utf8'));
    const table = read('table.json');
    const rows = sqlCallbacks(read('got-slots.json'), read('invoke-slots.json'), table.initialLength, table.length);
    writeFileSync(join(dir, 'sql-callbacks.tsv'), rows.map(row => row.join('\t')).join('\n') + '\n', { flag: 'wx' });
    console.log('Typed SQL callback fixture checked', JSON.stringify(rows));
}
