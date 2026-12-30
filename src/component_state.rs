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

/// A reference representation is rooted in its defining component even when
/// its owning handle is held by the host, a child or a suspended task.
#[derive(Clone, Debug)]
pub struct ObjectResource {
    pub kind: u32,
    pub raw: u64,
    pub holder: Option<u32>,
}

#[derive(Clone, Debug)]
pub enum RootCall {
    Queued(Vec<ComponentValue>, usize),
    Host(u64),
    Guest,
}

#[derive(Clone, Debug, Default)]
pub struct WaitableSet {
    pub members: usize,
    pub cursor: u32,
    // Unresolved subtasks require polling. Idle channel ends do not.
    pub ready: BTreeSet<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Scheduler {
    pub roots: BTreeMap<u64, (usize, RootCall, bool)>,
    pub queued_bytes: usize,
    pub handoff: Option<u64>,
    pub switching: bool,
    pub completed: BTreeMap<u64, Result<ComponentCall, super::Trap>>,
    pub background: BTreeMap<u64, usize>,
    pub objects: BTreeMap<u32, ObjectResource>,
    pub owner: u32,
    pub agents: Option<std::sync::Arc<AgentGroup>>,
    pub parallelism: Option<std::sync::Arc<std::sync::OnceLock<u32>>>,
    pub values: BTreeMap<&'static str, ComponentValue>,
    pub parked_handles: usize,
    pub parked_errors: usize,
    pub parked: BTreeMap<u32, Box<super::ComponentResources>>,
    pub task: Option<Task>,
    pub suspended: BTreeMap<u64, Task>,
    pub suspended_handles: usize,
    pub exclusive: Option<u64>,
    pub pressure: u16,
    pub waiting_to_enter: usize,
    pub legacy_wait_cancellation: bool,
    pub locked_down: bool,
    pub legacy_trap_recovery: bool,
    pub discard_error_messages: bool,
    pub adapter_context: Option<[u64; 2]>,
    pub sets: BTreeMap<u32, WaitableSet>,
    pub membership: BTreeMap<u32, u32>,
    pub tasks: BTreeMap<u32, Subtask>,
    /// Raw flat parameters retained until the callee accepts the task.
    pub starting: BTreeMap<u32, Vec<u64>>,
    /// Direct lowers have no guest-visible subtask handle. Keep the target
    /// lift and whether the original arguments may contain GC references.
    pub direct_starts: BTreeMap<u32, (usize, bool, Vec<u64>)>,
    pub loans: BTreeMap<u32, Vec<u32>>,
    pub lent: BTreeMap<u32, u32>,
    pub outstanding: usize,
    pub ends: BTreeMap<u32, Endpoint>,
    // Shared by all siblings and carried by the active table. Single-instance
    // stores leave this empty and access their local table directly.
    pub end_owners: BTreeMap<u32, u32>,
    pub inputs: BTreeMap<u32, std::collections::VecDeque<ComponentValue>>,
    pub errors: BTreeMap<u32, String>,
    pub error_bytes: usize,
}

impl ComponentValue {
    pub fn source_roots(&self, roots: &mut Vec<u64>) {
        match self {
            Self::GcSource(raw, ..) => roots.push(*raw),
            Self::Product(fields) | Self::List(fields) => {
                for value in fields {
                    value.source_roots(roots);
                }
            }
            Self::Case(_, Some(value)) => value.source_roots(roots),
            _ => {}
        }
    }
}
impl Scheduler {
    /// Keep the reverse index in handle order for fair round-robin polling.
    pub fn join_waitable(&mut self, id: u32, set: u32) {
        if self.membership.get(&id) == Some(&set) {
            return;
        }
        self.leave_waitable(id);
        self.membership.insert(id, set);
        let target = self.sets.get_mut(&set).expect("validated waitable set");
        target.members += 1;
        if self.tasks.get(&id).is_some_and(|t| !t.delivered)
            || self.ends.get(&id).is_some_and(|e| e.event.is_some())
        {
            target.ready.insert(id);
        }
    }

