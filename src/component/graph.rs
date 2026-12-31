//! Lexical component definitions are immutable. Each instantiation gets fresh
//! core index spaces, resources, adapters and module initializers.
use super::*;
use std::{ops::Bound, rc::Rc};
use wasmparser::{Encoding, FuncValidatorAllocations, ValidPayload};

type Fields<'a> = BTreeMap<Cow<'a, str>, LinkedItem<'a>>;

#[derive(Default)]
pub(super) struct Graph<'a> {
    pub linker: Linker<'a>,
    pub lowers: Vec<String>,
    pub starts: Vec<String>,
    pub threads: bool,
    pub lifts: Vec<String>,
    pub forwards: Vec<(usize, String, String)>,
    pub channels: BTreeMap<u32, String>,
    pub resource_types: Vec<(u32, bool, Option<String>)>,
    pub object_types: Vec<u32>,
    next_instance: u32,
    expanded: usize,
    schema_cost: usize,
    witness: usize,
    legacy_shared_draft: bool,
}

#[derive(Clone)]
pub(super) struct Definition<'a> {
    bytes: &'a [u8],
    start: u64,
    parent: Option<Rc<Scope<'a>>>,
}

#[derive(Clone, Default)]
struct Scope<'a> {
    parent: Option<Rc<Self>>,
    modules: Vec<&'a [u8]>,
    components: Vec<Definition<'a>>,
}
impl Scope<'_> {
    fn outer(&self, count: u32) -> Res<&Self> {
        let mut scope = self;
        for _ in 0..count {
            scope = scope
                .parent
                .as_deref()
                .ok_or("outer component not in scope")?;
        }
        Ok(scope)
    }
}

