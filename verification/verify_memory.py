#!/usr/bin/env python3
"""Verify the actual emitted i32 memory roundtrip dispatcher and native word helpers."""
from __future__ import annotations
import argparse
import json
import pathlib
import re
import subprocess
import sys

sys.dont_write_bytecode = True
from verify_chain import HERE, DISPATCH_SIG, digest, function_parts, replace_once
from verify_control import RUNTIME_PREFIX, tick_tail
from verify_memory_helpers import (WAT, ADDRESS_SIG, WINDOW_SIG, ADDRESS_CONTRACT,
    WINDOW_CONTRACT, ADDRESS_CLOSURE, WINDOW_CLOSURE)

LOAD_AT = "fn load_u32_at(memory: &[u8], pos: usize) -> Result<u64, Trap>"
STORE_AT = "fn store_u32_at(memory: &mut [u8], pos: usize, value: u64) -> Result<(), Trap>"
LOAD_FROM = "pub fn load_u32_from(memory: &[u8], addr: u64, offset: u64) -> Result<u64, Trap>"
STORE_TO = "pub fn store_u32_to(memory: &mut [u8], addr: u64, offset: u64, value: u64) -> Result<(), Trap>"
LOAD_CONTRACT = """
    requires memory@.len() <= usize::MAX as nat,
    ensures match load_le_i32(memory@, pos as nat) {
        Some(value) => result == Ok(value as u64),
        None => result == Err(Trap::MemoryOutOfBounds),
    },
"""
STORE_CONTRACT = """
    requires old(memory)@.len() <= usize::MAX as nat,
    ensures match store_le_i32(old(memory)@, pos as nat, raw_slot_i32(value)) {
        Some(written) => result == Ok(()) && final(memory)@ == written,
        None => result == Err(Trap::MemoryOutOfBounds) && final(memory)@ == old(memory)@,
    },
"""
LOAD_FROM_CONTRACT = LOAD_CONTRACT.replace("pos as nat", "addr as nat + offset as nat")
STORE_TO_CONTRACT = STORE_CONTRACT.replace("pos as nat", "addr as nat + offset as nat")
LOAD_GHOST = """
        proof {
            assert(bytes@ == memory@.subrange(pos as int, pos as int + 4));
            assert(bytes@.len() == 4);
            let a = bytes@[0]; let b = bytes@[1]; let c = bytes@[2]; let d = bytes@[3];
            assert((a as u64) | ((b as u64) << 8) | ((c as u64) << 16) | ((d as u64) << 24)
                == ((a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)) as u64) by(bit_vector);
        }
"""
STORE_GHOST = """
        proof {
            assert(bytes@.len() == 4);
            assert((value >> 8u64) as u8 == ((value as u32) >> 8u32) as u8) by(bit_vector);
            assert((value >> 16u64) as u8 == ((value as u32) >> 16u32) as u8) by(bit_vector);
            assert((value >> 24u64) as u8 == ((value as u32) >> 24u32) as u8) by(bit_vector);
            lemma_raw_slot_i32(value);
            assert(bytes@[0] == value as u8);
            assert((value as u8) == ((value as u32) as u8)) by(bit_vector);
            assert(bytes@[0] == value as u32 as u8);
            assert(bytes@[1] == (value >> 8u64) as u8);
            assert(bytes@[2] == (value >> 16u64) as u8);
            assert(bytes@[3] == (value >> 24u64) as u8);
            assert(bytes@ =~= seq![value as u32 as u8,
                ((value as u32) >> 8u32) as u8,
                ((value as u32) >> 16u32) as u8,
                ((value as u32) >> 24u32) as u8]);
        }
"""
SPEC = """
pub open spec fn typed_value(x: Seq<u64>) -> u64 { raw_slot_i32(x[1]) as u64 }
pub open spec fn in_bounds(memory: Seq<u8>, x: Seq<u64>) -> bool {
    x[0] as nat + 4 <= memory.len()
}
pub open spec fn written(memory: Seq<u8>, x: Seq<u64>) -> Seq<u8> {
    store_le_i32(memory, x[0] as nat, raw_slot_i32(x[1])).unwrap()
}
pub open spec fn partial_slots(x: Seq<u64>) -> Seq<u64> {
    seq![x[0], x[1], typed_value(x), x[1]]
}
pub open spec fn memory_outcome(entry: Seq<u64>, after: Seq<u64>,
    memory: Seq<u8>, new_memory: Seq<u8>, fuel:u64, remaining:u64,
    result: Result<Step,Trap>) -> bool
{
    if fuel < 5 {
        result == Err(Trap::FuelExhausted) && remaining == fuel && after == entry
            && new_memory == memory
    } else if !in_bounds(memory, entry) {
        result == Err(Trap::MemoryOutOfBounds) && remaining == fuel - 5
            && after == seq![entry[0], entry[1], entry[0], entry[1]]
            && new_memory == memory
    } else if fuel == 5 {
        result == Err(Trap::FuelExhausted) && remaining == 0
            && after == partial_slots(entry) && new_memory == written(memory, entry)
    } else {
        result == Ok(Step::Return) && remaining == fuel - 6
            && after == seq![typed_value(entry), entry[1], typed_value(entry), entry[1]]
            && new_memory == written(memory, entry)
    }
}
"""
DISPATCH_CONTRACT = """
    requires old(x)@.len() == 4, pc == 0,
        old(x)@[0] <= u32::MAX as u64,
        old(rt).memory@.len() <= usize::MAX as nat,
        old(rt).memory@.len() <= 4294967296nat,
    ensures final(hi)@ == old(hi)@,
        final(rt).globals@ == old(rt).globals@,
        memory_outcome(old(x)@, final(x)@, old(rt).memory@, final(rt).memory@,
            old(rt).limits.fuel, final(rt).limits.fuel, result),
"""
GHOST = """
let ghost entry = x@;
let ghost entry_hi = hi@;
let ghost entry_fuel = rt.limits.fuel;
let ghost entry_memory = rt.memory@;
let ghost entry_globals = rt.globals@;
"""
LOOP = """loop
    invariant entry == old(x)@,
        entry_hi == old(hi)@, entry_fuel == old(rt).limits.fuel,
        entry_memory == old(rt).memory@, entry_globals == old(rt).globals@,
        entry.len() == 4, x@.len() == 4,
        entry[0] <= u32::MAX as u64,
        entry_memory.len() <= usize::MAX as nat,
        entry_memory.len() <= 4294967296nat,
        rt.memory@.len() == entry_memory.len(),
        hi@ == entry_hi, rt.globals@ == entry_globals,
        pc == 0 || pc == 5,
        if pc == 0 { x@ == entry && rt.memory@ == entry_memory && rt.limits.fuel == entry_fuel }
        else { entry_fuel >= 5 && rt.limits.fuel == entry_fuel - 5
            && in_bounds(entry_memory, entry)
            && x@ == partial_slots(entry)
            && rt.memory@ == written(entry_memory, entry) },
    decreases if pc == 0 { 1nat } else { 0nat },
{"""
BEFORE_WINDOW = """
proof {
    assert(x@ =~= seq![entry[0], entry[1], entry[0], entry[1]]);
    assert(rt.memory@ == entry_memory);
}
"""
AFTER_WINDOW = """
proof {
    assert(span2@ == entry_memory.subrange(entry[0] as int, entry[0] as int + 4));
    assert(span2@.len() == 4);
    assert(in_bounds(entry_memory, entry));
    lemma_little_endian_roundtrip(span2@, 0nat, raw_slot_i32(entry[1]));
    lemma_little_endian_roundtrip(entry_memory, entry[0] as nat, raw_slot_i32(entry[1]));
}
let ghost before_span = span2@;
"""
AFTER_STORE = """
proof {
    assert(span2@ == store_le_i32(before_span, 0nat, raw_slot_i32(entry[1])).unwrap());
    assert(load_le_i32(span2@, 0nat) == Some(raw_slot_i32(entry[1])));
}
"""
AFTER_LOAD = """
proof {
    assert(x@[2] == typed_value(entry));
    assert(x@ =~= partial_slots(entry));
    let after = rt.memory@;
    let updated = written(entry_memory, entry);
    assert(after.len() == updated.len());
    assert forall |i:int| 0 <= i < after.len() implies #[trigger] after[i] == updated[i] by {
        if i >= entry[0] as int && i < entry[0] as int + 4 {
            assert(after[i] == updated[i]);
        }
    }
    assert(after =~= updated);
}
"""
AFTER_COPY = """
proof {
    assert(x@[0] == typed_value(entry));
    assert(x@ =~= seq![typed_value(entry), entry[1], typed_value(entry), entry[1]]);
}
"""
BRIDGE = """
pub fn verify_memory(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize)
    -> (result: Result<Step,Trap>)
    requires old(x)@.len() == 4,
        old(x)@[0] <= u32::MAX as u64,
        old(rt).memory@.len() <= usize::MAX as nat,
        old(rt).memory@.len() <= 4294967296nat,
    ensures
        memory_outcome(old(x)@, final(x)@, old(rt).memory@, final(rt).memory@,
            old(rt).limits.fuel, final(rt).limits.fuel, result),
        final(rt).globals@ == old(rt).globals@,
        final(hi)@ == old(hi)@,
        old(rt).limits.fuel < 5 ==> model_store(final(rt)) == model_store(old(rt)),
        old(rt).limits.fuel >= 5 && !in_bounds(old(rt).memory@, old(x)@) ==>
            wasm_memory_roundtrip(raw_slot_i32(old(x)@[0]), raw_slot_i32(old(x)@[1]), model_store(old(rt)))
                == Transition::Trap(TrapKind::MemoryOutOfBounds, model_store(final(rt))),
        old(rt).limits.fuel >= 5 && in_bounds(old(rt).memory@, old(x)@) ==>
            wasm_memory_roundtrip(raw_slot_i32(old(x)@[0]), raw_slot_i32(old(x)@[1]), model_store(old(rt)))
                == Transition::Return(seq![Value::I32(final(x)@[2] as u32)], model_store(final(rt))),
{
    let ghost a = x@[0];
    let ghost v = x@[1];
    let ghost fuel = rt.limits.fuel;
    let ghost store = model_store(rt);
    proof {
        lemma_raw_slot_i32(a);
        assert(raw_slot_i32(a) as u64 == a);
        lemma_raw_slot_i32(v);
        lemma_wasm_memory_roundtrip(raw_slot_i32(a), raw_slot_i32(v), store);
    }
    let result = f0(rt,x,hi,0usize,base);
    proof {
        let after = model_store(rt);
        assert(after.globals =~= store.globals);
        if fuel < 5 || !in_bounds(store.memories[0], old(x)@) {
            assert(after.memories =~= store.memories);
        } else {
            let updated = store_le_i32(store.memories[0], a as nat, raw_slot_i32(v)).unwrap();
            assert(after.memories =~= seq![updated]);
            assert(x@[2] == raw_slot_i32(v) as u64);
            assert(x@[2] as u32 == raw_slot_i32(v));
            assert(valid_memory_arg(store.memories[0], memory_roundtrip_arg()));
            assert(store.memories.len() == 1);
            assert(raw_slot_i32(a) as nat == a as nat);
            assert(store.memories.update(0, updated) =~= after.memories);
            assert(after == Store { memories: store.memories.update(0, updated), ..store });
            assert(memory_roundtrip_expected(raw_slot_i32(a), raw_slot_i32(v), store)
                == Transition::Return(seq![Value::I32(raw_slot_i32(v))], after));
            assert(wasm_memory_roundtrip(raw_slot_i32(a), raw_slot_i32(v), store)
                == Transition::Return(seq![Value::I32(raw_slot_i32(v))], after));
        }
    }
    result
}
"""

