//! Proof-only nullable funcref table and element-segment mutation extension.
//! General reference subtyping, GC/externref, actual compiler mapping and
//! native synchronization/allocations are distinct unavailable obligations.
#[path = "wasm_indirect_calls.rs"]
pub mod wasm_indirect_calls;
use vstd::prelude::*;
use wasm_indirect_calls::*;
use wasm_indirect_calls::wasm_call_semantics::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub ghost enum TableOperand { Num(Value), Ref(FuncRef) }

pub ghost struct TableFrame {
    pub pc: nat,
    pub locals: Seq<TableOperand>,
    pub stack: Seq<TableOperand>,
    pub store: TableExtendedStore,
}

pub ghost enum TableOp {
    RefNull,
    RefFunc(nat),
    RefIsNull,
    Get(nat), Set(nat), Size(nat), Grow(nat), Fill(nat),
    Copy(nat, nat), // resolved destination/source table identities
    Init(nat, nat), // resolved table/element segment identities
    ElemDrop(nat),
}

pub ghost enum TableTransition {
    Next(TableFrame),
    Trap(TableTrapKind, TableExtendedStore),
    Invalid,
}

pub open spec fn refs_valid(refs: Seq<FuncRef>, functions: nat) -> bool {
    forall |i: int| 0 <= i < refs.len() ==> ref_identity_valid(#[trigger] refs[i], functions)
}

pub open spec fn typed_table_valid(env: TableEnvironment, table: nat, functions: nat) -> bool {
    table_valid(env, table) && refs_valid(env.tables[table as int], functions)
}

pub open spec fn element_valid(env: TableEnvironment, element: nat, functions: nat) -> bool {
    element < env.elements.len() && env.elements[element as int].len() <= 4294967295
        && refs_valid(env.elements[element as int], functions)
}

pub open spec fn table_addr(value: TableOperand, ty: ValueType) -> Option<nat> {
    match value { TableOperand::Num(v) => address_value(v, ty), _ => None }
}

pub open spec fn table_copy_length_type(dst: ValueType, src: ValueType) -> ValueType {
    match (dst, src) { (ValueType::I64, ValueType::I64) => ValueType::I64, _ => ValueType::I32 }
}

pub open spec fn fill_refs(refs: Seq<FuncRef>, start: nat, len: nat, value: FuncRef) -> Option<Seq<FuncRef>> {
    if start + len > refs.len() { None }
    else { Some(Seq::new(refs.len(), |i: int| if start <= i < start + len { value } else { refs[i] })) }
}

pub open spec fn copy_refs(dest: Seq<FuncRef>, source: Seq<FuncRef>, dst: nat, src: nat, len: nat) -> Option<Seq<FuncRef>> {
    if dst + len > dest.len() || src + len > source.len() { None }
    else { Some(Seq::new(dest.len(), |i: int| if dst <= i < dst + len {
        source[src as int + i - dst as int] } else { dest[i] })) }
}

pub open spec fn grow_refs(old: Seq<FuncRef>, delta: nat, value: FuncRef) -> Seq<FuncRef> {
    Seq::new(old.len() + delta, |i: int| if i < old.len() { old[i] } else { value })
}

pub open spec fn advance_table(s: TableFrame, stack: Seq<TableOperand>) -> TableFrame {
    TableFrame { pc: s.pc + 1, stack, ..s }
}

pub open spec fn update_table(s: TableFrame, table: nat, refs: Seq<FuncRef>, stack: Seq<TableOperand>) -> TableFrame {
    TableFrame { pc: s.pc + 1, stack, store: TableExtendedStore {
        environment: TableEnvironment { tables: s.store.environment.tables.update(table as int, refs),
            ..s.store.environment }, ..s.store }, ..s }
}

#[verifier::opaque]
pub open spec fn table_state_step(s: TableFrame, op: TableOp, functions: nat, allocation_succeeds: bool) -> TableTransition {
    let env = s.store.environment;
    let h = s.stack.len();
    match op {
        TableOp::RefNull => TableTransition::Next(advance_table(s, s.stack.push(TableOperand::Ref(FuncRef::Null)))),
        TableOp::RefFunc(id) => if id < functions {
            TableTransition::Next(advance_table(s, s.stack.push(TableOperand::Ref(FuncRef::Func(id)))))
        } else { TableTransition::Invalid },
        TableOp::RefIsNull => if h == 0 { TableTransition::Invalid } else { match s.stack.last() {
            TableOperand::Ref(r) => if ref_identity_valid(r, functions) {
                TableTransition::Next(advance_table(s,s.stack.subrange(0,(h-1) as int).push(TableOperand::Num(ref_is_null(r)))))
            } else { TableTransition::Invalid },
            _ => TableTransition::Invalid,
        } },
        TableOp::Get(table) => if h == 0 || !typed_table_valid(env,table,functions) { TableTransition::Invalid }
            else { match table_addr(s.stack.last(),env.table_types[table as int].index_type) {
                Some(i) => if i < env.tables[table as int].len() {
                    TableTransition::Next(advance_table(s,s.stack.subrange(0,(h-1) as int)
                        .push(TableOperand::Ref(env.tables[table as int][i as int]))))
                } else { TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
                None => TableTransition::Invalid,
            } },
        TableOp::Set(table) => if h < 2 || !typed_table_valid(env,table,functions) { TableTransition::Invalid }
            else { match (table_addr(s.stack[(h-2) as int],env.table_types[table as int].index_type),s.stack.last()) {
                (Some(i),TableOperand::Ref(r)) => if !ref_identity_valid(r,functions) { TableTransition::Invalid }
                    else if i < env.tables[table as int].len() {
                        TableTransition::Next(update_table(s,table,env.tables[table as int].update(i as int,r),s.stack.subrange(0,(h-2) as int)))
                    } else { TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
                _ => TableTransition::Invalid,
            } },
        TableOp::Size(table) => if typed_table_valid(env,table,functions) {
            TableTransition::Next(advance_table(s,s.stack.push(TableOperand::Num(page_count_value(
                env.table_types[table as int].index_type,env.tables[table as int].len())))))
        } else { TableTransition::Invalid },
        TableOp::Grow(table) => if h < 2 || !typed_table_valid(env,table,functions) { TableTransition::Invalid }
            else { let decl=env.table_types[table as int]; let old=env.tables[table as int];
                match (s.stack[(h-2) as int],table_addr(s.stack.last(),decl.index_type)) {
                    (TableOperand::Ref(r),Some(delta)) => if !ref_identity_valid(r,functions) { TableTransition::Invalid }
                        else if allocation_succeeds && old.len()+delta <= table_cap(decl) {
                            TableTransition::Next(update_table(s,table,grow_refs(old,delta,r),s.stack.subrange(0,(h-2) as int)
                                .push(TableOperand::Num(page_count_value(decl.index_type,old.len())))))
                        } else { TableTransition::Next(advance_table(s,s.stack.subrange(0,(h-2) as int)
                            .push(TableOperand::Num(grow_failure_value(decl.index_type))))) },
                    _ => TableTransition::Invalid,
                }
            },
        TableOp::Fill(table) => if h < 3 || !typed_table_valid(env,table,functions) { TableTransition::Invalid }
            else { let ty=env.table_types[table as int].index_type;
                match (table_addr(s.stack[(h-3) as int],ty),s.stack[(h-2) as int],table_addr(s.stack.last(),ty)) {
                    (Some(start),TableOperand::Ref(r),Some(len)) => if !ref_identity_valid(r,functions) { TableTransition::Invalid }
                        else { match fill_refs(env.tables[table as int],start,len,r) {
                            Some(written) => TableTransition::Next(update_table(s,table,written,s.stack.subrange(0,(h-3) as int))),
                            None => TableTransition::Trap(TableTrapKind::OutOfBounds,s.store),
                        } },
                    _ => TableTransition::Invalid,
                }
            },
        TableOp::Copy(dst,src) => if h < 3 || !typed_table_valid(env,dst,functions) || !typed_table_valid(env,src,functions) { TableTransition::Invalid }
            else { let dty=env.table_types[dst as int].index_type; let sty=env.table_types[src as int].index_type;
                match (table_addr(s.stack[(h-3) as int],dty),table_addr(s.stack[(h-2) as int],sty),
                    table_addr(s.stack.last(),table_copy_length_type(dty,sty))) {
                    (Some(d),Some(i),Some(len)) => match copy_refs(env.tables[dst as int],env.tables[src as int],d,i,len) {
                        Some(written) => TableTransition::Next(update_table(s,dst,written,s.stack.subrange(0,(h-3) as int))),
                        None => TableTransition::Trap(TableTrapKind::OutOfBounds,s.store),
                    },
                    _ => TableTransition::Invalid,
                }
            },
        TableOp::Init(table,element) => if h < 3 || !typed_table_valid(env,table,functions) || !element_valid(env,element,functions) {
                TableTransition::Invalid
            } else { let ty=env.table_types[table as int].index_type;
                match (table_addr(s.stack[(h-3) as int],ty),s.stack[(h-2) as int],s.stack.last()) {
                    (Some(d),TableOperand::Num(Value::I32(i)),TableOperand::Num(Value::I32(len))) =>
                        match copy_refs(env.tables[table as int],env.elements[element as int],d,i as nat,len as nat) {
                            Some(written) => TableTransition::Next(update_table(s,table,written,s.stack.subrange(0,(h-3) as int))),
                            None => TableTransition::Trap(TableTrapKind::OutOfBounds,s.store),
                        },
                    _ => TableTransition::Invalid,
                }
            },
        TableOp::ElemDrop(element) => if element_valid(env,element,functions) {
            TableTransition::Next(TableFrame { pc: s.pc+1, store: TableExtendedStore {
                environment: TableEnvironment { elements: env.elements.update(element as int,Seq::empty()), ..env }, ..s.store }, ..s })
        } else { TableTransition::Invalid },
    }
}

pub open spec fn table_step_relation(s: TableFrame, op: TableOp, functions: nat, t: TableTransition) -> bool {
    table_state_step(s,op,functions,true)==t || table_state_step(s,op,functions,false)==t
}

pub proof fn lemma_table_update_scope(s: TableFrame, table: nat, refs: Seq<FuncRef>, stack: Seq<TableOperand>, functions: nat)
    requires typed_table_valid(s.store.environment,table,functions), refs_valid(refs,functions),
        s.store.environment.table_types[table as int].minimum <= refs.len(), refs.len() <= table_cap(s.store.environment.table_types[table as int]),
    ensures ({ let next=update_table(s,table,refs,stack); let env=next.store.environment;
        next.pc==s.pc+1 && next.locals==s.locals && next.stack==stack && next.store.core==s.store.core
        && env.table_types==s.store.environment.table_types && env.elements==s.store.environment.elements
        && env.tables.len()==s.store.environment.tables.len() && env.tables[table as int]==refs
        && typed_table_valid(env,table,functions)
        && (forall |i: int| 0 <= i < env.tables.len() && i != table ==> #[trigger] env.tables[i]==s.store.environment.tables[i])
    }),
{
    let tables=s.store.environment.tables.update(table as int,refs);
    assert forall |i: int| 0<=i<tables.len() && i!=table implies #[trigger] tables[i]==s.store.environment.tables[i] by {}
}

pub proof fn lemma_fill_refs_exact(old: Seq<FuncRef>, start: nat, len: nat, r: FuncRef, functions: nat)
    requires refs_valid(old,functions), ref_identity_valid(r,functions), start+len<=old.len(),
    ensures fill_refs(old,start,len,r).is_some(),
        ({ let filled=fill_refs(old,start,len,r).unwrap(); filled.len()==old.len() && refs_valid(filled,functions)
            && (forall |i: int| start<=i<start+len ==> #[trigger] filled[i]==r)
            && (forall |i: int| 0<=i<old.len() && (i<start || i>=start+len) ==> #[trigger] filled[i]==old[i]) }),
{
    let filled=fill_refs(old,start,len,r).unwrap();
    assert forall |i: int| 0<=i<filled.len() implies ref_identity_valid(#[trigger] filled[i],functions) by {
        if start<=i<start+len { assert(filled[i]==r); }
        else { assert(filled[i]==old[i]); assert(ref_identity_valid(old[i],functions)); }
    }
}

pub proof fn lemma_copy_refs_exact(dest: Seq<FuncRef>, source: Seq<FuncRef>, d: nat, i: nat, len: nat, functions: nat)
    requires refs_valid(dest,functions), refs_valid(source,functions), d+len<=dest.len(), i+len<=source.len(),
    ensures copy_refs(dest,source,d,i,len).is_some(),
        ({ let copied=copy_refs(dest,source,d,i,len).unwrap(); copied.len()==dest.len() && refs_valid(copied,functions)
            && (forall |j: int| d<=j<d+len ==> #[trigger] copied[j]==source[i as int+j-d as int])
            && (forall |j: int| 0<=j<dest.len() && (j<d || j>=d+len) ==> #[trigger] copied[j]==dest[j]) }),
{
    let copied=copy_refs(dest,source,d,i,len).unwrap();
    assert forall |j: int| 0<=j<copied.len() implies ref_identity_valid(#[trigger] copied[j],functions) by {
        if d<=j<d+len {
            let k=i as int+j-d as int;
            assert(0<=k<source.len() && copied[j]==source[k]); assert(ref_identity_valid(source[k],functions));
        } else { assert(copied[j]==dest[j]); assert(ref_identity_valid(dest[j],functions)); }
    }
}

pub proof fn lemma_grow_refs_exact(old: Seq<FuncRef>, delta: nat, r: FuncRef, functions: nat)
    requires refs_valid(old,functions), ref_identity_valid(r,functions),
    ensures grow_refs(old,delta,r).len()==old.len()+delta, refs_valid(grow_refs(old,delta,r),functions),
        forall |i: int| 0<=i<old.len() ==> #[trigger] grow_refs(old,delta,r)[i]==old[i],
        forall |i: int| old.len()<=i<old.len()+delta ==> #[trigger] grow_refs(old,delta,r)[i]==r,
        delta==0 ==> grow_refs(old,delta,r)==old,
{
    let grown=grow_refs(old,delta,r);
    assert forall |i: int| 0<=i<grown.len() implies ref_identity_valid(#[trigger] grown[i],functions) by {
        if i<old.len() { assert(grown[i]==old[i]); assert(ref_identity_valid(old[i],functions)); }
        else { assert(grown[i]==r); }
    }
    if delta==0 { assert(grown =~= old); }
}

pub proof fn lemma_ref_stack_ops(s: TableFrame, functions: nat, r: FuncRef)
    ensures table_state_step(s,TableOp::RefNull,functions,true)==TableTransition::Next(advance_table(s,s.stack.push(TableOperand::Ref(FuncRef::Null)))),
        match r { FuncRef::Func(id) => if id < functions {
            table_state_step(s,TableOp::RefFunc(id),functions,true)==TableTransition::Next(advance_table(s,s.stack.push(TableOperand::Ref(r))))
        } else { table_state_step(s,TableOp::RefFunc(id),functions,true)==TableTransition::Invalid }, _ => true },
        s.stack.len()>0 && s.stack.last()==TableOperand::Ref(r) && ref_identity_valid(r,functions)
            ==> table_state_step(s,TableOp::RefIsNull,functions,true)==TableTransition::Next(advance_table(s,
                s.stack.subrange(0,(s.stack.len()-1) as int).push(TableOperand::Num(ref_is_null(r))))),
{
    reveal(table_state_step);
}

pub proof fn lemma_table_get_state(s: TableFrame, table: nat, functions: nat, index: nat)
    requires typed_table_valid(s.store.environment,table,functions), s.stack.len()>0,
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(index),
    ensures table_state_step(s,TableOp::Get(table),functions,true)==if index<s.store.environment.tables[table as int].len() {
        TableTransition::Next(advance_table(s,s.stack.subrange(0,(s.stack.len()-1) as int)
            .push(TableOperand::Ref(s.store.environment.tables[table as int][index as int]))))
    } else { TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
{
    reveal(table_state_step);
}

pub proof fn lemma_table_set_state(s: TableFrame, table: nat, functions: nat, index: nat, r: FuncRef)
    requires typed_table_valid(s.store.environment,table,functions), s.stack.len()>=2,
        ref_identity_valid(r,functions), s.stack.last()==TableOperand::Ref(r),
        table_addr(s.stack[(s.stack.len()-2) as int],s.store.environment.table_types[table as int].index_type)==Some(index),
    ensures if index<s.store.environment.tables[table as int].len() {
        ({ let next=update_table(s,table,s.store.environment.tables[table as int].update(index as int,r),s.stack.subrange(0,(s.stack.len()-2) as int));
            table_state_step(s,TableOp::Set(table),functions,true)==TableTransition::Next(next)
            && typed_table_valid(next.store.environment,table,functions) && next.store.environment.tables[table as int][index as int]==r
            && next.store.environment.tables[table as int].len()==s.store.environment.tables[table as int].len()
            && next.store.core==s.store.core && next.store.environment.elements==s.store.environment.elements
            && (forall |j: int| 0<=j<s.store.environment.tables[table as int].len() && j!=index
                ==> #[trigger] next.store.environment.tables[table as int][j]==s.store.environment.tables[table as int][j]) })
    } else { table_state_step(s,TableOp::Set(table),functions,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
{
    reveal(table_state_step);
    let old=s.store.environment.tables[table as int];
    if index<old.len() {
        let updated=old.update(index as int,r);
        assert forall |i: int| 0<=i<updated.len() implies ref_identity_valid(#[trigger] updated[i],functions) by {
            if i!=index { assert(updated[i]==old[i]); assert(ref_identity_valid(old[i],functions)); }
        }
        lemma_table_update_scope(s,table,updated,s.stack.subrange(0,(s.stack.len()-2) as int),functions);
    }
}

pub proof fn lemma_table_set_then_resolve(program: Seq<CallFunction>, s: TableFrame, table: nat, index: nat, r: FuncRef, selector: Value, expected: Signature)
    requires typed_table_valid(s.store.environment,table,program.len()), s.stack.len()>=2,
        index<s.store.environment.tables[table as int].len(), ref_identity_valid(r,program.len()),
        s.stack.last()==TableOperand::Ref(r), table_addr(s.stack[(s.stack.len()-2) as int],s.store.environment.table_types[table as int].index_type)==Some(index),
        address_value(selector,s.store.environment.table_types[table as int].index_type)==Some(index),
    ensures match table_state_step(s,TableOp::Set(table),program.len(),true) {
        TableTransition::Next(next) => lookup_table(next.store.environment,table,selector)==TableLookup::Reference(r)
            && resolve_indirect(program,next.store.environment,table,selector,expected)==resolve_ref(program,r,expected,true),
        _ => false,
    },
{
    lemma_table_set_state(s,table,program.len(),index,r);
    if let TableTransition::Next(next)=table_state_step(s,TableOp::Set(table),program.len(),true) {
        assert(next.store.environment.table_types==s.store.environment.table_types);
        lemma_lookup_table(next.store.environment,table,selector,index);
    }
}

pub proof fn lemma_table_size_state(s: TableFrame, table: nat, functions: nat)
    requires typed_table_valid(s.store.environment,table,functions),
    ensures table_state_step(s,TableOp::Size(table),functions,true)==TableTransition::Next(advance_table(s,
        s.stack.push(TableOperand::Num(page_count_value(s.store.environment.table_types[table as int].index_type,
            s.store.environment.tables[table as int].len()))))),
        address_value(page_count_value(s.store.environment.table_types[table as int].index_type,s.store.environment.tables[table as int].len()),
            s.store.environment.table_types[table as int].index_type)==Some(s.store.environment.tables[table as int].len()),
{
    reveal(table_state_step);
    lemma_page_limit_representable(s.store.environment.table_types[table as int].index_type,PageSize::OneByte,s.store.environment.tables[table as int].len());
}

pub proof fn lemma_table_grow_success(s: TableFrame, table: nat, functions: nat, delta: nat, r: FuncRef)
    requires typed_table_valid(s.store.environment,table,functions),s.stack.len()>=2,
        ref_identity_valid(r,functions),s.stack[(s.stack.len()-2) as int]==TableOperand::Ref(r),
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(delta),
        s.store.environment.tables[table as int].len()+delta<=table_cap(s.store.environment.table_types[table as int]),
    ensures match table_state_step(s,TableOp::Grow(table),functions,true) {
        TableTransition::Next(next) => next.pc==s.pc+1 && next.locals==s.locals
            && next.stack==s.stack.subrange(0,(s.stack.len()-2) as int).push(TableOperand::Num(page_count_value(s.store.environment.table_types[table as int].index_type,s.store.environment.tables[table as int].len())))
            && next.store.core==s.store.core && next.store.environment.elements==s.store.environment.elements
            && next.store.environment.table_types==s.store.environment.table_types && typed_table_valid(next.store.environment,table,functions)
            && next.store.environment.tables[table as int].len()==s.store.environment.tables[table as int].len()+delta
            && (forall |i: int| 0<=i<s.store.environment.tables.len() && i!=table ==> #[trigger] next.store.environment.tables[i]==s.store.environment.tables[i])
            && (forall |i: int| 0<=i<s.store.environment.tables[table as int].len() ==> #[trigger] next.store.environment.tables[table as int][i]==s.store.environment.tables[table as int][i])
            && (forall |i: int| s.store.environment.tables[table as int].len()<=i<next.store.environment.tables[table as int].len() ==> #[trigger] next.store.environment.tables[table as int][i]==r)
            && (delta==0 ==> next.store==s.store),
        _ => false,
    },
{
    reveal(table_state_step);
    let old=s.store.environment.tables[table as int];let decl=s.store.environment.table_types[table as int];
    lemma_grow_refs_exact(old,delta,r,functions);
    lemma_table_update_scope(s,table,grow_refs(old,delta,r),s.stack.subrange(0,(s.stack.len()-2) as int).push(TableOperand::Num(page_count_value(decl.index_type,old.len()))),functions);
    if delta==0 { assert(s.store.environment.tables.update(table as int,old) =~= s.store.environment.tables); }
}

pub proof fn lemma_table_grow_failure(s: TableFrame, table: nat, functions: nat, delta: nat, r: FuncRef, allocation_succeeds: bool)
    requires typed_table_valid(s.store.environment,table,functions),s.stack.len()>=2,
        ref_identity_valid(r,functions),s.stack[(s.stack.len()-2) as int]==TableOperand::Ref(r),
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(delta),
        !allocation_succeeds || s.store.environment.tables[table as int].len()+delta>table_cap(s.store.environment.table_types[table as int]),
    ensures table_state_step(s,TableOp::Grow(table),functions,allocation_succeeds)==TableTransition::Next(advance_table(s,
        s.stack.subrange(0,(s.stack.len()-2) as int).push(TableOperand::Num(grow_failure_value(s.store.environment.table_types[table as int].index_type))))),
{
    reveal(table_state_step);
}

pub proof fn lemma_table_fill_state(s: TableFrame, table: nat, functions: nat, start: nat, len: nat, r: FuncRef)
    requires typed_table_valid(s.store.environment,table,functions), s.stack.len()>=3, ref_identity_valid(r,functions),
        table_addr(s.stack[(s.stack.len()-3) as int],s.store.environment.table_types[table as int].index_type)==Some(start),
        s.stack[(s.stack.len()-2) as int]==TableOperand::Ref(r),
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(len),
    ensures if start+len<=s.store.environment.tables[table as int].len() {
        ({ let next=update_table(s,table,fill_refs(s.store.environment.tables[table as int],start,len,r).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int));
            table_state_step(s,TableOp::Fill(table),functions,true)==TableTransition::Next(next) && typed_table_valid(next.store.environment,table,functions)
            && next.store.core==s.store.core && next.store.environment.elements==s.store.environment.elements
            && (forall |i: int| start<=i<start+len ==> #[trigger] next.store.environment.tables[table as int][i]==r)
            && (forall |i: int| 0<=i<s.store.environment.tables[table as int].len() && (i<start || i>=start+len) ==> #[trigger] next.store.environment.tables[table as int][i]==s.store.environment.tables[table as int][i]) })
    } else { table_state_step(s,TableOp::Fill(table),functions,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
{
    reveal(table_state_step);
    let old=s.store.environment.tables[table as int];
    if start+len<=old.len() {
        lemma_fill_refs_exact(old,start,len,r,functions);
        lemma_table_update_scope(s,table,fill_refs(old,start,len,r).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int),functions);
    }
}

pub proof fn lemma_table_copy_state(s: TableFrame, dst: nat, src: nat, functions: nat, d: nat, i: nat, len: nat)
    requires typed_table_valid(s.store.environment,dst,functions),typed_table_valid(s.store.environment,src,functions),s.stack.len()>=3,
        table_addr(s.stack[(s.stack.len()-3) as int],s.store.environment.table_types[dst as int].index_type)==Some(d),
        table_addr(s.stack[(s.stack.len()-2) as int],s.store.environment.table_types[src as int].index_type)==Some(i),
        table_addr(s.stack.last(),table_copy_length_type(s.store.environment.table_types[dst as int].index_type,s.store.environment.table_types[src as int].index_type))==Some(len),
    ensures if d+len<=s.store.environment.tables[dst as int].len() && i+len<=s.store.environment.tables[src as int].len() {
        ({ let next=update_table(s,dst,copy_refs(s.store.environment.tables[dst as int],s.store.environment.tables[src as int],d,i,len).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int));
            table_state_step(s,TableOp::Copy(dst,src),functions,true)==TableTransition::Next(next) && typed_table_valid(next.store.environment,dst,functions)
            && next.store.core==s.store.core && next.store.environment.elements==s.store.environment.elements
            && (forall |j: int| d<=j<d+len ==> #[trigger] next.store.environment.tables[dst as int][j]==s.store.environment.tables[src as int][i as int+j-d as int])
            && (forall |j: int| 0<=j<s.store.environment.tables[dst as int].len() && (j<d || j>=d+len) ==> #[trigger] next.store.environment.tables[dst as int][j]==s.store.environment.tables[dst as int][j]) })
    } else { table_state_step(s,TableOp::Copy(dst,src),functions,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
{
    reveal(table_state_step);
    let dest=s.store.environment.tables[dst as int];let source=s.store.environment.tables[src as int];
    if d+len<=dest.len() && i+len<=source.len() {
        lemma_copy_refs_exact(dest,source,d,i,len,functions);
        lemma_table_update_scope(s,dst,copy_refs(dest,source,d,i,len).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int),functions);
    }
}

pub proof fn lemma_table_init_state(s: TableFrame, table: nat, element: nat, functions: nat, d: nat, i: u32, len: u32)
    requires typed_table_valid(s.store.environment,table,functions),element_valid(s.store.environment,element,functions),s.stack.len()>=3,
        table_addr(s.stack[(s.stack.len()-3) as int],s.store.environment.table_types[table as int].index_type)==Some(d),
        s.stack[(s.stack.len()-2) as int]==TableOperand::Num(Value::I32(i)),s.stack.last()==TableOperand::Num(Value::I32(len)),
    ensures if d+len as nat<=s.store.environment.tables[table as int].len() && i as nat+len as nat<=s.store.environment.elements[element as int].len() {
        ({ let next=update_table(s,table,copy_refs(s.store.environment.tables[table as int],s.store.environment.elements[element as int],d,i as nat,len as nat).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int));
            table_state_step(s,TableOp::Init(table,element),functions,true)==TableTransition::Next(next) && typed_table_valid(next.store.environment,table,functions)
            && next.store.core==s.store.core && next.store.environment.elements==s.store.environment.elements
            && (forall |j: int| d<=j<d+len as nat ==> #[trigger] next.store.environment.tables[table as int][j]==s.store.environment.elements[element as int][i as int+j-d as int])
            && (forall |j: int| 0<=j<s.store.environment.tables[table as int].len() && (j<d || j>=d+len as nat) ==> #[trigger] next.store.environment.tables[table as int][j]==s.store.environment.tables[table as int][j]) })
    } else { table_state_step(s,TableOp::Init(table,element),functions,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,s.store) },
{
    reveal(table_state_step);
    let dest=s.store.environment.tables[table as int];let source=s.store.environment.elements[element as int];
    if d+len as nat<=dest.len() && i as nat+len as nat<=source.len() {
        lemma_copy_refs_exact(dest,source,d,i as nat,len as nat,functions);
        lemma_table_update_scope(s,table,copy_refs(dest,source,d,i as nat,len as nat).unwrap(),s.stack.subrange(0,(s.stack.len()-3) as int),functions);
    }
}

pub proof fn lemma_table_init_i32_operands(s: TableFrame,table: nat,element: nat,functions: nat)
    requires typed_table_valid(s.store.environment,table,functions),element_valid(s.store.environment,element,functions),s.stack.len()>=3,
        (table_addr(s.stack[(s.stack.len()-2) as int],ValueType::I32).is_none() || table_addr(s.stack.last(),ValueType::I32).is_none()),
    ensures table_state_step(s,TableOp::Init(table,element),functions,true)==TableTransition::Invalid,
{
    reveal(table_state_step);
}

pub proof fn lemma_table_copy_wrong_length(s: TableFrame,dst: nat,src: nat,functions: nat)
    requires typed_table_valid(s.store.environment,dst,functions),typed_table_valid(s.store.environment,src,functions),s.stack.len()>=3,
        table_addr(s.stack.last(),table_copy_length_type(s.store.environment.table_types[dst as int].index_type,s.store.environment.table_types[src as int].index_type)).is_none(),
    ensures table_state_step(s,TableOp::Copy(dst,src),functions,true)==TableTransition::Invalid,
{
    reveal(table_state_step);
}

pub proof fn lemma_elem_drop_state(s: TableFrame, element: nat, functions: nat)
    requires element_valid(s.store.environment,element,functions),
    ensures match table_state_step(s,TableOp::ElemDrop(element),functions,true) {
        TableTransition::Next(next) => next.pc==s.pc+1 && next.locals==s.locals && next.stack==s.stack && next.store.core==s.store.core
            && next.store.environment.tables==s.store.environment.tables && next.store.environment.table_types==s.store.environment.table_types
            && next.store.environment.elements.len()==s.store.environment.elements.len() && next.store.environment.elements[element as int]==Seq::<FuncRef>::empty()
            && (forall |j: int| 0<=j<s.store.environment.elements.len() && j!=element ==> #[trigger] next.store.environment.elements[j]==s.store.environment.elements[j])
            && element_valid(next.store.environment,element,functions)
            && table_state_step(next,TableOp::ElemDrop(element),functions,true)==TableTransition::Next(advance_table(next,next.stack)),
        _ => false,
    },
{
    reveal(table_state_step);
    let dropped=s.store.environment.elements.update(element as int,Seq::<FuncRef>::empty());
    assert forall |j: int| 0<=j<dropped.len() && j!=element implies #[trigger] dropped[j]==s.store.environment.elements[j] by {}
    assert(dropped.update(element as int,Seq::empty()) =~= dropped);
}

pub proof fn lemma_elem_drop_then_init(s: TableFrame,table: nat,element: nat,functions: nat,d: nat,i: u32,len: u32)
    requires typed_table_valid(s.store.environment,table,functions),element_valid(s.store.environment,element,functions),s.stack.len()>=3,
        table_addr(s.stack[(s.stack.len()-3) as int],s.store.environment.table_types[table as int].index_type)==Some(d),
        s.stack[(s.stack.len()-2) as int]==TableOperand::Num(Value::I32(i)),s.stack.last()==TableOperand::Num(Value::I32(len)),
    ensures match table_state_step(s,TableOp::ElemDrop(element),functions,true) {
        TableTransition::Next(dropped) => if i==0 && len==0 && d<=s.store.environment.tables[table as int].len() {
            table_state_step(dropped,TableOp::Init(table,element),functions,true)==TableTransition::Next(advance_table(dropped,dropped.stack.subrange(0,(dropped.stack.len()-3) as int)))
        } else { table_state_step(dropped,TableOp::Init(table,element),functions,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,dropped.store) },
        _ => false,
    },
{
    lemma_elem_drop_state(s,element,functions);
    if let TableTransition::Next(dropped)=table_state_step(s,TableOp::ElemDrop(element),functions,true) {
        assert(typed_table_valid(dropped.store.environment,table,functions));
        lemma_table_init_state(dropped,table,element,functions,d,i,len);
        if i==0 && len==0 && d<=s.store.environment.tables[table as int].len() {
            let old=dropped.store.environment.tables[table as int];
            assert(copy_refs(old,dropped.store.environment.elements[element as int],d,0,0).unwrap() =~= old);
            assert(dropped.store.environment.tables.update(table as int,old) =~= dropped.store.environment.tables);
        }
    }
}


pub proof fn lemma_table_grow_choices(s: TableFrame, table: nat, functions: nat, delta: nat, r: FuncRef)
    requires typed_table_valid(s.store.environment,table,functions),s.stack.len()>=2,
        ref_identity_valid(r,functions),s.stack[(s.stack.len()-2) as int]==TableOperand::Ref(r),
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(delta),
    ensures table_step_relation(s,TableOp::Grow(table),functions,TableTransition::Next(advance_table(s,
        s.stack.subrange(0,(s.stack.len()-2) as int).push(TableOperand::Num(grow_failure_value(s.store.environment.table_types[table as int].index_type)))))),
        s.store.environment.tables[table as int].len()+delta>table_cap(s.store.environment.table_types[table as int])
            ==> table_state_step(s,TableOp::Grow(table),functions,true)==table_state_step(s,TableOp::Grow(table),functions,false),
{
    lemma_table_grow_failure(s,table,functions,delta,r,false);
    if s.store.environment.tables[table as int].len()+delta>table_cap(s.store.environment.table_types[table as int]) {
        lemma_table_grow_failure(s,table,functions,delta,r,true);
    }
}

pub proof fn lemma_table_grow_then_size(s: TableFrame,table: nat,functions: nat,delta: nat,r: FuncRef)
    requires typed_table_valid(s.store.environment,table,functions),s.stack.len()>=2,
        ref_identity_valid(r,functions),s.stack[(s.stack.len()-2) as int]==TableOperand::Ref(r),
        table_addr(s.stack.last(),s.store.environment.table_types[table as int].index_type)==Some(delta),
        s.store.environment.tables[table as int].len()+delta<=table_cap(s.store.environment.table_types[table as int]),
    ensures match table_state_step(s,TableOp::Grow(table),functions,true) {
        TableTransition::Next(next) => match table_state_step(next,TableOp::Size(table),functions,true) {
            TableTransition::Next(final_state) => final_state.pc==s.pc+2 && final_state.store==next.store
                && final_state.stack==s.stack.subrange(0,(s.stack.len()-2) as int)
                    .push(TableOperand::Num(page_count_value(s.store.environment.table_types[table as int].index_type,s.store.environment.tables[table as int].len())))
                    .push(TableOperand::Num(page_count_value(s.store.environment.table_types[table as int].index_type,s.store.environment.tables[table as int].len()+delta))),
            _ => false,
        },
        _ => false,
    },
{
    lemma_table_grow_success(s,table,functions,delta,r);
    if let TableTransition::Next(next)=table_state_step(s,TableOp::Grow(table),functions,true) {
        lemma_table_size_state(next,table,functions);
    }
}

pub proof fn lemma_table_copy_mixed_width(d: ValueType, s: ValueType)
    ensures d==ValueType::I32 || s==ValueType::I32 ==> table_copy_length_type(d,s)==ValueType::I32,
        d==ValueType::I64 && s==ValueType::I64 ==> table_copy_length_type(d,s)==ValueType::I64,
{
}

pub proof fn lemma_copy_refs_overlap_examples()
    ensures copy_refs(seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],
        seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],1,0,3)
        == Some(seq![FuncRef::Func(1),FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2)]),
        copy_refs(seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],
            seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],0,1,3)
            == Some(seq![FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3),FuncRef::Func(3)]),
{
    let old=seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)];
    assert(copy_refs(old,old,1,0,3).unwrap() =~= seq![FuncRef::Func(1),FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2)]);
    assert(copy_refs(old,old,0,1,3).unwrap() =~= seq![FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3),FuncRef::Func(3)]);
}

pub proof fn lemma_table_zero_length(dest: Seq<FuncRef>,source: Seq<FuncRef>,d: nat,i: nat,r: FuncRef)
    ensures copy_refs(dest,source,d,i,0)==if d<=dest.len() && i<=source.len() { Some(dest) } else { None },
        fill_refs(dest,d,0,r)==if d<=dest.len() { Some(dest) } else { None },
{
    if d<=dest.len() {
        assert(fill_refs(dest,d,0,r).unwrap() =~= dest);
        if i<=source.len() { assert(copy_refs(dest,source,d,i,0).unwrap() =~= dest); }
    }
}

pub proof fn lemma_table_nonwrapping_copy_fill(refs: Seq<FuncRef>,r: FuncRef)
    requires refs.len()<=4294967295,
    ensures copy_refs(refs,refs,4294967295,0,2)==None, fill_refs(refs,4294967295,2,r)==None,
{
}

}
