// V8 executes the exact Wasm bytes later translated by Igata.
const fs = require("node:fs");
const mod = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const g = new WebAssembly.Instance(mod).exports;
const memory = new DataView(g.memory.buffer);
const u64 = n => BigInt.asUintN(64,n);
let seed = 0xacfb706bcc8d413en;
function random() {
  seed = u64(seed * 6364136223846793005n + 1442695040888963407n);
  return seed;
}
for (let op=16; op<=78; op++) {
  for (let i=0; i<64; i++) {
    const old = i===0 ? 0n : i===1 ? u64(-1n) : random();
    const a = [old,0n,1n,u64(-1n),random()][i % 5];
    const b = random();
    memory.setBigUint64(8,old,true);
    const returned = u64(g[op](a,b));
    const after = memory.getBigUint64(8,true);
    console.log([op,old,a,b,returned,after].join(" "));
  }
}
