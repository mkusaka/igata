//! Independent SIMD v128 byte and integer-lane representation, pure lane
//! manipulation and typed projected source transitions.
#[path="wasm_semantics.rs"]
pub mod wasm_semantics;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod_converse,lemma_fundamental_div_mod,lemma_mod_bound};
use wasm_semantics::*;

verus! {
pub open spec fn vector_valid(v:Seq<u8>)->bool{v.len()==16}
pub open spec fn lane_valid(v:Seq<u8>,w:nat,i:nat)->bool{
    vector_valid(v)&&valid_integer_memory_width(w)&&(i+1)*w<=16
}
pub proof fn lemma_lane_covers_byte(v:Seq<u8>,w:nat,j:nat)
    requires vector_valid(v),valid_integer_memory_width(w),j<16,
    ensures lane_valid(v,w,j/w),(j/w)*w<=j<((j/w)+1)*w,
{
    lemma_fundamental_div_mod(j as int,w as int);lemma_mod_bound(j as int,w as int);
    if w==1 {assert(j/1==j);}
    else if w==2 {assert(j/2<8);}
    else if w==4 {assert(j/4<4);}
    else {assert(w==8);assert(j/8<2);}
}
pub open spec fn lane_extract(v:Seq<u8>,w:nat,i:nat)->Option<u64>{
    if !lane_valid(v,w,i){None}else{load_le_width(v,i*w,w)}
}
pub open spec fn lane_replace(v:Seq<u8>,w:nat,i:nat,n:u64)->Option<Seq<u8>>{
    if !lane_valid(v,w,i){None}else{store_le_width(v,i*w,w,n)}
}

pub proof fn lemma_load_equal_range(a:Seq<u8>,b:Seq<u8>,start:nat,w:nat)
    requires valid_integer_memory_width(w),start+w<=a.len(),start+w<=b.len(),
        forall |j:nat| start<=j<start+w ==> a[j as int]==#[trigger] b[j as int],
    ensures load_le_width(a,start,w)==load_le_width(b,start,w),
{
    assert forall |k:nat| k<w implies #[trigger] le_byte(a,start,k)==le_byte(b,start,k) by{
        assert(a[(start+k) as int]==b[(start+k) as int]);
    }
    assert(le_byte(a,start,0)==le_byte(b,start,0));
    if w>=2{assert(le_byte(a,start,1)==le_byte(b,start,1));}
    if w>=4{assert(le_byte(a,start,2)==le_byte(b,start,2)&&le_byte(a,start,3)==le_byte(b,start,3));}
    if w==8{
        assert(le_byte(a,start,4)==le_byte(b,start,4)&&le_byte(a,start,5)==le_byte(b,start,5)
            &&le_byte(a,start,6)==le_byte(b,start,6)&&le_byte(a,start,7)==le_byte(b,start,7));
    }
}
pub proof fn lemma_lane_replace_extract(v:Seq<u8>,w:nat,i:nat,n:u64)
    requires lane_valid(v,w,i),
    ensures lane_replace(v,w,i,n).is_some(),
        vector_valid(lane_replace(v,w,i,n).unwrap()),
        lane_extract(lane_replace(v,w,i,n).unwrap(),w,i)==Some(low_memory_word(n,w)),
        forall |j:nat| j<16&&!(i*w<=j<(i+1)*w) ==> #[trigger] lane_replace(v,w,i,n).unwrap()[j as int]==v[j as int],
{
    assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    lemma_le_width_roundtrip(v,i*w,w,n);
}
pub proof fn lemma_other_lane_unchanged(v:Seq<u8>,w:nat,i:nat,j:nat,n:u64)
    requires lane_valid(v,w,i),lane_valid(v,w,j),i!=j,
    ensures lane_extract(lane_replace(v,w,i,n).unwrap(),w,j)==lane_extract(v,w,j),
{
    lemma_lane_replace_extract(v,w,i,n);
    let out=lane_replace(v,w,i,n).unwrap();
    assert(j*w+w==(j+1)*w)by(nonlinear_arith);
    if i<j{
        assert((i+1)*w<=j*w)by(nonlinear_arith)requires i+1<=j,w>0;
    }else{
        assert((j+1)*w<=i*w)by(nonlinear_arith)requires j+1<=i,w>0;
    }
    assert forall |k:nat| j*w<=k<j*w+w implies out[k as int]==#[trigger] v[k as int] by{
        assert(!(i*w<=k<(i+1)*w));
        assert(k<16);
    }
    lemma_load_equal_range(out,v,j*w,w);
}

