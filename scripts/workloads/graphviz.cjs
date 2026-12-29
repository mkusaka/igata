const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");

const mod = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const out = process.argv[3];
const graphs = [
  "digraph G { foo -> bar; bar -> baz; }",
  'digraph D { rankdir=LR; a [label="x & y"]; a -> b [label="hello"]; b -> a; }',
  'graph U { node [shape=box]; subgraph cluster_0 { label="Pair"; a -- b; } b -- c; }',
];

for (const [index, dot] of graphs.entries()) {
  const host = {};
  for (const { module, name } of WebAssembly.Module.imports(mod)) {
    (host[module] ??= {})[name] = () => {
      throw Error("unexpected import: " + module + "." + name);
    };
  }
  const memory = () => Buffer.from(g.memory.buffer);
  const wasi = host.wasi_snapshot_preview1;
  wasi.clock_time_get = (_, __, dest) => {
    memory().writeBigUInt64LE(1000000000n, dest);
    return 0;
  };
  wasi.environ_sizes_get = (a, b) => {
    memory().writeUInt32LE(0, a);
    memory().writeUInt32LE(0, b);
    return 0;
  };
  const g = new WebAssembly.Instance(mod, host).exports;
  const put = (value) => {
    const bytes = Buffer.from(value + "\0");
    const ptr = g.malloc(bytes.length);
    assert.notEqual(ptr, 0);
    memory().set(bytes, ptr);
    return ptr;
  };
  g.__wasm_call_ctors();
  const context = g.gvContext();
  assert.notEqual(context, 0);
  const plugins = [g.gvplugin_dot_layout_LTX_library.value, g.gvplugin_core_LTX_library.value];
  assert.deepEqual(plugins, [362208, 363648]);
  for (const ptr of plugins) g.gvAddLibrary(context, ptr);
  const input = put(dot);
  const graph = g.agmemread(input);
  assert.notEqual(graph, 0);
  const layout = put("dot");
  assert.equal(g.gvLayout(context, graph, layout), 0);
  const slot = g.malloc(8);
  assert.notEqual(slot, 0);
  const fmt = put("svg");
  assert.equal(g.gvRenderData(context, graph, fmt, slot, slot + 4), 0);
  const ptr = memory().readUInt32LE(slot);
  const size = memory().readUInt32LE(slot + 4);
  assert.ok(ptr && size && ptr + size <= memory().length);
  const svg = memory().subarray(ptr, ptr + size);
  assert.match(svg.toString(), /<svg[\s\S]+class="edge"[\s\S]+<\/svg>/);
  fs.writeFileSync(path.join(out, index + ".svg"), svg);
  fs.writeFileSync(path.join(out, index + ".dot"), dot);
  g.gvFreeRenderData(ptr);
  assert.equal(g.gvFreeLayout(context, graph), 0);
  assert.equal(g.agclose(graph), 0);
  assert.equal(g.gvFreeContext(context), 0);
  for (const p of [input, layout, slot, fmt]) g.free(p);
}