def contract_signature(signature, old, new, contract, body):
    return replace_once(signature,old,new)+contract+body

def native_overlay(runtime, tail):
    addr = function_parts(runtime, ADDRESS_SIG)
    win = function_parts(runtime, WINDOW_SIG)
    load_at = function_parts(runtime, LOAD_AT)
    store_at = function_parts(runtime, STORE_AT)
    load_from = function_parts(runtime, LOAD_FROM)
    store_to = function_parts(runtime, STORE_TO)
    a = replace_once(addr[1], "|n| usize::try_from(n).ok()", ADDRESS_CLOSURE)
    w = replace_once(win[1], "|m| m.get_mut(..len)", WINDOW_CLOSURE)
    l = replace_once(load_at[1], "        Ok((bytes[0]", LOAD_GHOST + "        Ok((bytes[0]")
    s = replace_once(store_at[1], "        Ok(())", STORE_GHOST + "        Ok(())")
    if (replace_once(a, ADDRESS_CLOSURE, "|n| usize::try_from(n).ok()") != addr[1]
        or replace_once(w, WINDOW_CLOSURE, "|m| m.get_mut(..len)") != win[1]
        or replace_once(l, LOAD_GHOST, "") != load_at[1]
        or replace_once(s, STORE_GHOST, "") != store_at[1]):
        raise ValueError("native helper annotation erasure differs")
    prefix = RUNTIME_PREFIX.replace("FuelExhausted }", "FuelExhausted, MemoryOutOfBounds }")
    methods = [
        contract_signature(win[0],"-> Result<&mut [u8], Trap>","-> (result: Result<&mut [u8], Trap>)",WINDOW_CONTRACT,w),
        contract_signature(load_at[0],"-> Result<u64, Trap>","-> (result: Result<u64, Trap>)",LOAD_CONTRACT,l),
        contract_signature(store_at[0],"-> Result<(), Trap>","-> (result: Result<(), Trap>)",STORE_CONTRACT,s),
        contract_signature(load_from[0],"-> Result<u64, Trap>","-> (result: Result<u64, Trap>)",LOAD_FROM_CONTRACT,load_from[1]),
        contract_signature(store_to[0],"-> Result<(), Trap>","-> (result: Result<(), Trap>)",STORE_TO_CONTRACT,store_to[1]),
    ]
    addr_overlay=contract_signature(addr[0],"-> Result<usize, Trap>","-> (result: Result<usize, Trap>)",ADDRESS_CONTRACT,a)
    source = prefix + "{\n" + tail + "\n" + "\n".join(methods) + "\n}\n" + addr_overlay
    return source, {label:digest(part[1].encode()) for label,part in
        zip(("effective_address","checked_window","load_u32_at","store_u32_at","load_u32_from","store_u32_to"),
            (addr,win,load_at,store_at,load_from,store_to))}

