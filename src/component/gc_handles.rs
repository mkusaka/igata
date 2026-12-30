//! The draft add-opts prefix applies GC handles to operations that previously
//! had no option vector. A private marker keeps resource type remapping intact.
use super::*;
use wasm_encoder as e;
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
pub(super) struct Handle {
    pub tag: u8,
    pub resource: u32,
}
impl Handle {
    pub fn from(op: &CanonicalFunction) -> Option<Self> {
        use CanonicalOption::CoreType as T;
        if let CanonicalFunction::FutureRead { ty, options } = op
            && let [T(u32::MAX), T(tag @ (2..=4 | 0x1e))] = **options
        {
            return Some(Self {
                tag: tag as u8,
                resource: *ty,
            });
        }
        None
    }
    pub fn name(self, wide: bool) -> String {
        format!("handle-{}-0-{}-{}", self.tag, self.resource, wide as u8)
    }
    pub fn signature(self, types: &mut e::TypeSection, wide: bool) {
        use e::ValType::{I32, Ref};
        let handle = Ref(e::RefType {
            nullable: false,
            heap_type: e::HeapType::EXTERN,
        });
        let rep = if wide { e::ValType::I64 } else { I32 };
        match self.tag {
            2 => types.ty().function([rep], [handle]),
            4 => types.ty().function([handle], [rep]),
            _ => types.ty().function([handle], []),
        }
    }
    pub fn check(self, types: &Types, limit: u32, local: &BTreeSet<ct::ResourceId>) -> Res<()> {
        if self.tag == 0x1e {
            return Ok(());
        }
        if self.resource >= limit || self.resource >= types.as_ref().component_type_count() {
            return Err("unknown GC resource".into());
        }
        let ct::ComponentAnyTypeId::Resource(id) = types.component_any_type_at(self.resource)
        else {
            return Err("expected GC resource type".into());
        };
        if self.tag != 3 && !local.contains(&id.resource()) {
            return Err("expected local GC resource".into());
        }
        Ok(())
    }
}
