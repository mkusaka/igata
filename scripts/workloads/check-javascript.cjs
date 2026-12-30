// Replay both QuickJS histories independently in V8. No guest snapshots needed.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const wasm = new WebAssembly.Module(readFileSync(process.argv[2]));

function replay(last, expected) {
    const imports = {};
    for (const { module, name } of WebAssembly.Module.imports(wasm)) {
        const namespace = imports[module] ??= {};
        namespace[name] = () => { throw new Error(`unexpected import: ${module}.${name}`); };
    }
    const wasi = imports.wasi_snapshot_preview1;
    wasi.clock_time_get = (_clock, _precision, ptr) => {
        new DataView(q.memory.buffer).setBigUint64(ptr, 1230000000n, true);
        return 0;
    };
    wasi.random_get = (ptr, len) => {
        new Uint8Array(q.memory.buffer, ptr, len).fill(3);
        return 0;
    };
    const q = new WebAssembly.Instance(wasm, imports).exports;
    const runtime = q.New_QJS(32 * 1024 * 1024, 0, 0, 0);
    assert.notEqual(runtime, 0);
    const ctx = q.QJS_GetContext(runtime);
    assert.notEqual(ctx, 0);

    function alloc(text) {
        const bytes = Buffer.from(text + '\0');
        const ptr = q.malloc(bytes.length);
        assert.notEqual(ptr, 0);
        new Uint8Array(q.memory.buffer, ptr, bytes.length).set(bytes);
        return ptr;
    }

    for (const [source, value] of [
        ['6*7', 42],
        ['[1,2,3,4].reduce((a,b)=>a+b,0)', 10],
        ['(() => {try { throw new Error("x"); } catch(e){return e.message.length}})()', 1],
        ['JSON.parse(\'{"x": 123}\').x', 123],
        ['globalThis.next = (() => { let x = 40; return () => ++x })(); next()', 41],
        [last, expected],
    ]) {
        const src = alloc(source);
        const file = alloc('test.js');
        const options = q.QJS_CreateEvalOption(src, Buffer.byteLength(source), 0, 0, file, 0);
        assert.notEqual(options, 0);
        const result = q.QJS_Eval(ctx, options);
        assert.equal(q.JS_HasException(ctx), 0, source);
        assert.equal(q.QJS_ToInt32(ctx, result), value, source);
        q.QJS_FreeValue(ctx, result);
        for (const ptr of [options, src, file]) q.free(ptr);
    }
    q.QJS_Free(runtime);
}

replay('next() + next()', 85);
replay('next()', 42);
// The bounded loop completes without Igata's per-branch fuel limit.
replay('next(); for (let i = 0; i < 100000; ++i) next();', 100042);
