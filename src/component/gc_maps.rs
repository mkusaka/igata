//! The GC ABI desugars map<K,V> to list<tuple<K,V>>. Retain the original
//! declaration so the validator still checks the map key restrictions.
use super::*;
use wasm_encoder::{
    self as e,
    reencode::{Error, Reencode, ReencodeComponent, component_utils as utils},
};
use wasmparser::{ComponentTypeDeclaration as D, InstanceTypeDeclaration as I};
type E = Error<std::convert::Infallible>;

#[derive(Default)]
struct Scope {
    count: u32,
    // Original indices of map declarations, in ascending order. Every
    // following reference skips the retained declaration and the tuple.
    maps: Vec<u32>,
}

#[derive(Default)]
struct Maps {
    outer: Vec<Scope>,
    scope: Scope,
    marker: Option<u32>,
    lengths: std::collections::BTreeSet<u32>,
}

impl Maps {
    fn index(scope: &Scope, index: u32) -> u32 {
        index.saturating_add(2 * scope.maps.partition_point(|&i| i <= index) as u32)
    }

    fn expand(&mut self, t: &ComponentType<'_>) -> Option<[e::ComponentValType; 2]> {
        if self.marker.is_some()
            && let ComponentType::Defined(ComponentDefinedType::FixedLengthList(_, n)) = t
        {
            self.lengths.insert(*n);
        }
        let at = self.scope.count;
        self.scope.count += 1;
        let ComponentType::Defined(ComponentDefinedType::Map(k, v)) = t else {
            return None;
        };
        self.scope.maps.push(at);
        Some([self.component_val_type(*k), self.component_val_type(*v)])
    }

    fn list(&self, dst: e::ComponentDefinedTypeEncoder<'_>) {
        let pair =
            e::ComponentValType::Type(self.scope.count + 2 * self.scope.maps.len() as u32 - 2);
        match self.marker {
            Some(n) => dst.fixed_length_list(pair, n),
            None => dst.list(pair),
        }
    }

    fn encode(&mut self, input: &[u8]) -> Res<Vec<u8>> {
        let mut dst = e::Component::new();
        let mut parser = Parser::new(0);
        parser.set_features(features());
        self.parse_component(&mut dst, parser, input)?;
        Ok(dst.finish())
    }
}

fn alias(a: &ComponentAlias<'_>) -> bool {
    matches!(
        a,
        ComponentAlias::Outer {
            kind: ComponentOuterAliasKind::Type,
            ..
        } | ComponentAlias::InstanceExport {
            kind: ComponentExternalKind::Type,
            ..
        }
    )
}
fn reference(t: &ComponentTypeRef) -> bool {
    matches!(t, ComponentTypeRef::Type(_))
}

impl Reencode for Maps {
    type Error = std::convert::Infallible;
}

