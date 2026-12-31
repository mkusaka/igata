//! Bounded, nonmoving storage for Wasm aggregate values.
//! Handles carry an index and generation. Collection never reuses a live ID.
extern crate alloc;

use self::alloc::{collections::BTreeMap, vec, vec::Vec};
use super::Trap;
use core::{ops::Range, slice};

const I31_TAG: u64 = 1 << 62;
const OBJECT_TAG: u64 = 1 << 63;
const TAG_MASK: u64 = 3 << 62;
const GENERATION_MAX: u32 = (1 << 29) - 1;
const SHARED: u64 = 1 << 61;
pub fn is_shared(r: u64) -> bool {
    r & TAG_MASK == OBJECT_TAG && r & SHARED != 0
}
const NULL: u64 = u64::MAX;

#[inline]
pub fn i31(value: u64) -> u64 {
    I31_TAG | (value & 0x7fff_ffff)
}
#[inline]
pub fn is_i31(r: u64) -> bool {
    r & !0x7fff_ffff == I31_TAG
}
#[inline]
pub fn i31_get(r: u64, signed: bool) -> Result<u64, Trap> {
    if !is_i31(r) {
        return Err(invalid(r));
    }
    let bits = r as u32;
    Ok(if signed {
        (((bits << 1) as i32) >> 1) as u32 as u64
    } else {
        bits as u64
    })
}

#[inline]
pub fn pack(value: u128, width: u8) -> u128 {
    match width {
        8 => value & 255,
        16 => value & 65535,
        _ => value,
    }
}
#[inline]
pub fn unpack(value: u128, width: u8, signed: bool) -> u128 {
    match (width, signed) {
        (8, true) => value as i8 as u32 as u128,
        (16, true) => value as i16 as u32 as u128,
        _ => pack(value, width),
    }
}

fn invalid(r: u64) -> Trap {
    if r == NULL {
        Trap::NullReference
    } else {
        Trap::InvalidReference
    }
}

#[derive(Clone, Debug)]
struct Object {
    frozen: bool,
    descriptor: u64,
    ty: u32,
    array: bool,
    fields: Vec<u128>,
}

#[derive(Clone, Debug)]
struct Slot {
    generation: u32,
    object: Option<Object>,
    next_free: Option<usize>,
}

/// The quota counts one header and one slot per stored field or element.
/// Even zero-length arrays consume one slot.
#[derive(Clone, Debug)]
pub struct Heap {
    namespace: u64,
    slots: Vec<Slot>,
    free: Option<usize>,
    used: usize,
    limit: usize,
    auto: bool,
    callers: Vec<u64>,
    pins: BTreeMap<u64, usize>,
    collections: u64,
}

impl Default for Heap {
    fn default() -> Self {
        Self::new(1 << 20)
    }
}

impl Heap {
    pub fn shared(limit: usize) -> Self {
        Self {
            namespace: SHARED,
            ..Self::new(limit)
        }
    }
    pub fn new(max_values: usize) -> Self {
        Self {
            namespace: 0,
            slots: Vec::new(),
            free: None,
            used: 0,
            limit: max_values,
            auto: false,
            callers: Vec::new(),
            pins: Default::default(),
            collections: 0,
        }
    }

    /// The embedding must pin references retained outside active guest frames.
    pub fn set_automatic(&mut self, enabled: bool) {
        self.auto = enabled;
        if !enabled {
            self.callers.clear();
        }
    }

    pub fn collections(&self) -> u64 {
        self.collections
    }

    /// Retain a live handle across allocating calls. Pins are reference-counted.
    pub fn pin(&mut self, r: u64) -> Result<(), Trap> {
        self.index(r)?;
        let n = self.pins.entry(r).or_default();
        *n = n.checked_add(1).ok_or(Trap::ResourceLimitExceeded)?;
        Ok(())
    }
    pub fn unpin(&mut self, r: u64) -> Result<(), Trap> {
        let count = self.pins.get_mut(&r).ok_or(Trap::InvalidReference)?;
        *count -= 1;
        if *count == 0 {
            self.pins.remove(&r);
        }
        Ok(())
    }

