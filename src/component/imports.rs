//! Bind root core module and component imports at their declaration sites.
use super::{Res, features, gc_wait, graph::Graph};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use wasm_encoder::{
    self as e, Encode,
    reencode::{ReencodeComponent, RoundtripReencoder},
};
use wasmparser::{
    ComponentAlias, ComponentExternalKind as K, ComponentOuterAliasKind as Outer, ComponentTypeRef,
    Parser, Payload, Validator,
};

/// Replace selected root module and component imports with closed definitions.
/// Inputs accept either WAT or binary. The result is a validated component
/// binary. All other imports remain available to the host or a later binding.
pub fn bind_imports(
    input: &[u8],
    providers: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, String> {
    bind(input, providers).map_err(|e| e.to_string())
}

fn parse(input: &[u8]) -> Res<Cow<'_, [u8]>> {
    if input.starts_with(b"\0asm") {
        return Ok(Cow::Borrowed(input));
    }
    let text = std::str::from_utf8(input)?;
    let bytes = match wat::parse_str(text) {
        Ok(bytes) => gc_wait::parsed_wat(text, bytes)?,
        Err(original) => gc_wait::wat(text)?.ok_or(original)?,
    };
    Ok(Cow::Owned(bytes))
}

fn bind(input: &[u8], providers: &BTreeMap<String, Vec<u8>>) -> Res<Vec<u8>> {
    let bytes = parse(input)?;
    if !Parser::is_component(&bytes) {
        return Err("expected component input".into());
    }
    Graph::check_definitions(&bytes)?;
    let mut out = e::Component::new();
    let mut used = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut witnesses = Vec::new();
    let (mut modules, mut components) = (0, 0);
    let mut depth = 0;
    let mut parser = Parser::new(0);
    parser.set_features(features());
    for item in parser.parse_all(&bytes) {
        let item = item?;
        let nested = matches!(
            item,
            Payload::ModuleSection { .. } | Payload::ComponentSection { .. }
        );
        if depth != 0 {
            if nested {
                depth += 1;
            } else if matches!(item, Payload::End(_)) {
                depth -= 1;
            }
            continue;
        }
        if nested {
            depth += 1;
        }
        let Some((id, range)) = item.as_section() else {
            continue;
        };
        match item {
            Payload::ModuleSection { .. } => modules += 1,
            Payload::ComponentSection { .. } => components += 1,
            Payload::ComponentAliasSection(section) => {
                for alias in section {
                    match alias? {
                        ComponentAlias::InstanceExport {
                            kind: K::Module, ..
                        }
                        | ComponentAlias::Outer {
                            kind: Outer::CoreModule,
                            ..
                        } => modules += 1,
                        ComponentAlias::InstanceExport {
                            kind: K::Component, ..
                        }
                        | ComponentAlias::Outer {
                            kind: Outer::Component,
                            ..
                        } => components += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentExportSection(section) => {
                for export in section {
                    let export = export?;
                    names.insert(export.name.name.to_ascii_lowercase());
                    match export.kind {
                        K::Module => modules += 1,
                        K::Component => components += 1,
                        _ => {}
                    }
                }
            }
            Payload::ComponentImportSection(section) => {
                for import in section {
                    let import = import?;
                    let ty = RoundtripReencoder.component_type_ref(import.ty)?;
                    let name = import.name.full_name();
                    let index = match import.ty {
                        ComponentTypeRef::Module(_) => &mut modules,
                        ComponentTypeRef::Component(_) => &mut components,
                        _ => {
                            if providers.contains_key(name.as_ref()) {
                                return Err(
                                    format!("{name} is not a static definition import").into()
                                );
                            }
                            out.section(e::ComponentImportSection::new().import(import.name, ty));
                            continue;
                        }
                    };
                    if let Some(data) = providers.get(name.as_ref()) {
                        used.insert(name.into_owned());
                        let data = parse(data)?;
                        let module = matches!(import.ty, ComponentTypeRef::Module(_));
                        if module != Parser::is_core_wasm(&data) {
                            return Err("component import provider kind mismatch".into());
                        }
                        // Providers must be valid independently of the consumer's
                        // lexical environment, including any outer aliases.
                        if module {
                            Validator::new_with_features(features()).validate_all(&data)?;
                        } else if Parser::is_component(&data) {
                            Graph::check_definitions(&data)?;
                        } else {
                            return Err("expected a component provider".into());
                        }
                        let (section, kind) = if module {
                            (
                                e::ComponentSectionId::CoreModule,
                                e::ComponentExportKind::Module,
                            )
                        } else {
                            (
                                e::ComponentSectionId::Component,
                                e::ComponentExportKind::Component,
                            )
                        };
                        out.section(&e::RawSection {
                            id: section.into(),
                            data: &data,
                        });
                        witnesses.push((kind, *index, ty));
                    } else {
                        out.section(e::ComponentImportSection::new().import(import.name, ty));
                    }
                    *index += 1;
                }
                continue;
            }
            _ => {}
        }
        out.section(&e::RawSection {
            id,
            data: &bytes[usize::try_from(range.start)?..usize::try_from(range.end)?],
        });
    }
    if let Some(name) = providers.keys().find(|key| !used.contains(*key)) {
        return Err(format!("unknown static definition import {name}").into());
    }

    // An unused import still has a contract. Check each supplied definition
    // against the original declared type with a temporary ascribed export.
    // Appending the witnesses keeps every existing index stable.
    let mut exports = e::ComponentExportSection::new();
    let mut n = 0;
    for (kind, index, ty) in witnesses {
        while names.contains(&format!("binding{n}")) {
            n += 1;
        }
        exports.export(format!("binding{n}").as_str(), kind, index, Some(ty));
        n += 1;
    }
    let mut output = out.finish();
    let len = output.len();
    if !exports.is_empty() {
        output.push(e::ComponentSectionId::Export.into());
        exports.encode(&mut output);
    }
    Graph::check_definitions(&output)?;
    output.truncate(len);
    Ok(output)
}
