//! WIT worlds cannot export individual types. Present the root types and
//! their functions as one inline interface, keeping imports and existing
//! exported interfaces intact. This view is only used for WIT printing.
use super::*;
use wasm_encoder::{
    self as e,
    reencode::{Error, Reencode, ReencodeComponent, component_utils},
};
use wasmparser::ComponentExternalKind as K;
type E = Error<std::convert::Infallible>;

#[derive(Default)]
struct World {
    members: Vec<(String, e::ComponentExportKind, u32)>,
    names: BTreeSet<String>,
    instances: u32,
    funcs: Vec<u32>,
    next: u32,
    has_type: bool,
}
impl World {
    fn func(&mut self) {
        self.funcs.push(self.next);
        self.next += 1;
    }
}
impl Reencode for World {
    type Error = std::convert::Infallible;
}
impl ReencodeComponent for World {
    fn component_func_index(&mut self, i: u32) -> u32 {
        self.funcs.get(i as usize).copied().unwrap_or(i)
    }
    fn parse_component_submodule(
        &mut self,
        dst: &mut e::Component,
        _: Parser,
        data: &[u8],
    ) -> Result<(), E> {
        dst.section(&e::RawSection {
            id: e::ComponentSectionId::CoreModule.into(),
            data,
        });
        Ok(())
    }
    fn parse_component_subcomponent(
        &mut self,
        dst: &mut e::Component,
        _: Parser,
        data: &[u8],
        _: &[u8],
    ) -> Result<(), E> {
        dst.section(&e::RawSection {
            id: e::ComponentSectionId::Component.into(),
            data,
        });
        Ok(())
    }
    fn parse_component_payload(
        &mut self,
        dst: &mut e::Component,
        part: Payload<'_>,
        whole: &[u8],
    ) -> Result<(), E> {
        match &part {
            Payload::ComponentImportSection(section) => {
                for item in section.clone() {
                    let item = item?;
                    self.names.insert(item.name.name.to_owned());
                    match item.ty {
                        ComponentTypeRef::Func(_) => self.func(),
                        ComponentTypeRef::Instance(_) => self.instances += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentCanonicalSection(section) => {
                for op in section.clone() {
                    if matches!(op?, CanonicalFunction::Lift { .. }) {
                        self.func();
                    }
                }
            }
            Payload::ComponentAliasSection(section) => {
                for a in section.clone() {
                    if let ComponentAlias::InstanceExport { kind, .. } = a? {
                        match kind {
                            K::Func => self.func(),
                            K::Instance => self.instances += 1,
                            _ => {}
                        }
                    }
                }
            }
            Payload::ComponentInstanceSection(section) => self.instances += section.count(),
            Payload::ComponentExportSection(section) => {
                for item in section.clone() {
                    let export = item?;
                    let name = export.name.full_name().into_owned();
                    self.names.insert(name.clone());
                    let index = self.component_external_index(export.kind, export.index);
                    match export.kind {
                        K::Type => {
                            self.has_type = true;
                            // Each export defines another local index. Preserve
                            // the type slot even in later outer aliases.
                            let mut aliases = e::ComponentAliasSection::new();
                            aliases.alias(e::Alias::Outer {
                                kind: e::ComponentOuterAliasKind::Type,
                                count: 0,
                                index,
                            });
                            dst.section(&aliases);
                        }
                        K::Func => self.funcs.push(index),
                        _ => {
                            self.instances += u32::from(export.kind == K::Instance);
                            let mut exports = e::ComponentExportSection::new();
                            self.parse_component_export(&mut exports, export)?;
                            dst.section(&exports);
                            continue;
                        }
                    }
                    self.members.push((name, export.kind.into(), index));
                }
                return Ok(());
            }
            _ => {}
        }
        component_utils::parse_component_payload(self, dst, part, whole)
    }
}
pub(super) fn project(input: &[u8]) -> Res<Option<(Vec<u8>, String)>> {
    let mut world = World::default();
    let mut dst = e::Component::new();
    let mut parser = Parser::new(0);
    parser.set_features(features());
    world.parse_component(&mut dst, parser, input)?;
    if !world.has_type {
        return Ok(None);
    }
    let mut name = String::from("bindings");
    let mut i = 0;
    while world.names.contains(&name) {
        i += 1;
        name = format!("bindings{i}");
    }
    let mut instances = e::ComponentInstanceSection::new();
    instances.export_items(
        world
            .members
            .iter()
            .map(|(name, kind, i)| (name.as_str(), *kind, *i)),
    );
    let mut exports = e::ComponentExportSection::new();
    exports.export(
        name.as_str(),
        e::ComponentExportKind::Instance,
        world.instances,
        None,
    );
    dst.section(&instances).section(&exports);
    Ok(Some((dst.finish(), name)))
}

// A function that only mentions world imports must stay at world scope.
// Only functions tied to types in the new interface belong inside it.
pub(super) fn restore(
    decoded: &mut wit_component::DecodedWasm,
    name: String,
) -> Result<(), String> {
    use wit_parser::{Interface, LiveTypes, Type, TypeDefKind, TypeOwner, WorldItem, WorldKey};
    let wit_component::DecodedWasm::Component(resolve, world) = decoded else {
        return Err("expected a component world".into());
    };
    let exports = &resolve.worlds[*world].exports;
    let Some(&WorldItem::Interface { id, .. }) = exports.get(&WorldKey::Name(name)) else {
        return Err("missing interface for exported component types".into());
    };
    let functions = std::mem::take(&mut resolve.interfaces[id].functions);
    for (name, f) in functions {
        let mut live = LiveTypes::default();
        live.add_func(resolve, &f);
        if live
            .iter()
            .any(|i| resolve.types[i].owner == TypeOwner::Interface(id))
        {
            resolve.interfaces[id].functions.insert(name, f);
        } else {
            resolve.worlds[*world]
                .exports
                .insert(WorldKey::Name(name), WorldItem::Function(f));
        }
    }
    // A function can mention both an imported resource and an exported
    // type. WIT has no "use" path to a world. Give the shared imports a
    // named interface so both scopes can refer to the same nominal type.
    let mut live = LiveTypes::default();
    live.add_interface(resolve, id);
    let shared: Vec<_> = live
        .iter()
        .filter(|&i| {
            let ty = &resolve.types[i];
            ty.owner == TypeOwner::World(*world) && ty.name.is_some()
        })
        .collect();
    if shared.is_empty() {
        return Ok(());
    }
    let package = resolve.worlds[*world]
        .package
        .ok_or("missing world package")?;
    let mut name = "imported-types".to_string();
    let mut n = 0;
    while resolve.packages[package].interfaces.contains_key(&name) {
        n += 1;
        name = format!("imported-types{n}");
    }
    let imports = resolve.interfaces.alloc(Interface {
        name: Some(name.clone()),
        package: Some(package),
        types: Default::default(),
        functions: Default::default(),
        docs: Default::default(),
        stability: Default::default(),
        span: Default::default(),
        clone_of: None,
    });
    resolve.packages[package].interfaces.insert(name, imports);
    for i in shared {
        let mut definition = resolve.types[i].clone();
        let name = definition.name.clone().ok_or("unnamed shared import")?;
        definition.owner = TypeOwner::Interface(imports);
        let source = resolve.types.alloc(definition);
        resolve.interfaces[imports]
            .types
            .insert(name.clone(), source);
        resolve.types[i].kind = TypeDefKind::Type(Type::Id(source));
        let mut alias = resolve.types[i].clone();
        alias.owner = TypeOwner::Interface(id);
        let alias = resolve.types.alloc(alias);
        if resolve.interfaces[id].types.insert(name, alias).is_some() {
            return Err("WIT name collision between imported and exported types".into());
        }
    }
    Ok(())
}
