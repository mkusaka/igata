// Shared memories are initialized as private buffers, then published exactly
// once before start. A memory's lock orders atomic and ordinary accesses,
// including overlapping accesses of different widths. Never retain a slice
// across a wait, a memory growth or a release of the lock.
use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc, Condvar, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Default)]
struct Waiter {
    ready: AtomicBool,
    wake: Condvar,
}

#[derive(Debug)]
struct ImportedBudget {
    peaks: std::sync::Weak<Mutex<Vec<u64>>>,
    indices: Vec<usize>,
    limit: u64,
}

#[derive(Debug, Default)]
struct Shared {
    imports: Vec<ImportedBudget>,
    private: bool,
    bytes: Vec<u8>,
    waiting: BTreeMap<usize, VecDeque<Arc<Waiter>>>,
}

impl Shared {
    fn register_import(
        &mut self,
        budget: &Arc<Mutex<Vec<u64>>>,
        index: usize,
        limit: u64,
        page_size: usize,
    ) -> Result<(), Trap> {
        let mut peaks = budget.lock().unwrap_or_else(|e| e.into_inner());
        let peak = peaks.get_mut(index).ok_or(Trap::InvalidArguments)?;
        *peak = (self.bytes.len() / page_size) as u64;
        if peaks.iter().sum::<u64>() > limit {
            return Err(Trap::ResourceLimitExceeded);
        }
        self.imports.retain(|b| b.peaks.strong_count() != 0);
        let key = Arc::as_ptr(budget);
        match self.imports.binary_search_by_key(&key, |b| b.peaks.as_ptr()) {
            Ok(i) => self.imports[i].indices.push(index),
            Err(i) => self.imports.insert(
                i,
                ImportedBudget {
                    peaks: Arc::downgrade(budget),
                    indices: vec![index],
                    limit,
                },
            ),
        }
        Ok(())
    }

    // A host buffer can be mounted at multiple indices and by independent
    // instances. Lock budgets in the same order for every backing buffer.
    // A dropped instance immediately stops limiting the host's memory.
    fn grow_import(&mut self, cap: u32, delta: u64, failed: u64, page_size: usize) -> u64 {
        let Some(pages) = ((self.bytes.len() / page_size) as u64).checked_add(delta) else {
            return failed;
        };
        if pages > u64::from(cap) {
            return failed;
        }
        let budgets = self
            .imports
            .iter()
            .filter_map(|b| b.peaks.upgrade().map(|p| (p, b)))
            .collect::<Vec<_>>();
        let mut locks = budgets
            .iter()
            .map(|(p, b)| (p.lock().unwrap_or_else(|e| e.into_inner()), *b))
            .collect::<Vec<_>>();
        for (peaks, b) in &locks {
            let total = peaks.iter().sum::<u64>();
            let added = delta.saturating_mul(b.indices.len() as u64);
            if total.saturating_add(added) > b.limit {
                return failed;
            }
        }
        let old = grow_buffer(&mut self.bytes, cap, delta, failed, page_size);
        if old != failed {
            for (peaks, b) in &mut locks {
                for &i in &b.indices {
                    peaks[i] = pages;
                }
            }
        }
        old
    }
}

#[derive(Debug, Clone)]
pub struct SharedMemory(Arc<Mutex<Shared>>);

impl SharedMemory {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The slice is exclusively borrowed for this callback. Do not block or
    /// reenter the memory from the callback.
    pub fn with_bytes<R>(&self, f: impl FnOnce(&mut [u8]) -> R) -> R {
        f(&mut self.lock().bytes)
    }
    pub fn waiter_count(&self, address: usize) -> usize {
        self.lock().waiting.get(&address).map_or(0, VecDeque::len)
    }
}

fn atomic_position(address: u64, offset: u64, width: usize) -> Result<usize, Trap> {
    let pos = effective_address(address, offset)?;
    if !pos.is_multiple_of(width) {
        return Err(Trap::UnalignedAtomic);
    }
    Ok(pos)
}

fn read_atomic(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    buf[..bytes.len()].copy_from_slice(bytes);
    u64::from_le_bytes(buf)
}

