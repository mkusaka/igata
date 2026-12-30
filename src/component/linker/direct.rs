//! Capture validated function signatures for canonicals lifted directly,
//! without a core module importing them first. A nested component can use
//! a distinct validator arena. Keep its recursive groups together.
use super::*;
use wasmparser::{UnpackedIndex, types::CoreTypeId};

#[derive(Default)]
pub(super) struct Direct {
    roots: BTreeMap<usize, CoreTypeId>,
    groups: BTreeMap<CoreTypeId, Vec<(CoreTypeId, wasmparser::SubType)>>,
}

// Traverse concrete references without relying on their original module
// indices. Recursion groups may refer to themselves and earlier groups.
#[derive(Default)]
struct Discover(Vec<CoreTypeId>);

impl Reencode for Discover {
    type Error = std::io::Error;
    fn type_index_unpacked(&mut self, i: UnpackedIndex) -> Result<u32, Failure> {
        self.0.push(
            i.as_core_type_id()
                .ok_or(Error::CanonicalizedHeapTypeReference)?,
        );
        Ok(0)
    }
}

#[derive(Default)]
struct Remap(BTreeMap<CoreTypeId, u32>);

impl Reencode for Remap {
    type Error = std::io::Error;
    fn type_index_unpacked(&mut self, i: UnpackedIndex) -> Result<u32, Failure> {
        i.as_core_type_id()
            .and_then(|id| self.0.get(&id).copied())
            .ok_or(Error::CanonicalizedHeapTypeReference)
    }
}

impl Linker<'_> {
    pub fn capture_direct(&mut self, functions: &[Symbol], types: &Types) -> Res<()> {
        let mut direct = Direct::default();
        let mut todo = Discover::default();
        let missing = self
            .exports
            .values()
            .filter_map(|symbol| match symbol {
                Symbol::Import(i) if !self.imports.contains_key(i) => Some(*i),
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        if missing.is_empty() {
            return Ok(());
        }
        for (index, symbol) in functions.iter().enumerate() {
            if let Symbol::Import(i) = symbol
                && missing.contains(i)
            {
                let id = types.func(index as u32);
                direct.roots.insert(*i, id);
                todo.0.push(id);
            }
        }
        let arena = types.as_ref();
        while let Some(id) = todo.0.pop() {
            let group = arena.rec_group_elements(arena.rec_group_id_of(id));
            let mut group = group.peekable();
            let first = *group.peek().ok_or("empty canonical recursive group")?;
            if direct.groups.contains_key(&first) {
                continue;
            }
            let mut definitions = Vec::with_capacity(group.len());
            for member in group {
                let ty = types[member].clone();
                todo.sub_type(ty.clone())?;
                definitions.push((member, ty));
            }
            direct.groups.insert(first, definitions);
        }
        if !direct.roots.is_empty() {
            self.direct.push(direct);
        }
        Ok(())
    }

    pub(super) fn direct_groups(&mut self) -> Res<Vec<Vec<enc::SubType>>> {
        let mut result = Vec::new();
        for direct in self.direct.drain(..) {
            if direct.roots.keys().all(|k| self.imports.contains_key(k)) {
                continue;
            }
            let mut map = Remap::default();
            for group in direct.groups.into_values() {
                for (id, _) in &group {
                    map.0.insert(*id, self.type_count);
                    add(&mut self.type_count, 1)?;
                }
                result.push(
                    group
                        .into_iter()
                        .map(|(_, ty)| map.sub_type(ty))
                        .collect::<Result<Vec<_>, _>>()?,
                );
            }
            for (i, id) in direct.roots {
                let n = self.imports.len() as u32;
                self.imports.entry(i).or_insert((n, map.0[&id]));
            }
        }
        Ok(result)
    }
}
