use super::{Module, Res, ValType};
use std::fmt::Write;

impl Module {
    // A callback can be the only implementation of a declared table type.
    pub(super) fn table_callback_signature(&self, params: &[ValType]) -> Option<usize> {
        if !matches!(params, [] | [ValType::I32])
            || self.table_refs.first() != Some(&wasmparser::RefType::FUNCREF)
            || self.table64[0]
            || !self.shared_tables.is_empty()
        {
            return None;
        }
        let mut candidates = self.types.iter().enumerate().filter_map(|(i, sig)| {
            (!self.object[i]
                && !self.continuations.contains_key(&(i as u32))
                && !self.shared_types[i]
                && sig.params() == params
                && sig.results() == [ValType::I32])
                .then_some(self.signatures[i])
        });
        let signature = candidates.next()?;
        candidates
            .all(|other| other == signature)
            .then_some(signature)
    }

    pub(super) fn emit_table_callbacks(
        &self,
        root: &mut String,
        support: &mut String,
    ) -> Res<bool> {
        let types = [&[][..], &[ValType::I32][..]]
            .map(|params| self.table_callback_signature(params));
        if types == [None, None] {
            return Ok(false);
        }
        writeln!(
            support,
            "#[doc(hidden)]pub const TABLE_CALLBACK_TYPES:[Option<usize>;2]={types:?};"
        )?;
        support.push_str(
            "#[inline]pub fn function_signature(rt:&Runtime,id:usize)->Option<usize>{\
             SIGNATURES.get(id).copied().or_else(||TABLE_CALLBACK_TYPES[rt.table_callback(id)?.kind.params().len()])}\n",
        );
        root.push_str(include_str!("table_callbacks.in"));
        Ok(true)
    }
}
