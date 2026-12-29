// Build single-instruction MVP SIMD modules directly so validation in V8
// independently checks each encoding, input arity and output width.
const range = (n, lo, hi) => n >= lo && n <= hi;
function oracle(op, arity, imm) {
  // Scalar parameters load from the low bytes of their respective slots.
  const loads = [0x28, 0x28, 0x28, 0x29, 0x2a, 0x2b];
  const input = i => {
    if (i === 0 && range(op, 15,20)) return loads[op - 15];
    if (i === 1) {
      if ([0x17,0x1a,0x1c,0x1e,0x20,0x22].includes(op))
        return loads[[0x17,0x1a,0x1c,0x1e,0x20,0x22].indexOf(op)];
      if (range(op, 0x6b, 0xcd) && range(op & 31, 11, 13)) return 0x28;
    }
  };
  const code = [0, 0x41, 48];
  for (let i = 0; i < arity; ++i) {
    code.push(0x41, i * 16);
    if (input(i)) code.push(input(i), 0, 0);
    else code.push(0xfd, 0, 0, 0);
  }
  code.push(0xfd, ...(op < 128 ? [op] : [op, 1]));
  if (op === 13) code.push(...imm);
  if (range(op, 0x15, 0x22)) code.push(imm[0]);
  if ([0x15,0x16,0x18,0x19,0x1b,0x53,0x63,0x64,0x83,0x84,0xa3,0xa4,0xc3,0xc4].includes(op))
    code.push(0x36, 0, 0);
  else if (op===0x1d) code.push(0x37,0,0);
  else if (op===0x1f) code.push(0x38,0,0);
  else if (op===0x21) code.push(0x39,0,0);
  else code.push(0xfd,11,0,0);
  code.push(11);
  const bytes = [
    0,97,115,109,1,0,0,0,
    1,4,1,96,0,0, 3,2,1,0, 5,3,1,0,1,
    7,9,2,1,109,2,0,1,102,0,0,
    10,code.length+2,1,code.length,...code
  ];
  return new WebAssembly.Instance(new WebAssembly.Module(Uint8Array.from(bytes))).exports;
}

const hex = x => Buffer.from(x, "hex").reverse();
for (const line of require("node:fs").readFileSync(0,"utf8").trim().split("\n")) {
  const [op,arity,imm,a,b,c] = line.split(" ");
  const {m,f} = oracle(+op,+arity,hex(imm));
  const bytes = new Uint8Array(m.buffer);
  bytes.set(hex(a),0);
  bytes.set(hex(b),16);
  bytes.set(hex(c),32);
  f();
  console.log(Buffer.from(bytes.subarray(48,64)).reverse().toString("hex"));
}
