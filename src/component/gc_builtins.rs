//! Older component validators always require a linear memory for channel and
//! error builtins. In a validation-only view, replace each draft binding with
//! an alias of the very same declared core type. No extra function indices
//! are introduced. Check the operation-specific contracts in gc_validate.
use super::*;
use wasm_encoder::{
    self as e,
    reencode::{Error, Reencode, ReencodeComponent, component_utils},
};
type E = Error<std::io::Error>;

pub(super) fn options(op: &CanonicalFunction) -> Option<&[CanonicalOption]> {
    use CanonicalFunction::*;
    let options = match op {
        Lower { options, .. }
        | TaskReturn { options, .. }
        | StreamRead { options, .. }
        | StreamWrite { options, .. }
        | FutureRead { options, .. }
        | FutureWrite { options, .. }
        | ErrorContextNew { options }
        | ErrorContextDebugMessage { options } => options,
        _ => return None,
    };
    (options.contains(&CanonicalOption::Gc)
        && !options
            .iter()
            .any(|o| matches!(o, CanonicalOption::Memory(_))))
    .then_some(options)
}
pub(super) fn inferred(op: &CanonicalFunction) -> Option<&[CanonicalOption]> {
    options(op).filter(|options| {
        !options
            .iter()
            .any(|o| matches!(o, CanonicalOption::CoreType(_)))
    })
}
fn declaration(op: &CanonicalFunction) -> Res<Option<u32>> {
    let Some(options) = options(op) else {
        return Ok(None);
    };
    use CanonicalOption::*;
    let mut index = None;
    let mut flags = 0;
    for &option in options {
        let flag = match option {
            UTF8 | UTF16 | CompactUTF16 => 1,
            Gc => 2,
            Async
                if !matches!(
                    op,
                    CanonicalFunction::TaskReturn { .. }
                        | CanonicalFunction::ErrorContextNew { .. }
                        | CanonicalFunction::ErrorContextDebugMessage { .. }
                ) =>
            {
                4
            }
            CoreType(i) => {
                index = Some(i);
                8
            }
            _ => return Err("invalid GC builtin option".into()),
        };
        if flags & flag != 0 {
            return Err("duplicate GC builtin option".into());
        }
        flags |= flag;
    }
    Ok(index)
}

// A core type alias can refer to one member of an outer recursion group.
// The validation module has its own type space. Replay the reachable groups
// once, in declaration order, with all references rebased to that space.
type Member = (usize, u32);

struct Group {
    ty: wasmparser::RecGroup,
    refs: BTreeMap<u32, Member>,
}

struct Rebase<F>(F);
impl<F: FnMut(u32) -> Option<u32>> Reencode for Rebase<F> {
    type Error = std::io::Error;
    fn type_index(&mut self, i: u32) -> Result<u32, E> {
        self.0(i).ok_or_else(|| {
            Error::UserError(std::io::Error::other("unknown core type in GC signature"))
        })
    }
}

// The pinned validator only models i32 captures and table32. Reconstruct
// the exact shared signature from the original type and table declaration
// so that ordinary module import validation still checks both parameters.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Spawn {
    local: bool,
    ty: u32,
    table: Option<u32>,
}
impl Spawn {
    fn from(op: &CanonicalFunction) -> Option<Self> {
        use CanonicalFunction::*;
        match *op {
            ThreadSpawnRef { func_ty_index } => Some(Self {
                local: false,
                ty: func_ty_index,
                table: None,
            }),
            ThreadSpawnIndirect {
                func_ty_index,
                table_index,
            } => Some(Self {
                local: false,
                ty: func_ty_index,
                table: Some(table_index),
            }),
            _ => {
                let (tag, ty, table) = gc_wait::local_spawn(op)?;
                (tag != 0x42).then_some(Self {
                    local: true,
                    ty,
                    table: (tag == 0x41).then_some(table),
                })
            }
        }
    }