    pub fn leave_waitable(&mut self, id: u32) {
        if let Some(set) = self.membership.remove(&id) {
            let old = self.sets.get_mut(&set).expect("joined waitable set");
            old.members -= 1;
            old.ready.remove(&id);
        }
    }

    /// Enumerate all members for diagnostics, including idle endpoints.
    /// Dispatch uses the per-set ready index instead of this full scan.
    pub fn waitables(&self, set: u32) -> impl Iterator<Item = u32> + '_ {
        self.membership
            .iter()
            .filter_map(move |(&id, &owner)| (owner == set).then_some(id))
    }

    // Producers can belong to another component. Update the receiving
    // scheduler's index at the same time as its event, including on detach.
    pub fn event_end(&mut self, id: u32, ready: bool) -> Option<&mut Endpoint> {
        let table = if self.end_owners.is_empty() {
            self
        } else {
            let owner = *self.end_owners.get(&id)?;
            if owner == self.owner {
                self
            } else {
                &mut self.parked.get_mut(&owner)?.scheduler
            }
        };
        let end = table.ends.get_mut(&id)?;
        if let Some(set) = table.membership.get(&id) {
            let pending = &mut table.sets.get_mut(set)?.ready;
            if ready {
                pending.insert(id);
            } else {
                pending.remove(&id);
            }
        }
        Some(end)
    }

