const assert = require('node:assert/strict');
const { TextDecoder } = require('node:util');

// Inspect only the binary metadata needed by the reference observer.
// The real WebAssembly engine still validates and instantiates the module.
// Avoid compiling a second copy of the large module merely to list imports.
function scanSection(bytes, target, visit) {
    assert.ok(bytes instanceof Uint8Array);
    assert.deepEqual([...bytes.subarray(0, 8)], [0, 97, 115, 109, 1, 0, 0, 0]);
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    let pos = 8;
    function byte(limit) {
        assert.ok(pos < limit, 'Truncated Wasm byte');
        return bytes[pos++];
    }
    function u32(limit) {
        let n = 0;
        for (let shift = 0; shift <= 28; shift += 7) {
            assert.ok(pos < limit, 'Truncated Wasm integer');
            const next = bytes[pos++];
            if (shift === 28) assert.ok(next <= 15, 'Wasm integer exceeds u32');
            n += (next & 127) * 2 ** shift;
            if (!(next & 128)) return n;
        }
        throw new Error('Wasm integer exceeds u32');
    }
    function string(limit) {
        const length = u32(limit);
        assert.ok(length <= limit - pos, 'Truncated Wasm name');
        const name = decoder.decode(bytes.subarray(pos, pos + length));
        pos += length;
        return name;
    }
    let found = false;
    while (pos < bytes.length) {
        const id = bytes[pos++];
        const size = u32(bytes.length);
        const end = pos + size;
        assert.ok(end <= bytes.length, 'Truncated Wasm section');
        if (id !== target) {
            pos = end;
            continue;
        }
        assert.ok(!found, 'Duplicate Wasm metadata section');
        found = true;
        const count = u32(end);
        visit(count, () => byte(end), () => u32(end), () => string(end));
        assert.equal(pos, end, 'Trailing Wasm metadata bytes');
    }
}

// Recover original function indices, which Module.exports does not expose.
function forEachFunctionExport(bytes, visit) {
    scanSection(bytes, 7, (count, byte, u32, string) => {
        const names = new Set();
        for (let i = 0; i < count; i++) {
            const name = string();
            assert.ok(!names.has(name), 'Duplicate Wasm export name');
            names.add(name);
            const kind = byte();
            assert.ok(kind <= 4, 'Unknown Wasm export kind');
            const index = u32();
            if (kind === 0) visit(name, index);
        }
    });
}

// This import inventory intentionally supports only the pinned MVP's
// core encodings. It is checked against the instantiated engine's
// Module.imports result. Unknown encodings are errors, not skipped bytes.
function moduleImports(bytes) {
    const imports = [];
    scanSection(bytes, 2, (count, byte, u32, string) => {
        function limits() {
            const flags = u32();
            assert.ok(flags <= 1, 'Unsupported reference import limits');
            u32();
            if (flags === 1) u32();
        }
        for (let i = 0; i < count; i++) {
            const module = string();
            const name = string();
            let kind;
            switch (byte()) {
                case 0:
                    kind = 'function';
                    u32();
                    break;
                case 1:
                    kind = 'table';
                    assert.equal(byte(), 0x70, 'Unsupported reference table type');
                    limits();
                    break;
                case 2:
                    kind = 'memory';
                    limits();
                    break;
                case 3:
                    kind = 'global';
                    assert.ok([0x7f, 0x7e, 0x7d, 0x7c].includes(byte()), 'Unsupported reference global type');
                    assert.ok(byte() <= 1, 'Invalid reference global mutability');
                    break;
                default:
                    throw new Error('Unsupported reference import kind');
            }
            imports.push({ module, name, kind });
        }
    });
    return imports;
}

function functionExports(bytes) {
    const exports = new Map();
    forEachFunctionExport(bytes, (name, index) => exports.set(name, index));
    return exports;
}

function captureAppendedSlots(bytes, instanceExports, table, initialLength, gotFunctions) {
    const length = table.length;
    assert.ok(Number.isSafeInteger(initialLength) && initialLength >= 0 && initialLength <= length);
    const bySlot = new Map();
    const names = new Set();
    for (const [name, slot] of gotFunctions) {
        assert.equal(typeof name, 'string');
        assert.ok(!names.has(name), 'Duplicate GOT function name');
        names.add(name);
        assert.ok(Number.isSafeInteger(slot) && slot >= 0 && slot < length, 'GOT slot outside table');
        if (!bySlot.has(slot)) bySlot.set(slot, []);
        bySlot.get(slot).push(name);
    }
    for (const linked of bySlot.values()) linked.sort();

    const slots = [];
    const guest = new Map();
    let nulls = 0;
    for (let slot = 0; slot < length; slot++) {
        // Active element segments in the initial table are already part
        // of the module. Only record their entries if GOT references them.
        const got = bySlot.get(slot) ?? [];
        if (slot < initialLength && !got.length) continue;
        const fn = table.get(slot);
        if (fn === null) {
            assert.equal(got.length, 0, 'GOT refers to an empty function slot');
            nulls++;
            continue;
        }
        assert.equal(typeof fn, 'function', 'Expected a function table');
        slots.push({ slot, got, fn });
        guest.set(fn, undefined);
    }
    // Scan exported names once, retaining only the identities present
    // in the linked slots. The binary can export many more functions
    // than the loader actually put into its new table entries.
    forEachFunctionExport(bytes, (name, index) => {
        const fn = instanceExports[name];
        assert.equal(typeof fn, 'function', 'Missing function export');
        if (!guest.has(fn)) return;
        const previous = guest.get(fn);
        if (previous === undefined) {
            guest.set(fn, { index, name });
        } else if (previous && previous.index !== index) {
            // Identity cannot distinguish distinct Wasm indices.
            guest.set(fn, null);
        }
    });

    const entries = [];
    const existingGot = [];
    for (const { slot, got, fn } of slots) {
        const match = guest.get(fn);
        let entry;
        if (match) {
            entry = { slot, kind: 'guest', index: match.index, name: match.name, got };
        } else if (match === null) {
            entry = { slot, kind: 'ambiguous', got };
        } else if (got.length) {
            // GOT-labelled but not identified by a raw guest export identity.
            // Do not infer its origin, signature or behavior from a name.
            entry = { slot, kind: 'got', got };
        } else {
            entry = { slot, kind: 'unknown', got };
        }
        (slot < initialLength ? existingGot : entries).push(entry);
    }
    assert.equal(entries.length + nulls, length - initialLength);
    return { initialLength, length, nulls, entries, existingGot };
}

module.exports = { functionExports, moduleImports, captureAppendedSlots };
