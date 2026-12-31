// Standalone support code. Keep dependencies in the standard library so this file
// can also be embedded directly in the generated crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    Unreachable,
    NullReference,
    ArrayOutOfBounds,
    InvalidReference,
    MemoryOutOfBounds,
    UnalignedAtomic,
    WaitOnUnsharedMemory,
    TableOutOfBounds,
    IntegerDivisionByZero,
    IntegerOverflow,
    InvalidConversionToInteger,
    IndirectCallTypeMismatch,
    UninitializedElement,
    StackOverflow,
    FuelExhausted,
    DeadlineExceeded,
    Cancelled,
    ResourceLimitExceeded,
    Exit(u32),
    UnknownImport,
    InvalidArguments,
    ComponentLocked,
    UnknownExport,
    UncaughtException(u32),
    UnhandledSuspension(u32),
    InvalidException,
    HostException(u32),
}

impl std::fmt::Display for Trap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Trap {}

/// Owned canonical ABI values used by generated component bindings.
/// Products use declaration order. A variant carries its case index.
#[derive(Clone, Debug, PartialEq)]
pub enum ComponentValue {
    Bool(bool),
    Signed(i64),
    Unsigned(u64),
    F32(f32),
    F64(f64),
    Char(char),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<ComponentValue>),
    Product(Vec<ComponentValue>),
    Case(u32, Option<Box<ComponentValue>>),
    Handle(u32),
    /// Local resource representation with a 64-bit core type.
    Handle64(u64),
    /// A validated source reference, reserved for internal GC-to-GC transfers.
    #[doc(hidden)]
    GcSource(u64, u32, u8, Option<Box<ComponentValue>>),
}

#[doc(hidden)]
pub mod component_state {
    include!("component_state.rs");
}
pub use component_state::ComponentCall;

/// Lazily allocated canonical resource table. Keys are never reused.
/// Each entry holds the resource identity, representation and ownership.
#[derive(Clone, Debug, Default)]
#[doc(hidden)]
pub struct ComponentResources {
    pub next: u32,
    pub entries: std::collections::BTreeMap<u32, (u32, u64, bool)>,
    pub borrow_count: usize,
    pub scheduler: component_state::Scheduler,
    pub nesting: usize,
}

/// Only explicitly provided imports can observe or affect the outside world.
pub trait Host {
    /// Supply the size of an instance-owned nullable imported table before
    /// active element segments run. The table starts with null entries.
    /// Return `None` to use the declared minimum.
    fn imported_table_size(&self, _module: &str, _name: &str) -> Result<Option<u64>, Trap> {
        Ok(None)
    }
    /// Install a host-owned linear memory before active data segments run.
    /// Used by the C adapter for a module with imported memories.
    fn bind_memory(&self, _index: usize, _memory: &mut Runtime) -> Result<(), Trap> {
        Err(Trap::UnknownImport)
    }
    /// Supply a root component value once, during instantiation.
    fn component_value(&mut self, _name: &str) -> Result<ComponentValue, Trap> {
        Err(Trap::UnknownImport)
    }
    /// Called after validating and copying the arguments of a canonical import.
    fn canonical(
        &mut self,
        _interface: &str,
        _function: &str,
        _args: &[ComponentValue],
    ) -> Result<Option<ComponentValue>, Trap> {
        Err(Trap::UnknownImport)
    }
    /// Start an async-lowered component import. Ready-only hosts may use the default.
    fn canonical_start(
        &mut self,
        interface: &str,
        function: &str,
        args: &[ComponentValue],
    ) -> Result<ComponentCall, Trap> {
        self.canonical(interface, function, args)
            .map(ComponentCall::Ready)
    }
    /// Advance a pending operation without blocking. Cancel stays set until resolved.
    fn canonical_poll(&mut self, _token: u64, _cancel: bool) -> Result<ComponentCall, Trap> {
        Err(Trap::UnknownImport)
    }
    /// Cooperative task cancellation, separate from hard runtime limits.
    fn canonical_cancel_requested(&mut self) -> bool {
        false
    }
    /// Check an imported Wasm signature before guest initialization. Hosts
    /// that forward a capability should also forward this validation hook.
    fn validate_import(
        &self,
        _module: &str,
        _name: &str,
        _params: &[&str],
        _results: &[&str],
    ) -> Result<(), Trap> {
        Ok(())
    }
    /// Return None to use the normal linear-memory import path. GC-aware
    /// adapters can access packed arrays without exposing a memory pointer.
    fn call_gc(
        &mut self,
        _module: &str,
        _name: &str,
        _args: &[u64],
        _heap: &mut crate::gc::Heap,
    ) -> Option<Result<Vec<u64>, Trap>> {
        None
    }
    /// An immutable extern reference imported from the strings namespace.
    fn string_constant(&mut self, value: &str) -> Result<u64, Trap> {
        self.global("strings", value)
    }
    fn call128(
        &mut self,
        _module: &str,
        _name: &str,
        _args: &[u128],
        _memory: &mut [u8],
    ) -> Result<Vec<u128>, Trap> {
        Err(Trap::UnknownImport)
    }
    fn global128(&mut self, _module: &str, _name: &str) -> Result<u128, Trap> {
        Err(Trap::UnknownImport)
    }
    fn global(&mut self, _module: &str, _name: &str) -> Result<u64, Trap> {
        Err(Trap::UnknownImport)
    }
    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap>;
}

impl Host for () {
    fn call(&mut self, _: &str, _: &str, _: &[u64], _: &mut [u8]) -> Result<Vec<u64>, Trap> {
        Err(Trap::UnknownImport)
    }
}

/// Signature of a host callback installed into a guest function table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableCallbackType {
    /// `() -> i32`
    I32,
    /// `(i32) -> i32`
    I32ToI32,
}

