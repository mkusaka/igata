// Feed identical bit patterns to V8 and the generated Rust guest. Integer
// wrappers avoid loss of NaN payloads and JS Number precision at the ABI.
const fs = require("node:fs");
const wasm = new WebAssembly.Module(fs.readFileSync("input.wasm"));
const trace = [];
const { exports: guest } = new WebAssembly.Instance(wasm, {
  env: {
    observe: (a, b) => {
      trace.push([a >>> 0, b >>> 0].join(" "));
      return (a + b) | 0;
    }
  }
});
let state = 0x783ef41dc01d29aan;
function random() {
  state ^= state >> 12n;
  state ^= BigInt.asUintN(64, state << 25n);
  state ^= state >> 27n;
  return BigInt.asUintN(64, state * 2685821657736338717n);
}
const edges = [
  0n, 1n, -1n, 2n, -2n, 31n, 32n, 63n, 64n, 65532n, 65536n,
  0x7fffffffn, 0x80000000n, 0x7f800000n, 0xff800000n, 0x7fc12345n,
  0x7fffffffffffffffn, 0x8000000000000000n, 0x7ff0000000000000n,
  0xfff0000000000000n, 0x7ff8123456789abcn, 0x8000000080000000n
];
const cases = [];
for (const [name, input, output] of JSON.parse(fs.readFileSync("spec.json"))) {
  const wrap = value => BigInt.asUintN(input, value);
  const arg = value => input === 32 ? Number(value) : value;
  for (let i = 0; i < 96; ++i) {
    const a = wrap(i < edges.length ? edges[i] : random());
    const b = wrap(i < edges.length ? [-1n, 0n, 1n][i % 3] : random());
    let result;
    try {
      result = BigInt.asUintN(output, BigInt(guest[name](arg(a), arg(b))));
    } catch (e) {
      if (!(e instanceof WebAssembly.RuntimeError)) throw e;
      result = "trap";
    }
    cases.push([name, a, b, result].join(" "));
  }
}
fs.writeFileSync("cases.txt", cases.join("\n"));
fs.writeFileSync("trace.txt", trace.join("\n") + "\n" + (guest.state.value >>> 0));
fs.writeFileSync("bytes.bin", new Uint8Array(guest.bytes.buffer));