    #[doc(hidden)]
    #[inline]
    pub fn pressure(&self, fields: u64) -> bool {
        self.auto && self.used != 0 && fields >= (self.limit - self.used) as u64
    }

    // The prefix below the current frame is immutable until the caller
    // resumes. Copy only newly suspended slots, never the full call stack.
    #[doc(hidden)]
    pub fn suspend(&mut self, stack: &[u64]) -> Result<(), Trap> {
        if self.auto {
            self.callers.truncate(stack.len());
            let suffix = &stack[self.callers.len()..];
            self.callers
                .try_reserve(suffix.len())
                .map_err(|_| Trap::ResourceLimitExceeded)?;
            self.callers.extend_from_slice(suffix);
        }
        Ok(())
    }

    pub fn used_values(&self) -> usize {
        self.used
    }

    pub fn set_limit(&mut self, max_values: usize) -> Result<(), Trap> {
        if max_values < self.used {
            return Err(Trap::ResourceLimitExceeded);
        }
        self.limit = max_values;
        Ok(())
    }

    fn index(&self, r: u64) -> Result<usize, Trap> {
        if r & TAG_MASK != OBJECT_TAG || r & SHARED != self.namespace {
            return Err(invalid(r));
        }
        let i = r as u32 as usize;
        let slot = self.slots.get(i).ok_or(Trap::InvalidReference)?;
        if slot.generation != ((r & !(TAG_MASK | SHARED)) >> 32) as u32 || slot.object.is_none() {
            return Err(Trap::InvalidReference);
        }
        Ok(i)
    }

    fn object(&self, r: u64) -> Result<&Object, Trap> {
        self.slots[self.index(r)?]
            .object
            .as_ref()
            .ok_or(Trap::InvalidReference)
    }

    fn fields(&self, r: u64, array: bool) -> Result<&[u128], Trap> {
        let o = self.object(r)?;
        if o.array != array {
            return Err(Trap::InvalidReference);
        }
        Ok(&o.fields)
    }
    fn fields_mut(&mut self, r: u64, array: bool) -> Result<&mut [u128], Trap> {
        let i = self.index(r)?;
        let o = self.slots[i]
            .object
            .as_mut()
            .ok_or(Trap::InvalidReference)?;
        if o.array != array || o.frozen {
            return Err(Trap::InvalidReference);
        }
        Ok(&mut o.fields)
    }
    pub fn is_array(&self, r: u64) -> bool {
        self.object(r).is_ok_and(|o| o.array)
    }
    pub fn is_struct(&self, r: u64) -> bool {
        self.object(r).is_ok_and(|o| !o.array)
    }
    pub fn type_id(&self, r: u64) -> Result<u32, Trap> {
        Ok(self.object(r)?.ty)
    }

    /// Reject objects that could never fit, even after collection. The
    /// actual allocation still accounts for all live objects at commit.
    #[doc(hidden)]
    pub fn check_object_size(&self, n: usize) -> Result<(), Trap> {
        if n >= self.limit || n > u32::MAX as usize {
            return Err(Trap::ResourceLimitExceeded);
        }
        Ok(())
    }

    fn check_size(&self, n: usize) -> Result<(), Trap> {
        if n >= self.limit - self.used || n > u32::MAX as usize {
            return Err(Trap::ResourceLimitExceeded);
        }
        Ok(())
    }

    fn allocate(
        &mut self,
        ty: u32,
        array: bool,
        n: usize,
        fill: impl FnOnce(&Self, &mut Vec<u128>),
    ) -> Result<u64, Trap> {
        self.check_size(n)?;
        let mut fields = Vec::new();
        fields
            .try_reserve_exact(n)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        fill(self, &mut fields);
        self.commit_fields(ty, array, fields)
    }

