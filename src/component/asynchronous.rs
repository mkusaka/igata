//! Translate canonical asynchronous intrinsics to fixed, validated descriptors.
use super::*;

impl Schema<'_> {
    fn value(&mut self, value: Option<wasmparser::ComponentValType>) -> Res<String> {
        let ty = value.map(|v| match v {
            wasmparser::ComponentValType::Type(i) => {
                ct::ComponentValType::Type(self.types.component_defined_type_at(i))
            }
            wasmparser::ComponentValType::Primitive(p) => ct::ComponentValType::Primitive(p),
        });
        self.optional(ty, 0)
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
        let mut sig = |result: String, opts: &[CanonicalOption]| {
            Self::descriptor(String::new(), result, opts, core, linker)
        };
        let code = match op {
            BackpressureInc => "Pressure(true)".into(),
            BackpressureDec => "Pressure(false)".into(),
            ContextGet { slot: 0, .. } => "Get".into(),
            ContextSet { slot: 0, .. } => "Set".into(),
            TaskReturn { result, options } => {
                format!("Return({})", sig(self.value(result)?, &options)?)
            }
            TaskCancel => "CancelTask".into(),
            ThreadYield => "Yield".into(),
            SubtaskDrop => "DropTask".into(),
            SubtaskCancel { async_ } => format!("CancelSubtask({async_})"),
            WaitableSetNew => "SetNew".into(),
            WaitableSetDrop => "SetDrop".into(),
            WaitableJoin => "Join".into(),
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
                format!("ErrorNew({})", sig("T::String".into(), &options)?)
            }
            ErrorContextDebugMessage { options } => {
                format!("ErrorMessage({})", sig("T::String".into(), &options)?)
            }
            ErrorContextDrop => "ErrorDrop".into(),
            _ => return Err("unsupported canonical instruction".into()),
        };
        Ok(format!("Lower::Async(Async::{code})"))
    }
}
