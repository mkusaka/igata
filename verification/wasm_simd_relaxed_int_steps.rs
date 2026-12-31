//! Independent projected typed SIMD value-relation stack lift for the proved
//! Q15, dot pair, dot-add and standard dot source math. Invalid shape and
//! rejected output are distinct; only accepted output advances pure state.
#[path="wasm_simd_standard_dot.rs"]
pub mod wasm_simd_standard_dot;
use vstd::prelude::*;
use wasm_simd_standard_dot::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
pub ghost enum PureSimdRelationStep{Next(SimdFrame),InvalidShape,RejectedOutput}
pub open spec fn valid_vector_operand(x:SimdOperand)->bool{
    match x{SimdOperand::Vector(v)=>vector_valid(v),_=>false}
}
pub open spec fn vector_operand_value(x:SimdOperand)->Seq<u8>{
    match x{SimdOperand::Vector(v)=>v,_=>Seq::empty()}
}
pub open spec fn simd_pure_shape(s:SimdFrame,n:nat)->bool{
    1<=n<=3&&s.stack.len()>=n&&forall |i:int|0<=i<n==>valid_vector_operand(#[trigger] s.stack[(s.stack.len()-n) as int+i])
}
pub open spec fn simd_pure_args(s:SimdFrame,n:nat)->Option<Seq<Seq<u8>>>{
    if !simd_pure_shape(s,n){None}else{Some(Seq::new(n,|i:int|vector_operand_value(s.stack[(s.stack.len()-n) as int+i])))}
}
pub open spec fn simd_pure_apply(s:SimdFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)->PureSimdRelationStep{
    match simd_pure_args(s,n){
        None=>PureSimdRelationStep::InvalidShape,
        Some(args)=>if !vector_valid(proposed)||!relation(args,proposed){PureSimdRelationStep::RejectedOutput}
            else{PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-n) as int).push(SimdOperand::Vector(proposed))))},
    }
}
pub proof fn lemma_simd_pure_args_exact(s:SimdFrame,n:nat,args:Seq<Seq<u8>>)
    requires 1<=n<=3,s.stack.len()>=n,args.len()==n,
        forall |i:int|0<=i<n==>#[trigger] s.stack[(s.stack.len()-n) as int+i]==SimdOperand::Vector(args[i])&&vector_valid(args[i]),
    ensures simd_pure_shape(s,n),simd_pure_args(s,n)==Some(args),
{
    assert forall |i:int|0<=i<n implies valid_vector_operand(#[trigger] s.stack[(s.stack.len()-n) as int+i]) by{
        assert(s.stack[(s.stack.len()-n) as int+i]==SimdOperand::Vector(args[i])&&vector_valid(args[i]));
    }
    let z=simd_pure_args(s,n).unwrap();assert(z =~= args)by{
        assert forall |i:int|0<=i<n implies z[i]==#[trigger] args[i] by{
            assert(s.stack[(s.stack.len()-n) as int+i]==SimdOperand::Vector(args[i]));
        }
    }
}
pub proof fn lemma_simd_pure_args_all_valid(s:SimdFrame,n:nat)
    requires simd_pure_shape(s,n),
    ensures simd_pure_args(s,n).is_some(),simd_pure_args(s,n).unwrap().len()==n,
        forall |i:int|0<=i<n==>vector_valid(#[trigger] simd_pure_args(s,n).unwrap()[i]),
{
    let args=simd_pure_args(s,n).unwrap();assert forall |i:int|0<=i<n implies vector_valid(#[trigger] args[i]) by{
        assert(valid_vector_operand(s.stack[(s.stack.len()-n) as int+i]));
    }
}
pub proof fn lemma_simd_pure_success(s:SimdFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires simd_pure_shape(s,n),vector_valid(proposed),relation(simd_pure_args(s,n).unwrap(),proposed),
    ensures simd_pure_apply(s,n,relation,proposed)==PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-n) as int).push(SimdOperand::Vector(proposed)))),
        ({let next=simd_advance(s,s.stack.subrange(0,(s.stack.len()-n) as int).push(SimdOperand::Vector(proposed)));
            next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==SimdOperand::Vector(proposed)&&
            forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);let next=simd_advance(s,prefix.push(SimdOperand::Vector(proposed)));
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_simd_pure_wrong_arity(s:SimdFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires n==0||n>3||s.stack.len()<n,
    ensures simd_pure_apply(s,n,relation,proposed)==PureSimdRelationStep::InvalidShape,
{}
pub proof fn lemma_simd_pure_wrong_operand(s:SimdFrame,n:nat,i:int,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires 1<=n<=3,s.stack.len()>=n,0<=i<n,!valid_vector_operand(s.stack[(s.stack.len()-n) as int+i]),
    ensures simd_pure_apply(s,n,relation,proposed)==PureSimdRelationStep::InvalidShape,
{
    if simd_pure_shape(s,n){assert(valid_vector_operand(s.stack[(s.stack.len()-n) as int+i]));}
}
pub proof fn lemma_simd_pure_reject_output(s:SimdFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires simd_pure_shape(s,n),!vector_valid(proposed)||!relation(simd_pure_args(s,n).unwrap(),proposed),
    ensures simd_pure_apply(s,n,relation,proposed)==PureSimdRelationStep::RejectedOutput,
{}
pub open spec fn projected_q15_relation(deterministic:bool,alternate:bool)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==2&&vec_relaxed_q15_allowed(deterministic,alternate,args[0],args[1],out)
}
pub open spec fn projected_dot_pair_relation(deterministic:bool,alternate:bool)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==2&&vec_dot8_pair_allowed(deterministic,alternate,args[0],args[1],out)
}
pub open spec fn projected_dot_add_relation(deterministic:bool,cfg:RelaxedDotConfig)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==3&&vec_relaxed_dot_add_allowed(deterministic,cfg,args[0],args[1],args[2],out)
}
pub open spec fn projected_std_dot_relation()->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==2&&vec_dot_i16_allowed(args[0],args[1],out)
}
pub proof fn lemma_projected_q15_step(s:SimdFrame,deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures simd_pure_apply(s,2,projected_q15_relation(deterministic,alternate),vec_relaxed_q15(deterministic,alternate,a,b).unwrap())==
        PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(SimdOperand::Vector(vec_relaxed_q15(deterministic,alternate,a,b).unwrap())))),
{
    let args=seq![a,b];lemma_simd_pure_args_exact(s,2,args);lemma_vec_relaxed_q15_total_unique(deterministic,alternate,a,b);
    lemma_simd_pure_success(s,2,projected_q15_relation(deterministic,alternate),vec_relaxed_q15(deterministic,alternate,a,b).unwrap());
}
pub proof fn lemma_projected_dot_pair_step(s:SimdFrame,deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures simd_pure_apply(s,2,projected_dot_pair_relation(deterministic,alternate),vec_dot8_pair(deterministic,alternate,a,b).unwrap())==
        PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(SimdOperand::Vector(vec_dot8_pair(deterministic,alternate,a,b).unwrap())))),
{
    let args=seq![a,b];lemma_simd_pure_args_exact(s,2,args);lemma_vec_dot8_pair_total_unique(deterministic,alternate,a,b);
    lemma_simd_pure_success(s,2,projected_dot_pair_relation(deterministic,alternate),vec_dot8_pair(deterministic,alternate,a,b).unwrap());
}
pub proof fn lemma_simd_three_args_exact(s:SimdFrame,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==SimdOperand::Vector(a),s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(b),s.stack.last()==SimdOperand::Vector(c),
        vector_valid(a),vector_valid(b),vector_valid(c),
    ensures simd_pure_shape(s,3),simd_pure_args(s,3)==Some(seq![a,b,c]),
{
    let args=seq![a,b,c];
    assert forall |i:int|0<=i<3 implies #[trigger] s.stack[(s.stack.len()-3) as int+i]==SimdOperand::Vector(args[i])&&vector_valid(args[i]) by{
        if i==0{assert(args[i]==a);}else if i==1{assert(args[i]==b);}else{assert(i==2);assert(args[i]==c);}
    }
    lemma_simd_pure_args_exact(s,3,args);
}
pub proof fn lemma_projected_dot_add_result(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),
    ensures vector_valid(vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap()),
        projected_dot_add_relation(deterministic,cfg)(seq![a,b,c],vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap()),
{
    lemma_vec_relaxed_dot_add_total_unique(deterministic,cfg,a,b,c);
}
pub proof fn lemma_projected_dot_add_step(s:SimdFrame,deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==SimdOperand::Vector(a),s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(b),s.stack.last()==SimdOperand::Vector(c),
        vector_valid(a),vector_valid(b),vector_valid(c),
    ensures simd_pure_args(s,3)==Some(seq![a,b,c]),
        simd_pure_apply(s,3,projected_dot_add_relation(deterministic,cfg),vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap())==
        PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-3) as int).push(SimdOperand::Vector(vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap())))),
{
    lemma_simd_three_args_exact(s,a,b,c);lemma_projected_dot_add_result(deterministic,cfg,a,b,c);
    lemma_simd_pure_success(s,3,projected_dot_add_relation(deterministic,cfg),vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap());
}
pub proof fn lemma_projected_std_dot_step(s:SimdFrame,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures simd_pure_apply(s,2,projected_std_dot_relation(),vec_dot_i16(a,b).unwrap())==
        PureSimdRelationStep::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(SimdOperand::Vector(vec_dot_i16(a,b).unwrap())))),
{
    let args=seq![a,b];lemma_simd_pure_args_exact(s,2,args);lemma_vec_dot_i16_total_unique(a,b);
    lemma_simd_pure_success(s,2,projected_std_dot_relation(),vec_dot_i16(a,b).unwrap());
}
}
