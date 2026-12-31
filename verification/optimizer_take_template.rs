//! Proof-only projection of the exact Expressions::take body.
//! Text payloads use opaque tokens; no formatting or native ownership
//! of the real String values is asserted.
use vstd::prelude::*;

verus! {

pub enum Value {
    Slot(usize),
    Word(usize),
    Bits(u64),
    Term(u64),
    Choice(u64),
    WordChoice(u64),
}

pub struct Expressions {
    pub pending: Vec<(usize, Value)>,
    pub ops: usize,
}

impl Expressions {
    // The real caller's pending-top/height invariant is a precondition;
    // proving each emit call site supplies it remains an obligation.
    pub fn take(&mut self, slot: usize) -> (result: Value)
        requires old(self).pending@.len() == 0 || old(self).pending@.last().0 == slot,
        ensures final(self).ops == old(self).ops
            && if old(self).pending@.len() == 0 {
                final(self).pending@ == old(self).pending@ && result == Value::Slot(slot)
            } else {
                final(self).pending@ == old(self).pending@.subrange(0, old(self).pending@.len() as int - 1)
                    && result == old(self).pending@.last().1
            },
@ACTUAL_TAKE_BODY@
}

}