pub open spec fn lane_splat(w:nat,n:u64)->Seq<u8>{
    Seq::new(16,|i:int|word_byte(n,((i as nat)%w) as nat))
}
pub proof fn lemma_splat_lane(w:nat,n:u64,i:nat)
    requires valid_integer_memory_width(w),(i+1)*w<=16,
    ensures vector_valid(lane_splat(w,n)),lane_extract(lane_splat(w,n),w,i)==Some(low_memory_word(n,w)),
{
    let v=lane_splat(w,n);let zeros=Seq::new(16,|i:int|0u8);
    let start=i*w;assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    let written=store_le_width(zeros,start,w,n).unwrap();
    lemma_le_width_roundtrip(zeros,start,w,n);
    assert forall |j:nat| start<=j<start+w implies v[j as int]==#[trigger] written[j as int] by{
        let r=(j-start) as nat;
        assert(j as int==(i as int)*(w as int)+r as int);
        lemma_fundamental_div_mod_converse(j as int,w as int,i as int,r as int);
        assert(v[j as int]==word_byte(n,r));
    }
    lemma_load_equal_range(v,written,start,w);
}

pub open spec fn halves_to_vector(low:u64,high:u64)->Seq<u8>{
    Seq::new(16,|i:int|if i<8{word_byte(low,i as nat)}else{word_byte(high,(i-8) as nat)})
}
pub open spec fn vector_halves(v:Seq<u8>)->Option<(u64,u64)>{
    if !vector_valid(v){None}else{Some((load_le_width(v,0,8).unwrap(),load_le_width(v,8,8).unwrap()))}
}
pub proof fn lemma_halves_roundtrip(low:u64,high:u64)
    ensures vector_valid(halves_to_vector(low,high)),vector_halves(halves_to_vector(low,high))==Some((low,high)),
{
    let v=halves_to_vector(low,high);let z=Seq::new(16,|i:int|0u8);
    let lo=store_le_width(z,0,8,low).unwrap();let hi=store_le_width(z,8,8,high).unwrap();
    lemma_le_width_roundtrip(z,0,8,low);lemma_le_width_roundtrip(z,8,8,high);
    assert forall |j:nat| j<8 implies v[j as int]==#[trigger] lo[j as int] by{}
    assert forall |j:nat| 8<=j<16 implies v[j as int]==#[trigger] hi[j as int] by{}
    lemma_load_equal_range(v,lo,0,8);lemma_load_equal_range(v,hi,8,8);
}