impl Runtime {
    /// Host-owned buffers use the same lock as shared memory, even for a
    /// private memory. Preserve the guest's declared wait semantics.
    #[doc(hidden)]
    pub fn publish_import(&mut self, shared: bool) -> Result<(), Trap> {
        self.share_memories(&[0])?;
        let mut state = self.shared.as_ref().ok_or(Trap::InvalidArguments)?.lock();
        state.private = !shared;
        state.register_import(
            self.growth_budget.as_ref().ok_or(Trap::InvalidArguments)?,
            0,
            u64::from(self.limits.max_pages),
            self.page_size,
        )
    }

    #[doc(hidden)]
    pub fn bind_import(&mut self, host: &Self) -> Result<(), Trap> {
        let memory = host.shared.as_ref().ok_or(Trap::UnknownImport)?;
        if self.page_size != host.page_size || self.grow_failed != host.grow_failed {
            return Err(Trap::UnknownImport);
        }
        self.memory = Vec::new();
        self.shared = Some(memory.clone());
        self.page_cap = self.page_cap.min(host.page_cap);
        Ok(())
    }

    /// Publish all shared memories together before any guest invocation.
    #[doc(hidden)]
    pub fn share_memories(&mut self, indices: &[usize]) -> Result<(), Trap> {
        if self.growth_budget.is_some() {
            return Err(Trap::InvalidArguments);
        }
        self.growth_budget = Some(Arc::new(Mutex::new(
            std::iter::once(self.size())
                .chain(self.extra.iter().map(Self::size))
                .collect(),
        )));
        let budget = self.growth_budget.as_ref().ok_or(Trap::InvalidArguments)?;
        for (i, mem) in std::iter::once(&*self).chain(&self.extra).enumerate() {
            if let Some(shared) = &mem.shared {
                shared.lock().register_import(
                    budget,
                    i,
                    u64::from(self.limits.max_pages),
                    mem.page_size,
                )?;
            }
        }
        for &index in indices {
            let rt = if index == 0 {
                &mut *self
            } else {
                self.extra
                    .get_mut(index - 1)
                    .ok_or(Trap::InvalidArguments)?
            };
            if rt.shared.is_some() {
                return Err(Trap::InvalidArguments);
            }
            rt.shared = Some(SharedMemory(Arc::new(Mutex::new(Shared {
                bytes: std::mem::take(&mut rt.memory),
                ..Default::default()
            }))));
        }
        Ok(())
    }
    pub fn shared_memory(&self, index: usize) -> Option<SharedMemory> {
        if index == 0 {
            self.shared.clone()
        } else {
            self.extra.get(index - 1)?.shared.clone()
        }
    }
    #[inline]
    pub fn with_memory<R>(&self, f: impl FnOnce(&[u8]) -> R) -> R {
        if let Some(shared) = &self.shared {
            f(&shared.lock().bytes)
        } else {
            f(&self.memory)
        }
    }
    #[inline]
    pub fn with_memory_mut<R>(&mut self, f: impl FnOnce(&mut [u8]) -> R) -> R {
        if let Some(shared) = &self.shared {
            shared.with_bytes(f)
        } else {
            f(&mut self.memory)
        }
    }