    /// Adopt fields prepared by the canonical ABI without a second allocation.
    #[doc(hidden)]
    pub fn aggregate_owned(
        &mut self,
        ty: u32,
        array: bool,
        fields: Vec<u128>,
    ) -> Result<u64, Trap> {
        self.check_size(fields.len())?;
        self.commit_fields(ty, array, fields)
    }

    fn commit_fields(&mut self, ty: u32, array: bool, fields: Vec<u128>) -> Result<u64, Trap> {
        let n = fields.len();
        let i = if let Some(i) = self.free {
            self.free = self.slots[i].next_free.take();
            i
        } else {
            let i = self.slots.len();
            if i > u32::MAX as usize {
                return Err(Trap::ResourceLimitExceeded);
            }
            self.slots
                .try_reserve(1)
                .map_err(|_| Trap::ResourceLimitExceeded)?;
            self.slots.push(Slot {
                generation: 0,
                object: None,
                next_free: None,
            });
            i
        };
        let slot = &mut self.slots[i];
        slot.object = Some(Object {
            frozen: false,
            ty,
            array,
            fields,
            descriptor: u64::MAX,
        });
        self.used += n + 1;
        Ok(OBJECT_TAG | self.namespace | ((slot.generation as u64) << 32) | i as u64)
    }