pub open spec fn shuffle_valid(a:Seq<u8>,b:Seq<u8>,indices:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(b)&&vector_valid(indices)&&forall |i:int|0<=i<16==>#[trigger] indices[i]<32
}
pub open spec fn shuffle(a:Seq<u8>,b:Seq<u8>,indices:Seq<u8>)->Option<Seq<u8>>{
    if !shuffle_valid(a,b,indices){None}else{Some(Seq::new(16,|i:int|{
        let k=indices[i] as int;if k<16{a[k]}else{b[k-16]}
    }))}
}
pub open spec fn swizzle(a:Seq<u8>,indices:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(indices){None}else{Some(Seq::new(16,|i:int|{
        let k=indices[i] as int;if k<16{a[k]}else{0u8}
    }))}
}
pub proof fn lemma_shuffle_bytes(a:Seq<u8>,b:Seq<u8>,indices:Seq<u8>)
    requires shuffle_valid(a,b,indices),
    ensures shuffle(a,b,indices).is_some(),vector_valid(shuffle(a,b,indices).unwrap()),
        forall |i:int|0<=i<16 ==> #[trigger] shuffle(a,b,indices).unwrap()[i]==
            if indices[i]<16{a[indices[i] as int]}else{b[(indices[i] as int)-16]},
{
}
pub proof fn lemma_swizzle_bytes(a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),
    ensures swizzle(a,indices).is_some(),vector_valid(swizzle(a,indices).unwrap()),
        forall |i:int|0<=i<16 ==> #[trigger] swizzle(a,indices).unwrap()[i]==
            if indices[i]<16{a[indices[i] as int]}else{0u8},
{
}
pub proof fn lemma_shuffle_identity(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures shuffle(a,b,Seq::new(16,|i:int|i as u8))==Some(a),
        shuffle(a,b,Seq::new(16,|i:int|(16+i) as u8))==Some(b),
        swizzle(a,Seq::new(16,|i:int|i as u8))==Some(a),
        swizzle(a,Seq::new(16,|i:int|255u8))==Some(Seq::new(16,|i:int|0u8)),
{
    let l=Seq::new(16,|i:int|i as u8);let r=Seq::new(16,|i:int|(16+i) as u8);
    let bad=Seq::new(16,|i:int|255u8);
    assert(shuffle_valid(a,b,l)&&shuffle_valid(a,b,r));lemma_shuffle_bytes(a,b,l);lemma_shuffle_bytes(a,b,r);
    lemma_swizzle_bytes(a,l);lemma_swizzle_bytes(a,bad);
    assert(shuffle(a,b,l).unwrap() =~= a);
    assert(shuffle(a,b,r).unwrap() =~= b);
    assert(swizzle(a,l).unwrap() =~= a);
    assert(swizzle(a,bad).unwrap() =~= Seq::new(16,|i:int|0u8));
}
pub open spec fn bitselect(a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b)||!vector_valid(mask){None}
    else{Some(Seq::new(16,|i:int|(a[i]&mask[i])|(b[i]&!mask[i])))}
}
pub proof fn lemma_bitselect_mask(a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(mask),
    ensures bitselect(a,b,mask).is_some(),vector_valid(bitselect(a,b,mask).unwrap()),
        forall |i:int|0<=i<16 ==> #[trigger] bitselect(a,b,mask).unwrap()[i]==(a[i]&mask[i])|(b[i]&!mask[i]),
{
}
pub proof fn lemma_bitselect_uniform(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures bitselect(a,b,Seq::new(16,|i:int|0u8))==Some(b),
        bitselect(a,b,Seq::new(16,|i:int|255u8))==Some(a),
{
    let z=Seq::new(16,|i:int|0u8);let one=Seq::new(16,|i:int|255u8);
    lemma_bitselect_mask(a,b,z);lemma_bitselect_mask(a,b,one);
    let p=bitselect(a,b,z).unwrap();let q=bitselect(a,b,one).unwrap();
    assert forall |i:int|0<=i<16 implies #[trigger] p[i]==b[i] by{
        let x=a[i];let y=b[i];
        assert((x&0u8)|(y&!0u8)==y)by(bit_vector);
    }
    assert forall |i:int|0<=i<16 implies #[trigger] q[i]==a[i] by{
        let x=a[i];let y=b[i];
        assert((x&255u8)|(y&!255u8)==x)by(bit_vector);
    }
    assert(p.len()==b.len()&&q.len()==a.len());
    assert(p =~= b);
    assert(q =~= a);
}