impl TableCallbackType {
    #[doc(hidden)]
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::I32 => &[],
            Self::I32ToI32 => &["i32"],
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct InstalledTableCallback {
    id: usize,
    pub kind: TableCallbackType,
    pub module: &'static str,
    pub name: &'static str,
}

/// Cloning this configuration shares the cancellation token.
#[derive(Clone, Debug)]
pub struct Limits {
    pub max_pages: u32,
    pub max_table: u32,
    pub max_call_depth: u32,
    pub max_stack_values: usize,
    pub fuel: u64,
    pub deadline: Option<std::time::Instant>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_pages: 1024,
            max_table: 1 << 20,
            max_call_depth: 512,
            max_stack_values: 1 << 20,
            fuel: 100_000_000,
            deadline: None,
            cancel: Default::default(),
        }
    }
}

include!("threads.rs");

/// Clones share declared shared memories. Private guest state is copied.
#[derive(Clone, Debug)]
pub struct Runtime {
    // @dynamic-field
    #[doc(hidden)]
    pub string_pool: Vec<(std::sync::Arc<[u16]>, Option<usize>)>,
    #[doc(hidden)]
    pub string_units: usize,
    #[doc(hidden)]
    pub fibers: fibers::Store,
    /// Primary private memory. For shared memory use with_memory and with_memory_mut.
    pub memory: Vec<u8>,
    shared: Option<SharedMemory>,
    entities: Option<Arc<Mutex<Entities>>>,
    growth_budget: Option<Arc<Mutex<Vec<u64>>>>,
    #[doc(hidden)]
    pub extra: Vec<Runtime>,
    pub table: Vec<u64>,
    table_callbacks: Vec<InstalledTableCallback>,
    extra_tables: Vec<Vec<u64>>,
    table_caps: Vec<u32>,
    pub globals: Vec<u64>,
    pub heap: crate::gc::Heap,
    pub high_globals: Vec<u64>,
    pub function_counts: Vec<u64>,
    #[doc(hidden)]
    pub pending: Option<u64>,
    #[doc(hidden)]
    pub canonical_lock: bool,
    #[doc(hidden)]
    pub resources: Option<Box<ComponentResources>>,
    exceptions: Vec<GuestException>,
    exception_slots: usize,
    pub limits: Limits,
    pub data: Vec<&'static [u8]>,
    pub elements: Vec<std::borrow::Cow<'static, [u64]>>,
    request_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    depth: u32,
    page_cap: u32,
    page_size: usize,
    grow_failed: u64,
    table_cap: u32,
}

const PAGE_SIZE: usize = 65536;
const GROW_FAILED: u64 = u32::MAX as u64;

fn extend_to<T: Clone>(values: &mut Vec<T>, len: usize, init: T) -> Result<(), Trap> {
    if len > values.len() {
        values
            .try_reserve_exact(len - values.len())
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        values.resize(len, init);
    }
    Ok(())
}

#[inline]
fn checked_span(
    start: u64,
    len: u64,
    bound: usize,
    trap: Trap,
) -> Result<std::ops::Range<usize>, Trap> {
    let end = start.checked_add(len).ok_or(trap)?;
    if end > bound as u64 {
        return Err(trap);
    }
    Ok(start as usize..end as usize)
}

#[derive(Clone, Debug)]
pub struct GuestException {
    pub tag: u32,
    pub low: Vec<u64>,
    pub high: Vec<u64>,
}
impl Runtime {
    pub fn exception(&self, id: u64) -> Result<&GuestException, Trap> {
        let i = usize::try_from(id).map_err(|_| Trap::InvalidException)?;
        self.exceptions.get(i).ok_or(Trap::InvalidException)
    }
    #[inline]
    pub fn same_tag(&self, a: u32, b: u32) -> bool {
        // @bound-tags
        a == b
    }
    pub fn throw(&mut self, tag: u32, low: &[u64], high: &[u64]) -> Result<u64, Trap> {
        let next = self
            .exception_slots
            .checked_add(1 + low.len())
            .filter(|&n| n <= self.limits.max_stack_values)
            .ok_or(Trap::ResourceLimitExceeded)?;
        let id = self.exceptions.len() as u64;
        self.exceptions
            .try_reserve(1)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        self.exceptions.push(GuestException {
            tag,
            low: low.to_vec(),
            high: high.to_vec(),
        });
        self.exception_slots = next;
        Ok(id)
    }

    pub fn new(
        limits: Limits,
        min_pages: u32,
        max_pages: u32,
        min_table: u32,
        max_table: u32,
    ) -> Result<Self, Trap> {
        Self::initialize(
            limits,
            min_pages.into(),
            max_pages.min(65536).into(),
            min_table,
            max_table,
            GROW_FAILED,
            PAGE_SIZE,
        )
    }

    /// Memory64 uses 64-bit addresses and a full-width failure sentinel.
    /// Table indices and the host-configured page quota remain 32-bit.
    pub fn new64(
        limits: Limits,
        min_pages: u64,
        max_pages: u64,
        min_table: u32,
        max_table: u32,
    ) -> Result<Self, Trap> {
        Self::initialize(
            limits,
            min_pages,
            max_pages,
            min_table,
            max_table,
            u64::MAX,
            PAGE_SIZE,
        )
    }