    pub fn described(&mut self, ty: u32, values: &[u128], descriptor: u64) -> Result<u64, Trap> {
        self.object(descriptor)?;
        let r = self.struct_new(ty, values)?;
        let i = self.index(r)?;
        self.slots[i]
            .object
            .as_mut()
            .ok_or(Trap::InvalidReference)?
            .descriptor = descriptor;
        Ok(r)
    }
    pub fn descriptor(&self, r: u64) -> Result<u64, Trap> {
        let d = self.object(r)?.descriptor;
        if d == u64::MAX {
            return Err(Trap::InvalidReference);
        }
        Ok(d)
    }
    pub fn matches_descriptor(&self, r: u64, d: u64, nullable: bool) -> Result<bool, Trap> {
        self.object(d)?;
        Ok(if r == u64::MAX {
            nullable
        } else {
            self.descriptor(r) == Ok(d)
        })
    }
    pub fn struct_new(&mut self, ty: u32, values: &[u128]) -> Result<u64, Trap> {
        self.allocate(ty, false, values.len(), |_, v| v.extend_from_slice(values))
    }
    pub fn struct_get(&self, r: u64, field: u32) -> Result<u128, Trap> {
        self.fields(r, false)?
            .get(field as usize)
            .copied()
            .ok_or(Trap::InvalidReference)
    }
    pub fn struct_set(&mut self, r: u64, field: u32, value: u128) -> Result<(), Trap> {
        *self
            .fields_mut(r, false)?
            .get_mut(field as usize)
            .ok_or(Trap::InvalidReference)? = value;
        Ok(())
    }
    pub fn array_new(&mut self, ty: u32, init: u128, len: u64) -> Result<u64, Trap> {
        let n = usize::try_from(len).map_err(|_| Trap::ResourceLimitExceeded)?;
        self.allocate(ty, true, n, |_, v| v.resize(n, init))
    }
    pub fn array_fixed(&mut self, ty: u32, values: &[u128]) -> Result<u64, Trap> {
        self.allocate(ty, true, values.len(), |_, v| v.extend_from_slice(values))
    }
    /// Snapshot a validated source range directly into the new field buffer.
    /// No intermediate vector or allocation proportional to an invalid length.
    pub fn array_new_array(
        &mut self,
        ty: u32,
        source: u64,
        src: u64,
        len: u64,
    ) -> Result<u64, Trap> {
        let range = self.span(source, src, len)?;
        let index = self.index(source)?;
        self.allocate(ty, true, range.len(), |heap, fields| {
            // allocate fills before changing any slots. span checked the object.
            let object = heap.slots[index].object.as_ref().unwrap();
            fields.extend_from_slice(&object.fields[range]);
        })
    }
    #[doc(hidden)]
    pub fn array_slice(&self, source: u64, src: u64, len: u64) -> Result<&[u128], Trap> {
        let range = self.span(source, src, len)?;
        Ok(&self.fields(source, true)?[range])
    }
    #[doc(hidden)]
    pub fn array_write_slice(
        &mut self,
        target: u64,
        dst: u64,
        values: &[u128],
    ) -> Result<(), Trap> {
        let range = self.span(target, dst, values.len() as u64)?;
        self.fields_mut(target, true)?[range].copy_from_slice(values);
        Ok(())
    }
    pub fn array_len(&self, r: u64) -> Result<u64, Trap> {
        Ok(self.fields(r, true)?.len() as u64)
    }
    pub fn array_get(&self, r: u64, i: u64) -> Result<u128, Trap> {
        let idx = usize::try_from(i).map_err(|_| Trap::ArrayOutOfBounds)?;
        self.fields(r, true)?
            .get(idx)
            .copied()
            .ok_or(Trap::ArrayOutOfBounds)
    }
    pub fn array_set(&mut self, r: u64, i: u64, value: u128) -> Result<(), Trap> {
        let idx = usize::try_from(i).map_err(|_| Trap::ArrayOutOfBounds)?;
        *self
            .fields_mut(r, true)?
            .get_mut(idx)
            .ok_or(Trap::ArrayOutOfBounds)? = value;
        Ok(())
    }
    fn span(&self, r: u64, start: u64, len: u64) -> Result<Range<usize>, Trap> {
        let size = self.array_len(r)?;
        let end = start
            .checked_add(len)
            .filter(|n| *n <= size)
            .ok_or(Trap::ArrayOutOfBounds)?;
        Ok(start as usize..end as usize)
    }
    pub fn array_fill(&mut self, r: u64, dst: u64, value: u128, len: u64) -> Result<(), Trap> {
        let span = self.span(r, dst, len)?;
        self.fields_mut(r, true)?[span].fill(value);
        Ok(())
    }
    pub fn array_copy(
        &mut self,
        dst_ref: u64,
        dst: u64,
        src_ref: u64,
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        let to = self.span(dst_ref, dst, len)?;
        let from = self.span(src_ref, src, len)?;
        if dst_ref == src_ref {
            self.fields_mut(dst_ref, true)?.copy_within(from, to.start);
        } else {
            let indices = [self.index(dst_ref)?, self.index(src_ref)?];
            let [left, right] = self
                .slots
                .get_disjoint_mut(indices)
                .map_err(|_| Trap::InvalidReference)?;
            let d = left.object.as_mut().ok_or(Trap::InvalidReference)?;
            let s = right.object.as_ref().ok_or(Trap::InvalidReference)?;
            if d.frozen {
                return Err(Trap::InvalidReference);
            }
            d.fields[to].copy_from_slice(&s.fields[from]);
        }
        Ok(())
    }

    /// Collect unreachable objects at a stop-the-world boundary. The caller
    /// supplies all live references held outside the heap. Conservatively scan
    /// field bits to avoid losing an edge when no precise type map is available.
    /// Returns the number of reclaimed objects, including unreachable cycles.
    pub fn collect(&mut self, roots: &[u64]) -> Result<usize, Trap> {
        let mut visited = Vec::new();
        let mut work = Vec::new();
        let n = self.slots.len();
        visited
            .try_reserve_exact(n)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        work.try_reserve_exact(n)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        visited.resize(n, false);
        let mut mark = |r, work: &mut Vec<usize>| {
            if let Ok(i) = self.index(r)
                && !visited[i]
            {
                visited[i] = true;
                work.push(i);
            }
        };
        for &r in roots.iter().chain(&self.callers).chain(self.pins.keys()) {
            mark(r, &mut work)
        }
        while let Some(i) = work.pop() {
            if let Some(obj) = &self.slots[i].object {
                mark(obj.descriptor, &mut work);
                for &field in &obj.fields {
                    mark(field as u64, &mut work)
                }
            }
        }
        let mut reclaimed = 0;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if visited[i] {
                continue;
            }
            if let Some(obj) = slot.object.take() {
                self.used -= obj.fields.len() + 1;
                reclaimed += 1;
                // Retire an exhausted slot instead of wrapping its generation.
                if slot.generation < GENERATION_MAX {
                    slot.generation += 1;
                    slot.next_free = self.free;
                    self.free = Some(i);
                }
            }
        }
        self.collections = self.collections.saturating_add(1);
        Ok(reclaimed)
    }
}