def annotate_dispatch(body):
    x=replace_once("{" + GHOST + body[1:], "loop{", LOOP)
    x=replace_once(x,"let span2=Runtime::checked_window",BEFORE_WINDOW+"let span2=Runtime::checked_window")
    insertions = (
        ("let span2=Runtime::checked_window(&mut rt.memory,x[2],0,4)?;",AFTER_WINDOW),
        ("Runtime::store_u32_to(span2,0,0,x[3])?;",AFTER_STORE),
        ("x[2]=Runtime::load_u32_from(span2,0,0)?;",AFTER_LOAD),
    )
    for marker, ghost in insertions:
        # Negative variants retain the same contract and ghost proof.
        if marker not in x and marker.startswith("Runtime::store_u32_to"):
            marker=marker.replace("x[3]","x[3]^1")
        x=replace_once(x,marker,marker+ghost)
    x=replace_once(x,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(x,LOOP,"loop{")
    for ghost in (BEFORE_WINDOW,AFTER_WINDOW,AFTER_STORE,AFTER_LOAD,AFTER_COPY):
        erased=replace_once(erased,ghost,"")
    if "{" + erased[1+len(GHOST):] != body:
        raise ValueError("dispatcher annotation erasure differs")
    return x

def check_result(code, stdout, filename, name):
    m=re.search(r"verification results:: (\d+) verified, (\d+) errors",stdout)
    if not m:
        raise RuntimeError("missing exact verifier result")
    verified,errors=map(int,m.groups())
    diagnostics=[line for line in re.findall(r"^error: (.+)$",stdout,re.M)
                 if not line.startswith("aborting due to")]
    if name=="positive":
        if code!=0 or errors!=0 or verified==0 or diagnostics:
            raise RuntimeError("positive memory proof failed")
        expected=None
    else:
        if name=="wrong_store":
            expected="assert(span2@ == store_le_i32(before_span, 0nat, raw_slot_i32(entry[1])).unwrap());"
            valid=diagnostics==["assertion failed"] and expected in stdout
        else:
            expected="actual dispatcher metering invariant or outcome postcondition"
            allowed={"invariant not satisfied at end of loop body", "postcondition not satisfied"}
            valid=(bool(diagnostics) and len(diagnostics)<=2 and set(diagnostics)<=allowed
                   and ("invariant not satisfied at end of loop body" not in diagnostics or "entry_fuel - 5" in stdout)
                   and ("postcondition not satisfied" not in diagnostics or "memory_outcome(old(x)@" in stdout))
        if code!=1 or errors!=1 or filename not in stdout or not valid:
            raise RuntimeError("negative memory proof rejected unexpected obligation")
    return {"exit":code,"verified":verified,"errors":errors,
        "expected_diagnostic":expected,"diagnostic_headings":diagnostics,
        "log_sha256":digest(stdout.encode())}

def verify(verus, file, name, timeout):
    proc=subprocess.run([str(verus),"--crate-type","lib","--num-threads","1","--no-cheating",file.name],
        cwd=file.parent,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=timeout)
    file.with_suffix(".log").write_text(proc.stdout)
    print(proc.stdout,end="")
    return check_result(proc.returncode,proc.stdout,file.name,name)

def run(args):
    output=args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    wat=output/"input.wat";wat.write_bytes(WAT)
    guest=output/"guest"
    subprocess.run([str(args.igata_bin),"compile",str(wat),"-o",str(guest)],check=True,timeout=args.timeout)
    paths={name:guest/name for name in ("src/runtime.rs","src/lib.rs","src/part0.rs","Cargo.toml")}
    data={name:path.read_bytes() for name,path in paths.items()}
    runtime=data["src/runtime.rs"].decode()
    part=data["src/part0.rs"].decode()
    library=data["src/lib.rs"].decode()
    wide=re.findall(r"pub const WIDE:bool=false;",library)
    if len(wide)!=1:raise ValueError("unsupported wide signature")
    wrap_sig="pub fn export_memory_roundtrip(&mut self,a0:i32,a1:i32)->Result<i32,Trap>"
    wrapper=function_parts(library,wrap_sig)
    if wrapper[1]!="{let v=self.execute(0,&[a0 as u32 as u64,a1 as u32 as u64,])?;Ok(v[0] as i32)}":
        raise ValueError("unexpected typed export ABI")
    whole_tick,tail=tick_tail(runtime)
    native,helper_hashes=native_overlay(runtime,tail)
    signature,body=function_parts(part,DISPATCH_SIG)
    proof=output/"proof";proof.mkdir()
    semantics=args.semantics.read_bytes();(proof/"wasm_semantics.rs").write_bytes(semantics)
    candidates={
        "positive":body,
        "wrong_store":replace_once(body,"Runtime::store_u32_to(span2,0,0,x[3])?;","Runtime::store_u32_to(span2,0,0,x[3]^1)?;"),
        "wrong_fuel":replace_once(body,"rt.tick(5)?;","rt.tick(4)?;"),
    }
    results={}
    for name,candidate in candidates.items():
        source=native+"\n"+wide[0]+"\n"+SPEC+contract_signature(signature,
            "->Result<Step,Trap>","->(result: Result<Step, Trap>)",DISPATCH_CONTRACT,
            annotate_dispatch(candidate))+BRIDGE+"\n}\n"
        file=proof/(name+".rs");file.write_text(source)
        results[name]=verify(args.verus,file,name,args.timeout)
        if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
            raise RuntimeError("negative unexpected proof count")
    if any(paths[n].read_bytes()!=b for n,b in data.items()):
        raise RuntimeError("proof modified actual ordinary generated files")
    evidence={
        "scope":"actual fused i32 memory dispatcher and six actual native address/window/word helpers; typed ABI address, arbitrary store memory <= 2^32 and usize max, no external polling",
        "native_polling_link_execute_refinement":"unproved",
        "other_generic_load_store_widths":"unproved",
        "igata_binary_sha256":digest(args.igata_bin.read_bytes()),
        "wat_sha256":digest(WAT),
        "emitted_part_sha256":digest(data["src/part0.rs"]),
        "native_runtime_sha256":digest(data["src/runtime.rs"]),
        "ordinary_library_sha256":digest(data["src/lib.rs"]),
        "ordinary_manifest_sha256":digest(data["Cargo.toml"]),
        "native_body_sha256":helper_hashes,
        "native_tick_body_sha256":digest(whole_tick.encode()),
        "native_tick_tail_sha256":digest(tail.encode()),
        "native_export_wrapper_sha256":digest("".join(wrapper).encode()),
        "independent_semantics_sha256":digest(semantics),
        "verifier_version":subprocess.check_output([str(args.verus),"--version"],text=True).strip(),
        "results":results,
    }
    (output/"evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args();a.igata_bin=a.igata_bin.resolve(strict=True);a.verus=a.verus.resolve(strict=True);a.semantics=a.semantics.resolve(strict=True)
    run(a)
if __name__=="__main__":
    main()
