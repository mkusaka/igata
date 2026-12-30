use super::{Module, Res, ValType};
use std::fmt::Write;

impl Module {
    pub(super) fn emit_table_callbacks(
        &self,
        root: &mut String,
        support: &mut String,
    ) -> Res<bool> {
        if self.table_refs.first() != Some(&wasmparser::RefType::FUNCREF)
            || self.table64[0]
            || !self.shared_tables.is_empty()
        {
            return Ok(false);
        }
        let types = [&[][..], &[ValType::I32][..]].map(|params| {
            let mut candidates = self.types.iter().enumerate().filter_map(|(i, sig)| {
                (sig.params() == params && sig.results() == [ValType::I32] && !self.shared_types[i])
                    .then_some(self.signatures[i])
            });
            let signature = candidates.next()?;
            candidates
                .all(|other| other == signature)
                .then_some(signature)
        });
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