impl ReencodeComponent for Maps {
    fn push_depth(&mut self) {
        self.outer.push(std::mem::take(&mut self.scope))
    }
    fn pop_depth(&mut self) {
        self.scope = self.outer.pop().unwrap()
    }
    fn component_type_index(&mut self, index: u32) -> u32 {
        Self::index(&self.scope, index)
    }
    fn outer_component_type_index(&mut self, count: u32, index: u32) -> u32 {
        if count == 0 {
            return self.component_type_index(index);
        }
        match self.outer.len().checked_sub(count as usize) {
            Some(i) => Self::index(&self.outer[i], index),
            None => u32::MAX,
        }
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
        match &p {
            Payload::ComponentAliasSection(s) => {
                for a in s.clone() {
                    self.scope.count += alias(&a?) as u32
                }
            }
            Payload::ComponentExportSection(s) => {
                for a in s.clone() {
                    self.scope.count += (a?.kind == ComponentExternalKind::Type) as u32
                }
            }
            Payload::ComponentImportSection(s) => {
                for a in s.clone() {
                    self.scope.count += reference(&a?.ty) as u32
                }
            }
            _ => {}
        }
        utils::parse_component_payload(self, dst, p, whole)
    }
    fn parse_component_type_section(
        &mut self,
        dst: &mut e::ComponentTypeSection,
        section: ComponentTypeSectionReader<'_>,
    ) -> Result<(), E> {
        for t in section {
            let t = t?;
            let pair = self.expand(&t);
            self.parse_component_type(dst.ty(), t)?;
            if let Some(pair) = pair {
                dst.ty().defined_type().tuple(pair);
                self.list(dst.ty().defined_type());
            }
        }
        Ok(())
    }
    fn parse_component_type_declaration(
        &mut self,
        dst: &mut e::ComponentType,
        d: D<'_>,
    ) -> Result<(), E> {
        match &d {
            D::Alias(a) => self.scope.count += alias(a) as u32,
            D::Import(i) => self.scope.count += reference(&i.ty) as u32,
            D::Export { ty, .. } => self.scope.count += reference(ty) as u32,
            _ => {}
        }
        let pair = if let D::Type(t) = &d {
            self.expand(t)
        } else {
            None
        };
        utils::parse_component_type_declaration(self, dst, d)?;
        if let Some(pair) = pair {
            dst.ty().defined_type().tuple(pair);
            self.list(dst.ty().defined_type());
        }
        Ok(())
    }
    fn parse_component_instance_type_declaration(
        &mut self,
        dst: &mut e::InstanceType,
        d: I<'_>,
    ) -> Result<(), E> {
        match &d {
            I::Alias(a) => self.scope.count += alias(a) as u32,
            I::Export { ty, .. } => self.scope.count += reference(ty) as u32,
            _ => {}
        }
        let pair = if let I::Type(t) = &d {
            self.expand(t)
        } else {
            None
        };
        utils::parse_component_instance_type_declaration(self, dst, d)?;
        if let Some(pair) = pair {
            dst.ty().defined_type().tuple(pair);
            self.list(dst.ty().defined_type());
        }
        Ok(())
    }
}

pub(super) fn normalize(input: &[u8]) -> Res<Vec<u8>> {
    Maps::default().encode(input)
}

// A fixed list uses the same GC array as a variable list. Reserve an unused
// length for WIT extraction alone, so structural interning cannot merge a
// map with a genuine list of pairs. Restore the map before printing.
#[cfg(feature = "wit")]
pub(super) fn wit(input: &[u8]) -> Res<wit_component::DecodedWasm> {
    use wit_parser::{Type, TypeDefKind as Kind};
    let mut maps = Maps {
        marker: Some(1),
        ..Maps::default()
    };
    let mut bytes = maps.encode(input)?;
    let marker = (1..=u32::MAX)
        .find(|n| !maps.lengths.contains(n))
        .ok_or("no spare list length")?;
    if marker != 1 {
        bytes = Maps {
            marker: Some(marker),
            ..Maps::default()
        }
        .encode(input)?;
    }
    let mut decoded = match wit_component::decode(&bytes) {
        Ok(d) => d,
        Err(_) => wit_component::decode(&gc_compact::project(&bytes)?.bytes)
            .map_err(|e| format!("{e:#}"))?,
    };
    let resolve = match &mut decoded {
        wit_component::DecodedWasm::Component(r, _)
        | wit_component::DecodedWasm::WitPackage(r, _) => r,
    };
    let mut updates = Vec::new();
    for (id, def) in resolve.types.iter() {
        if let Kind::FixedLengthList(Type::Id(pair), n) = &def.kind
            && *n == marker
        {
            let Kind::Tuple(t) = &resolve.types[*pair].kind else {
                return Err("missing map tuple".into());
            };
            let [k, v] = t.types.as_slice() else {
                return Err("invalid map tuple".into());
            };
            updates.push((id, *k, *v));
        }
    }
    for (id, k, v) in updates {
        resolve.types[id].kind = Kind::Map(k, v);
    }
    Ok(decoded)
}
