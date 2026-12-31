// Inspect the pinned MVP input's function types and active element table
// without compiling a second native WebAssembly.Module. This is a checked
// ABI inventory, not a proof of dynamic forwarding or legalized wrappers.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { join } = require('node:path');
const { bindingMap } = require('./duckdb-link-fixture.cjs');
const { sqlCallbacks } = require('./duckdb-sql-fixture.cjs');

class Reader {
    constructor(data) { this.data = data; this.pos = 0; }
    byte() { assert.ok(this.pos < this.data.length, 'Unexpected EOF'); return this.data[this.pos++]; }
    take(n) {
        assert.ok(Number.isSafeInteger(n) && n >= 0 && n <= this.data.length - this.pos, 'Invalid section length');
        const start = this.pos; this.pos += n; return this.data.subarray(start, this.pos);
    }
    u32() {
        let result = 0;
        for (let i = 0; i < 5; i++) {
            const byte = this.byte();
            result += (byte & 127) * 2 ** (i * 7);
            if (!(byte & 128)) { assert.ok(result <= 0xffffffff); return result; }
        }
        throw new Error('Invalid u32');
    }
    name() { return new TextDecoder('utf-8', { fatal: true }).decode(this.take(this.u32())); }
    vector(read) { const n = this.u32(); assert.ok(n <= this.data.length - this.pos); return Array.from({ length: n }, read); }
    done() { assert.equal(this.pos, this.data.length, 'Trailing section bytes'); }
}
const limits = r => { const flags = r.u32(); assert.ok(flags === 0 || flags === 1); r.u32(); if (flags) r.u32(); };

function inventory(wasm, tableBase, initialLength) {
    const reader = new Reader(wasm);
    assert.deepEqual([...reader.take(8)], [0, 97, 115, 109, 1, 0, 0, 0]);
    const sections = new Map();
    while (reader.pos < wasm.length) {
        const id = reader.byte(), bytes = reader.take(reader.u32());
        if ([1, 2, 3, 9].includes(id)) { assert.ok(!sections.has(id)); sections.set(id, bytes); }
    }
    function section(id) { assert.ok(sections.has(id), 'Missing pinned section'); return new Reader(sections.get(id)); }
    const types = section(1);
    const signatures = types.vector(() => {
        assert.equal(types.byte(), 0x60);
        return [Array.from(types.take(types.u32())), Array.from(types.take(types.u32()))];
    });
    types.done();
    const imports = section(2), functionTypes = [], globals = [];
    imports.vector(() => {
        const module = imports.name(), name = imports.name();
        switch (imports.byte()) {
            case 0: functionTypes.push(imports.u32()); break;
            case 1: assert.equal(imports.byte(), 0x70); limits(imports); break;
            case 2: limits(imports); break;
            case 3: globals.push([module, name]); imports.take(2); break;
            default: throw new Error('Unexpected pinned import kind');
        }
    });
    imports.done();
    const funcs = section(3); functionTypes.push(...funcs.vector(() => funcs.u32())); funcs.done();
    assert.ok(functionTypes.every(i => i < signatures.length));
    const elements = section(9);
    assert.equal(elements.u32(), 1, 'Expected one pinned active element segment');
    assert.equal(elements.u32(), 0, 'Unexpected element encoding');
    assert.equal(elements.byte(), 0x23, 'Expected imported table base');
    assert.deepEqual(globals[elements.u32()], ['env', '__table_base']);
    assert.equal(elements.byte(), 0x0b);
    const members = elements.vector(() => elements.u32()); elements.done();
    assert.equal(tableBase + members.length, initialLength);
    const slots = new Map(members.map((f, n) => {
        assert.ok(f < functionTypes.length);
        return [n + tableBase, signatures[functionTypes[f]]];
    }));
    return { slots, typeCount: signatures.length, functionCount: functionTypes.length };
}

const scalar = { i: 0x7f, j: 0x7e, f: 0x7d, d: 0x7c };
function checkObserved(slots, report, callbacks, initialLength) {
    const callbackSlots = new Map(callbacks.map(([slot, , wrapper]) => [slot, wrapper]));
    return report.map(({ phase, calls }) => {
        let scalarCalls = 0, legalizedCalls = 0, callbackCalls = 0;
        for (const { name, slot, count } of calls) {
            assert.ok(Number.isSafeInteger(slot) && slot >= 0 && Number.isSafeInteger(count) && count > 0);
            assert.match(name, /^invoke_[vifdj][ifdj]*$/);
            if (slot >= initialLength) {
                assert.equal(callbackSlots.get(slot), name, 'Unknown or mistyped appended callback');
                callbackCalls += count;
                continue;
            }
            const suffix = name.slice(7);
            const expected = [Array.from(suffix.slice(1), ch => scalar[ch]), suffix[0] === 'v' ? [] : [scalar[suffix[0]]]];
            assert.deepEqual(slots.get(slot), expected, `Original Wasm type mismatch at slot ${slot} for ${name}`);
            if (suffix.includes('j')) legalizedCalls += count;
            else scalarCalls += count;
        }
        return { phase, scalarCalls, legalizedCalls, callbackCalls };
    });
}

module.exports = { inventory, checkObserved };
if (require.main === module) {
    const [archivePath, dir, ...extra] = process.argv.slice(2);
    assert.ok(archivePath && dir && !extra.length, 'Usage: duckdb-table-signatures.cjs ARCHIVE CAPTURE_DIR');
    const archive = readFileSync(archivePath);
    assert.equal(createHash('sha512').update(archive).digest('base64'), 'IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg==');
    const wasm = execFileSync('tar', ['-xzOf', '-', 'package/dist/duckdb-mvp.wasm'], { input: archive, maxBuffer: 64 * 1024 * 1024 });
    const read = name => JSON.parse(readFileSync(join(dir, name), 'utf8'));
    const manifest = read('table.json'), report = read('invoke-slots.json');
    const callbacks = sqlCallbacks(read('got-slots.json'), report, manifest.initialLength, manifest.length);
    const linked = bindingMap(readFileSync(join(dir, 'linked.tsv'), 'utf8'));
    const got = inventory(wasm, linked.get('global\tenv\t__table_base'), manifest.initialLength);
    assert.equal(got.typeCount, 662);
    assert.equal(got.functionCount, 62675);
    console.log(JSON.stringify({ typeCount: got.typeCount, functionCount: got.functionCount, initialSlots: got.slots.size, phases: checkObserved(got.slots, report, callbacks, manifest.initialLength) }));
}
