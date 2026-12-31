//! Independent Wasm 3.0 relaxed dot/add signed i8x16 by i7x16, four i32
//! result lanes. R_idot controls RHS extension and dot saturation together;
//! separate R_idot_add selects 16- or 32-bit pair intermediate width.
#[path="wasm_simd_relaxed_dot_pair.rs"]
pub mod wasm_simd_relaxed_dot_pair;
use vstd::prelude::*;
use wasm_simd_relaxed_dot_pair::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost struct RelaxedDotConfig{pub dot_r1:bool,pub dot_add_r1:bool}
pub open spec fn dot_add_pair_width(deterministic:bool,cfg:RelaxedDotConfig)->nat{if !deterministic&&cfg.dot_add_r1{4}else{2}}
pub open spec fn dot_add_rhs_alt(deterministic:bool,cfg:RelaxedDotConfig)->bool{!deterministic&&cfg.dot_r1}
pub open spec fn dot_add_pair_value(w:nat,alt:bool,a:Seq<u8>,b:Seq<u8>,i:nat)->int{
    lane_signed(w,dot8_pair_word(w,alt,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]))
}
pub open spec fn dot_add_word(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,i:nat)->u64{
    let w=dot_add_pair_width(deterministic,cfg);let alt=dot_add_rhs_alt(deterministic,cfg);
    lane_encode(4,dot_add_pair_value(w,alt,a,b,2*i)+dot_add_pair_value(w,alt,a,b,2*i+1)+lane_extract(c,4,i).unwrap() as int)
}
pub open spec fn vec_relaxed_dot_add(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b)||!vector_valid(c){None}else{Some(pack_int_words(4,|i:nat|dot_add_word(deterministic,cfg,a,b,c,i)))}
}
pub open spec fn vec_relaxed_dot_add_allowed(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(b)&&vector_valid(c)&&vector_valid(out)&&forall |i:nat|i<4==>
        #[trigger] lane_extract(out,4,i)==Some(dot_add_word(deterministic,cfg,a,b,c,i))
}
pub proof fn lemma_vec_relaxed_dot_add_lane(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,i:nat)
    requires vector_valid(a),vector_valid(b),vector_valid(c),i<4,
    ensures vec_relaxed_dot_add(deterministic,cfg,a,b,c).is_some(),vector_valid(vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap()),
        lane_extract(vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap(),4,i)==Some(dot_add_word(deterministic,cfg,a,b,c,i)),
{
    let w=dot_add_pair_width(deterministic,cfg);let alt=dot_add_rhs_alt(deterministic,cfg);
    lemma_lane_encoded(4,dot_add_pair_value(w,alt,a,b,2*i)+dot_add_pair_value(w,alt,a,b,2*i+1)+lane_extract(c,4,i).unwrap() as int);
    lemma_pack_int_word(4,|j:nat|dot_add_word(deterministic,cfg,a,b,c,j),i);
}
pub proof fn lemma_i32_lane_byte(v:Seq<u8>,i:nat,k:nat)
    requires lane_valid(v,4,i),k<4,
    ensures word_byte(lane_extract(v,4,i).unwrap(),k)==v[(i*4+k) as int],
{
    let s=i*4;let j=k as u64;let b0=v[s as int];let b1=v[(s+1) as int];let b2=v[(s+2) as int];let b3=v[(s+3) as int];
    assert(le_byte(v,s,0)==((b0 as u64)<<0u64));assert(((b0 as u64)<<0u64)==b0 as u64)by(bit_vector);
    assert(le_byte(v,s,1)==((b1 as u64)<<8u64));assert(le_byte(v,s,2)==((b2 as u64)<<16u64));assert(le_byte(v,s,3)==((b3 as u64)<<24u64));
    let bits=(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64);
    assert(lane_extract(v,4,i)==Some(bits));assert((8*k) as u64==8u64*j);
    assert((bits>>(8u64*j))as u8==(if j==0{b0}else if j==1{b1}else if j==2{b2}else{b3}))
      by(bit_vector)requires j<4,bits==(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64);
}
pub proof fn lemma_i32_vector_extensionality(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |i:nat|i<4==>lane_extract(a,4,i)==#[trigger] lane_extract(b,4,i),
    ensures a==b,
{
    assert(a =~= b)by{
        assert forall |j:int|0<=j<16 implies a[j]==#[trigger] b[j] by{
            let i=(j as nat)/4;let k=(j as nat)%4;lemma_lane_covers_byte(a,4,j as nat);lemma_lane_covers_byte(b,4,j as nat);
            assert(i<4&&k<4&&j==4*i+k);assert(lane_extract(a,4,i)==lane_extract(b,4,i));
            lemma_i32_lane_byte(a,i,k);lemma_i32_lane_byte(b,i,k);
        }
    }
}
pub proof fn lemma_vec_relaxed_dot_add_total_unique(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),
    ensures vec_relaxed_dot_add_allowed(deterministic,cfg,a,b,c,vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap()),
        forall |out:Seq<u8>| #[trigger] vec_relaxed_dot_add_allowed(deterministic,cfg,a,b,c,out)==>Some(out)==vec_relaxed_dot_add(deterministic,cfg,a,b,c),
{
    let z=vec_relaxed_dot_add(deterministic,cfg,a,b,c).unwrap();lemma_vec_relaxed_dot_add_lane(deterministic,cfg,a,b,c,0);
    assert forall |i:nat|i<4 implies #[trigger] lane_extract(z,4,i)==Some(dot_add_word(deterministic,cfg,a,b,c,i)) by{lemma_vec_relaxed_dot_add_lane(deterministic,cfg,a,b,c,i);}
    assert forall |out:Seq<u8>| #[trigger] vec_relaxed_dot_add_allowed(deterministic,cfg,a,b,c,out) implies Some(out)==vec_relaxed_dot_add(deterministic,cfg,a,b,c) by{
        assert forall |i:nat|i<4 implies lane_extract(out,4,i)==#[trigger] lane_extract(z,4,i) by{assert(lane_extract(out,4,i)==Some(dot_add_word(deterministic,cfg,a,b,c,i)));}
        lemma_i32_vector_extensionality(out,z);
    }
}
pub proof fn lemma_dot_add_pair_common(a:Seq<u8>,b:Seq<u8>,w:nat,alt:bool,i:nat)
    requires vector_valid(a),vector_valid(b),w==2||w==4,i<8,b[(2*i) as int]<128,b[(2*i+1) as int]<128,
    ensures dot_add_pair_value(w,alt,a,b,i)==dot_add_pair_value(2,false,a,b,i),
{
    lemma_dot8_pair_bounds(w,alt,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]);
    lemma_dot8_pair_bounds(2,false,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]);
}
pub proof fn lemma_vec_relaxed_dot_add_common(cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),forall |j:int|0<=j<16==>#[trigger] b[j]<128,
    ensures vec_relaxed_dot_add(false,cfg,a,b,c)==vec_relaxed_dot_add(true,cfg,a,b,c),
{
    let x=vec_relaxed_dot_add(false,cfg,a,b,c).unwrap();let y=vec_relaxed_dot_add(true,cfg,a,b,c).unwrap();
    lemma_vec_relaxed_dot_add_lane(false,cfg,a,b,c,0);lemma_vec_relaxed_dot_add_lane(true,cfg,a,b,c,0);
    assert forall |i:nat|i<4 implies lane_extract(x,4,i)==#[trigger] lane_extract(y,4,i) by{
        let w=dot_add_pair_width(false,cfg);let r=dot_add_rhs_alt(false,cfg);
        assert(b[(4*i) as int]<128&&b[(4*i+1) as int]<128&&b[(4*i+2) as int]<128&&b[(4*i+3) as int]<128);
        lemma_dot_add_pair_common(a,b,w,r,2*i);lemma_dot_add_pair_common(a,b,w,r,2*i+1);
        lemma_vec_relaxed_dot_add_lane(false,cfg,a,b,c,i);lemma_vec_relaxed_dot_add_lane(true,cfg,a,b,c,i);
    }
    lemma_i32_vector_extensionality(x,y);
}
pub proof fn lemma_vec_relaxed_dot_add_deterministic_ignores_config(cfg:RelaxedDotConfig,other:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),
    ensures vec_relaxed_dot_add(true,cfg,a,b,c)==vec_relaxed_dot_add(true,other,a,b,c),
{
    let x=vec_relaxed_dot_add(true,cfg,a,b,c).unwrap();let y=vec_relaxed_dot_add(true,other,a,b,c).unwrap();
    lemma_vec_relaxed_dot_add_lane(true,cfg,a,b,c,0);lemma_vec_relaxed_dot_add_lane(true,other,a,b,c,0);
    assert forall |i:nat|i<4 implies lane_extract(x,4,i)==#[trigger] lane_extract(y,4,i) by{
        lemma_vec_relaxed_dot_add_lane(true,cfg,a,b,c,i);lemma_vec_relaxed_dot_add_lane(true,other,a,b,c,i);
    }
    lemma_i32_vector_extensionality(x,y);
}
pub proof fn lemma_relaxed_dot_add_pair_width_diverges()
    ensures vec_relaxed_dot_add(false,RelaxedDotConfig{dot_r1:true,dot_add_r1:false},Seq::new(16,|j:int|128u8),Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8))!=
        vec_relaxed_dot_add(false,RelaxedDotConfig{dot_r1:true,dot_add_r1:true},Seq::new(16,|j:int|128u8),Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8)),
{
    let a=Seq::new(16,|j:int|128u8);let b=Seq::new(16,|j:int|255u8);let c=Seq::new(16,|j:int|0u8);
    let p=RelaxedDotConfig{dot_r1:true,dot_add_r1:false};let q=RelaxedDotConfig{dot_r1:true,dot_add_r1:true};
    lemma_signed_encode(1,-128);lemma_lane_encoded(1,-128);assert(lane_encode(1,-128)==128u64);assert(lane_signed(1,128)==-128);
    assert(dot8_pair_sum(true,128,128,255,255)==-65280);
    lemma_signed_encode(2,-32768);lemma_signed_encode(4,-65280);
    assert(lane_signed(2,dot8_pair_word(2,true,128,128,255,255))==-32768);
    assert(lane_signed(4,dot8_pair_word(4,true,128,128,255,255))==-65280);
    assert(c[0]==0u8&&c[1]==0u8&&c[2]==0u8&&c[3]==0u8);
    assert((0u64<<0u64)==0u64&&(0u64<<8u64)==0u64&&(0u64<<16u64)==0u64&&(0u64<<24u64)==0u64)by(bit_vector);
    assert(le_byte(c,0,0)==0u64&&le_byte(c,0,1)==0u64&&le_byte(c,0,2)==0u64&&le_byte(c,0,3)==0u64);
    assert(vector_valid(c)&&lane_valid(c,4,0));
    assert((0u64|0u64|0u64|0u64)==0u64)by(bit_vector);
    assert(load_le_width(c,0,4)==Some(le_byte(c,0,0)|le_byte(c,0,1)|le_byte(c,0,2)|le_byte(c,0,3)));
    assert(load_le_width(c,0,4)==Some(0u64));
    assert(lane_extract(c,4,0)==Some(0u64));assert(dot_add_word(false,p,a,b,c,0)==lane_encode(4,-65536));
    assert(dot_add_word(false,q,a,b,c,0)==lane_encode(4,-130560));
    lemma_signed_encode(4,-65536);lemma_signed_encode(4,-130560);
    lemma_vec_relaxed_dot_add_lane(false,p,a,b,c,0);lemma_vec_relaxed_dot_add_lane(false,q,a,b,c,0);
}
}
