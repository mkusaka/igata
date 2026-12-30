//! The draft add-opts prefix applies GC handles to operations that previously
//! had no option vector. A private marker keeps resource type remapping intact.
use super::*;
use wasm_encoder as e;
#[derive(Clone, Copy)]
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
    pub fn name(tag: u8) -> String {
        format!("handle-{tag}")
    }
    pub fn signature(tag: u8, types: &mut e::TypeSection) {
        use e::ValType::{I32, Ref};
        let handle = Ref(e::RefType {
            nullable: false,
            heap_type: e::HeapType::EXTERN,
        });
        match tag {
            2 => types.ty().function([I32], [handle]),
            4 => types.ty().function([handle], [I32]),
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