fn segment<T>(data: &[T], src: u64, len: u64, trap: Trap) -> Result<&[T], Trap> {
    let end = src
        .checked_add(len)
        .filter(|n| *n <= data.len() as u64)
        .ok_or(trap)?;
    Ok(&data[src as usize..end as usize])
}

fn data_values(
    data: &[u8],
    src: u64,
    len: u64,
    width: usize,
) -> Result<impl Iterator<Item = u128> + '_, Trap> {
    if !matches!(width, 1 | 2 | 4 | 8 | 16) {
        return Err(Trap::InvalidReference);
    }
    let count = len
        .checked_mul(width as u64)
        .ok_or(Trap::MemoryOutOfBounds)?;
    let bytes = segment(data, src, count, Trap::MemoryOutOfBounds)?;
    Ok(bytes.chunks_exact(width).map(|b| {
        let mut value = [0; 16];
        value[..b.len()].copy_from_slice(b);
        u128::from_le_bytes(value)
    }))
}

impl Heap {
    pub fn array_new_data(
        &mut self,
        ty: u32,
        data: &[u8],
        src: u64,
        len: u64,
        width: usize,
    ) -> Result<u64, Trap> {
        let values = data_values(data, src, len, width)?;
        self.allocate(ty, true, len as usize, |_, v| v.extend(values))
    }
    pub fn array_init_data(
        &mut self,
        r: u64,
        dst: u64,
        data: &[u8],
        src: u64,
        len: u64,
        width: usize,
    ) -> Result<(), Trap> {
        let to = self.span(r, dst, len)?;
        let values = data_values(data, src, len, width)?;
        for (slot, value) in self.fields_mut(r, true)?[to].iter_mut().zip(values) {
            *slot = value;
        }
        Ok(())
    }
    pub fn array_new_elem(
        &mut self,
        ty: u32,
        elem: &[u64],
        src: u64,
        len: u64,
    ) -> Result<u64, Trap> {
        let values = segment(elem, src, len, Trap::TableOutOfBounds)?;
        self.allocate(ty, true, values.len(), |_, v| {
            v.extend(values.iter().copied().map(u128::from))
        })
    }
    pub fn array_init_elem(
        &mut self,
        r: u64,
        dst: u64,
        elem: &[u64],
        src: u64,
        len: u64,
    ) -> Result<(), Trap> {
        let to = self.span(r, dst, len)?;
        let values = segment(elem, src, len, Trap::TableOutOfBounds)?;
        for (slot, &value) in self.fields_mut(r, true)?[to].iter_mut().zip(values) {
            *slot = value.into();
        }
        Ok(())
    }
}

