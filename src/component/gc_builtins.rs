//! Older component validators always require a linear memory for channel and
//! error builtins. In a validation-only view, replace each draft binding with
//! an alias of the very same declared core type. No extra function indices
//! are introduced. Check the operation-specific contracts in gc_validate.
use super::*;
use wasm_encoder::{
    self as e,
    reencode::{Error, Reencode, ReencodeComponent, RoundtripReencoder, component_utils},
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

#[derive(Default)]
struct Scope {
    types: e::TypeSection,
    count: u32,
    exports: BTreeSet<u32>,
    event: bool,
    arrays: BTreeSet<gc_array::Array>,
    handles: BTreeSet<gc_handles::Handle>,
}
impl Scope {
    fn insert(mut self, dst: &mut e::Component) {
        let mut module = e::Module::new();
        let mut funcs = e::FunctionSection::new();
        let mut exports = e::ExportSection::new();
        let mut code = e::CodeSection::new();
        let mut declare = |name: String| {
            exports.export(&name, e::ExportKind::Func, funcs.len());
            funcs.function(self.count);
            self.count += 1;
            let mut f = e::Function::new([]);
            f.instruction(&e::Instruction::Unreachable)
                .instruction(&e::Instruction::End);
            code.function(&f);
        };
        for handle in self.handles {
            for wide in 0..=2 {
                if wide > 0 && !matches!(handle.tag, 2 | 4 | 50 | 52) {
                    break;
                }
                handle.signature(&mut self.types, wide);
                declare(handle.name(wide));
            }
        }
        for array in self.arrays {
            for wide in [false, true] {
                if array.tag == 0x43 && wide {
                    break;
                }
                array.signature(&mut self.types, wide);
                declare(array.name(wide));
            }
        }
        if self.event {
            self.types
                .ty()
                .function([e::ValType::I32], [e::ValType::I32; 3]);
            self.exports.insert(u32::MAX);
        }
        for i in self.exports {
            exports.export(&i.to_string(), e::ExportKind::Func, funcs.len());
            funcs.function(if i == u32::MAX { self.count } else { i });
            let mut f = e::Function::new([]);
            f.instruction(&e::Instruction::Unreachable)
                .instruction(&e::Instruction::End);
            code.function(&f);
        }
        module
            .section(&self.types)
            .section(&funcs)
            .section(&exports)
            .section(&code);
        let mut instances = e::InstanceSection::new();
        instances.instantiate(0, [] as [(&str, e::ModuleArg); 0]);
        dst.section(&e::ModuleSection(&module)).section(&instances);
    }
}

#[derive(Default)]
struct Projection {
    scopes: BTreeMap<u64, Scope>,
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
                    .insert(dst);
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

pub(super) fn project(bytes: &[u8]) -> Res<Option<(Vec<u8>, Vec<u64>)>> {
    let mut view = Projection::default();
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
                            scope.count += g.types().len() as u32;
                            RoundtripReencoder.parse_recursive_type_group(scope.types.ty(), g)?;
                        }
                        CoreType::Module(_) => {
                            scope.count += 1;
                            scope.types.ty().struct_([]);
                        }
                    }
                }
            }
            Payload::ComponentAliasSection(s) => {
                for a in s {
                    if matches!(
                        a?,
                        ComponentAlias::Outer {
                            kind: ComponentOuterAliasKind::CoreType,
                            ..
                        }
                    ) {
                        scope.count += 1;
                        scope.types.ty().struct_([]);
                    }
                }
            }
            Payload::ComponentCanonicalSection(s) => {
                for op in s {
                    let op = op?;
                    if let Some(handle) = gc_handles::Handle::projected(&op) {
                        scope.handles.insert(handle);
                        variable_width |= matches!(handle.tag, 2 | 4 | 50 | 52);
                        found = true;
                    }
                    if let Some(array) = gc_array::Array::from(&op) {
                        if array.dst >= scope.count || array.tag == 0x43 && array.src >= scope.count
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
                        if i >= scope.count {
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
                        && gc_lift::candidate(options)
                    {
                        let schema = Schema {
                            types: types.get(&s.start).ok_or("unknown async lift scope")?,
                            remaining: 65536,
                            witness,
                            resources: Default::default(),
                            wide_resources: Default::default(),
                            lift_borrows: false,
                            channels: Default::default(),
                            owner: 0,
                        };
                        schema.check_gc_call(s.funcs, core_func_index, options, false, s.core)?;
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
