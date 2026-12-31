// Non-recursive representation of one-shot continuations. The current
// activation lives in Instance. Only suspended contexts own saved registers.
extern crate alloc;

use self::alloc::{collections::BTreeMap, sync::Arc, vec, vec::Vec};
use super::Trap;
use core::mem;
pub type Location = (usize, usize, usize);

#[derive(Clone, Copy, Debug)]
pub enum Handler {
    Label(u32, usize, usize),
    Switch(u32),
}

#[derive(Debug)]
pub enum Transfer {
    Resume {
        lo: usize,
        count: usize,
        pc: usize,
        handlers: &'static [Handler],
        throw: Option<u32>,
        reference: bool,
    },
    Suspend {
        lo: usize,
        count: usize,
        pc: usize,
        tag: u32,
    },
    Switch {
        lo: usize,
        count: usize,
        pc: usize,
        tag: u32,
    },
}

#[derive(Clone, Debug)]
pub enum Handlers {
    Static(&'static [Handler]),
    Owned(Arc<[Handler]>),
}
impl Default for Handlers {
    fn default() -> Self {
        Self::Static(&[])
    }
}
impl Handlers {
    fn get(&self) -> &[Handler] {
        match self {
            Self::Static(h) => h,
            Self::Owned(h) => h,
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct Context {
    pub at: Location,
    pub frames: Vec<Location>,
    pub low: Vec<u64>,
    pub high: Vec<u64>,
    pub dst: usize,
    pub handlers: Handlers,
}

impl Context {
    pub fn size(&self) -> usize {
        1 + self.low.len() + self.frames.len()
    }
    pub fn supply(
        &mut self,
        low: &[u64],
        high: &[u64],
        wide: bool,
        limit: usize,
    ) -> Result<(), Trap> {
        let end = self
            .dst
            .checked_add(low.len())
            .filter(|n| *n <= limit && self.low.len() <= limit)
            .ok_or(Trap::StackOverflow)?;
        self.low.resize(self.low.len().max(end), 0);
        self.low[self.dst..end].copy_from_slice(low);
        if wide {
            self.high.resize(self.high.len().max(end), 0);
            self.high[self.dst..end].fill(0);
            self.high[self.dst..self.dst + high.len()].copy_from_slice(high);
        }
        self.dst = end;
        Ok(())
    }
}

#[derive(Default, Clone, Debug)]
pub struct Store {
    active: Vec<Context>,
    active_depth: usize,
    parked: BTreeMap<u64, Vec<Context>>,
    saved: BTreeMap<u64, Vec<Context>>,
    next: u64,
    // Both suspended callers and parked continuations count against the
    // slot limit. Cache these totals so nested resumes stay linear overall.
    used: usize,
}
impl Store {
    pub fn roots(&self, out: &mut Vec<u64>) {
        for ctx in self
            .active
            .iter()
            .chain(self.saved.values().flatten())
            .chain(self.parked.values().flatten())
        {
            out.extend_from_slice(&ctx.low);
        }
    }
    // Canonical threads isolate their resume chains but share the same
    // guest continuation namespace. Keep parked parents rooted and charged.
    pub fn park(&mut self) -> Option<u64> {
        if self.active.is_empty() {
            return None;
        }
        let id = self.next;
        self.next += 1;
        self.active_depth = 0;
        self.parked.insert(id, mem::take(&mut self.active));
        Some(id)
    }
    pub fn restore(&mut self, id: Option<u64>) -> Result<(), Trap> {
        if !self.active.is_empty() {
            return Err(Trap::InvalidReference);
        }
        if let Some(id) = id {
            self.active = self.parked.remove(&id).ok_or(Trap::InvalidReference)?;
            self.active_depth = self.active.iter().map(|c| c.frames.len() + 1).sum();
        }
        Ok(())
    }
    pub fn discard(&mut self, id: Option<u64>) -> Result<(), Trap> {
        if let Some(id) = id {
            let chain = self.parked.remove(&id).ok_or(Trap::InvalidReference)?;
            self.used -= chain.iter().map(Context::size).sum::<usize>();
        }
        Ok(())
    }
    pub fn remaining(&self, max: usize) -> Result<usize, Trap> {
        max.checked_sub(self.used).ok_or(Trap::StackOverflow)
    }
    pub fn depth(&self) -> usize {
        self.active_depth
    }
    pub fn push(&mut self, ctx: Context) {
        self.active_depth += 1 + ctx.frames.len();
        self.used += ctx.size();
        self.active.push(ctx);
    }
    pub fn extend(&mut self, stack: Vec<Context>) {
        for ctx in stack {
            self.push(ctx);
        }
    }
    fn release(&mut self, ctx: &Context) {
        self.active_depth -= 1 + ctx.frames.len();
        self.used -= ctx.size();
    }
    pub fn pop(&mut self) -> Option<Context> {
        let ctx = self.active.pop()?;
        self.release(&ctx);
        Some(ctx)
    }
    pub fn split_off(&mut self, index: usize) -> Vec<Context> {
        let stack = self.active.split_off(index);
        for ctx in &stack {
            self.release(ctx);
        }
        stack
    }
    pub fn clear_active(&mut self) {
        while self.pop().is_some() {}
    }
    pub fn store(&mut self, stack: Vec<Context>, limit: usize) -> Result<u64, Trap> {
        let n = stack.iter().map(Context::size).sum::<usize>();
        if n > limit.saturating_sub(self.used) || self.next >= (1 << 60) {
            return Err(Trap::ResourceLimitExceeded);
        }
        let id = (1u64 << 61) | self.next;
        self.next += 1;
        self.used += n;
        self.saved.insert(id, stack);
        Ok(id)
    }
    pub fn take(&mut self, id: u64) -> Result<Vec<Context>, Trap> {
        if id == u64::MAX {
            return Err(Trap::NullReference);
        }
        let v = self.saved.remove(&id).ok_or(Trap::InvalidReference)?;
        self.used -= v.iter().map(Context::size).sum::<usize>();
        Ok(v)
    }
    pub fn new_func(&mut self, id: usize, limit: usize) -> Result<u64, Trap> {
        self.store(
            vec![Context {
                at: (id, 0, 0),
                ..Context::default()
            }],
            limit,
        )
    }
    pub fn bind(
        &mut self,
        id: u64,
        low: &[u64],
        high: &[u64],
        wide: bool,
        limit: usize,
    ) -> Result<u64, Trap> {
        let mut stack = self.take(id)?;
        stack
            .last_mut()
            .ok_or(Trap::InvalidReference)?
            .supply(low, high, wide, limit)?;
        self.store(stack, limit)
    }
    pub fn find(&self, tag: u32, switch: bool) -> Result<(usize, Handler), Trap> {
        self.find_by(tag, switch, |a, b| a == b)
    }
    pub fn find_by(
        &self,
        tag: u32,
        switch: bool,
        same: impl Fn(u32, u32) -> bool,
    ) -> Result<(usize, Handler), Trap> {
        for (i, parent) in self.active.iter().enumerate().rev() {
            for &h in parent.handlers.get() {
                match h {
                    Handler::Label(t, ..) if !switch && same(t, tag) => return Ok((i, h)),
                    Handler::Switch(t) if switch && same(t, tag) => return Ok((i, h)),
                    _ => {}
                }
            }
        }
        Err(Trap::UnhandledSuspension(tag))
    }
}