    fn name(self, wide: bool) -> String {
        match self.table {
            Some(i) if self.local => format!("spawn-local-{}-{i}-{}", self.ty, u8::from(wide)),
            None if self.local => format!("spawn-private-{}", self.ty),
            Some(i) => format!("spawn-table-{}-{i}-{}", self.ty, u8::from(wide)),
            None => format!("spawn-ref-{}", self.ty),
        }
    }
}

#[derive(Default)]
struct Scope {
    members: Vec<Option<Member>>,
    exports: BTreeSet<u32>,
    event: bool,
    arrays: BTreeSet<gc_array::Array>,
    handles: BTreeSet<gc_handles::Handle>,
    spawns: BTreeMap<Spawn, e::ValType>,
    parallelism: bool,
}
impl Scope {
    fn insert(
        mut self,
        dst: &mut e::Component,
        groups: &[Group],
        legacy_shared_draft: bool,
    ) -> Result<(), E> {
        let mut needed = BTreeSet::new();
        let mut pending = Vec::new();
        for i in self
            .exports
            .iter()
            .copied()
            .chain(self.spawns.keys().map(|s| s.ty))
            .chain(self.arrays.iter().flat_map(|a| {
                [Some(a.dst), (a.tag == 0x43).then_some(a.src)]
                    .into_iter()
                    .flatten()
            }))
        {
            let (group, _) = self.members[i as usize].ok_or_else(|| {
                Error::UserError(std::io::Error::other(
                    "expected a GC type, found a module type",
                ))
            })?;
            pending.push(group);
        }
        while let Some(i) = pending.pop() {
            if needed.insert(i) {
                pending.extend(groups[i].refs.values().map(|&(g, _)| g));
            }
        }
        let mut types = e::TypeSection::new();
        let mut count = 0;
        let mut base = BTreeMap::new();
        for i in needed {
            let group = &groups[i];
            base.insert(i, count);
            count += group.ty.types().len() as u32;
            Rebase(|j| {
                let (id, offset) = group.refs.get(&j)?;
                Some(base.get(id)? + offset)
            })
            .parse_recursive_type_group(types.ty(), group.ty.clone())?;
        }
        let remap = |i: u32| {
            let (id, offset) = self.members[i as usize].expect("checked GC type");
            base[&id] + offset
        };
        let mut module = e::Module::new();
        let mut funcs = e::FunctionSection::new();
        let mut exports = e::ExportSection::new();
        let mut code = e::CodeSection::new();
        let mut declare = |name: String| {
            exports.export(&name, e::ExportKind::Func, funcs.len());
            funcs.function(count);
            count += 1;
            let mut f = e::Function::new([]);
            f.instruction(&e::Instruction::Unreachable)
                .instruction(&e::Instruction::End);
            code.function(&f);
        };
        if self.parallelism {
            types.ty().function([], [e::ValType::I32]);
            declare("parallelism".into());
        }
        for (spawn, arg) in self.spawns {
            use e::ValType::{I32, I64, Ref};
            for wide in [false, true] {
                let target = match spawn.table {
                    Some(_) if wide => I64,
                    Some(_) => I32,
                    None if wide => break,
                    None => Ref(e::RefType {
                        nullable: true,
                        heap_type: e::HeapType::Concrete(remap(spawn.ty)),
                    }),
                };
                types.ty().subtype(&e::SubType {
                    is_final: true,
                    supertype_idxs: vec![],
                    composite_type: e::CompositeType {
                        // Historical canonical thread builtins return ordinary (unshared) core functions.
                        shared: !spawn.local && !legacy_shared_draft,
                        descriptor: None,
                        describes: None,
                        inner: e::CompositeInnerType::Func(e::FuncType::new([target, arg], [I32])),
                    },
                });
                declare(spawn.name(wide));
            }
        }
        for handle in self.handles {
            for wide in 0..=2 {
                if wide > 0 && !matches!(handle.tag, 2 | 4 | 50 | 52) {
                    break;
                }
                handle.signature(&mut types, wide);
                declare(handle.name(wide));
            }
        }
        for array in self.arrays {
            for wide in [false, true] {
                if array.tag == 0x43 && wide {
                    break;
                }
                let mut witness = array;
                witness.dst = remap(array.dst);
                if array.tag == 0x43 {
                    witness.src = remap(array.src);
                }
                witness.signature(&mut types, wide);
                declare(array.name(wide));
            }
        }
        if self.event {
            types.ty().function([e::ValType::I32], [e::ValType::I32; 3]);
            self.exports.insert(u32::MAX);
        }
        for i in self.exports {
            exports.export(&i.to_string(), e::ExportKind::Func, funcs.len());
            funcs.function(if i == u32::MAX { count } else { remap(i) });
            let mut f = e::Function::new([]);
            f.instruction(&e::Instruction::Unreachable)
                .instruction(&e::Instruction::End);
            code.function(&f);
        }
        module
            .section(&types)
            .section(&funcs)
            .section(&exports)
            .section(&code);
        let mut instances = e::InstanceSection::new();
        instances.instantiate(0, [] as [(&str, e::ModuleArg); 0]);
        dst.section(&e::ModuleSection(&module)).section(&instances);
        Ok(())
    }
}

