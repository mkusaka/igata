const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash, webcrypto } = require('node:crypto');
const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { createContext, runInContext } = require('node:vm');
const { captureAppendedSlots, moduleImports } = require('./duckdb-table-map.cjs');

// Copy the three fields into this realm before a strict comparison with
// the byte inventory. Native Module.imports otherwise returns VM-realm objects.
function engineImports(wasm, module) {
    return Array.from(wasm.Module.imports(module), ({ module, name, kind }) => ({ module, name, kind }));
}

function traceLoader(browser, bytes, output, relocations, tableOutput, linkedOutput, constructorCapture) {
    const wasm = runInContext('WebAssembly', browser);
    const declarations = moduleImports(bytes);
    const counts = new Map();
    const bindings = new Map();
    for (const { module: namespace, name, kind } of declarations) {
        const category = `${namespace} ${kind}`;
        counts.set(category, (counts.get(category) ?? 0) + 1);
        if (kind !== 'function') bindings.set(`${namespace}.${name}`, { namespace, name, kind });
    }
    console.log('Declared Wasm imports', JSON.stringify(Object.fromEntries(counts)));

    function readBinding(kind, item) {
        if (kind === 'memory') return item.buffer.byteLength / 65536;
        if (kind === 'table') return item.length;
        return item instanceof wasm.Global ? item.value : item;
    }

    function observe(imports) {
        if (imports == null) return imports;
        return new Proxy({}, {
            get(_, namespace) {
                const original = imports[namespace];
                if (original == null) return original;
                return new Proxy({}, {
                    get(_, name) {
                        const item = original[name];
                        const binding = bindings.get(`${namespace}.${name}`);
                        if (binding && !Object.hasOwn(binding, 'item')) {
                            binding.item = item;
                            binding.initial = readBinding(binding.kind, item);
                        }
                        return item;
                    },
                });
            },
        });
    }

    let streamed = false;
    for (const name of ['instantiate', 'instantiateStreaming']) {
        const original = wasm[name];
        if (typeof original !== 'function') continue;
        if (name === 'instantiateStreaming') {
            wasm[name] = async (input, imports, ...options) => {
                const result = await original(input, observe(imports), ...options);
                assert.ok(!streamed, 'Expected a single streamed DuckDB module');
                assert.deepEqual(engineImports(wasm, result.module), declarations);
                streamed = true;
                return result;
            };
        } else {
            wasm[name] = (input, imports, ...options) => original(input, observe(imports), ...options);
        }
    }
    wasm.Instance = new Proxy(wasm.Instance, {
        construct(original, [module, imports, ...options], target) {
            return Reflect.construct(original, [module, observe(imports), ...options], target);
        },
    });

    function saveBindings(path, linked) {
        const lines = [];
        for (const { namespace, name, kind, item, initial } of bindings.values()) {
            const value = linked ? readBinding(kind, item) : initial;
            assert.ok(Number.isSafeInteger(value) && value >= 0);
            assert.doesNotMatch(namespace + name, /[\t\r\n]/);
            lines.push([kind, namespace, name, value].join('\t'));
        }
        assert.equal(lines.length, 287);
        writeFileSync(path, lines.join('\n') + '\n', { flag: 'wx' });
    }

    let relocated = false, constructed = false;
    if (relocations || tableOutput || linkedOutput || constructorCapture) {
        const instantiate = wasm.instantiateStreaming;
        wasm.instantiateStreaming = async (...args) => {
            const { module, instance } = await instantiate(...args);
            const memory = bindings.get('env.memory').item;
            const snapshot = name => writeFileSync(
                `${relocations}/${name}.bin`, new Uint8Array(memory.buffer), { flag: 'wx' },
            );
            // The original exports object has non-configurable properties.
            const exports = { ...instance.exports };
            exports.__wasm_apply_data_relocs = (...params) => {
                assert.equal(relocated, false);
                if (tableOutput) {
                    const tables = [...bindings.values()].filter(binding => binding.kind === 'table');
                    assert.equal(tables.length, 1);
                    const [table] = tables;
                    const got = [...bindings.values()]
                        .filter(binding => binding.kind === 'global' && binding.namespace === 'GOT.func')
                        .map(binding => [binding.name, readBinding(binding.kind, binding.item)]);
                    const manifest = captureAppendedSlots(bytes, instance.exports, table.item, table.initial, got);
                    writeFileSync(tableOutput, JSON.stringify(manifest) + '\n', { flag: 'wx' });
                    const counts = Object.create(null);
                    for (const entry of manifest.entries) counts[entry.kind] = (counts[entry.kind] ?? 0) + 1;
                    console.log('Linked table inventory', JSON.stringify({
                        initial: manifest.initialLength, linked: manifest.length, nulls: manifest.nulls,
                        existingGot: manifest.existingGot.length, counts,
                    }));
                }
                if (linkedOutput) saveBindings(linkedOutput, true);
                if (relocations) {
                    saveBindings(`${relocations}/linked.tsv`, true);
                    snapshot('before');
                }
                const result = instance.exports.__wasm_apply_data_relocs(...params);
                if (relocations) snapshot('after');
                relocated = true;
                return result;
            };
            if (constructorCapture) {
                // Observe the internal constructor export itself. Do not
                // wrap public guest exports or change the loader's other
                // function identities and registrations.
                const constructors = instance.exports.__wasm_call_ctors;
                assert.equal(typeof constructors, 'function');
                const capture = name => writeFileSync(
                    join(constructorCapture.dir, name), new Uint8Array(memory.buffer), { flag: 'wx' },
                );
                exports.__wasm_call_ctors = (...params) => {
                    assert.ok(relocated, 'Worker constructors ran before data relocation');
                    assert.ok(!constructed, 'Worker called constructors twice');
                    // Emscripten calls its runtime callbacks with a JS
                    // argument. Forward it unchanged; the zero-parameter
                    // Wasm export itself ignores the extra JS argument.
                    saveBindings(join(constructorCapture.dir, 'before-ctors-bindings.tsv'), true);
                    capture('before-ctors.bin');
                    constructorCapture.phase('constructors');
                    let result;
                    try {
                        result = constructors(...params);
                    } finally {
                        constructorCapture.phase('worker initialization');
                    }
                    saveBindings(join(constructorCapture.dir, 'after-ctors-bindings.tsv'), true);
                    capture('after-ctors.bin');
                    constructed = true;
                    return result;
                };
            }
            return { module, instance: { exports } };
        };
    }

    return () => {
        assert.ok(streamed, 'The DuckDB worker did not stream the pinned module');
        if (relocations || tableOutput || linkedOutput || constructorCapture) {
            assert.ok(relocated, 'Worker did not apply data relocations');
        }
        if (constructorCapture) assert.ok(constructed, 'Worker did not run constructors');
        if (output) saveBindings(output, false);
        let changedFunctions = 0;
        for (const [name, { kind, item, initial }] of bindings) {
            assert.notEqual(item, undefined, `No loader binding observed for ${name}`);
            const current = readBinding(kind, item);
            if (name.startsWith('GOT.func.')) {
                if (initial !== current) changedFunctions++;
                if (name !== 'GOT.func.duckdb_web_test_platform_feature') continue;
            }
            const unit = { memory: ' pages', table: ' entries' }[kind] ?? '';
            console.log(`Loader ${name} ${initial} -> ${current}${unit}`);
        }
        console.log(`GOT.func globals changed during initialization ${changedFunctions}`);
    };
}

