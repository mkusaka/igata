const assert = require('node:assert/strict');
const { test } = require('node:test');
const { checkObserved } = require('./duckdb-table-signatures.cjs');

test('check initial scalar and legalized Wasm target signatures separately', () => {
    const slots = new Map([[1, [[0x7f], [0x7f]]], [2, [[0x7e], [0x7e]]]]);
    const callbacks = [[3, 'host', 'invoke_i']];
    const report = [{ phase: 'connect', calls: [
        { name: 'invoke_ii', slot: 1, count: 2 },
        { name: 'invoke_jj', slot: 2, count: 4 },
        { name: 'invoke_i', slot: 3, count: 1 },
    ] }];
    assert.deepEqual(checkObserved(slots, report, callbacks, 3), [{ phase: 'connect', scalarCalls: 2, legalizedCalls: 4, callbackCalls: 1 }]);
    for (const change of [
        r => { r[0].calls[0].name = 'invoke_i'; },
        r => { r[0].calls[1].name = 'invoke_ii'; },
        r => { r[0].calls[0].slot = 0; },
        r => { r[0].calls[2].slot = 4; },
    ]) {
        const bad = structuredClone(report); change(bad);
        assert.throws(() => checkObserved(slots, bad, callbacks, 3));
    }
});
