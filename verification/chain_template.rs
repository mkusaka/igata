//! Proof-only model and annotation template for the emitted chain.
//! The runner substitutes the actual emitted function signatures and bodies.
//! Runtime below is a verified, no-interruption model, NOT the native
//! generated Runtime. The native cancellation/deadline wrapper is unproved.
use vstd::prelude::*;
mod wasm_semantics;
use wasm_semantics::*;

verus! {
pub enum Trap { StackOverflow, Unreachable, FuelExhausted }
pub enum Step { Return }

pub struct Runtime {
    pub fuel: u64,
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
    pub fn tick(&mut self, cost: u64) -> (result: Result<(), Trap>)
        ensures
            final(self).memory@ == old(self).memory@,
            final(self).globals@ == old(self).globals@,
            if old(self).fuel >= cost {
                result == Ok(()) && final(self).fuel == old(self).fuel - cost
            } else {
                result == Err(Trap::FuelExhausted)
                    && final(self).fuel == old(self).fuel
            },
    {
        self.fuel = self.fuel.checked_sub(cost).ok_or(Trap::FuelExhausted)?;
        Ok(())
    }
}

// @EMITTED_LEAF@

pub open spec fn leaf_slots(before: Seq<u64>, after: Seq<u64>) -> bool {
    after.len() == 3
    && after[0] == before[0] as u32 as u64
    && after[1] == before[0] as u32 as u64
    && after[2] == before[2]
}

// @EMITTED_DISPATCH@

// This wrapper relates the untouched generated dispatcher to the
// independent Wasm evaluator under the verified Runtime model.
pub fn verify_chain(
    rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize
) -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 3,
    ensures
        final(hi)@ == old(hi)@,
        model_store(final(rt)) == model_store(old(rt)),
        if old(rt).fuel < 9 {
            result == Err(Trap::FuelExhausted)
            && final(rt).fuel == old(rt).fuel
            && final(x)@ == old(x)@
            && meter_chain(raw_slot_i32(old(x)@[0]), model_store(old(rt)),
                old(rt).fuel as nat, false, false, false, false)
                == MeteredTransition::Trap(TrapKind::FuelExhausted, model_store(final(rt)),
                    final(rt).fuel as nat)
        } else if old(rt).fuel == 9 {
            result == Err(Trap::FuelExhausted)
            && final(rt).fuel == 0
            && leaf_slots(old(x)@, final(x)@)
            && meter_chain(raw_slot_i32(old(x)@[0]), model_store(old(rt)),
                old(rt).fuel as nat, false, false, false, false)
                == MeteredTransition::Trap(TrapKind::FuelExhausted, model_store(final(rt)),
                    final(rt).fuel as nat)
        } else {
            result == Ok(Step::Return)
            && final(rt).fuel == old(rt).fuel - 10
            && leaf_slots(old(x)@, final(x)@)
            && wasm_chain(raw_slot_i32(old(x)@[0])) == Some(final(x)@[0] as u32)
            && meter_chain(raw_slot_i32(old(x)@[0]), model_store(old(rt)),
                old(rt).fuel as nat, false, false, false, false)
                == MeteredTransition::Return(seq![Value::I32(final(x)@[0] as u32)],
                    model_store(final(rt)), final(rt).fuel as nat)
        },
{
    let ghost raw = x@[0];
    let ghost fuel = rt.fuel as nat;
    let ghost store = model_store(rt);
    proof {
        lemma_raw_slot_i32(raw);
        lemma_chain_identity(raw_slot_i32(raw));
        lemma_chain_no_interruptions(raw_slot_i32(raw), store, fuel);
    }
    let result = f0(rt, x, hi, 0usize, base);
    proof {
        assert(model_store(rt) == store);
    }
    result
}
}
