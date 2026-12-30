//! Draft compact strings use a private abstract array reference. wasmparser
//! requires concrete i8 arrays. Build a validation-only view with an unused
//! recursion-group arity so that no source array can match this witness.
//! Execution and relocation always use the original core modules.
use super::*;
use wasm_encoder::{
    self as e,
    reencode::{Error, Reencode, ReencodeComponent, component_utils, utils},
};
type E = Error<std::io::Error>;

pub(super) fn mismatch(err: &BinaryReaderError) -> bool {
    err.message()
        .contains("expected to lower component `string`")
        && err.message().contains("array")
}
pub(super) struct View {
    pub bytes: Vec<u8>,
    pub components: Vec<u64>,
    pub arity: usize,
}

pub(super) fn project(bytes: &[u8]) -> Res<View> {
    let mut components = vec![];
    let mut used = BTreeSet::new();
    let mut parser = Parser::new(0);
    parser.set_features(features());
    for p in parser.parse_all(bytes) {
        match p? {
            Payload::Version {
                encoding: Encoding::Component,
                range,
                ..
            } => components.push(range.start),
            Payload::ModuleSection {
                unchecked_range: r, ..
            } => {
                // Projecting the parameter types can change the types of
                // instructions in the body. Validate each unmodified module
                // including every function before generating the view.
                let m = bytes
                    .get(r.start.try_into()?..r.end.try_into()?)
                    .ok_or("invalid core module range")?;
                Validator::new_with_features(features()).validate_all(m)?;
            }
            Payload::TypeSection(s) => {
                for g in s {
                    used.insert(g?.types().len());
                }
            }
            Payload::CoreTypeSection(s) => {
                for t in s {
                    if let CoreType::Rec(g) = t? {
                        used.insert(g.types().len());
                    }
                }
            }
            _ => {}
        }
    }
    let arity = (2..).find(|i| !used.contains(i)).unwrap();
    let mut view = Projection {
        arity: arity as u32,
        found: false,
    };
    let mut dst = e::Component::new();
    let mut parser = Parser::new(0);
    parser.set_features(features());
    view.parse_component(&mut dst, parser, bytes)?;
    if !view.found {
        return Err("expected to lower component `string` to its selected array encoding".into());
    }
    Ok(View {
        bytes: dst.finish(),
        components,
        arity,
    })
}

struct Projection {
    arity: u32,
    found: bool,
}
impl Projection {
    fn witness(&self, ty: e::CoreTypeEncoder<'_>) {
        ty.rec((0..self.arity).map(|_| e::SubType {
            is_final: true,
            supertype_idxs: vec![],
            composite_type: e::CompositeType {
                inner: e::CompositeInnerType::Array(e::ArrayType(e::FieldType {
                    element_type: e::StorageType::I8,
                    mutable: false,
                })),
                shared: false,
                descriptor: None,
                describes: None,
            },
        }))
    }
}
impl Reencode for Projection {
    type Error = std::io::Error;
    fn type_index(&mut self, i: u32) -> Result<u32, E> {
        Ok(i.saturating_add(self.arity))
    }
    fn heap_type(&mut self, h: HeapType) -> Result<e::HeapType, E> {
        if matches!(
            h,
            HeapType::Abstract {
                shared: false,
                ty: AbstractHeapType::Array
            }
        ) {
            self.found = true;
            return Ok(e::HeapType::Concrete(0));
        }
        utils::heap_type(self, h)
    }
    fn parse_type_section(
        &mut self,
        dst: &mut e::TypeSection,
        s: TypeSectionReader<'_>,
    ) -> Result<(), E> {
        self.witness(dst.ty());
        utils::parse_type_section(self, dst, s)
    }
    fn parse_recursive_type_group(
        &mut self,
        dst: e::CoreTypeEncoder<'_>,
        g: RecGroup,
    ) -> Result<(), E> {
        if g.types().len() == self.arity as usize {
            return Err(Error::UserError(std::io::Error::other(
                "compact witness group collision",
            )));
        }
        utils::parse_recursive_type_group(self, dst, g)
    }
    fn parse_function_body(
        &mut self,
        dst: &mut e::CodeSection,
        _: FunctionBody<'_>,
    ) -> Result<(), E> {
        let mut f = e::Function::new([]);
        f.instruction(&e::Instruction::Unreachable)
            .instruction(&e::Instruction::End);
        dst.function(&f);
        Ok(())
    }
}
impl ReencodeComponent for Projection {
    fn parse_component_payload(
        &mut self,
        dst: &mut e::Component,
        p: Payload<'_>,
        whole: &[u8],
    ) -> Result<(), E> {
        if matches!(
            p,
            Payload::Version {
                encoding: Encoding::Component,
                ..
            }
        ) {
            let mut types = e::CoreTypeSection::new();
            self.witness(types.ty().core());
            dst.section(&types);
        }
        component_utils::parse_component_payload(self, dst, p, whole)
    }
    fn component_module_type(
        &mut self,
        decls: Box<[ModuleTypeDeclaration<'_>]>,
    ) -> Result<e::ModuleType, E> {
        let mut ty = e::ModuleType::new();
        self.witness(ty.ty());
        for d in decls.into_vec() {
            self.parse_component_module_type_declaration(&mut ty, d)?
        }
        Ok(ty)
    }
    fn component_type(
        &mut self,
        decls: Box<[ComponentTypeDeclaration<'_>]>,
    ) -> Result<e::ComponentType, E> {
        let mut ty = e::ComponentType::new();
        self.witness(ty.core_type().core());
        for d in decls.into_vec() {
            self.parse_component_type_declaration(&mut ty, d)?
        }
        Ok(ty)
    }
    fn component_instance_type(
        &mut self,
        decls: Box<[InstanceTypeDeclaration<'_>]>,
    ) -> Result<e::InstanceType, E> {
        let mut ty = e::InstanceType::new();
        self.witness(ty.core_type().core());
        for d in decls.into_vec() {
            self.parse_component_instance_type_declaration(&mut ty, d)?
        }
        Ok(ty)
    }
}
