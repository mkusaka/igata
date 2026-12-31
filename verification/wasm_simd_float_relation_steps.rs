//! Independent projected FloatVecFrame relation-based pure stack transitions.
//! Arbitrary permitted output choices are retained, not silently replaced by
//! one witness. Existing projected frame type does not represent scalar stack
//! operands, actual generated frames, native resource state, or metering.
#[path="wasm_simd_float_relaxed_fma_full.rs"]
pub mod wasm_simd_float_relaxed_fma_full;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_full::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn float_vec_pure_shape(s:FloatVecFrame,n:nat)->bool{
    1<=n<=3&&s.stack.len()>=n&&forall |i:int|0<=i<n==>float_vec_valid(#[trigger] s.stack[(s.stack.len()-n) as int+i])
}
pub open spec fn float_vec_pure_args(s:FloatVecFrame,n:nat)->Option<Seq<Seq<u8>>>{
    if !float_vec_pure_shape(s,n){None}else{Some(s.stack.subrange((s.stack.len()-n) as int,s.stack.len() as int))}
}
pub open spec fn float_vec_pure_advance(s:FloatVecFrame,n:nat,proposed:Seq<u8>)->FloatVecFrame{
    FloatVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-n) as int).push(proposed),..s}
}
pub open spec fn float_vec_pure_apply(s:FloatVecFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)->FloatVecStep{
    match float_vec_pure_args(s,n){None=>FloatVecStep::Invalid,Some(args)=>{
        if !float_vec_valid(proposed)||!relation(args,proposed){FloatVecStep::RejectedChoice}else{FloatVecStep::Next(float_vec_pure_advance(s,n,proposed))}
    }}
}
pub proof fn lemma_float_vec_pure_args_exact(s:FloatVecFrame,n:nat,args:Seq<Seq<u8>>)
    requires 1<=n<=3,s.stack.len()>=n,args.len()==n,
        forall |i:int|0<=i<n==>s.stack[(s.stack.len()-n) as int+i]==#[trigger] args[i]&&float_vec_valid(args[i]),
    ensures float_vec_pure_shape(s,n),float_vec_pure_args(s,n)==Some(args),
{
    assert forall |i:int|0<=i<n implies float_vec_valid(#[trigger] s.stack[(s.stack.len()-n) as int+i]) by{
        let arg=args[i];
        assert(0<=i<args.len());
        assert(s.stack[(s.stack.len()-n) as int+i]==arg);
        assert(float_vec_valid(arg));
    }
    let z=float_vec_pure_args(s,n).unwrap();assert(z =~= args)by{
        assert forall |i:int|0<=i<n implies z[i]==#[trigger] args[i] by{assert(s.stack[(s.stack.len()-n) as int+i]==args[i]);}
    }
}
pub proof fn lemma_float_vec_pure_args_valid(s:FloatVecFrame,n:nat)
    requires float_vec_pure_shape(s,n),
    ensures float_vec_pure_args(s,n).is_some(),float_vec_pure_args(s,n).unwrap().len()==n,
        forall |i:int|0<=i<n==>float_vec_valid(#[trigger] float_vec_pure_args(s,n).unwrap()[i]),
{
    let args=float_vec_pure_args(s,n).unwrap();assert forall |i:int|0<=i<n implies float_vec_valid(#[trigger] args[i]) by{
        assert(float_vec_valid(s.stack[(s.stack.len()-n) as int+i]));
    }
}
pub proof fn lemma_float_vec_pure_success(s:FloatVecFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(proposed),relation(float_vec_pure_args(s,n).unwrap(),proposed),
    ensures float_vec_pure_apply(s,n,relation,proposed)==FloatVecStep::Next(float_vec_pure_advance(s,n,proposed)),
        ({let next=float_vec_pure_advance(s,n,proposed);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&
            next.stack.len()==s.stack.len()-n+1&&next.stack.last()==proposed&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    let next=float_vec_pure_advance(s,n,proposed);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_float_vec_pure_invalid_arity(s:FloatVecFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires n==0||n>3||s.stack.len()<n,
    ensures float_vec_pure_apply(s,n,relation,proposed)==FloatVecStep::Invalid,
{}
pub proof fn lemma_float_vec_pure_invalid_vector(s:FloatVecFrame,n:nat,i:int,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires 1<=n<=3,s.stack.len()>=n,0<=i<n,!float_vec_valid(s.stack[(s.stack.len()-n) as int+i]),
    ensures float_vec_pure_apply(s,n,relation,proposed)==FloatVecStep::Invalid,
{if float_vec_pure_shape(s,n){assert(float_vec_valid(s.stack[(s.stack.len()-n) as int+i]));}}
pub proof fn lemma_float_vec_pure_reject(s:FloatVecFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,proposed:Seq<u8>)
    requires float_vec_pure_shape(s,n),!float_vec_valid(proposed)||!relation(float_vec_pure_args(s,n).unwrap(),proposed),
    ensures float_vec_pure_apply(s,n,relation,proposed)==FloatVecStep::RejectedChoice,
{}
pub proof fn lemma_float_vec_pure_distinct_choices(s:FloatVecFrame,n:nat,relation:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,x:Seq<u8>,y:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(x),float_vec_valid(y),x!=y,
        relation(float_vec_pure_args(s,n).unwrap(),x),relation(float_vec_pure_args(s,n).unwrap(),y),
    ensures float_vec_pure_apply(s,n,relation,x)!=float_vec_pure_apply(s,n,relation,y),
{
    lemma_float_vec_pure_success(s,n,relation,x);lemma_float_vec_pure_success(s,n,relation,y);
    assert(float_vec_pure_advance(s,n,x).stack.last()!=float_vec_pure_advance(s,n,y).stack.last());
}
pub open spec fn projected_float_arithmetic_relation(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==2&&vec_arithmetic_allowed(profile,fmt,op,args[0],args[1],out)
}
pub open spec fn projected_full_fma_relation(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==3&&vec_full_relaxed_fma_allowed(profile,fused,fmt,op,args[0],args[1],args[2],out)
}
pub proof fn lemma_float_vec_binary_args(s:FloatVecFrame,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
    ensures float_vec_pure_shape(s,2),float_vec_pure_args(s,2)==Some(seq![a,b]),
{
    let args=seq![a,b];
    assert forall |i:int|0<=i<2 implies #[trigger] s.stack[(s.stack.len()-2) as int+i]==args[i]&&float_vec_valid(args[i]) by{
        if i==0{assert(args[i]==a);}else{assert(i==1);assert(args[i]==b);}
    }
    lemma_float_vec_pure_args_exact(s,2,args);
}
pub proof fn lemma_float_vec_ternary_args(s:FloatVecFrame,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==a,s.stack[(s.stack.len()-2) as int]==b,s.stack.last()==c,float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),
    ensures float_vec_pure_shape(s,3),float_vec_pure_args(s,3)==Some(seq![a,b,c]),
{
    let args=seq![a,b,c];
    assert forall |i:int|0<=i<3 implies #[trigger] s.stack[(s.stack.len()-3) as int+i]==args[i]&&float_vec_valid(args[i]) by{
        if i==0{assert(args[i]==a);}else if i==1{assert(args[i]==b);}else{assert(i==2);assert(args[i]==c);}
    }
    lemma_float_vec_pure_args_exact(s,3,args);
}
pub proof fn lemma_projected_arithmetic_equivalent(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,out:Seq<u8>)
    ensures float_vec_pure_apply(s,2,projected_float_arithmetic_relation(profile,fmt,op),out)==vec_arithmetic_step(s,profile,fmt,op,out),
{
    reveal(vec_arithmetic_step);
    if s.stack.len()>=2{
        let a=s.stack[(s.stack.len()-2) as int];let b=s.stack.last();
        if float_vec_valid(a)&&float_vec_valid(b){lemma_float_vec_binary_args(s,a,b);}
        else if !float_vec_valid(a){lemma_float_vec_pure_invalid_vector(s,2,0,projected_float_arithmetic_relation(profile,fmt,op),out);}
        else{lemma_float_vec_pure_invalid_vector(s,2,1,projected_float_arithmetic_relation(profile,fmt,op),out);}
    }
}
pub proof fn lemma_projected_float_arithmetic_step(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,proposed:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
        vec_arithmetic_allowed(profile,fmt,op,a,b,proposed),
    ensures float_vec_pure_apply(s,2,projected_float_arithmetic_relation(profile,fmt,op),proposed)==FloatVecStep::Next(float_vec_pure_advance(s,2,proposed)),
{
    lemma_float_vec_binary_args(s,a,b);lemma_float_vec_pure_success(s,2,projected_float_arithmetic_relation(profile,fmt,op),proposed);
}
pub proof fn lemma_projected_full_fma_step(s:FloatVecFrame,profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,proposed:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==a,s.stack[(s.stack.len()-2) as int]==b,s.stack.last()==c,
        float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),vec_full_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,proposed),
    ensures float_vec_pure_args(s,3)==Some(seq![a,b,c]),
        float_vec_pure_apply(s,3,projected_full_fma_relation(profile,fused,fmt,op),proposed)==FloatVecStep::Next(float_vec_pure_advance(s,3,proposed)),
{
    lemma_float_vec_ternary_args(s,a,b,c);lemma_float_vec_pure_success(s,3,projected_full_fma_relation(profile,fused,fmt,op),proposed);
}
pub proof fn lemma_projected_full_fma_total_witness(s:FloatVecFrame,profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==a,s.stack[(s.stack.len()-2) as int]==b,s.stack.last()==c,float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),
    ensures float_vec_pure_apply(s,3,projected_full_fma_relation(profile,fused,fmt,op),vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c))==
        FloatVecStep::Next(float_vec_pure_advance(s,3,vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c))),
{
    lemma_vec_full_relaxed_fma_total(profile,fused,fmt,op,a,b,c);lemma_projected_full_fma_step(s,profile,fused,fmt,op,a,b,c,vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c));
}
}