    pub fn gc_roots(&self, roots: &mut Vec<u64>) {
        for outcome in self.completed.values() {
            if let Ok(ComponentCall::Ready(Some(value))) = outcome {
                value.source_roots(roots);
            }
        }
        roots.extend(self.objects.values().map(|r| r.raw));
        roots.extend(
            self.tasks
                .values()
                .filter(|t| t.gc && !t.delivered)
                .map(|t| t.destination),
        );
        for (_, gc, words) in self.direct_starts.values() {
            if *gc {
                roots.extend_from_slice(words);
            }
        }
        for (id, words) in &self.starting {
            if self.tasks.get(id).is_some_and(|task| task.gc) {
                roots.extend_from_slice(words);
            }
        }
        roots.extend(self.ends.values().filter_map(|e| e.buffer?.gc));
        for task in self.task.iter().chain(self.suspended.values()) {
            if task.reuse
                && let Some(Some(value)) = &task.result
            {
                value.source_roots(roots);
            }
        }
        for table in self.parked.values() {
            table.scheduler.gc_roots(roots);
        }
    }
    pub fn insert_end(&mut self, id: u32, end: Endpoint) {
        if !self.parked.is_empty() {
            self.end_owners.insert(id, self.owner);
        }
        self.ends.insert(id, end);
    }
    pub fn remove_end(&mut self, id: u32) -> Option<Endpoint> {
        let end = self.ends.remove(&id)?;
        self.end_owners.remove(&id);
        Some(end)
    }
    // Only follow a peer identifier obtained from a checked local endpoint.
    // Guest-supplied identifiers must always be looked up in the active table.
    pub fn peer_mut(&mut self, id: u32) -> Option<&mut Endpoint> {
        if let Some(endpoint) = self.ends.get_mut(&id) {
            return Some(endpoint);
        }
        let owner = self.end_owners.get(&id)?;
        self.parked.get_mut(owner)?.scheduler.ends.get_mut(&id)
    }
    pub fn endpoint_owner(&self, id: u32) -> Option<u32> {
        if self.ends.contains_key(&id) {
            return Some(self.owner);
        }
        self.end_owners.get(&id).copied()
    }
    pub fn count(&self) -> usize {
        self.parked_handles
            + self.roots.len()
            + self.background.len()
            + self.objects.len()
            + self.suspended_handles
            + self.sets.len()
            + self.tasks.len()
            + self.direct_starts.len()
            + self
                .task
                .as_ref()
                .and_then(|t| t.threads.as_ref())
                .map_or(0, |g| 1 + g.parked.len())
            + self.ends.len()
            + self.errors.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Task {
    pub lift: usize,
    pub reuse: bool,
    pub nesting: usize,
    pub context: [u64; 2],
    pub threads: Option<Box<ThreadGroup>>,
    pub bridge_token: Option<u64>,
    pub borrowed: BTreeMap<u32, (u32, u64, bool)>,
    pub object_borrows: BTreeSet<u32>,
    pub pause: Option<Pause>,
    pub request: Option<(usize, ThreadWait)>,
    pub cancel_requested: bool,
    pub cancellation: bool,
    pub cancelled: bool,
    pub direct_cancelled: bool,
    pub result: Option<Option<ComponentValue>>,
}

impl Task {
    pub fn parked_handles(&self) -> usize {
        self.borrowed.len() + self.threads.as_ref().map_or(0, |g| 1 + g.parked.len())
    }
}
impl super::ComponentResources {
    // Move non-owning entries out of the visible handle table. Other
    // invocations may use the instance while this task is suspended.
    pub fn park_task(&mut self, token: u64) {
        let mut task = self.scheduler.task.take().unwrap();
        if self.borrow_count != 0 {
            self.entries.retain(|&id, entry| {
                if !entry.2 {
                    task.borrowed.insert(id, *entry);
                }
                entry.2
            });
            self.borrow_count = 0;
        }
        self.scheduler.suspended_handles += task.parked_handles();
        self.scheduler.suspended.insert(token, task);
    }
    pub fn unpark_task(&mut self, token: u64) -> Result<(), super::Trap> {
        let mut task = self
            .scheduler
            .suspended
            .remove(&token)
            .ok_or(super::Trap::InvalidReference)?;
        self.scheduler.suspended_handles -= task.parked_handles();
        self.borrow_count = task.borrowed.len();
        if self.borrow_count != 0 {
            self.entries.append(&mut task.borrowed);
        }
        self.scheduler.task = Some(task);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Subtask {
    pub binding: usize,
    pub token: u64,
    pub destination: u64,
    pub gc: bool,
    pub cancelling: bool,
    pub delivered: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Buffer {
    pub binding: usize,
    pub ptr: usize,
    pub gc: Option<u64>,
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

/// Suspended dispatch frames are owned by a single canonical task.
#[derive(Clone, Debug, Default)]
pub struct ThreadGroup {
    pub implicit: u32,
    pub active: u32,
    pub request: Option<(u32, bool)>,
    pub ready: std::collections::VecDeque<u32>,
    pub waiting: BTreeMap<u32, (usize, ThreadWait)>,
    pub parked: BTreeMap<u32, GuestThread>,
    pub output: Option<(Vec<u64>, [u64; 2])>,
}

#[derive(Clone, Debug, Default)]
pub struct GuestThread {
    pub chain: (Option<u64>, u32),
    pub values: Vec<u64>,
    pub high: Vec<u64>,
    pub frames: Vec<(usize, usize, usize)>,
    pub resume: Option<(usize, usize, usize)>,
    pub pins: Vec<u64>,
    pub results: usize,
    pub context: [u64; 2],
}

#[derive(Clone, Copy, Debug)]
pub enum DirectSlot {
    Gc(usize),
    Flat,
    Indirect(usize),
}

#[derive(Clone, Copy, Debug)]
pub enum ThreadWait {
    Yield,
    Set(u32, usize, usize),
    GcSet(u32),
    Direct {
        loan: u32,
        binding: usize,
        slot: DirectSlot,
        token: u64,
        cancel: bool,
    },
    Copy(u32),
    Cancel(u32),
}

#[derive(Debug, Default)]
pub struct AgentGroup {
    pub limit: u32,
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub state: std::sync::Mutex<AgentState>,
}
#[derive(Debug, Default)]
pub struct AgentState {
    pub spawned: u32,
    pub first_error: Option<super::Trap>,
    pub children: Vec<std::thread::JoinHandle<u64>>,
}

pub type ParkedStack = ((usize, ThreadWait), GuestThread);

#[derive(Clone, Debug)]
pub enum Pause {
    Unresolved,
    Threads,
    Callback(u32),
    Stack(Box<ParkedStack>),
}