#[derive(Default)]
struct Projection {
    scopes: BTreeMap<u64, Scope>,
    groups: Vec<Group>,
    legacy_shared_draft: bool,
}
impl Reencode for Projection {
    type Error = std::io::Error;
}
impl ReencodeComponent for Projection {
    fn module_index(&mut self, i: u32) -> u32 {
        i.saturating_add(1)
    }
    fn instance_index(&mut self, i: u32) -> u32 {
        i.saturating_add(1)
    }
    fn parse_component_submodule(
        &mut self,
        dst: &mut e::Component,
        _: Parser,
        module: &[u8],
    ) -> Result<(), E> {
        dst.section(&e::RawSection {
            id: e::ComponentSectionId::CoreModule.into(),
            data: module,
        });
        Ok(())
    }
    fn parse_component_payload(
        &mut self,
        dst: &mut e::Component,
        p: Payload<'_>,
        whole: &[u8],
    ) -> Result<(), E> {
        match p {
            Payload::Version {
                encoding: Encoding::Component,
                range,
                ..
            } => {
                self.scopes
                    .remove(&range.start)
                    .ok_or_else(|| {
                        Error::UserError(std::io::Error::other("missing component scope"))
                    })?
                    .insert(dst, &self.groups, self.legacy_shared_draft)?;
            }
            Payload::ComponentTypeSection(s) => {
                let mut types = e::ComponentTypeSection::new();
                for ty in s {
                    match ty? {
                        // The projected resource is opaque to the component.
                        // Restore its actual rep and validate its original
                        // destructor separately before linking any instance.
                        ComponentType::Resource {
                            rep: gc_handles::ANY,
                            ..
                        } => {
                            types.ty().resource(e::ValType::I32, None);
                        }
                        ty => self.parse_component_type(types.ty(), ty)?,
                    }
                }
                dst.section(&types);
            }
            Payload::ComponentCanonicalSection(s) => {
                for op in s {
                    let op = op?;
                    let index = if gc_wait::is_event(&op) {
                        Some(u32::MAX)
                    } else {
                        declaration(&op)
                            .map_err(|err| Error::UserError(std::io::Error::other(err)))?
                    };
                    let name = gc_array::Array::from(&op)
                        .map(|a| a.name(false))
                        .or_else(|| gc_handles::Handle::projected(&op).map(|h| h.name(0)))
                        .or_else(|| Spawn::from(&op).map(|s| s.name(false)))
                        .or_else(|| gc_wait::local_spawn(&op).map(|_| "parallelism".into()))
                        .or_else(|| {
                            (self.legacy_shared_draft
                                && matches!(&op, CanonicalFunction::ThreadAvailableParallelism))
                            .then(|| "parallelism".into())
                        })
                        .or_else(|| index.map(|i| i.to_string()));
                    if let Some(name) = name {
                        let mut aliases = e::ComponentAliasSection::new();
                        aliases.alias(e::Alias::CoreInstanceExport {
                            instance: 0,
                            kind: e::ExportKind::Func,
                            name: &name,
                        });
                        dst.section(&aliases);
                    } else {
                        let mut section = e::CanonicalFunctionSection::new();
                        self.parse_component_canonical(&mut section, op)?;
                        dst.section(&section);
                    }
                }
            }
            p => component_utils::parse_component_payload(self, dst, p, whole)?,
        }
        Ok(())
    }
}