#[derive(Clone)]
enum Argument<'a> {
    Func(LinkedItem<'a>),
    Instance(Interface<'a>),
    Module(&'a [u8]),
    Component(Definition<'a>),
    Type(Option<u32>),
    Value(usize),
}

// Capture the validator's exact environment at each component end. In
// particular, validating a sliced nested component separately loses aliases
// to enclosing types and modules.
fn validate_raw(bytes: &[u8]) -> Res<BTreeMap<u64, Types>> {
    let mut validator = Validator::new_with_features(features());
    let mut parser = Parser::new(0);
    parser.set_features(features());
    let mut scopes = Vec::new();
    let mut types = BTreeMap::new();
    let mut allocs = FuncValidatorAllocations::default();
    for item in parser.parse_all(bytes) {
        let item = item?;
        if let Payload::Version {
            encoding, range, ..
        } = &item
        {
            scopes.push(
                (*encoding == Encoding::Component)
                    .then_some((range.start, gc_lift::Scope::default())),
            );
        }
        match validator.payload(&item)? {
            ValidPayload::Func(func, body) => {
                let mut f = func.into_validator(allocs);
                f.validate(&body)?;
                allocs = f.into_allocations();
            }
            ValidPayload::End(t) => {
                if let Some((start, shifts)) = scopes.pop().ok_or("unexpected component end")? {
                    types.insert(start, Types { raw: t, shifts });
                }
            }
            _ => {
                if let Payload::ComponentTypeSection(s) = &item
                    && let Some(Some((_, scope))) = scopes.last_mut()
                {
                    scope.record_reps(
                        validator.types(0).ok_or("unknown component types")?,
                        s,
                        &mut std::iter::empty(),
                    )?;
                }
            }
        }
    }
    Ok(types)
}

fn validate(bytes: &[u8]) -> Res<BTreeMap<u64, Types>> {
    match validate_raw(bytes) {
        Ok(t) => Ok(t),
        Err(original) => {
            let Some((view, keep)) = gc_lift::project(bytes)? else {
                return Err(original);
            };
            let types = validate_raw(&view)?;
            if keep.len() != types.len() {
                return Err("unexpected GC lift scope".into());
            }
            Ok(keep
                .into_iter()
                .zip(types.into_values())
                .map(|((start, mut shifts), mut t)| {
                    // Resource identities belong to the validator that interned the final types.
                    shifts.reps = t.shifts.reps;
                    t.shifts = shifts;
                    (start, t)
                })
                .collect())
        }
    }
}

impl<'a> Graph<'a> {
    pub(super) fn with_legacy_shared_draft(legacy_shared_draft: bool) -> Self {
        Self {
            legacy_shared_draft,
            ..Default::default()
        }
    }

    pub fn build(&mut self, bytes: &'a [u8]) -> Res<Fields<'a>> {
        let types = self.validate_types(bytes)?;
        self.use_types(bytes, types)
    }

    // Partial static bindings can still contain unbound definitions. Run
    // the linker validation views without instantiating the consumer.
    pub(super) fn check_definitions(bytes: &[u8]) -> Res<()> {
        let decoded = gc_wait::decode(bytes)?;
        let (prepared, _) = draft::prepare(&decoded)?;
        let mut graph = Self::default();
        match graph.validate_types(&prepared) {
            Err(err)
                if err
                    .downcast_ref::<BinaryReaderError>()
                    .is_some_and(gc_extension) =>
            {
                graph.validate_types(&gc_maps::normalize(&prepared)?)?;
            }
            result => {
                result?;
            }
        }
        Ok(())
    }

    fn validate_types(&mut self, bytes: &[u8]) -> Res<BTreeMap<u64, Types>> {
        let legacy_view = if self.legacy_shared_draft {
            gc_builtins::project(bytes, true)?
        } else {
            None
        };
        let (first, offsets) = match legacy_view {
            Some((view, offsets)) => (Cow::Owned(view), Some(offsets)),
            None => match validate_raw(bytes) {
                Err(err) if err.downcast_ref::<BinaryReaderError>().is_some() => {
                    match gc_builtins::project(bytes, self.legacy_shared_draft)? {
                        Some((view, offsets)) => (Cow::Owned(view), Some(offsets)),
                        None => (Cow::Borrowed(bytes), None),
                    }
                }
                result => return result,
            },
        };
        let types = match validate(&first) {
            Err(err)
                if err
                    .downcast_ref::<BinaryReaderError>()
                    .is_some_and(gc_compact::mismatch) =>
            {
                let view = gc_compact::project(&first)?;
                self.witness = view.arity;
                let projected = validate(&view.bytes)?;
                if projected.len() != view.components.len() {
                    return Err("component validation scope mismatch".into());
                }
                view.components
                    .into_iter()
                    .zip(projected.into_values())
                    .collect()
            }
            result => result?,
        };
        let mut types = if let Some(offsets) = offsets {
            if offsets.len() != types.len() {
                return Err("builtin validation scope mismatch".into());
            }
            offsets.into_iter().zip(types.into_values()).collect()
        } else {
            types
        };
        gc_builtins::validate_scopes(bytes, &mut types, self.witness)?;
        Ok(types)
    }
    fn use_types(&mut self, bytes: &'a [u8], types: BTreeMap<u64, Types>) -> Res<Fields<'a>> {
        self.instantiate(
            &types,
            Default::default(),
            Definition {
                bytes,
                start: 0,
                parent: None,
            },
            BTreeMap::new(),
            0,
        )
    }
    fn charge(&mut self, n: usize) -> Res<()> {
        self.expanded = self
            .expanded
            .checked_add(n)
            .ok_or("component graph overflow")?;
        if self.expanded > 512 << 20 {
            return Err("component graph expansion exceeds limits".into());
        }
        Ok(())
    }

    // Keep each imported value in a single initialization slot. Aliasing
    // an interface or forwarding it through a child must not call the host
    // again. Functions keep their original host path across these aliases.
    fn import_members(
        &mut self,
        schema: &mut Schema<'_>,
        owner: u32,
        id: ct::ComponentInstanceTypeId,
        path: &str,
        depth: usize,
    ) -> Res<Fields<'a>> {
        if depth >= 24 {
            return Err("nested component graph exceeds limits".into());
        }
        let mut fields = Fields::new();
        let types = schema.types;
        let mut interfaces = BTreeSet::new();
        for (name, item) in &types[id].exports {
            schema.remaining = schema
                .remaining
                .checked_sub(1)
                .ok_or("interface expansion exceeds limits")?;
            self.charge(path.len() + name.len() + 64)?;
            let member = match item.ty {
                ct::ComponentEntityType::Func(_) => {
                    LinkedItem::Imported(Cow::Owned(path.to_string()), Cow::Owned(name.clone()))
                }
                ct::ComponentEntityType::Value(ty) => {
                    let slot = self.starts.len();
                    let ty = schema.ty(ty, 0)?;
                    let full = format!("{path}#{name}");
                    self.starts
                        .push(format!("Init::Value({owner},{full:?},{ty})"));
                    LinkedItem::Value(slot)
                }
                ct::ComponentEntityType::Instance(child) => {
                    let public = item.full_name(name);
                    if !interfaces.insert(public.clone()) {
                        return Err("ambiguous nested host interface".into());
                    }
                    let next = format!("{path}#{public}");
                    for (key, f) in self.import_members(schema, owner, child, &next, depth + 1)? {
                        fields.insert(format!("{name}#{key}").into(), f);
                    }
                    continue;
                }
                _ => continue,
            };
            fields.insert(Cow::Owned(name.clone()), member);
        }
        Ok(fields)
    }

    fn has_export(types: &Types, mut id: ct::ComponentInstanceTypeId, path: &str) -> bool {
        let mut segments = path.split('#').peekable();
        while let Some(name) = segments.next() {
            let Some(item) = types[id].exports.get(name) else {
                return false;
            };
            if segments.peek().is_none() {
                return true;
            }
            let ct::ComponentEntityType::Instance(child) = item.ty else {
                return false;
            };
            id = child;
        }
        false
    }

    // Validator maps and aliases use the original name. Expand version
    // suffixes only when forming a public path or calling the host.
    fn public_export(
        &mut self,
        types: &Types,
        key: &str,
        interfaces: &mut BTreeMap<String, String>,
    ) -> Res<(String, ct::ComponentEntityType)> {
        let mut segments = key.split('#');
        let mut name = segments.next().ok_or("empty component export")?;
        let mut item = types
            .component_item_for_export(name)
            .ok_or("missing linked export")?;
        let mut path = String::new();
        loop {
            let public = item.full_name(name);
            self.charge(public.len() - name.len())?;
            path.push_str(&public);
            let Some(next) = segments.next() else {
                return Ok((path, item.ty));
            };
            let ct::ComponentEntityType::Instance(id) = item.ty else {
                return Err("expected interface".into());
            };
            if let Some(previous) = interfaces.get(&path) {
                if previous != name {
                    return Err("ambiguous public interface".into());
                }
            } else {
                self.charge(path.len() + name.len() + 64)?;
                interfaces.insert(path.clone(), name.to_owned());
            }
            path.push('#');
            name = next;
            item = types[id].exports.get(name).ok_or("unknown linked member")?;
        }
    }

    fn instantiate<'t>(
        &mut self,
        types: &'t BTreeMap<u64, Types>,
        results: result_types::Identities<'t>,
        def: Definition<'a>,
        args: BTreeMap<&'a str, Argument<'a>>,
        level: usize,
    ) -> Res<Fields<'a>> {
        if self.next_instance >= 4096 || level >= 24 {
            return Err("nested component graph exceeds limits".into());
        }
        let owner = self.next_instance;
        self.next_instance += 1;
        let bytes = def.bytes;
        self.charge(bytes.len())?;
        let mut scope = Scope {
            parent: def.parent,
            ..Default::default()
        };
        let mut schema = Schema {
            types: types.get(&def.start).ok_or("missing validated component")?,
            remaining: 65536,
            witness: self.witness,
            resources: Default::default(),
            wide_resources: Default::default(),
            lift_borrows: false,
            channels: Default::default(),
            results,
            owner,
        };
        let mut core: [Vec<Symbol>; 5] = Default::default();
        let mut cores: Vec<Exports<'_>> = vec![];

        let mut instances: Vec<Interface> = vec![];
        let mut funcs: Vec<LinkedItem> = vec![];
        let mut values = Vec::new();

        let mut type_count = 0;
        let mut exports = BTreeMap::new();
        let mut host_interfaces = BTreeSet::new();
        let mut depth = 0;
        use ComponentExternalKind as K;
        let f = ExternalKind::Func as usize;
        for p in Parser::new(0).parse_all(bytes) {
            use Payload::*;
            let p = p?;
            if depth != 0 {
                match p {
                    ModuleSection { .. } | ComponentSection { .. } => depth += 1,
                    End(_) => depth -= 1,
                    _ => {}
                }
                continue;
            }
            match p {
                ComponentTypeSection(s) => {
                    for ty in s {
                        if let ComponentType::Resource { rep, dtor } = ty? {
                            let id = schema.resource_at(type_count)?;
                            let wide = rep == ValType::I64;
                            if rep == gc_handles::ANY {
                                self.object_types.push(id);
                            }
                            if wide {
                                schema.wide_resources.insert(id);
                            }
                            let dtor = dtor.map(|i| {
                                let name = format!("resource-destructor-{id}");
                                self.linker
                                    .exports
                                    .insert(name.clone(), core[f][i as usize]);
                                name
                            });
                            self.resource_types.push((id, wide, dtor));
                        }
                        type_count += 1;
                    }
                }
                ModuleSection {
                    unchecked_range, ..
                } => {
                    scope.modules.push(
                        &bytes[usize::try_from(unchecked_range.start)?
                            ..usize::try_from(unchecked_range.end)?],
                    );
                    depth = 1;
                }
                ComponentSection {
                    unchecked_range, ..
                } => {
                    self.charge(scope.modules.len() * 16 + scope.components.len() * 48)?;
                    let start = def
                        .start
                        .checked_add(unchecked_range.start)
                        .ok_or("component offset overflow")?;
                    let bytes = &bytes[usize::try_from(unchecked_range.start)?
                        ..usize::try_from(unchecked_range.end)?];
                    let child = Definition {
                        bytes,
                        start,
                        parent: Some(Rc::new(scope.clone())),
                    };
                    scope.components.push(child);
                    depth = 1;
                }
                ComponentImportSection(s) => {
                    for imp in s {
                        let imp = imp?;
                        if level != 0 {
                            match args
                                .get(imp.name.name)
                                .ok_or("missing component instantiation argument")?
                            {
                                Argument::Value(i) => values.push(*i),
                                Argument::Func(f) => funcs.push(f.clone()),
                                Argument::Instance(i) => instances.push(i.clone()),
                                Argument::Module(m) => scope.modules.push(m),
                                Argument::Component(c) => scope.components.push(c.clone()),
                                Argument::Type(identity) => {
                                    if let Some(id) = identity {
                                        schema.bind_resource(type_count, *id)?
                                    }
                                    type_count += 1;
                                }
                            }
                            continue;
                        }
                        match imp.ty {
                            ComponentTypeRef::Func(_) => {
                                funcs.push(LinkedItem::Imported("".into(), imp.name.full_name()))
                            }
                            ComponentTypeRef::Instance(_) => {
                                let path = imp.name.full_name();
                                if !host_interfaces.insert(path.clone()) {
                                    return Err("ambiguous host interface".into());
                                }
                                let id = schema.types.component_instance_at(instances.len() as u32);
                                instances.push(
                                    if schema.types[id].exports.values().any(|item| {
                                        matches!(
                                            item.ty,
                                            ct::ComponentEntityType::Value(_)
                                                | ct::ComponentEntityType::Instance(_)
                                        )
                                    }) {
                                        Interface::Local(self.import_members(
                                            &mut schema,
                                            owner,
                                            id,
                                            &path,
                                            0,
                                        )?)
                                    } else {
                                        Interface::Imported(path)
                                    },
                                );
                            }
                            ComponentTypeRef::Value(_) => {
                                let ty =
                                    schema.ty(schema.types.value_at(values.len() as u32), 0)?;
                                values.push(self.starts.len());
                                self.starts.push(format!(
                                    "Init::Value({owner},{:?},{ty})",
                                    imp.name.full_name()
                                ));
                            }
                            ComponentTypeRef::Type(_) => type_count += 1,
                            _ => {
                                let name = imp.name.full_name();
                                return Err(format!(
                                    "bind static import {name} with link-component --import {name}=FILE"
                                )
                                .into());
                            }
                        }
                    }
                }
                InstanceSection(s) => {
                    for inst in s {
                        let group = match inst? {
                            wasmparser::Instance::FromExports(items) => items
                                .iter()
                                .map(|e| (e.name, core[core_space(e.kind)][e.index as usize]))
                                .collect(),
                            wasmparser::Instance::Instantiate { module_index, args } => {
                                let module = scope.modules[module_index as usize];
                                self.charge(module.len())?;
                                let result = self.linker.instantiate(module, &args, &cores)?;
                                if let Some(symbol) = self.linker.start.take() {
                                    let name = format!("core-start-{}", self.starts.len());
                                    self.linker.exports.insert(name.clone(), symbol);
                                    self.starts.push(format!("Init::Core({owner},{name:?})"));
                                    self.linker.after_start = true;
                                }
                                result
                            }
                        };
                        cores.push(group);
                    }
                }
                ComponentInstanceSection(s) => {
                    for inst in s {
                        let group = match inst? {
                            ComponentInstance::FromExports(items) => {
                                let mut fields = BTreeMap::new();
                                for item in items.iter() {
                                    match item.kind {
                                        K::Instance => {
                                            let name = item.name.name;
                                            let group = &instances[item.index as usize];
                                            let imported;
                                            let members = match group {
                                                Interface::Local(m) => m,
                                                Interface::Imported(path) => {
                                                    let id = schema
                                                        .types
                                                        .component_instance_at(item.index);
                                                    imported = self.import_members(
                                                        &mut schema,
                                                        owner,
                                                        id,
                                                        path,
                                                        0,
                                                    )?;
                                                    &imported
                                                }
                                            };
                                            for (key, f) in members {
                                                self.charge(name.len() + key.len() + 64)?;
                                                fields.insert(
                                                    format!("{name}#{key}").into(),
                                                    f.clone(),
                                                );
                                            }
                                        }
                                        K::Value => {
                                            fields.insert(
                                                Cow::Borrowed(item.name.name),
                                                LinkedItem::Value(values[item.index as usize]),
                                            );
                                        }
                                        K::Func => {
                                            fields.insert(
                                                Cow::Borrowed(item.name.name),
                                                funcs[item.index as usize].clone(),
                                            );
                                        }
                                        K::Type => {
                                            if let Some(id) = schema.resource_type(item.index) {
                                                fields.insert(
                                                    Cow::Borrowed(item.name.name),
                                                    LinkedItem::Resource(id),
                                                );
                                            }
                                        }
                                        K::Module => {
                                            fields.insert(
                                                Cow::Borrowed(item.name.name),
                                                LinkedItem::Module(
                                                    scope.modules[item.index as usize],
                                                ),
                                            );
                                        }
                                        K::Component => {
                                            let def = scope.components[item.index as usize].clone();
                                            fields.insert(
                                                Cow::Borrowed(item.name.name),
                                                LinkedItem::Component(def),
                                            );
                                        }
                                    }
                                }
                                Interface::Local(fields)
                            }
                            ComponentInstance::Instantiate {
                                component_index,
                                args,
                            } => {
                                let mut bindings = BTreeMap::new();
                                for arg in args.iter() {
                                    let i = arg.index as usize;
                                    let value = match arg.kind {
                                        K::Value => Argument::Value(values[i]),
                                        K::Func => Argument::Func(funcs[i].clone()),
                                        K::Instance => Argument::Instance(instances[i].clone()),
                                        K::Module => Argument::Module(scope.modules[i]),
                                        K::Component => {
                                            Argument::Component(scope.components[i].clone())
                                        }
                                        K::Type => Argument::Type(schema.resource_type(arg.index)),
                                    };
                                    bindings.insert(arg.name, value);
                                }
                                let def = scope.components[component_index as usize].clone();
                                Interface::Local(self.instantiate(
                                    types,
                                    schema.results.child(),
                                    def,
                                    bindings,
                                    level + 1,
                                )?)
                            }
                        };
                        instances.push(group);
                    }
                }
                ComponentAliasSection(s) => {
                    for alias in s {
                        match alias? {
                            ComponentAlias::CoreInstanceExport {
                                kind,
                                instance_index,
                                name,
                            } => core[core_space(kind)].push(
                                *cores[instance_index as usize]
                                    .get(name)
                                    .ok_or("missing linked export")?,
                            ),
                            ComponentAlias::InstanceExport {
                                kind: K::Instance,
                                instance_index,
                                name,
                            } => {
                                let Interface::Local(fields) = &instances[instance_index as usize]
                                else {
                                    return Err("missing nested interface".into());
                                };
                                let prefix = format!("{name}#");
                                let mut members = Fields::new();
                                // Matching paths are contiguous in the flattened map.
                                for (key, f) in fields.range::<str, _>((
                                    Bound::Included(prefix.as_str()),
                                    Bound::Unbounded,
                                )) {
                                    let Some(tail) = key.strip_prefix(&prefix) else {
                                        break;
                                    };
                                    self.charge(tail.len() + 64)?;
                                    members.insert(Cow::Owned(tail.to_string()), f.clone());
                                }
                                instances.push(Interface::Local(members));
                            }
                            ComponentAlias::InstanceExport {
                                kind: K::Value,
                                instance_index,
                                name,
                            } => {
                                let LinkedItem::Value(slot) =
                                    instances[instance_index as usize].get(name)?
                                else {
                                    return Err("expected a linked component value".into());
                                };
                                values.push(slot);
                            }
                            ComponentAlias::InstanceExport {
                                kind: K::Func,
                                instance_index,
                                name,
                            } => funcs.push(instances[instance_index as usize].get(name)?),
                            ComponentAlias::InstanceExport {
                                kind: K::Type,
                                instance_index,
                                name,
                            } => {
                                if let Interface::Local(fields) =
                                    &instances[instance_index as usize]
                                    && let Some(LinkedItem::Resource(id)) = fields.get(name)
                                {
                                    schema.bind_resource(type_count, *id)?;
                                }
                                type_count += 1;
                            }
                            ComponentAlias::Outer { kind, count, index } => {
                                let i = index as usize;
                                match kind {
                                    ComponentOuterAliasKind::Type => type_count += 1,
                                    ComponentOuterAliasKind::CoreType => {}
                                    ComponentOuterAliasKind::CoreModule => {
                                        let module = *scope
                                            .outer(count)?
                                            .modules
                                            .get(i)
                                            .ok_or("unknown outer module")?;
                                        scope.modules.push(module);
                                    }
                                    ComponentOuterAliasKind::Component => {
                                        let child = scope
                                            .outer(count)?
                                            .components
                                            .get(i)
                                            .ok_or("unknown outer component")?
                                            .clone();
                                        scope.components.push(child);
                                    }
                                }
                            }
                            ComponentAlias::InstanceExport {
                                kind: K::Module,
                                instance_index,
                                name,
                            } => {
                                let LinkedItem::Module(module) =
                                    instances[instance_index as usize].get(name)?
                                else {
                                    return Err("expected a linked core module".into());
                                };
                                scope.modules.push(module);
                            }
                            ComponentAlias::InstanceExport {
                                kind: K::Component,
                                instance_index,
                                name,
                            } => {
                                let LinkedItem::Component(def) =
                                    instances[instance_index as usize].get(name)?
                                else {
                                    return Err("expected a linked component definition".into());
                                };
                                scope.components.push(def);
                            }
                        }
                    }
                }
                ComponentCanonicalSection(s) => {
                    for item in s {
                        match item? {
                            CanonicalFunction::Lift {
                                core_func_index,
                                options,
                                ..
                            } => {
                                let sig = schema.signature(
                                    core_func_index,
                                    funcs.len() as u32,
                                    &options,
                                    &core,
                                    &mut self.linker,
                                    false,
                                )?;
                                let name = format!("lift-{}", self.lifts.len());
                                self.linker
                                    .exports
                                    .insert(name.clone(), core[f][core_func_index as usize]);
                                funcs.push(LinkedItem::Lifted(self.lifts.len()));
                                self.lifts.push(format!("({owner},{name:?},{sig})"));
                            }
                            CanonicalFunction::Lower {
                                func_index,
                                options,
                            } => {
                                let sig = schema.signature(
                                    core[f].len() as u32,
                                    func_index,
                                    &options,
                                    &core,
                                    &mut self.linker,
                                    true,
                                )?;
                                core[f].push(Symbol::Import(self.lowers.len()));
                                self.lowers.push(match &funcs[func_index as usize] {
                                    LinkedItem::Imported(interface, name) => {
                                        format!("Lower::Host({interface:?},{name:?},{sig})")
                                    }
                                    LinkedItem::Lifted(index) => {
                                        format!("Lower::Guest({index},{sig})")
                                    }
                                    _ => {
                                        return Err("expected a function binding".into());
                                    }
                                });
                            }
                            intrinsic @ (CanonicalFunction::ResourceDrop { resource }
                            | CanonicalFunction::ResourceNew { resource }
                            | CanonicalFunction::ResourceRep { resource }) => {
                                let kind = match intrinsic {
                                    CanonicalFunction::ResourceNew { .. } => "New",
                                    CanonicalFunction::ResourceRep { .. } => "Rep",
                                    _ => "Drop",
                                };
                                let ty = schema.resource_at(resource)?;
                                core[f].push(Symbol::Import(self.lowers.len()));
                                self.lowers.push(format!("Lower::{kind}({ty})"));
                            }
                            builtin => {
                                self.threads |= gc_wait::local_spawn(&builtin).is_some()
                                    || matches!(
                                        builtin,
                                        CanonicalFunction::ThreadNewIndirect { .. }
                                            | CanonicalFunction::ThreadSpawnRef { .. }
                                            | CanonicalFunction::ThreadSpawnIndirect { .. }
                                    );
                                core[f].push(Symbol::Import(self.lowers.len()));
                                self.lowers.push(schema.intrinsic(
                                    builtin,
                                    &core,
                                    &mut self.linker,
                                )?);
                            }
                        }
                    }
                }
                ComponentExportSection(s) => {
                    for exp in s {
                        let exp = exp?;
                        match exp.kind {
                            K::Value => {
                                let slot = values[exp.index as usize];
                                exports
                                    .insert(Cow::Borrowed(exp.name.name), LinkedItem::Value(slot));
                                values.push(slot);
                            }
                            K::Func => {
                                let func = funcs[exp.index as usize].clone();
                                exports.insert(Cow::Borrowed(exp.name.name), func.clone());
                                funcs.push(func);
                            }
                            K::Instance => {
                                let name = exp.name.name;
                                let entity = schema
                                    .types
                                    .component_item_for_export(name)
                                    .ok_or("missing linked instance export")?;
                                let ct::ComponentEntityType::Instance(id) = entity.ty else {
                                    return Err("expected linked instance export".into());
                                };
                                // Use the declared interface, which may expose fewer members
                                // than the source because of narrowing or export ascriptions.
                                let members: Fields<'a> = match &instances[exp.index as usize] {
                                    Interface::Local(fields) => fields
                                        .iter()
                                        .filter(|(key, _)| Self::has_export(schema.types, id, key))
                                        .map(|(key, item)| (key.clone(), item.clone()))
                                        .collect(),
                                    Interface::Imported(path) => schema.types[id]
                                        .exports
                                        .iter()
                                        .filter(|(_, item)| {
                                            matches!(item.ty, ct::ComponentEntityType::Func(_))
                                        })
                                        .map(|(name, _)| {
                                            (
                                                Cow::Owned(name.clone()),
                                                LinkedItem::Imported(
                                                    path.clone(),
                                                    Cow::Owned(name.clone()),
                                                ),
                                            )
                                        })
                                        .collect(),
                                };
                                for (member, item) in &members {
                                    self.charge(name.len() + member.len() + 64)?;
                                    exports.insert(format!("{name}#{member}").into(), item.clone());
                                }
                                instances.push(Interface::Local(members));
                            }
                            K::Type => {
                                if let Some(id) = schema.resource_type(exp.index) {
                                    exports.insert(
                                        Cow::Borrowed(exp.name.name),
                                        LinkedItem::Resource(id),
                                    );
                                }
                                type_count += 1;
                            }
                            K::Module => {
                                let module = scope.modules[exp.index as usize];
                                exports.insert(
                                    Cow::Borrowed(exp.name.name),
                                    LinkedItem::Module(module),
                                );
                                scope.modules.push(module);
                            }
                            K::Component => {
                                // Preserve the lexical scope of the definition. A later
                                // instantiation may use an outer alias into that scope.
                                let def = scope.components[exp.index as usize].clone();
                                exports.insert(
                                    Cow::Borrowed(exp.name.name),
                                    LinkedItem::Component(def.clone()),
                                );
                                scope.components.push(def);
                            }
                        }
                    }
                }
                ComponentStartSection { start, .. } => {
                    let args = start
                        .arguments
                        .iter()
                        .map(|&i| values[i as usize])
                        .collect::<Vec<_>>();
                    let result = start.results == 1;
                    let action = match &funcs[start.func_index as usize] {
                        LinkedItem::Lifted(id) => format!("Init::Lift({id},&{args:?},{result})"),
                        LinkedItem::Imported(interface, name) => {
                            let ty = if result {
                                schema.ty(schema.types.value_at(values.len() as u32), 0)?
                            } else {
                                "T::Unit".into()
                            };
                            let signature = schema.types.component_function_at(start.func_index);
                            let asynchronous = schema.types[signature].async_;
                            format!(
                                "Init::Host({owner},{interface:?},{name:?},&{args:?},{ty},{asynchronous})"
                            )
                        }
                        _ => return Err("expected a component start function".into()),
                    };
                    if result {
                        values.push(self.starts.len());
                    }
                    self.starts.push(action);
                    self.linker.after_start = true;
                }
                _ => {}
            }
        }
        // Keep host imports as imports until the root. A nested re-export
        // can still be lowered by its parent with different ABI options.
        if level == 0 {
            let mut interfaces = BTreeMap::new();
            for (key, entry) in std::mem::take(&mut exports) {
                let (path, entity) = self.public_export(schema.types, &key, &mut interfaces)?;
                let LinkedItem::Imported(interface, name) = entry else {
                    exports.insert(path.into(), entry);
                    continue;
                };
                let ct::ComponentEntityType::Func(id) = entity else {
                    return Err("expected forwarded function".into());
                };
                let ty = &schema.types[id];
                schema.lift_borrows = true;
                let params = ty
                    .params
                    .iter()
                    .map(|(_, t)| schema.ty(*t, 0))
                    .collect::<Res<Vec<_>>>()?
                    .join(",");
                schema.lift_borrows = false;
                let result = schema.optional(ty.result, 0)?;
                let opts = if ty.async_ {
                    &[CanonicalOption::Async][..]
                } else {
                    &[]
                };
                let sig = Schema::descriptor(params, result, opts, &core, &mut self.linker, false)?;
                let ordinal = self.lifts.len();
                self.forwards
                    .push((ordinal, interface.to_string(), name.to_string()));
                self.lifts.push(format!("({owner},\"\",{sig})"));
                exports.insert(path.into(), LinkedItem::Lifted(ordinal));
            }
        }
        self.linker
            .capture_direct(def.start, &core[f], schema.types)?;
        self.channels.extend(schema.channels);
        self.schema_cost += 65536 - schema.remaining;
        if self.schema_cost > 1 << 20 {
            return Err("combined component schema exceeds limits".into());
        }
        Ok(exports)
    }
}