    pub fn with_layout(
        limits: Limits,
        pages: (u64, u64),
        table: (u32, u32),
        wide: bool,
        shift: u32,
    ) -> Result<Self, Trap> {
        if !matches!(shift, 0 | 16) {
            return Err(Trap::ResourceLimitExceeded);
        }
        Self::initialize(
            limits,
            pages.0,
            pages.1,
            table.0,
            table.1,
            if wide { u64::MAX } else { GROW_FAILED },
            1usize << shift,
        )
    }
    fn initialize(
        limits: Limits,
        min_pages: u64,
        max_pages: u64,
        min_table: u32,
        max_table: u32,
        grow_failed: u64,
        page_size: usize,
    ) -> Result<Self, Trap> {
        let page_cap = max_pages.min(u64::from(limits.max_pages)) as u32;
        let table_cap = max_table.min(limits.max_table);
        if min_pages > u64::from(page_cap) || min_table > table_cap {
            return Err(Trap::ResourceLimitExceeded);
        }
        let mut rt = Self {
            // @dynamic-init
            memory: Vec::new(),
            shared: None,
            entities: None,
            growth_budget: None,
            extra: Vec::new(),
            table: Vec::new(),
            table_callbacks: Vec::new(),
            extra_tables: Vec::new(),
            table_caps: Vec::new(),
            globals: Vec::new(),
            string_pool: Vec::new(),
            string_units: 0,
            heap: crate::gc::Heap::new(limits.max_stack_values),
            high_globals: Vec::new(),
            function_counts: Vec::new(),
            pending: None,
            canonical_lock: false,
            resources: None,
            exceptions: Vec::new(),
            exception_slots: 0,
            limits,
            data: Vec::new(),
            elements: Vec::new(),
            request_cancel: None,
            depth: 0,
            fibers: Default::default(),
            page_cap,
            page_size,
            grow_failed,
            table_cap,
        };
        rt.tick(0)?;
        if rt.grow(min_pages) == grow_failed
            || rt.table_grow(u64::MAX, min_table.into()) == GROW_FAILED
        {
            return Err(Trap::ResourceLimitExceeded);
        }
        Ok(rt)
    }

    /// Optional worker-local token. Keep the owner's cancellation token independent.
    #[doc(hidden)]
    pub fn set_request_cancel(
        &mut self,
        token: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) {
        self.request_cancel = token;
    }

    /// Retain live execution limits and cancellation when replacing guest state.
    #[doc(hidden)]
    pub fn apply_restore_limits(&mut self, current: &Self) -> Result<(), Trap> {
        if self.table_callbacks.len() > current.limits.max_table as usize {
            return Err(Trap::ResourceLimitExceeded);
        }
        self.heap.set_limit(current.limits.max_stack_values)?;
        self.limits.clone_from(&current.limits);
        self.request_cancel.clone_from(&current.request_cancel);
        Ok(())
    }

