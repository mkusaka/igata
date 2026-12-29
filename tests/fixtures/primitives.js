// Keep the input bits separate so JS NaN canonicalization cannot affect the guest.
const view = new DataView(new ArrayBuffer(8));
const lines = [];
function emit(bits) {
    view.setBigUint64(0, bits);
    const n = view.getFloat64(0);
    lines.push([bits.toString(16), String(n), +Object.is(n, n | 0), +Object.is(n, n >>> 0)].join(" "));
}
for (const n of [0, -0, -1, 1, Infinity, -Infinity, NaN, 1e-7, 1e-6, 1e20, 1e21,
                 -2147483648, 2147483647, 2147483648, 4294967295, 4294967296,
                 Number.MIN_VALUE, Number.MAX_VALUE]) {
    view.setFloat64(0, n);
    emit(view.getBigUint64(0));
}
for (let exp = 1n; exp < 2047n; exp++) {
    for (const offset of [-1n, 0n, 1n]) emit((exp << 52n) + offset);
}
// Exact decimal ties where the shortest coefficient must round to even.
for (let i = 0; i < 4096; i++) {
    view.setFloat64(0, 2 ** 50 + i + (i % 2 ? 0.25 : 0.75));
    emit(view.getBigUint64(0));
}
let seed = 0x78ad231d;
function next() {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    return BigInt(seed >>> 0);
}
for (let i = 0; i < 32768; i++) emit((next() << 32n) | next());
process.stdout.write(lines.join("\n") + "\n");
