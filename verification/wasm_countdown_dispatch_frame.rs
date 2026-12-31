
use vstd::prelude::*;
#[path="wasm_countdown_derived.rs"] pub mod inferred;
use inferred::wasm::*;
verus! {
pub enum Trap { StackOverflow, Unreachable, FuelExhausted }
pub enum Step { Return }

pub struct Limits { pub fuel: u64 }
pub struct Runtime {
    pub limits: Limits,
    pub memory: Vec<u8>,
    pub globals: Vec<u64>,
}
pub open spec fn model_store(rt: &Runtime) -> Store {
    Store {
        memories: seq![rt.memory@],
        globals: Seq::new(rt.globals@.len(), |i: int|
            Global { value: Value::I64(rt.globals@[i]), mutable: true }),
    }
}

impl Runtime {
    // The host cancel/deadline prefix of actual Runtime::tick is
    // out of scope; this synchronous fuel model is independently verified, not native code.
    pub fn tick(&mut self, cost: u64) -> (result: Result<(), Trap>)
        ensures
            final(self).memory@ == old(self).memory@,
            final(self).globals@ == old(self).globals@,
            if old(self).limits.fuel >= cost {
                result == Ok(()) && final(self).limits.fuel == old(self).limits.fuel - cost
            } else {
                result == Err(Trap::FuelExhausted)
                    && final(self).limits.fuel == old(self).limits.fuel
            },
{
if self.limits.fuel<cost {return Err(Trap::FuelExhausted);} self.limits.fuel-=cost;Ok(())}
}
pub const WIDE:bool=false;

pub open spec fn total_cost(input: u32) -> int {
    9 + 12 * (input as int)
}
pub open spec fn final_count(entry: Seq<u64>, current: Seq<u64>) -> bool {
    current.len() == 4 && current[0] == entry[0] as u32 as u64
        && current[1] == entry[0] as u32 as u64
        && current[2] == entry[0] as u32 as u64
        && current[3] == entry[3]
}

pub open spec fn available_iterations(input:u32,fuel:u64)->int {
    if fuel<4u64 {0} else {
        let budget=(fuel as int-4)/12;
        if budget<input as int {budget} else {input as int}
    }
}
pub open spec fn failure_remaining(input:u32,fuel:u64)->int {
    if fuel<4u64 {fuel as int} else {
        let done=available_iterations(input,fuel);
        let rest=fuel as int-4-12*done;
        if rest<3 {rest} else if done<input as int {rest-3} else {0}
    }
}
pub open spec fn failure_progress(entry:Seq<u64>,current:Seq<u64>,fuel:u64)->bool {
    if fuel<4u64 {current==entry} else {
        let n=entry[0] as u32;
        let done=available_iterations(n,fuel);
        current.len()==4 && current[1] as int==done
        && (current[0] as u32) as int==n as int-done
        && current[3]==entry[3]
    }
}
proof fn lemma_progress_checkpoint(input:u32,fuel:u64,done:int,rest:int)
    requires fuel>=4u64, 0<=done<=input as int,
        0<=rest, fuel as int==4+12*done+rest,
        if done<input as int {rest<12} else {rest<5},
    ensures available_iterations(input,fuel)==done,
        failure_remaining(input,fuel)==
            if rest<3 {rest} else if done<input as int {rest-3} else {0},
{
    let avail=fuel as int-4;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(avail,12);
    assert(avail==12*(avail/12)+avail%12);
    assert(0<=avail%12<12);
    assert(avail==12*done+rest);
    if done<input as int {
        assert(rest<12);
        if avail/12<done {
            assert(avail/12<=done-1);
            assert(avail<12*done);
            assert(false);
        }
        if avail/12>done {
            assert(avail/12>=done+1);
            assert(avail>=12*(done+1));
            assert(false);
        }
        assert(avail/12==done);
    } else {
        if avail/12<done {
            assert(avail/12<=done-1);
            assert(avail<12*done);
            assert(false);
        }
        assert(avail/12>=done);
    }
}

pub open spec fn failure_exact_frame(entry:Seq<u64>,current:Seq<u64>,fuel:u64)->bool {
    if fuel<4u64 {current==entry} else {
        let n=entry[0] as u32;
        let done=available_iterations(n,fuel);
        let rest=fuel as int-4-12*done;
        current.len()==4
        && current[0]==if done==0 {entry[0]} else {(n as int-done) as u64}
        && current[1] as int==done
        && current[2]==if rest<3 {
            if done==0 {entry[2]} else {0u64}
        } else if done<n as int {0u64}
        else if rest==3 {1u64}
        else {done as u64}
        && current[3]==entry[3]
    }
}
pub open spec fn countdown_outcome(entry: Seq<u64>, current: Seq<u64>,
    fuel: u64, remaining: u64, result: Result<Step, Trap>) -> bool
{
    if fuel as int >= total_cost(entry[0] as u32) {
        result == Ok(Step::Return)
        && remaining as int == fuel as int - total_cost(entry[0] as u32)
        && final_count(entry, current)
    } else {
        result == Err(Trap::FuelExhausted)
        && remaining <= fuel
        && remaining < 9u64
        && remaining as int == failure_remaining(entry[0] as u32,fuel)
        && failure_progress(entry,current,fuel)
        && failure_exact_frame(entry,current,fuel)
    }
}
pub fn f0(rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],mut pc:usize,base:usize)->(result: Result<Step, Trap>)
    requires old(x)@.len() == 4, pc == 0,
    ensures
        final(hi)@ == old(hi)@,
        model_store(final(rt)) == model_store(old(rt)),
        countdown_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
{
let ghost entry = x@;
let ghost entry_hi = hi@;
let ghost fuel0 = rt.limits.fuel;
let ghost memory0 = rt.memory@;
let ghost globals0 = rt.globals@;
let ghost initial = x[0] as u32;
if x.len()!=4{return Err(Trap::StackOverflow)}loop
 invariant
    entry == old(x)@,
    entry_hi == old(hi)@,
    fuel0 == old(rt).limits.fuel,
    memory0 == old(rt).memory@,
    globals0 == old(rt).globals@,
    initial == entry[0] as u32,
    entry.len() == 4,
    x@.len() == 4,
    x@[3] == entry[3],
    hi@ == entry_hi,
    rt.memory@ == memory0,
    rt.globals@ == globals0,
    pc == 0 || pc == 4 || pc == 18 || pc == 19,
    if pc == 0 {
        x@ == entry && rt.limits.fuel == fuel0
    } else if pc == 4 {
        x@[1] as int + (x@[0] as u32) as int == initial as int
        && x@[1] <= u32::MAX as u64
        && (if x@[1]==0u64 {
            x@[0]==entry[0] && x@[2]==entry[2]
        } else {
            x@[0]==(x@[0] as u32) as u64 && x@[2]==0u64
        })
        && fuel0 as int >= 4 + 12 * x@[1] as int
        && rt.limits.fuel as int == fuel0 as int - 4 - 12 * x@[1] as int
    } else if pc == 18 {
        x@[0] as u32 == 0u32
        && x@[1] == initial as u64
        && fuel0 as int >= 7 + 12 * initial as int
        && rt.limits.fuel as int == fuel0 as int - 7 - 12 * initial as int
        && x@[2]==1u64
        && (if initial==0u32 {x@[0]==entry[0]} else {x@[0]==0u64})
    } else {
        x@[0] as u32 == 0u32
        && x@[1] == initial as u64
        && x@[2] == initial as u64
        && fuel0 as int >= 8 + 12 * initial as int
        && rt.limits.fuel as int == fuel0 as int - 8 - 12 * initial as int
        && (if initial==0u32 {x@[0]==entry[0]} else {x@[0]==0u64})
    },
 decreases if pc == 0 { (3 * initial as int + 4) as nat }
    else if pc == 4 { 3 * inferred::rank(x@[0] as u32) + 3 }
    else if pc == 18 { 2nat } else { 1nat },
{match pc{0=>{rt.tick(4)?;x[1]=0u64;
pc=4;

},4=>{
proof {
    if rt.limits.fuel<3u64 {
        lemma_progress_checkpoint(initial,fuel0,x@[1] as int,rt.limits.fuel as int);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
        assert(failure_exact_frame(entry,x@,fuel0));
    }
}
rt.tick(3)?;x[2]=(x[0] as u32==0) as u64;
if x[2] as u32!=0{pc=18;continue;}

proof {
    if rt.limits.fuel<9u64 {
        assert(x@[0] as u32!=0u32);
        lemma_progress_checkpoint(initial,fuel0,x@[1] as int,rt.limits.fuel as int+3);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
        assert(failure_exact_frame(entry,x@,fuel0));
    }
}
rt.tick(9)?;let extra=(x[0] as u32 as u64).wrapping_sub(1).min(63).min(rt.limits.fuel/12);
let ghost batch_count = x@[1] as int;
let ghost batch_remaining = (x@[0] as u32) as int;
let ghost batch_fuel = rt.limits.fuel as int;
proof {
    assert(batch_remaining > 0);
    assert(extra <= 63u64);
    assert((extra as int) < batch_remaining);
    assert((extra as int) <= batch_fuel / 12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(batch_fuel, 12);
    assert(0 <= batch_fuel % 12);
    assert(12 * (batch_fuel / 12) <= batch_fuel);
    assert(12 * (extra as int) <= 12 * (batch_fuel / 12));
    assert(12 * (extra as int) <= batch_fuel);
}

        rt.limits.fuel-=extra*12;
        for _ in batch_iter: 0..=extra
 invariant
    entry == old(x)@,
    entry_hi == old(hi)@,
    fuel0 == old(rt).limits.fuel,
    memory0 == old(rt).memory@,
    globals0 == old(rt).globals@,
    entry.len() == 4,
    initial == entry[0] as u32,
    x@.len() == 4,
    x@[3] == entry[3],
    hi@ == entry_hi,
    rt.memory@ == memory0,
    rt.globals@ == globals0,
    pc == 4,
    batch_count >= 0,
    batch_remaining > extra as int,
    batch_count + batch_remaining == initial as int,
    batch_iter.seq().len() == extra as int + 1,
    0 <= batch_iter.index() <= batch_iter.seq().len(),
    inferred::inv(initial,x@[0] as u32,x@[1] as u32),
    x@[1] as int == batch_count + batch_iter.index(),
    (x@[0] as u32) as int == batch_remaining - batch_iter.index(),
    x@[1] <= u32::MAX as u64,
    x@[2]==0u64,
    if batch_count==0 && batch_iter.index()==0 {x@[0]==entry[0]}
    else {x@[0]==(x@[0] as u32) as u64},
    fuel0 as int >= 4 + 12 * (batch_count + extra as int + 1),
    rt.limits.fuel as int == fuel0 as int - 4 - 12 * (batch_count + extra as int + 1),
{
proof {
    assert(batch_iter.index() <= extra as int);
    assert(x@[0] as u32 > 0u32);
    assert(x@[1] < u32::MAX as u64);
    inferred::iteration(initial,x@[0] as u32,x@[1] as u32,model_store(rt));
}
x[1]=(x[1] as u32).wrapping_add(1u64 as u32) as u64;
x[0]=(x[0] as u32).wrapping_sub(1u64 as u32) as u64;
}pc=4;continue;
},18=>{
proof {
    if rt.limits.fuel<1u64 {
        lemma_progress_checkpoint(initial,fuel0,initial as int,rt.limits.fuel as int+3);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
        assert(failure_exact_frame(entry,x@,fuel0));
    }
}
rt.tick(1)?;x[2]=x[1];
pc=19;

},19=>{
proof {
    if rt.limits.fuel<1u64 {
        lemma_progress_checkpoint(initial,fuel0,initial as int,rt.limits.fuel as int+4);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
        assert(failure_exact_frame(entry,x@,fuel0));
    }
}
rt.tick(1)?;x.copy_within(2..3,0);if WIDE{hi.copy_within(2..3,0);}
return Ok(Step::Return);},
_=>return Err(Trap::Unreachable)}}}
pub fn verify_countdown(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize)
    -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 4,
    ensures
        model_store(final(rt)) == model_store(old(rt)),
        final(hi)@ == old(hi)@,
        countdown_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
        result == Ok(Step::Return) ==>
            wasm_countdown(raw_slot_i32(old(x)@[0])) == Some(final(x)@[0] as u32),
        result == Ok(Step::Return) ==> eval_steps(inferred::decoded(),countdown_initial(old(x)@[0] as u32,model_store(old(rt))),12*((old(x)@[0] as u32) as nat)+7)==Transition::Return(seq![Value::I32(final(x)@[0] as u32)],model_store(final(rt))),
        result == Err(Trap::FuelExhausted) && old(rt).limits.fuel>=4u64 ==>
            eval_steps(inferred::decoded(),countdown_head(old(x)@[0] as u32,0u32,model_store(old(rt))),
                12*(available_iterations(old(x)@[0] as u32,old(rt).limits.fuel) as nat))==
                Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,model_store(final(rt)))),

{
    let ghost raw = x@[0];let ghost n=raw as u32;let ghost f=rt.limits.fuel;let ghost s=model_store(rt);
    proof {inferred::finish(n,s);if f>=4u64{let k=available_iterations(n,f);assert(0<=k<=n as int);inferred::prefix(n,k as nat,s);}}
    proof {
        lemma_raw_slot_i32(raw);
        lemma_wasm_countdown(raw_slot_i32(raw));
    }
    f0(rt, x, hi, 0usize, base)
}

}
