"""Offline stateful comparison against Wasmtime. Python 3.10+ and wasmtime 51."""
import collections
import hashlib
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

import wasmtime as wt


MODULE = r"""
(module
  (type $unary (func (param i32) (result i32)))
  (import "env" "effect" (func $effect (param i32 i32) (result i32)))
  (memory (export "memory") 1 3)
  (global $state (export "state") (mut i32) (i32.const 17))
  (data $d "abcde")
  (table 6 funcref)
  (elem $e func $inc $double $wrong)
  (func $inc (type $unary) local.get 0 i32.const 1 i32.add)
  (func $double (type $unary) local.get 0 i32.const 2 i32.mul)
  (func $wrong (result i32) i32.const -1)
  (func (export "indirect") (param i32 i32 i32) (result i32)
    local.get 1 local.get 0 call_indirect (type $unary))
  (func (export "table_init") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 table.init $e)
  (func (export "table_copy") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 table.copy)
  (func (export "table_clear") (param i32 i32 i32)
    local.get 0 ref.null func local.get 2 table.fill)
  (func (export "drop_elements") (param i32 i32 i32) elem.drop $e)
  (func (export "memory_init") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.init $d)
  (func (export "drop_data") (param i32 i32 i32) data.drop $d)
  (func (export "copy") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.copy)
  (func (export "fill") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.fill)
  (func (export "grow") (param i32 i32 i32) (result i32)
    local.get 0 memory.grow)
  (func (export "store") (param i32 i32 i32) (result i32)
    local.get 0 local.get 1 i32.store offset=1 align=1
    local.get 0 i32.load16_s offset=2 align=1)
  (func (export "effect") (param i32 i32 i32) (result i32)
    local.get 0 global.get $state call $effect global.set $state
    local.get 2 if unreachable end
    global.get $state local.get 1 i32.div_s)
  (func (export "divide") (param i32 i32 i32) (result i32)
    local.get 0 local.get 1 i32.div_s)
  (func (export "walk") (param i32 i32 i32) (result i32)
    block $end loop $next
      local.get 2 i32.eqz br_if $end
      local.get 0 local.get 1 i32.and
      if
        local.get 0 global.get $state i32.xor local.set 0
      else
        local.get 0 i32.const 9 i32.rotl local.set 0
      end
      local.get 2 i32.const 1 i32.sub local.set 2 br $next
    end end
    local.get 0 global.set $state global.get $state))
"""

HARNESS = r"""
#![forbid(unsafe_code)]
use igata_guest::{Host, Instance, Limits, Trap};
use std::{fs, io::Read};

#[derive(Default)]
struct Observe(Vec<u8>);
impl Host for Observe {
    fn call(&mut self, module:&str, name:&str, args:&[u64], mem:&mut [u8])
        -> Result<Vec<u64>,Trap> {
        assert_eq!((module,name,args.len()),("env","effect",2));
        let (a,b)=(args[0] as u32,args[1] as u32);
        self.0.extend(a.to_le_bytes());
        self.0.extend(b.to_le_bytes());
        let v=a.wrapping_add(b);
        mem[42]=v as u8;
        Ok(vec![v.into()])
    }
}

fn main(){
    let mut g=Instance::new(Observe::default(),Limits::default()).unwrap();
    let mut memory=fs::File::open("memory").unwrap();
    let mut data=Vec::new();
    for (i,case) in fs::read_to_string("cases").unwrap().lines().enumerate() {
        let f:Vec<_>=case.split_ascii_whitespace().collect();
        let n=|k:usize|f[k].parse::<u64>().unwrap();
        let result=match g.invoke(f[0],&[n(1),n(2),n(3)]) {
            Ok(v) if v.is_empty()=>"void".to_owned(),
            Ok(v)=>{assert_eq!(v.len(),1);v[0].to_string()},
            Err(trap)=>format!("{trap:?}"),
        };
        assert_eq!(result,f[4],"case {i}: {case}");
        assert_eq!(g.rt.globals[0],n(5),"global after case {i}");
        assert_eq!(g.host.0.len() as u64,n(6),"host effects after case {i}");
        if n(7)>0 {
            assert_eq!(g.rt.memory.len() as u64,n(7));
            data.resize(n(7) as usize,0);
            memory.read_exact(&mut data).unwrap();
            if let Some(at)=data.iter().zip(g.rt.memory.iter()).position(|(a,b)|a!=b){
                panic!("memory byte {at} differs after case {i}: {case}");
            }
        }
    }
    assert_eq!(memory.read(&mut [0]).unwrap(),0);
    assert_eq!(g.host.0,fs::read("effects").unwrap());
}
"""

TRAPS = {
    "MEMORY_OUT_OF_BOUNDS": "MemoryOutOfBounds",
    "TABLE_OUT_OF_BOUNDS": "TableOutOfBounds",
    "INDIRECT_CALL_TO_NULL": "UninitializedElement",
    "BAD_SIGNATURE": "IndirectCallTypeMismatch",
    "INTEGER_DIVISION_BY_ZERO": "IntegerDivisionByZero",
    "INTEGER_OVERFLOW": "IntegerOverflow",
    "UNREACHABLE": "Unreachable",
}
MASK = 0xFFFFFFFF