impl Heap {
    /// Stage only the touched bytes. An out-of-range store cannot modify a prefix.
    pub fn array_bytes<T>(
        &mut self,
        handle: u64,
        element: usize,
        address: u64,
        offset: u64,
        write: bool,
        access: impl FnOnce(&mut [u8]) -> Result<T, Trap>,
    ) -> Result<T, Trap> {
        let fields = self.fields(handle, true)?;
        let bad = Trap::ArrayOutOfBounds;
        if !matches!(element, 1 | 2 | 4 | 8 | 16) {
            return Err(Trap::InvalidReference);
        }
        let start = address
            .checked_add(offset)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or(bad)?;
        let remaining = fields
            .len()
            .checked_mul(element)
            .and_then(|n| n.checked_sub(start))
            .ok_or(bad)?;
        let mut buf = [0u8; 16];
        let bytes = &mut buf[..remaining.min(16)];
        for (i, b) in bytes.iter_mut().enumerate() {
            let p = start + i;
            *b = (fields[p / element] >> ((p % element) * 8)) as u8;
        }
        let result =
            access(bytes).map_err(|e| if e == Trap::MemoryOutOfBounds { bad } else { e })?;
        if write {
            let fields = self.fields_mut(handle, true)?;
            for (i, b) in bytes.iter().enumerate() {
                let p = start + i;
                let shift = (p % element) * 8;
                let f = &mut fields[p / element];
                *f = (*f & !(255u128 << shift)) | ((*b as u128) << shift);
            }
        }
        Ok(result)
    }
}

/// A checked source/destination type pair, layout and reference edges.
/// Edges record a field index, whether null is allowed and the source type.
/// The position usize::MAX denotes a descriptor edge.
/// Array elements share the rule at index zero. A type of u32::MAX
/// requires only a null check on an opaque value outside the GC heap.
pub type FreezeRule<'a> = (u32, u32, bool, &'a [(usize, bool, u32)]);

impl Heap {
    /// Validate the graph before advancing any generations. This preserves
    /// aliasing and cycles and makes all old handles stale in one commit.
    pub fn freeze(&mut self, root: u64, rules: &[FreezeRule<'_>]) -> Result<u64, Trap> {
        let fail = Trap::InvalidReference;
        let mut seen = BTreeMap::new();
        let mut pending = vec![(root, rules.first().ok_or(fail)?.0)];
        while let Some((r, expected)) = pending.pop() {
            let i = self.index(r)?;
            let obj = self.object(r)?;
            if obj.ty != expected || self.pins.contains_key(&r) {
                return Err(fail);
            }
            if seen.contains_key(&r) {
                continue;
            }
            if self.slots[i].generation >= GENERATION_MAX {
                return Err(Trap::ResourceLimitExceeded);
            }
            let &(_, dst, array, edges) =
                rules.iter().find(|rule| rule.0 == expected).ok_or(fail)?;
            if array != obj.array
                || (obj.descriptor != NULL) != edges.iter().any(|e| e.0 == usize::MAX)
            {
                return Err(fail);
            }
            seen.insert(r, (i, dst, edges));
            for &(pos, nullable, ty) in edges {
                if pos == usize::MAX {
                    pending.push((obj.descriptor, ty));
                    continue;
                }
                let fields = if array {
                    &obj.fields[..]
                } else {
                    slice::from_ref(obj.fields.get(pos).ok_or(fail)?)
                };
                for &item in fields {
                    if item as u64 == NULL {
                        if !nullable {
                            return Err(Trap::NullReference);
                        }
                    } else if ty != u32::MAX {
                        pending.push((item as u64, ty))
                    }
                }
            }
        }
        for (i, dst, edges) in seen.values().copied() {
            let slot = &mut self.slots[i];
            let obj = slot.object.as_mut().unwrap();
            for &(pos, _, ty) in edges {
                if pos == usize::MAX {
                    obj.descriptor += 1u64 << 32;
                    continue;
                }
                if ty == u32::MAX {
                    continue;
                }
                let fields = if obj.array {
                    &mut obj.fields[..]
                } else {
                    slice::from_mut(&mut obj.fields[pos])
                };
                for f in fields {
                    if *f as u64 != NULL {
                        *f += 1u128 << 32;
                    }
                }
            }
            slot.generation += 1;
            obj.ty = dst;
            obj.frozen = true;
        }
        Ok(root + (1u64 << 32))
    }
}
