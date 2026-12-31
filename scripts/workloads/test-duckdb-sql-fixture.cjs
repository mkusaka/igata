const assert = require('node:assert/strict');
const { test } = require('node:test');
const { sqlCallbacks } = require('./duckdb-sql-fixture.cjs');

test('admit only the two exact observed normal connection callbacks', () => {
    const got = [[2, 'duckdb_web_fs_get_default_data_protocol'], [3, 'duckdb_web_test_platform_feature']];
    const report = [{ phase: 'connect', calls: [
        { name: 'invoke_i', slot: 1, count: 100 },
        { name: 'invoke_i', slot: 2, count: 1 },
        { name: 'invoke_ii', slot: 3, count: 1 },
    ] }];
    assert.deepEqual(sqlCallbacks(got, report, 2, 4), [
        [2, 'duckdb_web_fs_get_default_data_protocol', 'invoke_i'],
        [3, 'duckdb_web_test_platform_feature', 'invoke_ii'],
    ]);
    for (const change of [
        r => { r[0].phase = 'first query'; },
        r => { r[0].calls[1].slot = 3; },
        r => { r[0].calls[1].name = 'invoke_ii'; },
        r => { r[0].calls[1].count = 2; },
        r => { r[0].calls.pop(); },
    ]) {
        const bad = structuredClone(report);
        change(bad);
        assert.throws(() => sqlCallbacks(got, bad, 2, 4));
    }
    const open = structuredClone(report);
    open[0].phase = 'open';
    open[0].calls[2].count = 2;
    assert.deepEqual(sqlCallbacks(got, open, 2, 4), sqlCallbacks(got, report, 2, 4));
    open[0].calls[2].count = 1;
    assert.throws(() => sqlCallbacks(got, open, 2, 4));
    assert.throws(() => sqlCallbacks([[2, 'other'], got[1]], report, 2, 4));
    assert.throws(() => sqlCallbacks([[2, ...got[0].slice(1), 'alias'], got[1]], report, 2, 4));
});
