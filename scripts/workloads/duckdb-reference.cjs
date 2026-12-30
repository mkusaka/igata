const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash, webcrypto } = require('node:crypto');
const { readFileSync, writeFileSync } = require('node:fs');
const { createContext, runInContext } = require('node:vm');

function traceLoader(browser, bytes, output) {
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

    return () => {
        if (output) {
            const lines = [];
            for (const { namespace, name, kind, initial } of bindings.values()) {
                assert.ok(Number.isSafeInteger(initial) && initial >= 0);
                assert.doesNotMatch(namespace + name, /[\t\r\n]/);
                lines.push([kind, namespace, name, initial].join('\t'));
            }
            assert.equal(lines.length, 287);
            writeFileSync(output, lines.join('\n') + '\n', { flag: 'wx' });
        }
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

async function main(args) {
    const output = args[0] === '--capture-bindings' ? args.splice(1, 1)[0] : undefined;
    const trace = args[0] === '--trace-imports' || Boolean(output);
    const [archive, ...rest] = trace ? args.slice(1) : args;
    if (!archive || rest.length) {
        throw new Error('Usage: duckdb-reference.cjs [--trace-imports|--capture-bindings FILE] duckdb-wasm-1.32.0.tgz');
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
    const reportBindings = trace ? traceLoader(browser, wasm, output) : undefined;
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
    const connection = await request('CONNECT', null, 'CONNECTION_INFO');
    try {
        const sql = "SELECT CASE WHEN sum(i) = 42 THEN 42 ELSE error('wrong sum') END AS total FROM (VALUES (10), (11), (21)) AS t(i)";
        const result = await request('RUN_QUERY', [connection, sql], 'QUERY_RESULT');
        assert.equal(Buffer.from(result).subarray(0, 6).toString(), 'ARROW1');
        console.log('Official DuckDB-Wasm SQL assertion and Arrow file header passed');
    } finally {
        await request('DISCONNECT', connection);
    }
}

main(process.argv.slice(2)).catch(error => {
    console.error(error);
    process.exitCode = 1;
});
