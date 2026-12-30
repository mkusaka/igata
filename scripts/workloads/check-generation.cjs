const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const names = ['mpy', 'qjs', 'graphviz', 'sqlite3', 'lua'];

// The producer rounds byte ratios to three decimals. Throughput is computed
// from nanoseconds before the elapsed milliseconds are rounded.
function checkMeasurements(name, row) {
    const { generate, generated_rs_bytes: bytes, input_wasm_bytes: input } = row;
    const positiveInteger = n => Number.isSafeInteger(n) && n > 0;
    const rounded = (value, expected, tolerance) =>
        Number.isFinite(value) && value >= 0 && Math.abs(value - expected) <=
            tolerance + 8 * Number.EPSILON * Math.max(value, expected, tolerance);
    if (!positiveInteger(input) || !positiveInteger(bytes) || !positiveInteger(generate?.peak_kib) ||
        !Number.isFinite(generate.ms) || generate.ms < 0 ||
        !Number.isFinite(generate.wasm_mb_per_s) || generate.wasm_mb_per_s < 0 ||
        !rounded(row.rust_bytes_per_wasm_byte, bytes / input, 0.0005) ||
        !rounded(generate.peak_rss_per_wasm_byte, generate.peak_kib * 1024 / input, 0.0005)) {
        throw new Error(`${name}: invalid generation metrics`);
    }
    // MB/s times milliseconds gives decimal kilobytes. Allow half a unit
    // in the last printed place of each operand, including the cross term.
    const { ms, wasm_mb_per_s: speed } = generate;
    const tolerance = speed * 0.0005 + ms * 0.0000005 + 0.0005 * 0.0000005;
    if (!rounded(ms * speed, input / 1000, tolerance)) {
        throw new Error(`${name}: inconsistent generation throughput`);
    }
}

function select(rows, name, scope) {
    const matches = rows.filter(r => r.workload === name && r.scope === scope);
    if (matches.length !== 1) throw new Error(`${name}: missing or duplicate ${scope} result`);
    const { scope: _, ...row } = matches[0];
    if (!Array.isArray(row.compile_args) || row.compile_args.some(arg =>
        typeof arg !== 'string' || !arg || arg.startsWith('--entry='))) {
        throw new Error(`${name}: invalid compiler arguments`);
    }
    if (![row.arch, row.os].every(value => typeof value === 'string' && value.trim()) ||
        row.arch !== rows[0].arch || row.os !== rows[0].os) {
        throw new Error(`${name}: missing or inconsistent generation platform`);
    }
    checkMeasurements(name, row);
    return row;
}
function splitReports(rows) {
    if (rows.length !== 2 * names.length) throw new Error('Expected five generation pairs');
    const filtered = [], full = [];
    for (const name of names) {
        const a = select(rows, name, 'entry-filtered');
        const b = select(rows, name, 'full-module');
        if (!/^[0-9a-f]{64}$/.test(a.input_wasm_sha256) || a.input_wasm_sha256 !== b.input_wasm_sha256 ||
            a.input_wasm_bytes !== b.input_wasm_bytes) {
            throw new Error(`${name}: mismatched inputs`);
        }
        const args = [];
        const entries = new Set();
        for (let i = 0; i < a.compile_args.length; i++) {
            if (a.compile_args[i] === '--entry') {
                const entry = a.compile_args[++i];
                if (!entry || entry.startsWith('--') || entries.has(entry)) {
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
    return [['', filtered], ['-full', full]];
}

module.exports = { splitReports };

if (require.main === module) {
    const rows = readFileSync(process.argv[2], 'utf8').trim().split('\n').map(line => JSON.parse(line));
    for (const [suffix, lines] of splitReports(rows)) {
        const file = join(process.argv[3], `large-workload-generation${suffix}.jsonl`);
        writeFileSync(file, lines.join('\n') + '\n', { flag: 'wx' });
    }
}
