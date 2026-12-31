const assert = require('node:assert/strict');
const { test } = require('node:test');
const { createContext, runInContext } = require('node:vm');
const { functionExports, moduleImports, captureAppendedSlots } = require('./duckdb-table-map.cjs');

const name = value => {
    const b = Buffer.from(value);
    assert.ok(b.length < 128);
    return [b.length, ...b];
};
const section = (id, body) => {
    assert.ok(body.length < 128);
    return [id, body.length, ...body];
};
const magic = [0, 97, 115, 109, 1, 0, 0, 0];
function binary(exports) {
    return Uint8Array.from([
        ...magic,
        ...section(1, [1, 0x60, 0, 1, 0x7f]),
        ...section(3, [2, 0, 0]),
        ...section(7, [exports.length, ...exports.flatMap(([n, i]) => [...name(n), 0, i])]),
        ...section(10, [2, 4, 0, 0x41, 42, 0x0b, 4, 0, 0x41, 17, 0x0b]),
    ]);
}

test('read original function indices and reject invalid export sections', () => {
    const bytes = binary([['forty_two', 0], ['alias', 0], ['seventeen', 1]]);
    assert.deepEqual([...functionExports(bytes)], [['forty_two', 0], ['alias', 0], ['seventeen', 1]]);
    assert.throws(() => functionExports(bytes.subarray(0, bytes.length - 1)), /Truncated Wasm section/);
    assert.throws(() => functionExports(binary([['same', 0], ['same', 1]])), /Duplicate Wasm export name/);
    assert.throws(() => functionExports(Uint8Array.from([...magic, 7, 5, 128, 128, 128, 128, 16])), /exceeds u32/);
});

test('map appended guest aliases, distinct host callbacks and unknown slots', () => {
    const bytes = binary([['forty_two', 0], ['alias', 0], ['seventeen', 1]]);
    const { exports } = new WebAssembly.Instance(new WebAssembly.Module(bytes));
    const outside = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
    const table = new WebAssembly.Table({ element: 'anyfunc', initial: 2 });
    table.set(1, exports.seventeen);
    table.grow(5);
    table.set(2, exports.alias);
    table.set(3, outside.seventeen);
    table.set(5, outside.forty_two);
    table.set(6, exports.seventeen);
    const manifest = captureAppendedSlots(bytes, exports, table, 2, [
        ['existing', 1], ['host_b', 3], ['host_a', 3], ['guest_alias', 6],
    ]);
    assert.deepEqual(manifest, {
        initialLength: 2, length: 7, nulls: 1,
        existingGot: [{ slot: 1, kind: 'guest', index: 1, name: 'seventeen', got: ['existing'] }],
        entries: [
            { slot: 2, kind: 'guest', index: 0, name: 'forty_two', got: [] },
            { slot: 3, kind: 'got', got: ['host_a', 'host_b'] },
            { slot: 5, kind: 'unknown', got: [] },
            { slot: 6, kind: 'guest', index: 1, name: 'seventeen', got: ['guest_alias'] },
        ],
    });
    assert.throws(() => captureAppendedSlots(bytes, exports, table, 2, [['bad', 4]]), /empty function slot/);
    assert.throws(() => captureAppendedSlots(bytes, exports, table, 2, [['bad', 7]]), /outside table/);
    assert.throws(() => captureAppendedSlots(bytes, exports, table, 2, [['same', 1], ['same', 2]]), /Duplicate GOT/);
});

test('do not guess a function index when identity is ambiguous', () => {
    const bytes = binary([['first', 0], ['second', 1]]);
    const { exports } = new WebAssembly.Instance(new WebAssembly.Module(bytes));
    const table = new WebAssembly.Table({ element: 'anyfunc', initial: 1 });
    table.set(0, exports.first);
    const result = captureAppendedSlots(bytes, { first: exports.first, second: exports.first }, table, 0, []);
    assert.deepEqual(result.entries, [{ slot: 0, kind: 'ambiguous', got: [] }]);
});


test('inventory MVP import encodings without a second native module compilation', () => {
    const imports = [
        [...name('env'), ...name('func'), 0, 0],
        [...name('env'), ...name('table'), 1, 0x70, 0, 1],
        [...name('env'), ...name('memory'), 2, 1, 1, 2],
        [...name('GOT.func'), ...name('global'), 3, 0x7f, 1],
    ];
    const bytes = Uint8Array.from([
        ...magic, ...section(1, [1, 0x60, 0, 1, 0x7f]),
        ...section(2, [imports.length, ...imports.flat()]),
    ]);
    assert.deepEqual(moduleImports(bytes), WebAssembly.Module.imports(new WebAssembly.Module(bytes)));
    const unsupported = Uint8Array.from([
        ...magic, ...section(2, [1, ...name('env'), ...name('mem'), 2, 2, 0]),
    ]);
    assert.throws(() => moduleImports(unsupported), /Unsupported reference import limits/);
});


test('map native table identities in the separate worker realm', () => {
    const bytes = binary([['first', 0], ['alias', 0], ['second', 1]]);
    const wasm = runInContext('WebAssembly', createContext({}));
    const module = new wasm.Module(bytes);
    const { exports } = new wasm.Instance(module);
    const table = new wasm.Table({ element: 'anyfunc', initial: 1 });
    table.grow(1);
    table.set(1, exports.alias);
    assert.deepEqual(Array.from(wasm.Module.imports(module), ({ module, name, kind }) => ({ module, name, kind })),
        moduleImports(bytes));
    assert.deepEqual(captureAppendedSlots(bytes, exports, table, 1, []).entries,
        [{ slot: 1, kind: 'guest', index: 0, name: 'first', got: [] }]);
});