    /// Install a temporary worker-group interrupt without replacing an existing one.
    #[doc(hidden)]
    pub fn begin_agent_group(
        &mut self,
        token: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<(), Trap> {
        if self.request_cancel.is_some() {
            return Err(Trap::InvalidArguments);
        }
        self.request_cancel = Some(token);
        Ok(())
    }

    /// True only when no host or worker can interrupt this private
    /// operation. Acquiring exclusive access also rules out weak owners.
    /// Recheck the flag in case a cancelling owner just dropped its token.
    #[doc(hidden)]
    #[inline]
    pub fn can_batch_without_poll(&mut self) -> bool {
        self.limits.deadline.is_none()
            && self.request_cancel.is_none()
            && std::sync::Arc::get_mut(&mut self.limits.cancel).is_some_and(|flag| !*flag.get_mut())
    }

    #[inline]
    pub fn tick(&mut self, cost: u64) -> Result<(), Trap> {
        if self
            .limits
            .cancel
            .load(std::sync::atomic::Ordering::Relaxed)
            || self
                .request_cancel
                .as_ref()
                .is_some_and(|token| token.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(Trap::Cancelled);
        }
        if self
            .limits
            .deadline
            .is_some_and(|end| std::time::Instant::now() >= end)
        {
            return Err(Trap::DeadlineExceeded);
        }
        self.limits.fuel = self
            .limits
            .fuel
            .checked_sub(cost)
            .ok_or(Trap::FuelExhausted)?;
        Ok(())
    }

    // An inlined leaf cannot call a guest or host, so no nested code can
    // observe the transient depth increment. Its stack and depth limits still apply.
    #[inline(always)]
    #[doc(hidden)]
    pub fn check_leaf(&mut self, end: usize, cost: u64) -> Result<(), Trap> {
        if self.depth >= self.limits.max_call_depth || end > self.limits.max_stack_values {
            return Err(Trap::StackOverflow);
        }
        // This bounded, straight-line sequence is part of the caller's basic
        // block. Cancellation and deadlines are polled at that block's entry.
        // Preserve the original accounting if fuel expires on the final End.
        if let Some(left) = self.limits.fuel.checked_sub(cost) {
            self.limits.fuel = left;
            return Ok(());
        }
        self.tick(cost.saturating_sub(1))?;
        self.tick(1)
    }

    #[inline]
    pub fn enter(&mut self) -> Result<(), Trap> {
        if self.depth >= self.limits.max_call_depth {
            return Err(Trap::StackOverflow);
        }
        self.depth += 1;
        Ok(())
    }

    #[inline]
    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Call only at an export boundary. Include all references retained by the host.
    pub fn collect(&mut self, host_roots: &[u64]) -> Result<usize, Trap> {
        let mut roots = host_roots.to_vec();
        self.fibers.roots(&mut roots);
        if let Some(table) = &self.resources {
            table.scheduler.gc_roots(&mut roots);
        }
        roots.extend_from_slice(&self.globals);
        // @table-roots
        roots.extend_from_slice(&self.table);
        for t in &self.extra_tables {
            roots.extend_from_slice(t)
        }
        for segment in &self.elements {
            roots.extend_from_slice(segment);
        }
        for e in &self.exceptions {
            roots.extend_from_slice(&e.low)
        }
        self.heap.collect(&roots)
    }
    pub fn total_pages(&self) -> u64 {
        self.size() + self.extra.iter().map(Self::size).sum::<u64>()
    }
    /// The start is a byte address. The length counts array elements.
    pub fn array_new_memory(
        &mut self,
        ty: u32,
        memory: usize,
        src: u64,
        len: u64,
        width: usize,
    ) -> Result<u64, Trap> {
        if memory == 0 {
            if let Some(shared) = &self.shared {
                return self
                    .heap
                    .array_new_data(ty, &shared.lock().bytes, src, len, width);
            }
            return self.heap.array_new_data(ty, &self.memory, src, len, width);
        }
        let other = self.extra.get(memory - 1).ok_or(Trap::MemoryOutOfBounds)?;
        other.with_memory(|bytes| self.heap.array_new_data(ty, bytes, src, len, width))
    }
    /// Snapshot references from the selected live table into a fresh array.
    pub fn array_new_table(
        &mut self,
        ty: u32,
        table: usize,
        src: u64,
        len: u64,
    ) -> Result<u64, Trap> {
        // @table-array
        let entries = if table == 0 {
            &self.table
        } else {
            self.extra_tables
                .get(table - 1)
                .ok_or(Trap::TableOutOfBounds)?
        };
        self.heap.array_new_elem(ty, entries, src, len)
    }
    pub fn memory_at(&self, index: usize) -> Option<&[u8]> {
        let memory = if index == 0 {
            self
        } else {
            self.extra.get(index - 1)?
        };
        memory.shared.is_none().then_some(&memory.memory)
    }
    pub fn grow_at(&mut self, index: usize, delta: u64) -> u64 {
        if self.growth_budget.is_some() {
            return self.grow_group(index, delta);
        }
        if self.total_pages().saturating_add(delta) > u64::from(self.limits.max_pages) {
            return if index == 0 {
                self.grow_failed
            } else {
                self.extra
                    .get(index - 1)
                    .map_or(u64::MAX, |m| m.grow_failed)
            };
        }
        if index == 0 {
            self.grow_private(delta)
        } else {
            self.extra
                .get_mut(index - 1)
                .map_or(u64::MAX, |m| m.grow(delta))
        }
    }
    pub fn copy_between(
        &mut self,
        di: usize,
        si: usize,
        dst: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        let err = Trap::MemoryOutOfBounds;
        // Same-memory copies (including overlapping moves) check both spans
        // inside memory_copy. Validate the memory index before dispatch.
        if di == si {
            return if di == 0 {
                self.memory_copy(dst, src, len)
            } else {
                self.extra
                    .get_mut(di - 1)
                    .ok_or(err)?
                    .memory_copy(dst, src, len)
            };
        }
        let (dest, ds, source, ss) = if di == 0 {
            let source = self.extra.get(si - 1).ok_or(err)?;
            (
                &mut self.memory,
                &self.shared,
                &source.memory,
                &source.shared,
            )
        } else if si == 0 {
            let dest = self.extra.get_mut(di - 1).ok_or(err)?;
            (&mut dest.memory, &dest.shared, &self.memory, &self.shared)
        } else {
            let [d, s] = self
                .extra
                .get_disjoint_mut([di - 1, si - 1])
                .map_err(|_| err)?;
            (&mut d.memory, &d.shared, &s.memory, &s.shared)
        };
        // The same memory can be imported at different indices by different
        // instances. Use the allocation order consistently in all instances.
        if let (Some(d), Some(s)) = (ds, ss)
            && Arc::ptr_eq(&d.0, &s.0)
        {
            return d.with_bytes(|bytes| copy_within(bytes, dst, src, len));
        }
        let destination_first = match (ds, ss) {
            (Some(d), Some(s)) => Arc::as_ptr(&d.0) < Arc::as_ptr(&s.0),
            _ => true,
        };
        let (mut d, s) = if destination_first {
            (
                ds.as_ref().map(SharedMemory::lock),
                ss.as_ref().map(SharedMemory::lock),
            )
        } else {
            let s = ss.as_ref().map(SharedMemory::lock);
            (ds.as_ref().map(SharedMemory::lock), s)
        };
        let dest = d.as_mut().map_or(dest, |guard| &mut guard.bytes);
        let source = s.as_ref().map_or(source, |guard| &guard.bytes);
        let from = checked_span(src, len, source.len(), err)?;
        let to = checked_span(dst, len, dest.len(), err)?;
        dest[to].copy_from_slice(&source[from]);
        Ok(())
    }
    pub fn init_at(
        &mut self,
        mem: usize,
        index: usize,
        dst: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        if mem == 0 {
            return self.memory_init(index, dst, src, len);
        }
        let err = Trap::MemoryOutOfBounds;
        let data = self.data.get(index).ok_or(err)?;
        let from = checked_span(src, len, data.len(), err)?;
        self.extra
            .get_mut(mem - 1)
            .ok_or(err)?
            .with_memory_mut(|memory| {
                let to = checked_span(dst, len, memory.len(), err)?;
                memory[to].copy_from_slice(&data[from]);
                Ok(())
            })
    }
    pub fn size(&self) -> u64 {
        self.with_memory(|m| (m.len() / self.page_size) as u64)
    }

    pub fn grow(&mut self, delta: u64) -> u64 {
        if self.growth_budget.is_some() || !self.extra.is_empty() {
            return self.grow_at(0, delta);
        }
        self.grow_private(delta)
    }

    fn grow_private(&mut self, delta: u64) -> u64 {
        if self.shared.is_some() {
            return self.grow_failed;
        }
        grow_buffer(
            &mut self.memory,
            self.page_cap.min(self.limits.max_pages),
            delta,
            self.grow_failed,
            self.page_size,
        )
    }

    /// The first table retains a separate field for the common one-table ABI.
    /// All table sizes together consume the instance's table quota.
    pub fn total_table_entries(&self) -> u64 {
        let shared = self.entities.as_ref().map_or(0, |s| {
            s.lock()
                .unwrap_or_else(|e| e.into_inner())
                .tables
                .iter()
                .map(|(_, t)| t.len() as u64)
                .sum::<u64>()
        });
        shared
            + self.table.len() as u64
            + self
                .extra_tables
                .iter()
                .map(|t| t.len() as u64)
                .sum::<u64>()
    }
    pub fn add_table(&mut self, min: u32, max: u32) -> Result<(), Trap> {
        if min > max
            || self.total_table_entries() + u64::from(min) > u64::from(self.limits.max_table)
        {
            return Err(Trap::ResourceLimitExceeded);
        }
        let mut table = Vec::new();
        extend_to(&mut table, min as usize, u64::MAX)?;
        self.extra_tables
            .try_reserve(1)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        self.table_caps
            .try_reserve(1)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        self.extra_tables.push(table);
        self.table_caps.push(max);
        Ok(())
    }
    #[inline]
    pub fn table_at(&self, t: usize) -> Result<&[u64], Trap> {
        if t == 0 {
            Ok(&self.table)
        } else {
            self.extra_tables
                .get(t - 1)
                .map(Vec::as_slice)
                .ok_or(Trap::TableOutOfBounds)
        }
    }
    #[inline]
    fn table_mut(&mut self, t: usize) -> Result<&mut Vec<u64>, Trap> {
        if t == 0 {
            Ok(&mut self.table)
        } else {
            self.extra_tables
                .get_mut(t - 1)
                .ok_or(Trap::TableOutOfBounds)
        }
    }
    #[inline]
    pub fn table_size_at(&self, t: usize) -> u64 {
        // @table-size
        self.table_at(t).map_or(GROW_FAILED, |v| v.len() as u64)
    }
    pub fn table_grow_at(&mut self, t: usize, init: u64, delta: u64) -> u64 {
        // @table-grow
        if self.total_table_entries().saturating_add(delta) > u64::from(self.limits.max_table) {
            return GROW_FAILED;
        }
        let cap = if t == 0 {
            self.table_cap
        } else if let Some(cap) = self.table_caps.get(t - 1) {
            *cap
        } else {
            return GROW_FAILED;
        };
        let Ok(table) = self.table_mut(t) else {
            return GROW_FAILED;
        };
        let old = table.len() as u64;
        let Some(new) = old.checked_add(delta).filter(|n| *n <= u64::from(cap)) else {
            return GROW_FAILED;
        };
        if extend_to(table, new as usize, init).is_err() {
            return GROW_FAILED;
        }
        old
    }
    pub fn table_grow(&mut self, init: u64, delta: u64) -> u64 {
        self.table_grow_at(0, init, delta)
    }

    #[doc(hidden)]
    pub fn table_callback(&self, id: usize) -> Option<InstalledTableCallback> {
        self.table_callbacks
            .binary_search_by_key(&id, |callback| callback.id)
            .ok()
            .map(|index| self.table_callbacks[index])
    }

    #[doc(hidden)]
    pub fn register_table_callback(
        &mut self,
        slot: u32,
        function_count: usize,
        kind: TableCallbackType,
        module: &'static str,
        name: &'static str,
    ) -> Result<(), Trap> {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        static NEXT_CALLBACK: AtomicUsize = AtomicUsize::new(0);

        let entry = self
            .table
            .get_mut(slot as usize)
            .ok_or(Trap::TableOutOfBounds)?;
        if *entry != u64::MAX {
            return Err(Trap::InvalidArguments);
        }
        if self.table_callbacks.len() >= self.limits.max_table as usize {
            return Err(Trap::ResourceLimitExceeded);
        }
        self.table_callbacks
            .try_reserve(1)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        // A checkpoint can retain a callback after its original branch installs
        // another. Never recycle IDs across branches or after restoring a checkpoint.
        let mut next = NEXT_CALLBACK.load(Relaxed);
        let id = loop {
            let id = function_count
                .checked_add(next)
                .filter(|&id| id < usize::MAX)
                .ok_or(Trap::ResourceLimitExceeded)?;
            match NEXT_CALLBACK.compare_exchange_weak(next, next + 1, Relaxed, Relaxed) {
                Ok(_) => break id,
                Err(current) => next = current,
            }
        };
        self.table_callbacks.push(InstalledTableCallback {
            id,
            kind,
            module,
            name,
        });
        *entry = id as u64;
        Ok(())
    }
    #[inline]
    pub fn table_get_at(&self, t: usize, index: u64) -> Result<u64, Trap> {
        let idx = usize::try_from(index).map_err(|_| Trap::TableOutOfBounds)?;
        // @table-get
        self.table_at(t)?
            .get(idx)
            .copied()
            .ok_or(Trap::TableOutOfBounds)
    }
    #[inline]
    pub fn table_set_at(&mut self, t: usize, index: u64, val: u64) -> Result<(), Trap> {
        let idx = usize::try_from(index).map_err(|_| Trap::TableOutOfBounds)?;
        // @table-set
        *self
            .table_mut(t)?
            .get_mut(idx)
            .ok_or(Trap::TableOutOfBounds)? = val;
        Ok(())
    }
    #[inline]
    pub fn table_get(&self, index: u64) -> Result<u64, Trap> {
        self.table_get_at(0, index)
    }
    #[inline]
    pub fn table_set(&mut self, index: u64, val: u64) -> Result<(), Trap> {
        self.table_set_at(0, index, val)
    }
    pub fn table_copy_between(
        &mut self,
        dt: usize,
        st: usize,
        dst: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        let err = Trap::TableOutOfBounds;
        // @table-copy
        let from = checked_span(src, len, self.table_at(st)?.len(), err)?;
        let to = checked_span(dst, len, self.table_at(dt)?.len(), err)?;
        if dt == st {
            self.table_mut(dt)?.copy_within(from, to.start);
            return Ok(());
        }
        // Both indices were validated above. The disjoint borrow avoids staging
        // a temporary allocation for large cross-table copies.
        let (d, s) = if dt == 0 {
            (&mut self.table, &self.extra_tables[st - 1])
        } else if st == 0 {
            (&mut self.extra_tables[dt - 1], &self.table)
        } else {
            let [d, s] = self
                .extra_tables
                .get_disjoint_mut([dt - 1, st - 1])
                .map_err(|_| err)?;
            (&mut *d, &*s)
        };
        d[to].copy_from_slice(&s[from]);
        Ok(())
    }
    pub fn table_fill_at(&mut self, t: usize, dst: u64, val: u64, len: u64) -> Result<(), Trap> {
        // @table-fill
        let table = self.table_mut(t)?;
        let to = checked_span(dst, len, table.len(), Trap::TableOutOfBounds)?;
        table[to].fill(val);
        Ok(())
    }
    pub fn table_init_at(
        &mut self,
        t: usize,
        elem: usize,
        dst: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        let err = Trap::TableOutOfBounds;
        let data = self.elements.get(elem).ok_or(err)?;
        let from = checked_span(src, len, data.len(), err)?;
        // @table-init
        let table = if t == 0 {
            &mut self.table
        } else {
            self.extra_tables.get_mut(t - 1).ok_or(err)?
        };
        let to = checked_span(dst, len, table.len(), err)?;
        table[to].copy_from_slice(&data[from]);
        Ok(())
    }

    #[inline]
    pub fn load(&self, op: u8, addr: u64, offset: u64) -> Result<u64, Trap> {
        self.with_memory(|memory| Self::load_from(memory, op, addr, offset))
    }

    #[inline]
    pub fn store(&mut self, op: u8, addr: u64, offset: u64, value: u64) -> Result<(), Trap> {
        self.with_memory_mut(|memory| Self::store_to(memory, op, addr, offset, value))
    }

    #[inline]
    #[doc(hidden)]
    pub fn checked_window(
        memory: &mut [u8],
        addr: u64,
        offset: u64,
        len: usize,
    ) -> Result<&mut [u8], Trap> {
        let pos = effective_address(addr, offset)?;
        memory
            .get_mut(pos..)
            .and_then(|m| m.get_mut(..len))
            .ok_or(Trap::MemoryOutOfBounds)
    }

    // Dedicated fused-window word primitives keep checked address/range and
    // little-endian semantics while exposing verifiable operations. Preserve
    // the generic load/store path independently; its performance is sensitive
    // to changes in its bounds checks and dispatch.
    #[inline]
    fn load_u32_at(memory: &[u8], pos: usize) -> Result<u64, Trap> {
        let end = pos.checked_add(4).ok_or(Trap::MemoryOutOfBounds)?;
        let bytes = memory.get(pos..end).ok_or(Trap::MemoryOutOfBounds)?;
        Ok((bytes[0] as u64)
            | ((bytes[1] as u64) << 8)
            | ((bytes[2] as u64) << 16)
            | ((bytes[3] as u64) << 24))
    }

    #[inline]
    fn store_u32_at(memory: &mut [u8], pos: usize, value: u64) -> Result<(), Trap> {
        let end = pos.checked_add(4).ok_or(Trap::MemoryOutOfBounds)?;
        let bytes = memory.get_mut(pos..end).ok_or(Trap::MemoryOutOfBounds)?;
        bytes.copy_from_slice(&[
            value as u8,
            (value >> 8) as u8,
            (value >> 16) as u8,
            (value >> 24) as u8,
        ]);
        Ok(())
    }

    #[inline]
    #[doc(hidden)]
    pub fn load_u32_from(memory: &[u8], addr: u64, offset: u64) -> Result<u64, Trap> {
        Self::load_u32_at(memory, effective_address(addr, offset)?)
    }

    #[inline]
    #[doc(hidden)]
    pub fn store_u32_to(memory: &mut [u8], addr: u64, offset: u64, value: u64) -> Result<(), Trap> {
        Self::store_u32_at(memory, effective_address(addr, offset)?, value)
    }

    #[inline]
    #[doc(hidden)]
    pub fn load_from(memory: &[u8], op: u8, addr: u64, offset: u64) -> Result<u64, Trap> {
        let pos = effective_address(addr, offset)?;
        // Byte accesses need only a single bounds check. Wider accesses
        // borrow a fixed-size chunk so unaligned little-endian reads stay safe.
        macro_rules! byte {
            () => {
                *memory.get(pos).ok_or(Trap::MemoryOutOfBounds)?
            };
        }
        macro_rules! read {
            ($ty:ty) => {
                <$ty>::from_le_bytes(
                    *memory
                        .get(pos..)
                        .and_then(|s| s.first_chunk())
                        .ok_or(Trap::MemoryOutOfBounds)?,
                )
            };
        }
        Ok(match op {
            0x28 | 0x2a => read!(u32) as u64,
            0x29 | 0x2b => read!(u64),
            0x2c => byte!() as i8 as u32 as u64,
            0x2d | 0x31 => byte!() as u64,
            0x2e => read!(i16) as u32 as u64,
            0x2f | 0x33 => read!(u16) as u64,
            0x30 => byte!() as i8 as u64,
            0x32 => read!(i16) as u64,
            0x34 => read!(i32) as u64,
            0x35 => read!(u32) as u64,
            _ => return Err(Trap::Unreachable),
        })
    }

    #[inline]
    #[doc(hidden)]
    pub fn store_to(
        memory: &mut [u8],
        op: u8,
        addr: u64,
        offset: u64,
        value: u64,
    ) -> Result<(), Trap> {
        let pos = effective_address(addr, offset)?;
        macro_rules! write {
            ($ty:ty) => {
                *memory
                    .get_mut(pos..)
                    .and_then(|s| s.first_chunk_mut())
                    .ok_or(Trap::MemoryOutOfBounds)? = (value as $ty).to_le_bytes()
            };
        }
        match op {
            0x36 | 0x38 | 0x3e => write!(u32),
            0x37 | 0x39 => write!(u64),
            0x3a | 0x3c => *memory.get_mut(pos).ok_or(Trap::MemoryOutOfBounds)? = value as u8,
            0x3b | 0x3d => write!(u16),
            _ => return Err(Trap::Unreachable),
        }
        Ok(())
    }

    pub fn memory_copy(&mut self, dst: u64, src: u64, len: u64) -> Result<(), Trap> {
        self.with_memory_mut(|memory| copy_within(memory, dst, src, len))
    }

    pub fn discard(&mut self, dst: u64, len: u64) -> Result<(), Trap> {
        let page = self.page_size;
        self.with_memory_mut(|mem| {
            let range = checked_span(dst, len, mem.len(), Trap::MemoryOutOfBounds)?;
            if !range.is_empty() {
                mem[range.start / page * page..range.end.div_ceil(page) * page].fill(0);
            }
            Ok(())
        })
    }
    pub fn memory_fill(&mut self, dst: u64, val: u64, len: u64) -> Result<(), Trap> {
        self.with_memory_mut(|memory| {
            let to = checked_span(dst, len, memory.len(), Trap::MemoryOutOfBounds)?;
            memory[to].fill(val as u8);
            Ok(())
        })
    }

    pub fn memory_init(&mut self, index: usize, dst: u64, src: u64, len: u64) -> Result<(), Trap> {
        let data = *self.data.get(index).ok_or(Trap::MemoryOutOfBounds)?;
        let from = checked_span(src, len, data.len(), Trap::MemoryOutOfBounds)?;
        self.with_memory_mut(|memory| {
            let to = checked_span(dst, len, memory.len(), Trap::MemoryOutOfBounds)?;
            memory[to].copy_from_slice(&data[from]);
            Ok(())
        })
    }

    pub fn table_copy(&mut self, dst: u64, src: u64, len: u64) -> Result<(), Trap> {
        self.table_copy_between(0, 0, dst, src, len)
    }
    pub fn table_fill(&mut self, dst: u64, val: u64, len: u64) -> Result<(), Trap> {
        self.table_fill_at(0, dst, val, len)
    }
    pub fn table_init(&mut self, elem: usize, dst: u64, src: u64, len: u64) -> Result<(), Trap> {
        self.table_init_at(0, elem, dst, src, len)
    }
}

fn copy_within(memory: &mut [u8], dst: u64, src: u64, len: u64) -> Result<(), Trap> {
    let from = checked_span(src, len, memory.len(), Trap::MemoryOutOfBounds)?;
    let to = checked_span(dst, len, memory.len(), Trap::MemoryOutOfBounds)?;
    memory.copy_within(from, to.start);
    Ok(())
}

#[inline]
fn effective_address(addr: u64, offset: u64) -> Result<usize, Trap> {
    addr.checked_add(offset)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(Trap::MemoryOutOfBounds)
}

// Converting the truncated integral part avoids rounding the upper bound to
// a representable integer. The upper bound is always an exact power of two.
#[inline]
fn truncated(x: f64, signed: bool, wide: bool) -> Result<u64, Trap> {
    let n = x.trunc();
    if n.is_nan() {
        return Err(Trap::InvalidConversionToInteger);
    }
    let upper = match (signed, wide) {
        (true, false) => 2147483648.0,
        (false, false) => 4294967296.0,
        (true, true) => 9223372036854775808.0,
        (false, true) => 18446744073709551616.0,
    };
    if n >= upper || n < (if signed { -upper } else { 0.0 }) {
        return Err(Trap::IntegerOverflow);
    }
    let bits = if signed { n as i64 as u64 } else { n as u64 };
    Ok(if wide { bits } else { bits as u32 as u64 })
}

/// Raw scalar instructions use WebAssembly opcode bytes. The eight saturating
/// conversions are assigned internal codes 0xc5..=0xcc in subopcode order.
#[inline]
pub fn unary(op: u8, a: u64) -> Result<u64, Trap> {
    let x = a as u32;
    let f = f32::from_bits(x);
    let d = f64::from_bits(a);
    Ok(match op {
        0x45 => (x == 0) as u64,
        0x50 => (a == 0) as u64,
        0x67 => x.leading_zeros() as u64,
        0x68 => x.trailing_zeros() as u64,
        0x69 => x.count_ones() as u64,
        0x79 => a.leading_zeros() as u64,
        0x7a => a.trailing_zeros() as u64,
        0x7b => a.count_ones() as u64,
        0x8b => f.abs().to_bits() as u64,
        0x8c => (-f).to_bits() as u64,
        // Some platform rounding functions return signaling NaNs unchanged.
        // Wasm arithmetic must quiet them, while abs and neg preserve payloads.
        0x8d..=0x91 if f.is_nan() => (x | 0x0040_0000) as u64,
        0x9b..=0x9f if d.is_nan() => a | 0x0008_0000_0000_0000,
        0x8d => f.ceil().to_bits() as u64,
        0x8e => f.floor().to_bits() as u64,
        0x8f => f.trunc().to_bits() as u64,
        0x90 => f.round_ties_even().to_bits() as u64,
        0x91 => f.sqrt().to_bits() as u64,
        0x99 => d.abs().to_bits(),
        0x9a => (-d).to_bits(),
        0x9b => d.ceil().to_bits(),
        0x9c => d.floor().to_bits(),
        0x9d => d.trunc().to_bits(),
        0x9e => d.round_ties_even().to_bits(),
        0x9f => d.sqrt().to_bits(),
        0xa7 | 0xad | 0xbc | 0xbe => x as u64,
        0xa8 | 0xa9 | 0xae | 0xaf => truncated(f.into(), op & 1 == 0, op >= 0xae)?,
        0xaa | 0xab | 0xb0 | 0xb1 => truncated(d, op & 1 == 0, op >= 0xb0)?,
        0xac | 0xc4 => a as i32 as u64,
        0xb2 => (x as i32 as f32).to_bits() as u64,
        0xb3 => (x as f32).to_bits() as u64,
        0xb4 => (a as i64 as f32).to_bits() as u64,
        0xb5 => (a as f32).to_bits() as u64,
        0xb6 => (d as f32).to_bits() as u64,
        0xb7 => (x as i32 as f64).to_bits(),
        0xb8 => (x as f64).to_bits(),
        0xb9 => (a as i64 as f64).to_bits(),
        0xba => (a as f64).to_bits(),
        0xbb => (f as f64).to_bits(),
        0xbd | 0xbf => a,
        0xc0 => x as i8 as u32 as u64,
        0xc1 => x as i16 as u32 as u64,
        0xc2 => a as i8 as u64,
        0xc3 => a as i16 as u64,
        0xc5 => f as i32 as u32 as u64,
        0xc6 => f as u32 as u64,
        0xc7 => d as i32 as u32 as u64,
        0xc8 => d as u32 as u64,
        0xc9 => f as i64 as u64,
        0xca => f as u64,
        0xcb => d as i64 as u64,
        0xcc => d as u64,
        _ => return Err(Trap::Unreachable),
    })
}

// Rust's min/max skip single NaNs. Wasm propagates NaNs and specifies the
// sign of zero for mixed signs.
macro_rules! float_extreme {
    ($x:expr, $y:expr, $min:expr) => {{
        let (left, right) = ($x, $y);
        if left.is_nan() || right.is_nan() {
            (left + right).to_bits()
        } else if left == right {
            if $min {
                left.to_bits() | right.to_bits()
            } else {
                left.to_bits() & right.to_bits()
            }
        } else if (left < right) == $min {
            left.to_bits()
        } else {
            right.to_bits()
        }
    }};
}

#[inline]
pub fn binary(op: u8, a: u64, b: u64) -> Result<u64, Trap> {
    let (x, y) = (a as u32, b as u32);
    let (i, j) = (x as i32, y as i32);
    let (s, t) = (a as i64, b as i64);
    let (f, g) = (f32::from_bits(x), f32::from_bits(y));
    let (d, e) = (f64::from_bits(a), f64::from_bits(b));
    Ok(match op {
        0x46 => (x == y) as u64,
        0x47 => (x != y) as u64,
        0x48 => (i < j) as u64,
        0x49 => (x < y) as u64,
        0x4a => (i > j) as u64,
        0x4b => (x > y) as u64,
        0x4c => (i <= j) as u64,
        0x4d => (x <= y) as u64,
        0x4e => (i >= j) as u64,
        0x4f => (x >= y) as u64,
        0x51 => (a == b) as u64,
        0x52 => (a != b) as u64,
        0x53 => (s < t) as u64,
        0x54 => (a < b) as u64,
        0x55 => (s > t) as u64,
        0x56 => (a > b) as u64,
        0x57 => (s <= t) as u64,
        0x58 => (a <= b) as u64,
        0x59 => (s >= t) as u64,
        0x5a => (a >= b) as u64,
        0x5b => (f == g) as u64,
        0x5c => (f != g) as u64,
        0x5d => (f < g) as u64,
        0x5e => (f > g) as u64,
        0x5f => (f <= g) as u64,
        0x60 => (f >= g) as u64,
        0x61 => (d == e) as u64,
        0x62 => (d != e) as u64,
        0x63 => (d < e) as u64,
        0x64 => (d > e) as u64,
        0x65 => (d <= e) as u64,
        0x66 => (d >= e) as u64,
        0x6a => x.wrapping_add(y) as u64,
        0x6b => x.wrapping_sub(y) as u64,
        0x6c => x.wrapping_mul(y) as u64,
        0x6d..=0x70 if y == 0 => return Err(Trap::IntegerDivisionByZero),
        0x6d => i.checked_div(j).ok_or(Trap::IntegerOverflow)? as u32 as u64,
        0x6e => (x / y) as u64,
        0x6f => i.wrapping_rem(j) as u32 as u64,
        0x70 => (x % y) as u64,
        0x71 => (x & y) as u64,
        0x72 => (x | y) as u64,
        0x73 => (x ^ y) as u64,
        0x74 => x.wrapping_shl(y) as u64,
        0x75 => i.wrapping_shr(y) as u32 as u64,
        0x76 => x.wrapping_shr(y) as u64,
        0x77 => x.rotate_left(y) as u64,
        0x78 => x.rotate_right(y) as u64,
        0x7c => a.wrapping_add(b),
        0x7d => a.wrapping_sub(b),
        0x7e => a.wrapping_mul(b),
        0x7f..=0x82 if b == 0 => return Err(Trap::IntegerDivisionByZero),
        0x7f => s.checked_div(t).ok_or(Trap::IntegerOverflow)? as u64,
        0x80 => a / b,
        0x81 => s.wrapping_rem(t) as u64,
        0x82 => a % b,
        0x83 => a & b,
        0x84 => a | b,
        0x85 => a ^ b,
        0x86 => a.wrapping_shl(y),
        0x87 => s.wrapping_shr(y) as u64,
        0x88 => a.wrapping_shr(y),
        0x89 => a.rotate_left(y),
        0x8a => a.rotate_right(y),
        0x92 => (f + g).to_bits() as u64,
        0x93 => (f - g).to_bits() as u64,
        0x94 => (f * g).to_bits() as u64,
        0x95 => (f / g).to_bits() as u64,
        0x96 | 0x97 => float_extreme!(f, g, op == 0x96) as u64,
        0x98 => f.copysign(g).to_bits() as u64,
        0xa0 => (d + e).to_bits(),
        0xa1 => (d - e).to_bits(),
        0xa2 => (d * e).to_bits(),
        0xa3 => (d / e).to_bits(),
        0xa4 | 0xa5 => float_extreme!(d, e, op == 0xa4),
        0xa6 => d.copysign(e).to_bits(),
        _ => return Err(Trap::Unreachable),
    })
}

#[doc(hidden)]
pub mod fibers {
    include!("fibers.rs");
}
impl Runtime {
    #[doc(hidden)]
    pub fn park_chain(&mut self) -> (Option<u64>, u32) {
        let depth = std::mem::take(&mut self.depth);
        self.limits.max_call_depth -= depth;
        (self.fibers.park(), depth)
    }
    #[doc(hidden)]
    pub fn restore_chain(&mut self, (id, depth): (Option<u64>, u32)) -> Result<(), Trap> {
        self.limits.max_call_depth += depth;
        self.depth = depth;
        self.fibers.restore(id)
    }
    #[doc(hidden)]
    pub fn fiber_depth(&mut self, n: usize) -> Result<(), Trap> {
        if n > self.limits.max_call_depth as usize {
            return Err(Trap::StackOverflow);
        }
        self.depth = n as u32;
        Ok(())
    }
}