function traceImportCalls(browser, bytes, destination, slotsOutput, countsOutput, probeFeature = true, splitConstructors = false) {
    const wasm = runInContext('WebAssembly', browser);
    const declarations = moduleImports(bytes);
    const functions = new Set(declarations.filter(({ kind }) => kind === 'function')
        .map(({ module, name }) => `${module}.${name}`));
    const phases = new Map([
        'core start', 'feature export', 'worker initialization',
        ...(splitConstructors ? ['constructors'] : []),
        'connect', 'first query', 'disconnect',
    ].map(name => [name, new Map()]));
    const instantiate = wasm.instantiateStreaming;
    const slots = new Map([...phases.keys()].map(name => [name, new Map()]));
    let phaseName = 'core start';
    let phase = phases.get(phaseName);
    function setPhase(name) {
        phaseName = name;
        phase = phases.get(phaseName);
        assert.ok(phase, 'Unknown import trace phase');
    }
    let streamed = false;

    wasm.instantiateStreaming = async (input, imports, ...options) => {
        assert.ok(!streamed, 'Expected a single streamed DuckDB module');
        streamed = true;
        const observed = new Proxy({}, {
            get(_, namespace) {
                const original = imports[namespace];
                if (original == null) return original;
                return new Proxy({}, {
                    get(_, name) {
                        const item = original[name];
                        const key = `${namespace}.${name}`;
                        if (typeof item !== 'function' || !functions.has(key)) return item;
                        return new Proxy(item, {
                            apply(fn, receiver, args) {
                                phase.set(key, (phase.get(key) ?? 0) + 1);
                                if (slotsOutput && key.startsWith('env.invoke_')) {
                                    const slot = args[0];
                                    assert.ok(Number.isSafeInteger(slot) && slot >= 0, 'Invalid invoke table index');
                                    const field = key.slice(4);
                                    const bySignature = slots.get(phaseName);
                                    if (!bySignature.has(field)) bySignature.set(field, new Map());
                                    const counts = bySignature.get(field);
                                    counts.set(slot, (counts.get(slot) ?? 0) + 1);
                                }
                                return Reflect.apply(fn, receiver, args);
                            },
                        });
                    },
                });
            },
        });
        const result = await instantiate(input, observed, ...options);
        assert.deepEqual(engineImports(wasm, result.module), declarations);
        if (probeFeature) {
            setPhase('feature export');
            // Probe after native core start, before Emscripten receives the instance.
            assert.equal(result.instance.exports.duckdb_web_get_feature_flags(), 16);
        }
        setPhase('worker initialization');
        return result;
    };

    return {
        setPhase,
        report() {
            assert.ok(streamed, 'The DuckDB worker did not stream the main module');
            if (destination) {
                const fields = new Set();
                for (const counts of phases.values()) {
                    for (const key of counts.keys()) {
                        if (key.startsWith('env.invoke_')) {
                            const field = key.slice(4);
                            assert.match(field, /^invoke_[vifdj][ifdj]*$/);
                            fields.add(field);
                        }
                    }
                }
                assert.ok(fields.size > 0);
                writeFileSync(destination, [...fields].sort().join('\n') + '\n', { flag: 'wx' });
            }
            if (slotsOutput) {
                // Only the invoke wrapper name, its first (table-index)
                // argument and invocation counts are recorded. No SQL
                // payloads or other direct import arguments are captured.
                const report = [...slots].map(([phase, signatures]) => {
                    const calls = [];
                    for (const [name, total] of [...phases.get(phase)].filter(([name]) => name.startsWith('env.invoke_'))) {
                        const field = name.slice(4);
                        const counts = signatures.get(field);
                        assert.ok(counts, 'Missing direct invoke table indices');
                        assert.equal([...counts.values()].reduce((sum, count) => sum + count, 0), total);
                        for (const [slot, count] of counts) calls.push({ name: field, slot, count });
                    }
                    calls.sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : a.slot - b.slot);
                    return { phase, calls };
                });
                writeFileSync(slotsOutput, JSON.stringify(report) + '\n', { flag: 'wx' });
            }
            const report = [...phases].map(([phase, counts]) => ({
                phase, total: [...counts.values()].reduce((sum, count) => sum + count, 0),
                counts: Object.fromEntries(counts),
            }));
            for (const phase of report) console.log('Direct Wasm import calls', JSON.stringify(phase));
            if (countsOutput) writeFileSync(countsOutput, JSON.stringify(report) + '\n', { flag: 'wx' });
        },
    };
}

