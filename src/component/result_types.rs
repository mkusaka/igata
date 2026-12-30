//! Preserve component type identity for task.return and channels. The value codec
//! deliberately represents records and tuples, among other pairs, alike.
use super::{Schema, ct};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Node<'a> {
    Primitive(u8),
    Record(Vec<(&'a str, u32)>),
    Variant(Vec<(&'a str, u32)>),
    Tuple(Vec<u32>),
    Flags(Vec<&'a str>),
    Enum(Vec<&'a str>),
    List(u32),
    FixedList(u32, u32),
    Map(u32, u32),
    Option(u32),
    Result(u32, u32),
    Future(u32),
    Stream(u32),
    Own(u32),
    Borrow(u32),
}

#[derive(Default)]
struct Index<'a> {
    nodes: BTreeMap<Node<'a>, u32>,
    channels: BTreeMap<(bool, u32), u32>,
}

#[derive(Default)]
pub(super) struct Identities<'a> {
    index: Rc<RefCell<Index<'a>>>,
    aliases: BTreeMap<ct::ComponentDefinedTypeId, u32>,
}

impl Identities<'_> {
    // A transferred endpoint can cross component boundaries. Intern its
    // element type in the same table, with aliases local to each instance.
    pub(super) fn child(&self) -> Self {
        Self {
            index: Rc::clone(&self.index),
            aliases: BTreeMap::new(),
        }
    }

    // Dense, one-based channel IDs double as indices in the generated table.
    pub(super) fn channel(&self, future: bool, element: u32) -> u32 {
        let mut index = self.index.borrow_mut();
        let next = index.channels.len() as u32 + 1;
        *index.channels.entry((future, element)).or_insert(next)
    }
}

impl Schema<'_> {
    // The codec has already checked depth and expansion limits. Intern
    // structural nodes once per graph and keep labels out of guests.
    pub(super) fn result_id(&mut self, ty: Option<ct::ComponentValType>) -> u32 {
        use ct::ComponentDefinedType as D;
        let Some(ty) = ty else { return 0 };
        let node = match ty {
            ct::ComponentValType::Primitive(p) => Node::Primitive(p as u8),
            ct::ComponentValType::Type(id) => {
                if let Some(&n) = self.results.aliases.get(&id) {
                    return n;
                }
                let types = self.types;
                match &types[id] {
                    D::Primitive(p) => Node::Primitive(*p as u8),
                    D::Record(r) => Node::Record(
                        r.fields
                            .iter()
                            .map(|(k, v)| (k.as_str(), self.result_id(Some(*v))))
                            .collect(),
                    ),
                    D::Variant(r) => Node::Variant(
                        r.cases
                            .iter()
                            .map(|(k, v)| (k.as_str(), self.result_id(v.ty)))
                            .collect(),
                    ),
                    D::Tuple(t) => {
                        Node::Tuple(t.types.iter().map(|v| self.result_id(Some(*v))).collect())
                    }
                    D::Enum(names) => Node::Enum(names.iter().map(|n| n.as_str()).collect()),
                    D::Flags(names) => Node::Flags(names.iter().map(|n| n.as_str()).collect()),
                    D::List { element, .. } => Node::List(self.result_id(Some(*element))),
                    D::FixedLengthList {
                        element, length, ..
                    } => Node::FixedList(self.result_id(Some(*element)), *length),
                    D::Map { key, value, .. } => {
                        Node::Map(self.result_id(Some(*key)), self.result_id(Some(*value)))
                    }
                    D::Option { ty, .. } => Node::Option(self.result_id(Some(*ty))),
                    D::Result { ok, err, .. } => {
                        Node::Result(self.result_id(*ok), self.result_id(*err))
                    }
                    D::Stream { ty, .. } => Node::Stream(self.result_id(*ty)),
                    D::Future { ty, .. } => Node::Future(self.result_id(*ty)),
                    D::Own(r) => Node::Own(self.resource(*r)),
                    D::Borrow(r) => Node::Borrow(self.resource(*r)),
                }
            }
        };
        let nodes = &mut self.results.index.borrow_mut().nodes;
        let next = nodes.len() as u32 + 1;
        let n = *nodes.entry(node).or_insert(next);
        if let ct::ComponentValType::Type(id) = ty {
            self.results.aliases.insert(id, n);
        }
        n
    }

    pub(super) fn stamp_result(&mut self, ty: Option<ct::ComponentValType>, sig: String) -> String {
        let id = self.result_id(ty);
        format!("Sig{{result_id:{id},..{sig}}}")
    }
}