    // A group reserves the high-water mark of each memory across its forks.
    // Growth in two agents must never race past the aggregate page budget.
    fn grow_group(&mut self, index: usize, delta: u64) -> u64 {
        let budget = self.growth_budget.as_ref().unwrap().clone();
        let max = u64::from(self.limits.max_pages);
        let mem = if index == 0 {
            &mut *self
        } else if let Some(rt) = self.extra.get_mut(index - 1) {
            rt
        } else {
            return u64::MAX;
        };
        let cap = mem.page_cap.min(mem.limits.max_pages);
        let mut state = mem.shared.as_ref().map(SharedMemory::lock);
        if let Some(shared) = &mut state
            && !shared.imports.is_empty()
        {
            return shared.grow_import(cap, delta, mem.grow_failed, mem.page_size);
        }
        let bytes = state.as_mut().map_or(&mut mem.memory, |s| &mut s.bytes);
        let mut peaks = budget.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&peak) = peaks.get(index) else {
            return mem.grow_failed;
        };
        let Some(pages) = ((bytes.len() / mem.page_size) as u64).checked_add(delta) else {
            return mem.grow_failed;
        };
        if (peaks.iter().sum::<u64>() - peak).saturating_add(pages) > max {
            return mem.grow_failed;
        }
        let old = grow_buffer(bytes, cap, delta, mem.grow_failed, mem.page_size);
        if old != mem.grow_failed {
            peaks[index] = peak.max(pages)
        }
        old
    }

    /// Loads, stores and read-modify-write operators in the threads proposal.
    /// The caller supplies the validated 0xfe subopcode and raw values.
    #[inline]
    pub fn atomic(
        &mut self,
        op: u8,
        address: u64,
        offset: u64,
        operand: u64,
        replacement: u64,
    ) -> Result<u64, Trap> {
        if !(0x10..=0x4e).contains(&op) {
            return Err(Trap::Unreachable);
        }
        let width = [4, 8, 1, 2, 1, 2, 4][usize::from((op - 0x10) % 7)];
        let pos = atomic_position(address, offset, width)?;
        self.with_memory_mut(|bytes| {
            let dst = bytes
                .get_mut(pos..)
                .and_then(|s| s.get_mut(..width))
                .ok_or(Trap::MemoryOutOfBounds)?;
            let old = read_atomic(dst);
            let next = match (op - 0x10) / 7 {
                0 => return Ok(old),
                1 | 7 => operand,
                2 => old.wrapping_add(operand),
                3 => old.wrapping_sub(operand),
                4 => old & operand,
                5 => old | operand,
                6 => old ^ operand,
                _ if old == (operand & (u64::MAX >> (64 - 8 * width))) => replacement,
                _ => return Ok(old),
            };
            dst.copy_from_slice(&next.to_le_bytes()[..width]);
            Ok(old)
        })
    }

    pub fn atomic_notify(&self, address: u64, offset: u64, count: u64) -> Result<u64, Trap> {
        let pos = atomic_position(address, offset, 4)?;
        let Some(shared) = &self.shared else {
            checked_span(pos as u64, 4, self.memory.len(), Trap::MemoryOutOfBounds)?;
            return Ok(0);
        };
        let mut state = shared.lock();
        checked_span(pos as u64, 4, state.bytes.len(), Trap::MemoryOutOfBounds)?;
        let Some(queue) = state.waiting.get_mut(&pos) else {
            return Ok(0);
        };
        let n = queue.len().min(count as u32 as usize);
        for waiter in queue.drain(..n) {
            waiter.ready.store(true, Ordering::Relaxed);
            waiter.wake.notify_one();
        }
        if queue.is_empty() {
            state.waiting.remove(&pos);
        }
        Ok(n as u64)
    }

    /// Wait outcomes are woken (0), mismatch (1), or timeout (2).
    pub fn atomic_wait(
        &mut self,
        index: usize,
        width: usize,
        address: u64,
        offset: u64,
        expected: u64,
        timeout: u64,
    ) -> Result<u64, Trap> {
        use std::time::{Duration, Instant};
        if !matches!(width, 4 | 8) {
            return Err(Trap::InvalidArguments);
        }
        let pos = atomic_position(address, offset, width)?;
        let Some(shared) = self.shared_memory(index) else {
            let size = self.memory_at(index).ok_or(Trap::MemoryOutOfBounds)?.len();
            checked_span(pos as u64, width as u64, size, Trap::MemoryOutOfBounds)?;
            return Err(Trap::WaitOnUnsharedMemory);
        };
        let mut state = shared.lock();
        let bytes = state
            .bytes
            .get(pos..)
            .and_then(|s| s.get(..width))
            .ok_or(Trap::MemoryOutOfBounds)?;
        if state.private {
            return Err(Trap::WaitOnUnsharedMemory);
        }
        if bytes != &expected.to_le_bytes()[..width] {
            return Ok(1);
        }
        if timeout == 0 {
            return Ok(2);
        }
        let start = Instant::now();
        let limit = if (timeout as i64) < 0 {
            None
        } else {
            Some(Duration::from_nanos(timeout))
        };
        let waiter = Arc::new(Waiter::default());
        state
            .waiting
            .entry(pos)
            .or_default()
            .push_back(waiter.clone());
        // A notify removes its own waiters under the same lock that guards
        // comparison and registration. Poll cancellation even for infinite waits.
        let result = loop {
            if waiter.ready.load(Ordering::Relaxed) {
                return Ok(0);
            }
            if let Err(trap) = self.tick(0) {
                break Err(trap);
            }
            let mut pause = Duration::from_millis(5);
            if let Some(limit) = limit {
                let remaining = limit.saturating_sub(start.elapsed());
                if remaining.is_zero() {
                    break Ok(2);
                }
                pause = pause.min(remaining);
            }
            if let Some(end) = self.limits.deadline {
                pause = pause.min(end.saturating_duration_since(Instant::now()));
            }
            state = waiter
                .wake
                .wait_timeout(state, pause)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        };
        if let Some(queue) = state.waiting.get_mut(&pos) {
            queue.retain(|item| !Arc::ptr_eq(item, &waiter));
            if queue.is_empty() {
                state.waiting.remove(&pos);
            }
        }
        result
    }
}

