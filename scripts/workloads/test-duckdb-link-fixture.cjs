const assert = require('node:assert/strict');
const { test } = require('node:test');
const { bindingMap, prepareTable, constructorImports, checkConstructorSlots } = require('./duckdb-link-fixture.cjs');

function bindings() {
    const keys = [
        'table\tenv\t__indirect_function_table',
        'global\tGOT.func\tfoo',
        'global\tGOT.func\tbar',
    ];
    return [
        bindingMap(keys.map((key, i) => key + '\t' + [1, 0, 0][i]).join('\n')),
        bindingMap(keys.map((key, i) => key + '\t' + [4, 2, 2][i]).join('\n')),
    ];
}
function fixture() {
    return {
        initialLength: 1,
        length: 4,
        nulls: 1,
        existingGot: [],
        entries: [
            { slot: 1, kind: 'guest', index: 7, name: 'real', got: [] },
            { slot: 2, kind: 'got', got: ['bar', 'foo'] },
        ],
    };
}

test('validate table aliases and original export indices', () => {
    const [initial, linked] = bindings();
    const exports = new Map([['real', 7]]);
    assert.deepEqual(prepareTable(fixture(), initial, linked, exports), {
        guestSlots: [[1, 7]],
        gotSlots: [[2, 'bar', 'foo']],
    });
    for (const change of [
        m => { m.nulls = 0; },
        m => { m.entries[0].index++; },
        m => { m.entries[0].kind = 'unknown'; },
        m => { m.entries[1].slot = 1; },
        m => { m.entries[1].got.pop(); },
        m => { m.entries[1].got = ['foo', 'foo']; },
    ]) {
        const m = fixture();
        change(m);
        assert.throws(() => prepareTable(m, initial, linked, exports));
    }
});

test('reject malformed bindings and keep observed constructor calls separate', () => {
    assert.throws(() => bindingMap('global\tenv\tx\t1\nglobal\tenv\tx\t2'), /Duplicate/);
    assert.throws(() => bindingMap('global\tenv\tx\tNaN'), /Invalid/);
    assert.equal(constructorImports([{ phase: 'connect', total: 1, counts: { 'env.invoke_i': 1 } }]), null);
    assert.deepEqual(constructorImports([{ phase: 'constructors', total: 3, counts: {
        'env.invoke_i': 2,
        'env._embind_register_void': 1,
    } }]), { invokes: ['invoke_i'], hosts: [['env._embind_register_void', 1]] });
    assert.throws(() => constructorImports([{ phase: 'constructors', total: 2, counts: { 'env.invoke_i': 1 } }]), /Incorrect/);
});

test('check that observed constructor wrappers reach only original table slots', () => {
    const imports = [{ phase: 'constructors', counts: { 'env.invoke_i': 3 } }];
    const good = [{ phase: 'constructors', calls: [
        { name: 'invoke_i', slot: 1, count: 2 },
        { name: 'invoke_i', slot: 2, count: 1 },
    ] }];
    checkConstructorSlots(imports, good, 3);
    for (const change of [
        m => { m[0].calls[1].slot = 3; },
        m => { m[0].calls[1].slot = 1; },
        m => { m[0].calls[0].count = 1; },
        m => { m[0].calls[0].name = 'invoke_ii'; },
    ]) {
        const m = structuredClone(good);
        change(m);
        assert.throws(() => checkConstructorSlots(imports, m, 3));
    }
});