pub ghost enum SimdOperand{Int(Value),Vector(Seq<u8>)}
pub ghost struct SimdFrame{pub pc:nat,pub locals:Seq<SimdOperand>,pub stack:Seq<SimdOperand>,pub store:Store}
pub ghost enum SimdTransition{Next(SimdFrame),Invalid}

pub open spec fn simd_scalar_type(w:nat)->ValueType{if w==8{ValueType::I64}else{ValueType::I32}}
pub open spec fn simd_scalar_bits(v:Value,w:nat)->Option<u64>{
    match(v,simd_scalar_type(w)){(Value::I32(x),ValueType::I32)=>Some(x as u64),(Value::I64(x),ValueType::I64)=>Some(x),_=>None}
}
pub open spec fn simd_extract_result(w:nat,signed:bool,n:u64)->Value{
    let kind=if w==1{if signed{IntegerLoadKind::I32Load8S}else{IntegerLoadKind::I32Load8U}}
    else if w==2{if signed{IntegerLoadKind::I32Load16S}else{IntegerLoadKind::I32Load16U}}
    else if w==4{IntegerLoadKind::I32Full}else{IntegerLoadKind::I64Full};
    integer_load_value(kind,n)
}
pub open spec fn simd_advance(s:SimdFrame,stack:Seq<SimdOperand>)->SimdFrame{SimdFrame{pc:s.pc+1,stack,..s}}
#[verifier::opaque]
pub open spec fn simd_extract_step(s:SimdFrame,w:nat,i:nat,signed:bool)->SimdTransition{
    if s.stack.len()==0||(signed&&w>2){SimdTransition::Invalid}else{
        match s.stack.last(){SimdOperand::Vector(v)=>match lane_extract(v,w,i){
            Some(n)=>SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(SimdOperand::Int(simd_extract_result(w,signed,n))))),
            None=>SimdTransition::Invalid,
        },_=>SimdTransition::Invalid}
    }
}
#[verifier::opaque]
pub open spec fn simd_replace_step(s:SimdFrame,w:nat,i:nat)->SimdTransition{
    let len=s.stack.len();
    if len<2{SimdTransition::Invalid}else{
        match(s.stack[(len-2) as int],s.stack.last()){
            (SimdOperand::Vector(v),SimdOperand::Int(value))=>match simd_scalar_bits(value,w){
                Some(raw)=>match lane_replace(v,w,i,raw){
                    Some(new)=>SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(len-2) as int).push(SimdOperand::Vector(new)))),
                    None=>SimdTransition::Invalid,
                },None=>SimdTransition::Invalid,
            },_=>SimdTransition::Invalid,
        }
    }
}
pub proof fn lemma_extract_step(s:SimdFrame,v:Seq<u8>,w:nat,i:nat,signed:bool)
    requires s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),lane_valid(v,w,i),!signed||w<=2,
    ensures simd_extract_step(s,w,i,signed)==SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-1) as int)
        .push(SimdOperand::Int(simd_extract_result(w,signed,lane_extract(v,w,i).unwrap()))))),
        value_type(simd_extract_result(w,signed,lane_extract(v,w,i).unwrap()))==simd_scalar_type(w),
{
    reveal(simd_extract_step);
    assert(i*w+w==(i+1)*w)by(nonlinear_arith);
}
pub proof fn lemma_replace_step(s:SimdFrame,v:Seq<u8>,value:Value,w:nat,i:nat)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(v),s.stack.last()==SimdOperand::Int(value),
        lane_valid(v,w,i),value_type(value)==simd_scalar_type(w),
    ensures ({
        let raw=simd_scalar_bits(value,w).unwrap();let new=lane_replace(v,w,i,raw).unwrap();
        simd_replace_step(s,w,i)==SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int)
            .push(SimdOperand::Vector(new))))&&lane_extract(new,w,i)==Some(low_memory_word(raw,w))
    }),
{
    let raw=simd_scalar_bits(value,w).unwrap();
    lemma_lane_replace_extract(v,w,i,raw);
    reveal(simd_replace_step);
}

}
