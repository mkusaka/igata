//! Translate canonical asynchronous intrinsics to fixed, validated descriptors.
use super::*;

impl Schema<'_> {
    pub(super) fn value(
        &self,
        value: Option<wasmparser::ComponentValType>,
    ) -> Res<Option<ct::ComponentValType>> {
        Ok(match value {
            Some(wasmparser::ComponentValType::Type(i))
                if i < self.types.as_ref().component_type_count() =>
            {
                let ct::ComponentAnyTypeId::Defined(id) = self.types.component_any_type_at(i)
                else {
                    return Err("expected a defined task result type".into());
                };
                Some(ct::ComponentValType::Type(id))
            }
            Some(wasmparser::ComponentValType::Primitive(p)) => {
                Some(ct::ComponentValType::Primitive(p))
            }
            None => None,
            _ => return Err("unknown task result type".into()),
        })
    }
    fn channel(&mut self, ty: u32) -> Res<String> {
        self.ty(
            ct::ComponentValType::Type(self.types.component_defined_type_at(ty)),
            0,
        )
    }

    pub(super) fn intrinsic(
        &mut self,
        op: CanonicalFunction,
        core: &[Vec<Symbol>; 5],
        linker: &mut Linker,
    ) -> Res<String> {
        use CanonicalFunction::*;
        let memory = |i: u32| core[ExternalKind::Memory as usize][i as usize].defined();
        if let Some((tag, _, table)) = gc_wait::local_spawn(&op) {
            if tag == 0x42 {
                return Ok("Lower::Async(Async::Parallelism)".into());
            }
            let idx = core[ExternalKind::Func as usize].len() as u32 - 1;
            let params = self.types[self.types.func(idx)].unwrap_func().params();
            let bits = if params[1] == ValType::I64 { 64 } else { 32 };
            let table = if tag == 0x41 {
                let t = core[ExternalKind::Table as usize][table as usize].defined()?;
                format!("Some({t})")
            } else {
                "None".into()
            };
            return Ok(format!("Lower::Async(Async::Cooperative({table},{bits}))"));
        }
        if let Some(handle) = gc_handles::Handle::from(&op) {
            linker.gc_abi = true;
            if handle.tag == 0x1e {
                return Ok("Lower::Async(Async::ErrorDrop(true))".into());
            }
            let kind = match handle.tag {
                2 => "GcNew",
                3 => "GcDrop",
                _ => "GcRep",
            };
            let id = self.resource_at(handle.resource)?;
            return Ok(format!("Lower::{kind}({id})"));
        }
        if let Some(array) = gc_array::Array::from(&op) {
            let (width, shared_table) = array.check(self.types, self.witness)?;
            let src = match array.tag {
                0x43 => 0,
                0x44 => memory(array.src)?,
                _ => core[ExternalKind::Table as usize][array.src as usize].defined()?,
            };
            linker.gc_abi = true;
            return Ok(format!(
                "Lower::Async(Async::Array({src},{width},{shared_table}))"
            ));
        }
        let projected = if let Some(options) = gc_builtins::options(&op) {
            self.check_builtin(
                &op,
                options,
                core[ExternalKind::Func as usize].len() as u32 - 1,
            )?;
            linker.gc_abi = true;
            true
        } else {
            false
        };
        let boxed = if projected
            && matches!(op, ErrorContextNew { .. } | ErrorContextDebugMessage { .. })
        {
            let idx = core[ExternalKind::Func as usize].len() as u32 - 1;
            let f = self.types[self.types.func(idx)].unwrap_func();
            matches!(
                if matches!(op, ErrorContextNew { .. }) {
                    f.results()[0]
                } else {
                    f.params()[0]
                },
                ValType::Ref(_)
            )
        } else {
            false
        };
        let mut sig = |result: String, opts: &[CanonicalOption]| {
            Self::descriptor(String::new(), result, opts, core, linker, projected)
        };
        let code = match op {
            BackpressureInc => "Pressure(true)".into(),
            BackpressureDec => "Pressure(false)".into(),
            ContextGet { slot, ty } => format!("Get({slot},{})", ty == ValType::I32),
            ContextSet { slot, ty } => format!("Set({slot},{})", ty == ValType::I32),
            TaskReturn { result, options } => {
                let ty = self.value(result)?;
                let gc = options.contains(&CanonicalOption::Gc);
                let result = self.optional(ty, 0)?;
                let mut sig = Self::descriptor(String::new(), result, &options, core, linker, gc)?;
                if gc {
                    linker.gc_abi = true;
                    let idx = core[ExternalKind::Func as usize].len() as u32 - 1;
                    sig = self.check_gc_return(ty, idx, &options)?.apply(sig);
                }
                format!("Return({sig})")
            }
            TaskCancel => "CancelTask".into(),
            ThreadSpawnRef { .. } | ThreadSpawnIndirect { .. } => {
                let idx = core[ExternalKind::Func as usize].len() as u32 - 1;
                let params = self.types[self.types.func(idx)].unwrap_func().params();
                let bits = if params[1] == ValType::I64 { 64 } else { 32 };
                if let ThreadSpawnIndirect { table_index, .. } = op {
                    let table =
                        core[ExternalKind::Table as usize][table_index as usize].defined()?;
                    format!("Spawn(Some({table}),{bits})")
                } else {
                    format!("Spawn(None,{bits})")
                }
            }
            ThreadIndex => "ThreadIndex".into(),
            ThreadAvailableParallelism => "Parallelism".into(),
            ThreadNewIndirect {
                func_ty_index,
                table_index,
            } => {
                let table = core[ExternalKind::Table as usize][table_index as usize].defined()?;
                let ty = self
                    .types
                    .as_ref()
                    .core_type_at_in_component(func_ty_index)
                    .unwrap_sub();
                let sig = self.types[ty].unwrap_func();
                let bits = if sig.params() == [ValType::I64] {
                    64
                } else {
                    32
                };
                format!("ThreadNew({table},{bits})")
            }
            ThreadResumeLater => "ResumeLater".into(),
            ThreadYield => "Yield".into(),
            ThreadSuspend => "Switch(false,false,false)".into(),
            ThreadYieldThenResume => "Switch(true,true,false)".into(),
            ThreadSuspendThenResume => "Switch(false,true,false)".into(),
            ThreadYieldThenPromote => "Switch(true,true,true)".into(),
            ThreadSuspendThenPromote => "Switch(false,true,true)".into(),
            SubtaskDrop => "DropTask".into(),
            SubtaskCancel { async_ } => format!("CancelSubtask({async_})"),
            WaitableSetNew => "SetNew".into(),
            WaitableSetDrop => "SetDrop".into(),
            WaitableJoin => "Join".into(),
            WaitableSetWait {
                memory: gc_wait::SENTINEL,
            } => "WaitGc(true)".into(),
            WaitableSetPoll {
                memory: gc_wait::SENTINEL,
            } => "WaitGc(false)".into(),
            WaitableSetWait { memory: i } => format!("Wait({},true)", memory(i)?),
            WaitableSetPoll { memory: i } => format!("Wait({},false)", memory(i)?),
            StreamNew { ty } | FutureNew { ty } => format!("Pair({})", self.channel(ty)?),
            StreamForward { ty } | FutureForward { ty } => {
                format!("Forward({})", self.channel(ty)?)
            }
            StreamRead { ty, options } | FutureRead { ty, options } => {
                format!("Copy({},false)", sig(self.channel(ty)?, &options)?)
            }
            StreamWrite { ty, options } | FutureWrite { ty, options } => {
                format!("Copy({},true)", sig(self.channel(ty)?, &options)?)
            }
            StreamCancelRead { ty, async_ } | FutureCancelRead { ty, async_ } => {
                format!("CancelCopy({},false,{async_})", self.channel(ty)?)
            }
            StreamCancelWrite { ty, async_ } | FutureCancelWrite { ty, async_ } => {
                format!("CancelCopy({},true,{async_})", self.channel(ty)?)
            }
            StreamDropReadable { ty } | FutureDropReadable { ty } => {
                format!("DropEnd({},false)", self.channel(ty)?)
            }
            StreamDropWritable { ty } | FutureDropWritable { ty } => {
                format!("DropEnd({},true)", self.channel(ty)?)
            }
            ErrorContextNew { options } => {
                format!("ErrorNew({},{boxed})", sig("T::String".into(), &options)?)
            }
            ErrorContextDebugMessage { options } => {
                format!(
                    "ErrorMessage({},{boxed})",
                    sig("T::String".into(), &options)?
                )
            }
            ErrorContextDrop => "ErrorDrop(false)".into(),
            Lift { .. }
            | Lower { .. }
            | ResourceNew { .. }
            | ResourceDrop { .. }
            | ResourceRep { .. } => return Err("expected an async canonical instruction".into()),
        };
        Ok(format!("Lower::Async(Async::{code})"))
    }
}
