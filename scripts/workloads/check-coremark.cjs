// Match the Rust test's virtual clock. This validates a deterministic result,
// not the performance of either execution engine.
const assert = require("node:assert/strict");
const wasm = new WebAssembly.Module(require("node:fs").readFileSync(process.argv[2]));
let clock = 0n;
const {exports: guest} = new WebAssembly.Instance(wasm, {
  env: {clock_ms: () => clock += 15000n},
});
assert.equal(guest.run(), Math.fround(10 / 15));
assert.equal(clock, 60000n);
let hash = 2166136261;
for (const byte of new Uint8Array(guest.memory.buffer)) {
  hash = Math.imul(hash ^ byte, 16777619) >>> 0;
}
assert.equal(hash, 3423744006);