fn grow_buffer(memory: &mut Vec<u8>, cap: u32, delta: u64, failed: u64, page_size: usize) -> u64 {
    let old = (memory.len() / page_size) as u64;
    let Some(pages) = old.checked_add(delta).filter(|&p| p <= u64::from(cap)) else {
        return failed;
    };
    let Some(bytes) = (pages as usize).checked_mul(page_size) else {
        return failed;
    };
    if extend_to(memory, bytes, 0).is_err() {
        return failed;
    }
    old
}

// The group owns only the declarations marked shared. A guest instruction
// borrows them for the duration of one operation, including its trap path.
// Never hold this lock during a call, suspension, blocking wait or host I/O.
#[derive(Debug)]
struct Entities {
    globals: Vec<(usize, u64, u64)>,
    tables: Vec<(usize, Vec<u64>)>,
    heap: crate::gc::Heap,
}
impl Entities {
    fn exchange(&mut self, rt: &mut Runtime, heap: bool) {
        for (index, low, high) in &mut self.globals {
            std::mem::swap(&mut rt.globals[*index], low);
            std::mem::swap(&mut rt.high_globals[*index], high);
        }
        for (index, table) in &mut self.tables {
            let slot = if *index == 0 {
                &mut rt.table
            } else {
                &mut rt.extra_tables[*index - 1]
            };
            std::mem::swap(slot, table);
        }
        if heap {
            std::mem::swap(&mut self.heap, &mut rt.heap)
        }
    }
}
impl Runtime {
    pub fn prepare_entities(&mut self) {
        self.entities = Some(Arc::new(Mutex::new(Entities {
            globals: vec![],
            tables: vec![],
            heap: crate::gc::Heap::shared(self.limits.max_stack_values),
        })));
    }
    pub fn publish_entities(&mut self, globals: &[usize], tables: &[usize]) -> Result<(), Trap> {
        let state = self.entities.clone().ok_or(Trap::InvalidReference)?;
        let mut s = state.lock().map_err(|_| Trap::InvalidReference)?;
        for &i in globals {
            s.globals.push((i, self.globals[i], self.high_globals[i]));
        }
        for &i in tables {
            s.tables.push((i, std::mem::take(self.table_mut(i)?)));
        }
        Ok(())
    }
    /// Copy a validated subslice between distinct heaps under the shared
    /// entity lock. Keep both heaps in place and allocate only the result.
    pub fn array_across_heaps(
        &mut self,
        shared_dst: bool,
        ty: u32,
        source: u64,
        src: u64,
        len: u64,
    ) -> Result<u64, Trap> {
        self.with_heap_pair(shared_dst, |from, to| {
            to.array_fixed(ty, from.array_slice(source, src, len)?)
        })
    }
    pub fn copy_across_heaps(
        &mut self,
        shared_dst: bool,
        target: u64,
        dst: u64,
        source: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        self.with_heap_pair(shared_dst, |from, to| {
            to.array_write_slice(target, dst, from.array_slice(source, src, len)?)
        })
    }
    fn with_heap_pair<T>(
        &mut self,
        shared_dst: bool,
        f: impl FnOnce(&crate::gc::Heap, &mut crate::gc::Heap) -> Result<T, Trap>,
    ) -> Result<T, Trap> {
        let mut state = self
            .entities
            .as_ref()
            .ok_or(Trap::InvalidReference)?
            .lock()
            .map_err(|_| Trap::InvalidReference)?;
        let (from, to) = if shared_dst {
            (&self.heap, &mut state.heap)
        } else {
            (&state.heap, &mut self.heap)
        };
        f(from, to)
    }
    pub fn entities<T>(
        &mut self,
        heap: bool,
        op: impl FnOnce(&mut Self) -> Result<T, Trap>,
    ) -> Result<T, Trap> {
        let Some(state) = self.entities.take() else {
            return op(self);
        };
        let mut s = state.lock().map_err(|_| Trap::InvalidReference)?;
        s.exchange(self, heap);
        let result = op(self);
        s.exchange(self, heap);
        drop(s);
        self.entities = Some(state);
        result
    }
}