def sequence(rng, count):
    yield from [
        ("memory_init", 1, 0, 5),
        ("table_init", 0, 0, 3),
        ("indirect", 2, 7, 0),
        ("indirect", 4, 7, 0),
        ("indirect", 6, 7, 0),
        ("store", MASK, 3, 0),
        ("effect", 42, 1, 1),
        ("divide", 0x80000000, MASK, 0),
        ("divide", 10, 0, 0),
        ("copy", 2, 1, 4),
    ]
    for i in range(count):
        if i == count // 2:
            for drop, init, end in [
                ("drop_data", "memory_init", 3 * 65536),
                ("drop_elements", "table_init", 6),
            ]:
                yield (drop, 0, 0, 0)
                yield (drop, 0, 0, 0)
                yield (init, 0, 0, 1)
                yield (init, 0, 1, 0)
                yield (init, 0, 0, 0)
                yield (init, end, 0, 0)
        if i % 128 == 0:
            for index in range(6):
                yield ("indirect", index, 7, 0)
        a, b = rng.getrandbits(32), rng.getrandbits(32)
        op = rng.choice(["walk", "effect", "divide", "fill", "copy", "store",
                         "grow", "memory_init", "table_init", "table_copy",
                         "table_clear", "indirect"])
        size = rng.randrange(9)
        pos = rng.choice([0, 1, 42, a % 196608, 65533, 196608, MASK])
        if op.startswith("table_"):
            yield (op, a % 8, b % 6, size % 5)
        elif op == "grow":
            yield (op, rng.choice([0, 1, MASK]), 0, 0)
        elif op == "walk":
            yield (op, a, b, size)
        elif op in ("effect", "divide"):
            yield (op, a, rng.choice([0, 1, MASK, b]), size % 2)
        elif op == "indirect":
            yield (op, a % 8, b, 0)
        elif op == "copy":
            yield (op, pos, b % 196608, size)
        elif op == "memory_init":
            yield (op, pos, b % 6, size)
        else:
            yield (op, pos, b, size)
    # Observe table mutations in the last partial block, including the last op.
    for index in range(6):
        yield ("indirect", index, 7, 0)


def signed(n):
    return n - 2**32 if n > 0x7FFFFFFF else n


def oracle(root, wasm, seed, count):
    engine = wt.Engine()
    store = wt.Store(engine)
    effects = bytearray()

    def observe(caller, a, b):
        for value in (a, b):
            effects.extend((value & MASK).to_bytes(4, "little"))
        value = (a + b) & MASK
        caller.get("memory").write(caller, bytes([value & 255]), 42)
        return signed(value)

    i32 = wt.ValType.i32()
    host = wt.Func(store, wt.FuncType([i32, i32], [i32]), observe, access_caller=True)
    exports = wt.Instance(store, wt.Module(engine, wasm), [host]).exports(store)
    cases = list(sequence(random.Random(seed), count))
    traps = collections.Counter()
    with (root / "cases").open("w") as out, (root / "memory").open("wb") as snapshots:
        for i, (name, a, b, c) in enumerate(cases):
            try:
                value = exports[name](store, signed(a), signed(b), signed(c))
                result = "void" if value is None else str(value & MASK)
            except wt.Trap as trap:
                result = TRAPS[trap.trap_code.name]
                traps[result] += 1
            state = exports["state"].value(store) & MASK
            length = 0
            if i % 128 == 0 or i == len(cases)-1:
                length = snapshots.write(exports["memory"].read(store))
            print(name, a, b, c, result, state, len(effects), length, file=out)
    (root / "effects").write_bytes(effects)
    if set(traps) != set(TRAPS.values()):
        raise AssertionError("not all planned trap classes exercised")
    return dict(seed=seed, cases=len(cases), callbacks=len(effects)//8, traps=traps,
                wasm_sha256=hashlib.sha256(wasm).hexdigest())


def main():
    seed = int(os.environ.get("IGATA_SEED", "0x1A7A"), 0)
    count = int(os.environ.get("IGATA_CASES", "4096"))
    if not 1 <= count <= 65536:
        raise ValueError("expected IGATA_CASES in 1..65536")
    tool = Path(os.environ.get("IGATA_BIN", "target/debug/igata")).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="igata-diff-") as temp:
        root = Path(temp).resolve()
        wasm = wt.wat2wasm(MODULE)
        (root / "input.wasm").write_bytes(wasm)
        report = oracle(root, wasm, seed, count)
        profiles = ["dev"]
        if os.environ.get("IGATA_DIFF_MATRIX") == "1":
            profiles.extend(["fast-build", "balanced", "speed", "size"])
        for profile in profiles:
            print(f"Replay seed={seed} profile={profile}", file=sys.stderr)
            guest = root / profile
            target = guest / "target"
            generate = [tool, "compile", root / "input.wasm", "-o", guest]
            build = ["cargo", "build", "--offline", "--quiet", "--manifest-path",
                     guest / "Cargo.toml", "--target-dir", target]
            mode = "debug"
            if profile != "dev":
                generate.extend(["--profile", profile])
                build.append("--release")
                mode = "release"
            subprocess.run(generate, check=True)
            (guest / "src/main.rs").write_text(HARNESS)
            subprocess.run(build, check=True)
            subprocess.run([target / mode / "igata-guest"], cwd=root, check=True)
        report["profiles"] = profiles
        print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