pub(super) fn project(bytes: &[u8], legacy_shared_draft: bool) -> Res<Option<(Vec<u8>, Vec<u64>)>> {
    let mut view = Projection {
        legacy_shared_draft,
        ..Default::default()
    };
    let mut parser = Parser::new(0);
    parser.set_features(features());
    let mut stack = vec![];
    let mut scope = Scope::default();
    let mut found = false;
    let mut variable_width = false;
    let mut reps = Vec::new();
    for part in parser.parse_all(bytes) {
        match part? {
            Payload::Version {
                encoding: Encoding::Component,
                range,
                ..
            } => stack.push((Some(range.start), std::mem::take(&mut scope))),
            Payload::Version { .. } => stack.push((None, Scope::default())),
            Payload::End(_) => {
                let (start, prev) = stack.pop().ok_or("invalid component scope")?;
                if let Some(start) = start {
                    view.scopes.insert(start, scope);
                    scope = prev;
                }
            }
            Payload::ComponentTypeSection(s) => {
                for ty in s {
                    if let ComponentType::Resource { rep, .. } = ty? {
                        found |= rep == gc_handles::ANY;
                        reps.push(rep);
                    }
                }
            }
            Payload::CoreTypeSection(s) => {
                for t in s {
                    match t? {
                        CoreType::Rec(g) => {
                            let id = view.groups.len();
                            scope
                                .members
                                .extend((0..g.types().len() as u32).map(|i| Some((id, i))));
                            let mut refs = BTreeMap::new();
                            Rebase(|i: u32| {
                                refs.insert(i, (*scope.members.get(i as usize)?)?);
                                Some(i)
                            })
                            .parse_recursive_type_group(e::TypeSection::new().ty(), g.clone())?;
                            view.groups.push(Group { ty: g, refs });
                        }
                        CoreType::Module(_) => scope.members.push(None),
                    }
                }
            }
            Payload::ComponentAliasSection(s) => {
                for a in s {
                    if let ComponentAlias::Outer {
                        kind: ComponentOuterAliasKind::CoreType,
                        count,
                        index,
                    } = a?
                    {
                        let outer = if count == 0 {
                            &scope
                        } else {
                            let pos = stack
                                .len()
                                .checked_sub(count as usize)
                                .ok_or("invalid outer core type depth")?;
                            &stack[pos].1
                        };
                        let member = *outer
                            .members
                            .get(index as usize)
                            .ok_or("invalid outer core type index")?;
                        scope.members.push(member);
                    }
                }
            }
            Payload::ComponentCanonicalSection(s) => {
                for op in s {
                    let op = op?;
                    if let Some(spawn) = Spawn::from(&op) {
                        let (group, slot) = scope
                            .members
                            .get(spawn.ty as usize)
                            .copied()
                            .flatten()
                            .ok_or("unknown spawn closure type")?;
                        let closure = view.groups[group]
                            .ty
                            .types()
                            .nth(slot as usize)
                            .ok_or("unknown spawn closure type")?;
                        let CompositeInnerType::Func(sig) = &closure.composite_type.inner else {
                            return Err("spawn type must be a function".into());
                        };
                        if closure.composite_type.shared == spawn.local || !sig.results().is_empty()
                        {
                            return Err("spawn requires matching sharedness and no results".into());
                        }
                        if legacy_shared_draft && (spawn.local || sig.params() != [ValType::I32]) {
                            return Err(
                                "legacy spawn requires a shared closure taking exactly one i32"
                                    .into(),
                            );
                        }
                        let arg = match sig.params() {
                            [ValType::I32] => e::ValType::I32,
                            [ValType::I64] => e::ValType::I64,
                            _ => return Err("spawn expects one i32 or i64 parameter".into()),
                        };
                        scope.spawns.insert(spawn, arg);
                        variable_width |= spawn.table.is_some();
                        found = true;
                    } else if gc_wait::local_spawn(&op).is_some()
                        || (legacy_shared_draft
                            && matches!(&op, CanonicalFunction::ThreadAvailableParallelism))
                    {
                        scope.parallelism = true;
                        found = true;
                    }
                    if let Some(handle) = gc_handles::Handle::projected(&op) {
                        scope.handles.insert(handle);
                        variable_width |= matches!(handle.tag, 2 | 4 | 50 | 52);
                        found = true;
                    }
                    if let Some(array) = gc_array::Array::from(&op) {
                        if array.dst >= scope.members.len() as u32
                            || array.tag == 0x43 && array.src >= scope.members.len() as u32
                        {
                            return Err("unknown constructor array type".into());
                        }
                        scope.arrays.insert(array);
                        variable_width = true;
                        found = true;
                    }
                    if gc_wait::is_event(&op) {
                        scope.event = true;
                        found = true;
                    }
                    if let Some(i) = declaration(&op)? {
                        if i >= scope.members.len() as u32 {
                            return Err("GC builtin core-type index out of bounds".into());
                        }
                        scope.exports.insert(i);
                        found = true;
                    }
                }
            }
            _ => {}
        }
    }
    if !found {
        return Ok(None);
    }
    let offsets = view.scopes.keys().copied().collect();
    let mut dst = e::Component::new();
    let mut parser = Parser::new(0);
    parser.set_features(features());
    view.parse_component(&mut dst, parser, bytes)?;
    let mut bytes = dst.finish();
    if variable_width {
        gc_array::address_widths(&mut bytes, &reps)?;
    }
    Ok(Some((bytes, offsets)))
}

