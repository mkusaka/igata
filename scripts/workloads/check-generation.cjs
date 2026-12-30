const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const names = ['mpy', 'qjs', 'graphviz', 'sqlite3', 'lua'];
const rows = readFileSync(process.argv[2], 'utf8').trim().split('\n').map(line => JSON.parse(line));
if (rows.length !== 2 * names.length) throw new Error('Expected five generation pairs');
function select(name, scope) {
    const matches = rows.filter(r => r.workload === name && r.scope === scope);
    if (matches.length !== 1) throw new Error(`${name}: missing or duplicate ${scope} result`);
    const { scope: _, ...row } = matches[0];
    if (!Array.isArray(row.compile_args) || row.compile_args.some(arg =>
        typeof arg !== 'string' || !arg || arg.startsWith('--entry='))) {
        throw new Error(`${name}: invalid compiler arguments`);
    }
    return row;
}
const filtered = [], full = [];
for (const name of names) {
    const a = select(name, 'entry-filtered');
    const b = select(name, 'full-module');
    if (!/^[0-9a-f]{64}$/.test(a.input_wasm_sha256) || a.input_wasm_sha256 !== b.input_wasm_sha256 ||
        !Number.isSafeInteger(a.input_wasm_bytes) || a.input_wasm_bytes <= 0 || a.input_wasm_bytes !== b.input_wasm_bytes) {
        throw new Error(`${name}: mismatched inputs`);
    }
    const args = [];
    const entries = new Set();
    for (let i = 0; i < a.compile_args.length; i++) {
        if (a.compile_args[i] === '--entry') {
            const entry = a.compile_args[++i];
            if (!entry || entry === '--entry' || entries.has(entry)) {
                throw new Error(`${name}: invalid entry name`);
            }
            entries.add(entry);
        } else {
            args.push(a.compile_args[i]);
        }
    }
    if (!entries.size || b.compile_args.includes('--entry') ||
        JSON.stringify(args) !== JSON.stringify(b.compile_args)) {
        throw new Error(`${name}: unexpected compiler arguments`);
    }
    filtered.push(JSON.stringify(a));
    full.push(JSON.stringify(b));
}
for (const [suffix, lines] of [['', filtered], ['-full', full]]) {
    const file = join(process.argv[3], `large-workload-generation${suffix}.jsonl`);
    writeFileSync(file, lines.join('\n') + '\n', { flag: 'wx' });
}
