const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { createHash, webcrypto } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { createContext, runInContext } = require('node:vm');

async function main(archive) {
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

main(process.argv[2]).catch(error => {
    console.error(error);
    process.exitCode = 1;
});