// Validation includes declarations in components that the program never
// instantiates. Count the original names at each call, not later definitions.
pub(super) fn validate_scopes(
    bytes: &[u8],
    types: &mut BTreeMap<u64, Types>,
    witness: usize,
) -> Res<()> {
    use CanonicalFunction as F;
    use ComponentExternalKind as K;
    #[derive(Default)]
    struct Indices {
        start: u64,
        funcs: u32,
        core: u32,
        types: u32,
        resources: BTreeSet<ct::ResourceId>,
        has_reference_resource: bool,
    }
    let mut stack = vec![];
    let mut s = Indices::default();
    let mut parser = Parser::new(0);
    parser.set_features(features());
    for p in parser.parse_all(bytes) {
        match p? {
            Payload::Version { range, .. } => stack.push(std::mem::replace(
                &mut s,
                Indices {
                    start: range.start,
                    ..Default::default()
                },
            )),
            Payload::End(_) => s = stack.pop().ok_or("unexpected scope end")?,
            Payload::ComponentAliasSection(items) => {
                for item in items {
                    match item? {
                        ComponentAlias::CoreInstanceExport {
                            kind: ExternalKind::Func | ExternalKind::FuncExact,
                            ..
                        } => s.core += 1,
                        ComponentAlias::InstanceExport { kind: K::Func, .. } => s.funcs += 1,
                        ComponentAlias::InstanceExport { kind: K::Type, .. }
                        | ComponentAlias::Outer {
                            kind: ComponentOuterAliasKind::Type,
                            ..
                        } => s.types += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentImportSection(items) => {
                for item in items {
                    match item?.ty {
                        ComponentTypeRef::Func(_) => s.funcs += 1,
                        ComponentTypeRef::Type(_) => s.types += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentExportSection(items) => {
                for item in items {
                    match item?.kind {
                        K::Func => s.funcs += 1,
                        K::Type => s.types += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentTypeSection(items) => {
                for ty in items {
                    if let ComponentType::Resource { rep, dtor } = ty? {
                        let t = types.get_mut(&s.start).ok_or("missing resource scope")?;
                        if rep == gc_handles::ANY
                            && let Some(dtor) = dtor
                        {
                            if dtor >= s.core || dtor >= t.funcs() {
                                return Err("unknown GC resource destructor".into());
                            }
                            let f = t[t.func(dtor)].unwrap_func();
                            if f.params() != [rep] || !f.results().is_empty() {
                                return Err("invalid GC resource destructor signature".into());
                            }
                        }
                        if let ct::ComponentAnyTypeId::Resource(resource) =
                            t.component_any_type_at(s.types)
                        {
                            s.has_reference_resource |= rep == gc_handles::ANY;
                            s.resources.insert(resource.resource());
                            t.shifts.reps.insert(resource.resource(), rep);
                        }
                    }
                    s.types += 1;
                }
            }
            Payload::ComponentCanonicalSection(items) => {
                for item in items {
                    let item = item?;
                    if let F::Lift {
                        core_func_index,
                        ref options,
                        ..
                    } = item
                        && (gc_lift::candidate(options) || s.has_reference_resource)
                    {
                        let mut schema = Schema {
                            types: types.get(&s.start).ok_or("unknown async lift scope")?,
                            remaining: 65536,
                            witness,
                            resources: Default::default(),
                            wide_resources: Default::default(),
                            lift_borrows: false,
                            channels: Default::default(),
                            results: Default::default(),
                            owner: 0,
                        };
                        if gc_lift::candidate(options) {
                            schema.check_gc_call(
                                s.funcs,
                                core_func_index,
                                options,
                                false,
                                s.core,
                            )?;
                        } else {
                            // The projection substitutes i32 for a GC resource.
                            // Check nested borrows before that stand-in can
                            // legalize a linear lift in an unused component.
                            schema.lift_borrows = true;
                            let id = schema.types.component_function_at(s.funcs);
                            for (_, ty) in &schema.types[id].params {
                                schema.ty(*ty, 0)?;
                            }
                        }
                    }
                    if let Some(handle) = gc_handles::Handle::projected(&item) {
                        handle.check(
                            types.get(&s.start).ok_or("unknown GC handle scope")?,
                            s.types,
                            &s.resources,
                        )?;
                    }
                    if let Some(array) = gc_array::Array::from(&item) {
                        array.check(
                            types
                                .get(&s.start)
                                .ok_or("unknown array constructor scope")?,
                            witness,
                        )?;
                    }
                    if let Some(opts) = options(&item) {
                        match item {
                            F::TaskReturn {
                                result: Some(wasmparser::ComponentValType::Type(i)),
                                ..
                            } if i >= s.types => return Err("forward GC task result type".into()),
                            F::Lower { func_index, .. } if func_index >= s.funcs => {
                                return Err("forward GC import".into());
                            }
                            F::StreamRead { ty, .. }
                            | F::StreamWrite { ty, .. }
                            | F::FutureRead { ty, .. }
                            | F::FutureWrite { ty, .. }
                                if ty >= s.types =>
                            {
                                return Err("forward GC channel type".into());
                            }
                            _ => {}
                        }
                        let schema = Schema {
                            types: types.get(&s.start).ok_or("unknown component scope")?,
                            remaining: 65536,
                            witness,
                            resources: Default::default(),
                            wide_resources: Default::default(),
                            lift_borrows: false,
                            channels: Default::default(),
                            results: Default::default(),
                            owner: 0,
                        };
                        if s.core >= schema.types.funcs() {
                            return Err("unknown GC function".into());
                        }
                        schema.check_builtin(&item, opts, s.core)?;
                    }
                    if matches!(item, F::Lift { .. }) {
                        s.funcs += 1
                    } else {
                        s.core += 1
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