function observeNumericThrows(browser) {
    const wasm = runInContext('WebAssembly', browser);
    let count = 0;
    wasm.Instance = new Proxy(wasm.Instance, {
        construct(original, [module, imports, ...options], target) {
            // The pinned worker uses a Wasm trampoline to put this JS
            // function into its function table.
            const fn = imports?.e?.f;
            if (typeof fn === 'function' && fn.name === '___cxa_throw') {
                const observed = new Proxy(fn, {
                    apply(call, receiver, args) {
                        try {
                            return Reflect.apply(call, receiver, args);
                        } catch (error) {
                            if (typeof error === 'number') count++;
                            throw error;
                        }
                    },
                });
                imports = { ...imports, e: { ...imports.e, f: observed } };
            }
            return Reflect.construct(original, [module, imports, ...options], target);
        },
    });
    return () => count;
}

async function main(args) {
    const relocations = args[0] === '--capture-relocations' ? args.splice(1, 1)[0] : undefined;
    const constructorDir = args[0] === '--capture-constructors' ? args.splice(1, 1)[0] : undefined;
    const linking = constructorDir || (args[0] === '--capture-linking' ? args.splice(1, 1)[0] : undefined);
    const output = relocations ? join(relocations, 'loader.tsv')
        : linking ? join(linking, 'loader.tsv')
        : args[0] === '--capture-bindings' ? args.splice(1, 1)[0] : undefined;
    const tableOutput = linking ? join(linking, 'table.json')
        : args[0] === '--capture-table' ? args.splice(1, 1)[0] : undefined;
    const linkedOutput = linking ? join(linking, 'linked.tsv') : undefined;
    const trace = args[0] === '--trace-imports' || Boolean(output) || Boolean(tableOutput);
    const invokes = linking ? join(linking, 'invokes')
        : args[0] === '--capture-invokes' ? args.splice(1, 1)[0] : undefined;
    const slotsOutput = linking ? join(linking, 'invoke-slots.json') : undefined;
    const countsOutput = linking ? join(linking, 'import-calls.json') : undefined;
    const inventory = args[0] === '--trace-import-calls' || Boolean(invokes);
    const arrowOutput = relocations ? join(relocations, 'duckdb-sum.arrow')
        : linking ? join(linking, 'duckdb-sum.arrow')
        : args[0] === '--capture-arrow' ? args.splice(1, 1)[0] : undefined;
    const errorRecovery = args[0] === '--check-error-recovery';
    const [archive, ...rest] = trace || inventory || arrowOutput || errorRecovery ? args.slice(1) : args;
    if (!archive || rest.length) {
        throw new Error('Usage: duckdb-reference.cjs [--trace-imports|--capture-bindings FILE|--capture-relocations DIR|--capture-linking DIR|--capture-constructors DIR|--capture-table FILE|--trace-import-calls|--capture-invokes FILE|--capture-arrow FILE|--check-error-recovery] duckdb-wasm-1.32.0.tgz');
    }
    const bytes = readFileSync(archive);
    const digest = 'IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg==';
    assert.equal(createHash('sha512').update(bytes).digest('base64'), digest);
    const member = name => execFileSync('tar', ['-xzOf', '-', `package/dist/${name}`], {
        input: bytes,
        maxBuffer: 64 * 1024 * 1024,
    });
    const wasm = member('duckdb-mvp.wasm');
    const url = 'https://duckdb.invalid/duckdb-mvp.wasm';
    let pending;
    const browser = createContext({
        console, URL, Request, Response, TransformStream, TextEncoder, TextDecoder,
        performance, setTimeout, clearTimeout, crypto: webcrypto,
        location: new URL(url),
        fetch: async request => {
            assert.equal(typeof request === 'string' ? request : request.url, url);
            return new Response(wasm, { headers: { 'content-type': 'application/wasm' } });
        },
        postMessage: message => {
            if (pending && message.requestId === pending.id &&
                ['OK', 'CONNECTION_INFO', 'QUERY_RESULT', 'ERROR'].includes(message.type)) {
                pending.resolve(message);
            }
        },
    });
    let calls;
    const constructorCapture = constructorDir ? { dir: constructorDir, phase: name => calls.setPhase(name) } : undefined;
    const reportBindings = trace
        ? traceLoader(browser, wasm, output, relocations, tableOutput, linkedOutput, constructorCapture)
        : undefined;
    const numericThrows = errorRecovery ? observeNumericThrows(browser) : undefined;
    calls = inventory
        ? traceImportCalls(browser, wasm, invokes, slotsOutput, countsOutput, !linking, Boolean(constructorDir))
        : undefined;
    runInContext('globalThis.self = globalThis; globalThis.importScripts = () => { throw new Error("Unexpected worker script"); };', browser);
    const filename = 'duckdb-browser-mvp.worker.js';
    runInContext(member(filename).toString('utf8'), browser, { filename });
    let messageId = 0;
    async function request(type, data, response = 'OK') {
        const id = ++messageId;
        let timer;
        try {
            const reply = await new Promise((resolve, reject) => {
                pending = { id, resolve };
                timer = setTimeout(() => reject(new Error(`Timed out awaiting ${type}`)), 15_000);
                Promise.resolve(browser.onmessage({ data: { messageId: id, type, data } })).catch(reject);
            });
            assert.equal(reply.type, response, JSON.stringify(reply.data));
            return reply.data;
        } finally {
            clearTimeout(timer);
            pending = undefined;
        }
    }
    await request('INSTANTIATE', [url, null]);
    reportBindings?.();
    calls?.setPhase('connect');
    const connection = await request('CONNECT', null, 'CONNECTION_INFO');
    try {
        if (numericThrows) {
            const before = numericThrows();
            const error = await request('RUN_QUERY', [connection, "SELECT error('numeric diagnostic')"], 'ERROR');
            assert.equal(numericThrows() - before, 1);
            assert.equal(error.name, 'ReferenceError');
            assert.equal(error.message, '_setThrew is not defined');
            console.log('Observed the pinned worker numeric exception and missing binding');
        }
        calls?.setPhase('first query');
        const sql = readFileSync(join(__dirname, 'duckdb-sum.sql'), 'utf8').trimEnd();
        const result = await request('RUN_QUERY', [connection, sql], 'QUERY_RESULT');
        const arrow = Buffer.from(result);
        assert.equal(arrow.subarray(0, 6).toString(), 'ARROW1');
        if (arrowOutput) writeFileSync(arrowOutput, arrow, { flag: 'wx' });
        console.log('Official DuckDB-Wasm SQL assertion and Arrow file header passed');
    } finally {
        calls?.setPhase('disconnect');
        await request('DISCONNECT', connection);
    }
    calls?.report();
}

main(process.argv.slice(2)).catch(error => {
    console.error(error);
    process.exitCode = 1;
});
