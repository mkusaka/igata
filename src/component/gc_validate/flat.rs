//! Draft GC flattening expands records and tuples, leaves arrays and sums as
//! references, and spills oversized argument vectors to a single structure.
use super::*;

#[derive(Default)]
pub(in super::super) struct Layout {
    params: Vec<String>,
    result: Option<String>,
    spill: bool,
    packed: bool,
}
impl Layout {
    pub(in super::super) fn apply(self, sig: String) -> String {
        let result = self.result.as_deref().unwrap_or("Form::One");
        let params = self.params.join(",");
        format!(
            "Sig{{packed:{},spill:{},input:&[{params}],output:{result},..{sig}}}",
            self.packed, self.spill
        )
    }
}
impl Check<'_> {
    fn fields(
        &mut self,
        parts: impl Iterator<Item = C>,
        leaves: &mut Vec<C>,
        depth: usize,
        limit: usize,
    ) -> Res<String> {
        let mut form = String::from("Form::Fields(&[");
        for part in parts {
            let child = self.flatten(part, leaves, depth + 1, limit)?;
            // The first overflowing leaf selects the storage representation.
            // The spill validator then checks every original field.
            if leaves.len() > limit {
                return Ok(String::new());
            }
            form.push_str(&child);
            form.push(',');
        }
        form.push_str("])");
        Ok(form)
    }

    fn flatten(&mut self, ty: C, leaves: &mut Vec<C>, depth: usize, limit: usize) -> Res<String> {
        if depth > 48 || self.remaining == 0 {
            return Err("GC flattening complexity limit".into());
        }
        self.remaining -= 1;
        let types = self.types;
        if let C::Type(id) = ty {
            match &types[id] {
                D::Record(r) => {
                    return self.fields(r.fields.values().copied(), leaves, depth, limit);
                }
                D::Tuple(t) => return self.fields(t.types.iter().copied(), leaves, depth, limit),
                _ => {}
            }
        }
        leaves.push(ty);
        Ok("Form::One".into())
    }
    fn values(&mut self, parts: impl ExactSizeIterator<Item = C>, core: &[ValType]) -> bool {
        parts.len() == core.len()
            && parts
                .zip(core)
                .all(|(ty, v)| self.value(ty, StorageType::Val(*v), 0))
    }
    fn arguments(
        &mut self,
        sig: &ct::ComponentFuncType,
        core: &[ValType],
        limit: usize,
    ) -> Res<Option<Layout>> {
        let params = || sig.params.iter().map(|(_, t)| *t);
        if self.values(params(), core) {
            return Ok(Some(Layout::default()));
        }
        let mut leaves = vec![];
        let mut forms = Vec::new();
        for ty in params() {
            forms.push(self.flatten(ty, &mut leaves, 0, limit)?);
            if leaves.len() > limit {
                break;
            }
        }
        if leaves.len() <= limit {
            if self.values(leaves.into_iter(), core) {
                return Ok(Some(Layout {
                    params: forms,
                    ..Default::default()
                }));
            }
        } else if core.len() == 1 && self.spill(params(), core).is_some() {
            return Ok(Some(Layout {
                spill: true,
                ..Default::default()
            }));
        }
        Ok(None)
    }
    fn returns(&mut self, result: Option<C>, core: &[ValType]) -> Res<Option<String>> {
        if self.values(result.into_iter(), core) {
            return Ok(None);
        }
        if let Some(t) = result {
            let mut leaves = vec![];
            let form = self.flatten(t, &mut leaves, 0, 16)?;
            if leaves.len() <= 16 && self.values(leaves.into_iter(), core) {
                return Ok(Some(form));
            }
        }
        Err("unsupported GC canonical layout for results".into())
    }
}

impl Schema<'_> {
    pub(in super::super) fn check_gc_return(
        &self,
        ty: Option<C>,
        index: u32,
        options: &[CanonicalOption],
    ) -> Res<Layout> {
        let core = self.types[self.types.func(index)].unwrap_func();
        if !core.results().is_empty() {
            return Err("GC task.return cannot produce core results".into());
        }
        let result = self.gc_check(options).returns(ty, core.params())?;
        Ok(Layout {
            result,
            ..Default::default()
        })
    }

    pub(in super::super) fn check_gc_call(
        &self,
        func: u32,
        index: u32,
        options: &[CanonicalOption],
        lower: bool,
        limit: u32,
    ) -> Res<Layout> {
        use CanonicalOption::*;
        let t = self.types.as_ref();
        if func >= t.component_function_count() || index >= limit || limit > self.types.funcs() {
            return Err("unknown GC canonical function".into());
        }
        let sig = &self.types[t.component_function_at(func)];
        let core = self.types[self.types.func(index)].unwrap_func();
        let mut flags = 0;
        let mut callback = false;
        let async_abi = options.contains(&Async);
        for option in options {
            let bit = match option {
                UTF8 | UTF16 | CompactUTF16 => 1,
                Gc => 2,
                Async => 4,
                Callback(i) if !lower && async_abi && *i < limit => {
                    let f = self.types[self.types.func(*i)].unwrap_func();
                    if f.params() != [ValType::I32; 3] || f.results() != [ValType::I32] {
                        return Err("invalid GC callback signature".into());
                    }
                    callback = true;
                    8
                }
                PostReturn(i) if !lower && !async_abi && *i < limit => {
                    let f = self.types[self.types.func(*i)].unwrap_func();
                    if f.params() != core.results() || !f.results().is_empty() {
                        return Err("invalid GC post-return signature".into());
                    }
                    16
                }
                CoreType(_) if lower => 32,
                _ => return Err("invalid async GC lift option".into()),
            };
            if flags & bit != 0 {
                return Err("duplicate async GC lift option".into());
            }
            flags |= bit;
        }
        if async_abi && !sig.async_ {
            return Err("GC function async mismatch".into());
        }
        let mut check = self.gc_check(options);
        check.lift_params = !lower;
        let asynchronous = lower && async_abi;
        let max = if asynchronous { 4 } else { 16 };
        if asynchronous && core.results() == [ValType::I32] {
            let params = match (sig.result, core.params().split_last()) {
                (None, _) => Some(core.params()),
                (Some(t), Some((&cell, params))) if check.buffer(t, cell, false, true) => {
                    Some(params)
                }
                _ => None,
            };
            if let Some(p) = params
                && let Some(mut plan) = check.arguments(sig, p, max)?
            {
                plan.packed = true;
                return Ok(plan);
            }
        }
        let Some(mut plan) = check.arguments(sig, core.params(), max)? else {
            if async_abi {
                return Err("invalid async GC lift arguments".into());
            }
            for (_, ty) in &sig.params {
                match *ty{
                    C::Primitive(P::String) if options.contains(&CompactUTF16)=>return Err("expected to lower component `string` into a byte array or compact array reference".into()),
                    C::Type(id) if matches!(self.types[id],D::Map{..})=>return Err("expected to lower component `tuple` into a key/value struct for a map entry".into()),
                    _=>{}
                }
            }
            return Err("unsupported GC canonical layout".into());
        };
        check.lift_params = false;
        if callback {
            if core.results() != [ValType::I32] {
                return Err("GC callback requires a single i32 control result".into());
            }
        } else if lower || !async_abi || !core.results().is_empty() {
            plan.result = check.returns(sig.result, core.results())?;
        }
        Ok(plan)
    }
}
