// Shared by generated code shards and the main instance. Store indices of
// validated bindings instead of pointers into generated static tables.
use super::ComponentValue;
use std::collections::{BTreeMap, BTreeSet};

/// Outcome of a cooperative host call. Tokens are private to the host.
#[derive(Clone, Debug)]
pub enum ComponentCall {
    Ready(Option<ComponentValue>),
    Pending(u64),
    Cancelled,
}

#[derive(Clone, Debug, Default)]
pub struct Scheduler {
    pub owner: u32,
    pub parked_handles: usize,
    pub parked_errors: usize,
    pub parked: BTreeMap<u32, Box<super::ComponentResources>>,
    pub task: Option<Task>,
    pub pressure: u16,
    pub sets: BTreeSet<u32>,
    pub membership: BTreeMap<u32, u32>,
    pub tasks: BTreeMap<u32, Subtask>,
    pub loans: BTreeMap<u32, Vec<u32>>,
    pub lent: BTreeMap<u32, u32>,
    pub outstanding: usize,
    pub ends: BTreeMap<u32, Endpoint>,
    pub inputs: BTreeMap<u32, std::collections::VecDeque<ComponentValue>>,
    pub errors: BTreeMap<u32, String>,
    pub error_bytes: usize,
    pub cursor: u32,
}

impl Scheduler {
    pub fn count(&self) -> usize {
        self.parked_handles
            + self.sets.len()
            + self.tasks.len()
            + self.ends.len()
            + self.errors.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Task {
    pub lift: usize,
    pub nesting: usize,
    pub context: u64,
    pub cancellation: bool,
    pub cancelled: bool,
    pub result: Option<Option<ComponentValue>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Subtask {
    pub binding: usize,
    pub token: u64,
    pub destination: usize,
    pub cancelling: bool,
    pub delivered: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Buffer {
    pub binding: usize,
    pub ptr: usize,
    pub len: usize,
    pub progress: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Endpoint {
    pub binding: usize,
    pub peer: u32,
    pub write: bool,
    pub done: bool,
    pub host: bool,
    pub host_id: u32,
    pub buffer: Option<Buffer>,
    pub event: Option<u32>,
}
