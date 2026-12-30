const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash, webcrypto } = require('node:crypto');
const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { createContext, runInContext } = require('node:vm');

function traceLoader(browser, bytes, output, relocations) {
    const wasm = runInContext('WebAssembly', browser);
    const module = new wasm.Module(bytes);
    const counts = new Map();
    const bindings = new Map();
    for (const { module: namespace, name, kind } of wasm.Module.imports(module)) {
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

    for (const name of ['instantiate', 'instantiateStreaming']) {
        const original = wasm[name];
        if (typeof original !== 'function') continue;
        wasm[name] = (input, imports, ...options) => original(input, observe(imports), ...options);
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

    let relocated = false;
    if (relocations) {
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
                saveBindings(`${relocations}/linked.tsv`, true);
                snapshot('before');
                const result = instance.exports.__wasm_apply_data_relocs(...params);
                snapshot('after');
                relocated = true;
                return result;
            };
            return { module, instance: { exports } };
        };
    }

    return () => {
        if (relocations) assert.ok(relocated, 'Worker did not apply data relocations');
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

function traceImportCalls(browser, bytes, destination) {
    const wasm = runInContext('WebAssembly', browser);
    const declarations = wasm.Module.imports(new wasm.Module(bytes));
    const functions = new Set(declarations.filter(({ kind }) => kind === 'function')
        .map(({ module, name }) => `${module}.${name}`));
    const phases = new Map([
        'core start', 'feature export', 'worker initialization', 'connect', 'first query', 'disconnect',
    ].map(name => [name, new Map()]));
    const instantiate = wasm.instantiateStreaming;
    let phase = phases.get('core start');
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
                                return Reflect.apply(fn, receiver, args);
                            },
                        });
                    },
                });
            },
        });
        const result = await instantiate(input, observed, ...options);
        assert.deepEqual(wasm.Module.imports(result.module), declarations);
        phase = phases.get('feature export');
        // Probe after native core start, before Emscripten receives the instance.
        assert.equal(result.instance.exports.duckdb_web_get_feature_flags(), 16);
        phase = phases.get('worker initialization');
        return result;
    };

    return {
        setPhase(name) { phase = phases.get(name); },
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
            for (const [name, counts] of phases) {
                const total = [...counts.values()].reduce((sum, count) => sum + count, 0);
                console.log('Direct Wasm import calls', JSON.stringify({
                    phase: name, total, counts: Object.fromEntries(counts),
                }));
            }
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
    const output = relocations ? `${relocations}/loader.tsv`
        : args[0] === '--capture-bindings' ? args.splice(1, 1)[0] : undefined;
    const trace = args[0] === '--trace-imports' || Boolean(output);
    const invokes = args[0] === '--capture-invokes' ? args.splice(1, 1)[0] : undefined;
    const inventory = args[0] === '--trace-import-calls' || Boolean(invokes);
    const arrowOutput = relocations ? join(relocations, 'duckdb-sum.arrow')
        : args[0] === '--capture-arrow' ? args.splice(1, 1)[0] : undefined;
    const errorRecovery = args[0] === '--check-error-recovery';
    const [archive, ...rest] = trace || inventory || arrowOutput || errorRecovery ? args.slice(1) : args;
    if (!archive || rest.length) {
        throw new Error('Usage: duckdb-reference.cjs [--trace-imports|--capture-bindings FILE|--capture-relocations DIR|--trace-import-calls|--capture-invokes FILE|--capture-arrow FILE|--check-error-recovery] duckdb-wasm-1.32.0.tgz');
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
    const reportBindings = trace ? traceLoader(browser, wasm, output, relocations) : undefined;
    const numericThrows = errorRecovery ? observeNumericThrows(browser) : undefined;
    const calls = inventory ? traceImportCalls(browser, wasm, invokes) : undefined;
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
