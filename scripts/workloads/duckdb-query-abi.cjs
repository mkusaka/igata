// Check the raw query exports of the pinned MVP module without instantiating it.
const { readFileSync } = require('node:fs');

const i32 = 0x7f;
const expected = new Map([
    ['duckdb_web_open', [[i32, i32], []]],
    ['duckdb_web_connect', [[], [i32]]],
    ['duckdb_web_query_run_buffer', [[i32, i32, i32, i32], []]],
    ['duckdb_web_clear_response', [[], []]],
    ['duckdb_web_disconnect', [[i32], []]],
]);

function inspect(bytes) {
    // The engine validates the section framing and cross-referenced indices.
    const module = new WebAssembly.Module(bytes);
    const imports = WebAssembly.Module.imports(module);
    const importedFunctions = imports.filter(item => item.kind === 'function').length;
    let memories = imports.filter(item => item.kind === 'memory').length;
    let hasStart = false;
    let types = [];
    let functions = [];
    const exported = new Map();
    let pos = 8;

    function u32() {
        let value = 0;
        let byte;
        let shift = 0;
        do {
            byte = bytes[pos++];
            value += (byte & 0x7f) * 2 ** shift;
            shift += 7;
        } while (byte & 0x80);
        return value;
    }

    function vector(readItem) {
        const length = u32();
        return Array.from({ length }, readItem);
    }

    while (pos < bytes.length) {
        const id = bytes[pos++];
        const size = u32();
        const end = pos + size;
        if (id === 1) {
            types = vector(() => {
                if (bytes[pos++] !== 0x60) {
                    throw new Error('expected a core MVP function type');
                }
                return [vector(() => bytes[pos++]), vector(() => bytes[pos++])];
            });
        } else if (id === 3) {
            functions = vector(u32);
        } else if (id === 5) {
            memories += u32();
        } else if (id === 7) {
            vector(() => {
                const length = u32();
                const name = bytes.toString('utf8', pos, pos + length);
                pos += length;
                const kind = bytes[pos++];
                const index = u32();
                if (kind === 0 && expected.has(name)) {
                    exported.set(name, types[functions[index - importedFunctions]]);
                }
            });
        } else if (id === 8) {
            hasStart = true;
        }
        if ((id === 1 || id === 3 || id === 7) && pos !== end) {
            throw new Error(`unexpected encoding in Wasm section ${id}`);
        }
        pos = end;
    }

    const spelling = new Map([[i32, 'i32'], [0x7e, 'i64'], [0x7d, 'f32'], [0x7c, 'f64']]);
    const signature = ([params, results]) => {
        const describe = types => types.map(type => spelling.get(type) ?? type).join(', ');
        return `(${describe(params)}) -> (${describe(results)})`;
    };
    for (const [name, type] of expected) {
        const actual = exported.get(name);
        if (!actual) {
            throw new Error(`missing defined DuckDB query export: ${name}`);
        }
        if (signature(actual) !== signature(type)) {
            throw new Error(`${name}: expected ${signature(type)}, found ${signature(actual)}`);
        }
        console.log(`${name}: ${signature(actual)}`);
    }
    if (memories !== 1) {
        throw new Error(`expected one Wasm memory for DuckDB buffers, found ${memories}`);
    }

    console.log(`Query ABI verified: ${expected.size} function signatures, ${memories} memory`);
    console.log(`Core start function: ${hasStart ? 'present' : 'absent'}`);
    console.log(`dylink.0 sections: ${WebAssembly.Module.customSections(module, 'dylink.0').length}`);
}

try {
    inspect(readFileSync(process.argv[2]));
} catch (error) {
    console.error(`DuckDB query ABI check failed: ${error.message}`);
    process.exitCode = 1;
}
