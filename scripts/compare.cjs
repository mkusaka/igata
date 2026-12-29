"use strict";

const fs = require("node:fs");
const [path, iterations, total] = process.argv.slice(2);
const n = Number(iterations);
const moduleBytes = fs.readFileSync(path);
const guest = new WebAssembly.Instance(new WebAssembly.Module(moduleBytes));
for (const name of ["mix", "ring", "calls"]) {
    const fn = guest.exports[name];
    for (let i = 0; i < Number(total); i++) {
        const seed = Math.imul(i, 2654435761);
        const start = process.hrtime.bigint();
        const result = fn(seed, n);
        const elapsed = process.hrtime.bigint() - start;
        console.log(name, result >>> 0, String(elapsed));
    }
}
