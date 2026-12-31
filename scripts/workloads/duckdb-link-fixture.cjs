const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { existsSync, readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { functionExports } = require('./duckdb-table-map.cjs');

const integer = value => Number.isSafeInteger(value) && value >= 0;
function bindingMap(text) {
    const bindings = new Map();
    for (const line of text.trimEnd().split('\n')) {
        const fields = line.split('\t');
        assert.equal(fields.length, 4, 'Invalid binding record');
        const [kind, module, name, literal] = fields;
        assert.ok(['global', 'memory', 'table'].includes(kind), 'Invalid binding kind');
        assert.ok(module && name && /^\d+$/.test(literal), 'Invalid binding field');
        const value = Number(literal);
        assert.ok(integer(value), 'Invalid binding value');
        const key = [kind, module, name].join('\t');
        assert.ok(!bindings.has(key), 'Duplicate binding record');
        bindings.set(key, value);
    }
    return bindings;
}

function prepareTable(manifest, initial, linked, exports) {
    const table = 'table\tenv\t__indirect_function_table';
    const { initialLength, length, nulls, entries, existingGot } = manifest;
    assert.ok(integer(initialLength) && integer(length) && initialLength <= length);
    assert.equal(initial.get(table), initialLength, 'Initial table binding differs');
    assert.equal(linked.get(table), length, 'Linked table binding differs');
    assert.ok(integer(nulls));
    assert.ok(Array.isArray(entries) && Array.isArray(existingGot));
    assert.equal(entries.length + nulls, length - initialLength, 'Missing appended slots');
    assert.equal(initial.size, linked.size);
    assert.ok([...initial.keys()].every(key => linked.has(key)), 'Loader binding set changed');

    const got = new Map();
    for (const [key, value] of linked) {
        const prefix = 'global\tGOT.func\t';
        if (key.startsWith(prefix)) got.set(key.slice(prefix.length), value);
    }
    const guestSlots = [], gotSlots = [];
    const slots = new Set();
    function process(entries, append) {
        let previous = -1;
        for (const entry of entries) {
            const { slot, kind, index, name, got: names } = entry;
            assert.ok(integer(slot) && slot < length, 'Invalid linked slot');
            assert.equal(slot >= initialLength, append, 'Slot in wrong table region');
            assert.ok(slot > previous && !slots.has(slot), 'Duplicate or unordered linked slot');
            previous = slot;
            slots.add(slot);
            assert.ok(Array.isArray(names), 'Missing GOT alias list');
            for (const n of names) {
                assert.equal(got.get(n), slot, 'GOT alias does not match linked value');
                got.delete(n);
            }
            if (kind === 'guest') {
                assert.ok(integer(index) && exports.get(name) === index, 'Wrong original guest function index');
                if (append) guestSlots.push([slot, index]);
            } else if (kind === 'got') {
                assert.ok(names.length > 0, 'Unidentified GOT slot');
                gotSlots.push([slot, ...names]);
            } else {
                throw new Error('Cannot install unknown or ambiguous table identity');
            }
        }
    }
    process(existingGot, false);
    process(entries, true);
    assert.equal(got.size, 0, 'GOT binding missing from linked table');
    return { guestSlots, gotSlots };
}

function constructorImports(report) {
    const phase = report.filter(row => row.phase === 'constructors');
    if (phase.length === 0) return null;
    assert.equal(phase.length, 1, 'Duplicate constructor phase');
    const { total, counts } = phase[0];
    assert.ok(integer(total) && counts && typeof counts === 'object' && !Array.isArray(counts));
    const invokes = [], hosts = [];
    let sum = 0;
    for (const [name, count] of Object.entries(counts)) {
        assert.ok(integer(count) && count > 0, 'Invalid constructor call count');
        sum += count;
        if (name.startsWith('env.invoke_')) {
            const field = name.slice(4);
            assert.match(field, /^invoke_[vifdj][ifdj]*$/);
            invokes.push(field);
        } else {
            assert.match(name, /^(env|wasi_snapshot_preview1)\.[A-Za-z0-9_]+$/);
            hosts.push([name, count]);
        }
    }
    assert.equal(sum, total, 'Incorrect constructor call total');
    invokes.sort();
    hosts.sort((a, b) => a[0].localeCompare(b[0], 'en'));
    return { invokes, hosts };
}

// The constructor-only adapter deliberately leaves GOT-labelled slots
// null. Require the reference's direct invoke wrappers to target only
// the original active table, not an unimplemented appended host slot.
function checkConstructorSlots(importReport, slotReport, initialLength) {
    const imports = importReport.filter(row => row.phase === 'constructors');
    const slots = slotReport.filter(row => row.phase === 'constructors');
    assert.equal(imports.length, 1);
    assert.equal(slots.length, 1);
    assert.ok(Array.isArray(slots[0].calls));
    const expected = new Map(Object.entries(imports[0].counts)
        .filter(([key]) => key.startsWith('env.invoke_')).map(([key, count]) => [key.slice(4), count]));
    const seen = new Set();
    for (const { name, slot, count } of slots[0].calls) {
        assert.ok(integer(slot) && slot < initialLength, 'Constructor uses an appended table slot');
        assert.ok(integer(count) && count > 0 && expected.has(name));
        const key = `${name}:${slot}`;
        assert.ok(!seen.has(key), 'Duplicate constructor slot count');
        seen.add(key);
        expected.set(name, expected.get(name) - count);
    }
    assert.ok([...expected.values()].every(value => value === 0), 'Constructor slot count differs');
}

function prepare(archivePath, dir) {
    const archive = readFileSync(archivePath);
    const digest = 'IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg==';
    assert.equal(createHash('sha512').update(archive).digest('base64'), digest);
    const wasm = execFileSync('tar', ['-xzOf', '-', 'package/dist/duckdb-mvp.wasm'], {
        input: archive, maxBuffer: 64 * 1024 * 1024,
    });
    const initial = bindingMap(readFileSync(join(dir, 'loader.tsv'), 'utf8'));
    const linked = bindingMap(readFileSync(join(dir, 'linked.tsv'), 'utf8'));
    const manifest = JSON.parse(readFileSync(join(dir, 'table.json'), 'utf8'));
    assert.equal(initial.size, 287);
    const { guestSlots, gotSlots } = prepareTable(manifest, initial, linked, functionExports(wasm));
    // This is the fixture's observed pinned loader inventory. A different
    // inventory is not silently accepted as the same test input.
    assert.equal(manifest.initialLength, 42171);
    assert.equal(manifest.length, 69632);
    assert.equal(guestSlots.length, 27184);
    assert.equal(gotSlots.length, 277);
    assert.equal(manifest.nulls, 0);
    assert.equal(manifest.existingGot.length, 0);

    const outputs = [
        ['guest-slots.tsv', guestSlots.map(row => row.join('\t')).join('\n') + '\n'],
        ['got-slots.json', JSON.stringify(gotSlots) + '\n'],
    ];
    const countsFile = join(dir, 'import-calls.json');
    let init;
    if (existsSync(countsFile)) {
        const report = JSON.parse(readFileSync(countsFile, 'utf8'));
        init = constructorImports(report);
        if (init) {
            checkConstructorSlots(report, JSON.parse(readFileSync(join(dir, 'invoke-slots.json'), 'utf8')), manifest.initialLength);
            outputs.push(['ctor-invokes', init.invokes.join('\n') + '\n']);
            outputs.push(['ctor-host-calls.tsv', init.hosts.map(row => row.join('\t')).join('\n') + '\n']);
        }
    }
    // Write only after all validation, and never overwrite a previous fixture.
    for (const [name] of outputs) assert.ok(!existsSync(join(dir, name)), 'Fixture output already exists');
    for (const [name, data] of outputs) writeFileSync(join(dir, name), data, { flag: 'wx' });
    console.log('Linked fixture checked', JSON.stringify({
        guestSlots: guestSlots.length, gotSlots: gotSlots.length,
        constructorInvokes: init?.invokes.length, constructorHostImports: init?.hosts.length,
    }));
}

module.exports = { bindingMap, prepareTable, constructorImports, checkConstructorSlots };

if (require.main === module) {
    const [archive, dir, ...extra] = process.argv.slice(2);
    assert.ok(archive && dir && !extra.length, 'Usage: duckdb-link-fixture.cjs ARCHIVE CAPTURE_DIR');
    prepare(archive, dir);
}
