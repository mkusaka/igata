//! Independent standard i16x8.q15mulr_sat_s and relaxed_q15mulr_s source math.
//! Fixed alternate selector affects only both signed-minimum lanes; the
//! deterministic profile always uses saturating output. No native claims.
#[path="wasm_simd_integer.rs"]
pub mod wasm_simd_integer;
use vstd::prelude::*;
use wasm_simd_integer::*;
use wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn q15_raw_round(a:u64,b:u64)->int{
    (lane_signed(2,a)*lane_signed(2,b)+16384)/32768
}
pub open spec fn q15_min_pair(a:u64,b:u64)->bool{lane_signed(2,a)==-32768&&lane_signed(2,b)==-32768}
pub open spec fn q15_saturate(a:u64,b:u64)->u64{lane_encode(2,clamp(q15_raw_round(a,b),-32768,32767))}
pub open spec fn relaxed_q15_word(deterministic:bool,alternate:bool,a:u64,b:u64)->u64{
    if !deterministic&&alternate&&q15_min_pair(a,b){lane_encode(2,-32768)}else{q15_saturate(a,b)}
}
pub proof fn lemma_q15_raw_bounds(a:u64,b:u64)
    ensures -32768<=q15_raw_round(a,b)<=32768,
        q15_min_pair(a,b)==>q15_raw_round(a,b)==32768,
        !q15_min_pair(a,b)==>q15_raw_round(a,b)<=32767,
{
    lemma_lane_range(2,a);lemma_lane_range(2,b);
    let x=lane_signed(2,a);let y=lane_signed(2,b);let p=x*y;
    assert(-32768<=x<=32767&&-32768<=y<=32767);
    if x>=0&&y>=0{assert(0<=p<=32767*32767)by(nonlinear_arith)requires p==x*y,0<=x<=32767,0<=y<=32767;}
    else if x<0&&y<0{
        assert(0<=p<=32768*32768)by(nonlinear_arith)requires p==x*y,-32768<=x<0,-32768<=y<0;
        if x!=-32768{assert(-32767<=x);assert(p<=32767*32768)by(nonlinear_arith)requires p==x*y,-32767<=x<0,-32768<=y<0;}
        else if y!=-32768{assert(-32767<=y);assert(p<=32767*32768)by(nonlinear_arith)requires p==x*y,-32768<=x<0,-32767<=y<0;}
    }else if x<0{assert(-32768*32767<=p<=0)by(nonlinear_arith)requires p==x*y,-32768<=x<0,0<=y<=32767;}
    else{assert(-32768*32767<=p<=0)by(nonlinear_arith)requires p==x*y,0<=x<=32767,-32768<=y<0;}
    if q15_min_pair(a,b){
        assert(x==-32768&&y==-32768);assert(p==1073741824)by(nonlinear_arith)requires p==x*y,x==-32768,y==-32768;
        assert((1073741824int+16384)/32768==32768)by(compute_only);
        assert(q15_raw_round(a,b)==32768);
    }
}
pub proof fn lemma_q15_word_relation(deterministic:bool,alternate:bool,a:u64,b:u64)
    ensures low_memory_word(relaxed_q15_word(deterministic,alternate,a,b),2)==relaxed_q15_word(deterministic,alternate,a,b),
        q15_min_pair(a,b)==>q15_saturate(a,b)==0x7fffu64,
        q15_min_pair(a,b)&&!deterministic&&alternate==>relaxed_q15_word(deterministic,alternate,a,b)==0x8000u64,
        deterministic||!alternate||!q15_min_pair(a,b)==>relaxed_q15_word(deterministic,alternate,a,b)==q15_saturate(a,b),
{
    lemma_q15_raw_bounds(a,b);lemma_lane_encoded(2,-32768);lemma_lane_encoded(2,clamp(q15_raw_round(a,b),-32768,32767));
    assert((-32768int)%65536==32768&&32767int%65536==32767)by(compute_only);
    assert(lane_encode(2,-32768)==0x8000u64&&lane_encode(2,32767)==0x7fffu64);
    if q15_min_pair(a,b){assert(q15_raw_round(a,b)==32768);assert(q15_saturate(a,b)==0x7fffu64);}
}
pub open spec fn vec_relaxed_q15(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b){None}else{Some(vector_map_words(a,b,2,|x:u64,y:u64|relaxed_q15_word(deterministic,alternate,x,y)))}
}
pub open spec fn vec_relaxed_q15_allowed(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(b)&&vector_valid(out)&&forall |i:nat|i<8==>
        #[trigger] lane_extract(out,2,i)==Some(relaxed_q15_word(deterministic,alternate,lane_extract(a,2,i).unwrap(),lane_extract(b,2,i).unwrap()))
}
pub proof fn lemma_vec_relaxed_q15_lane(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires vector_valid(a),vector_valid(b),i<8,
    ensures vec_relaxed_q15(deterministic,alternate,a,b).is_some(),vector_valid(vec_relaxed_q15(deterministic,alternate,a,b).unwrap()),
        lane_extract(vec_relaxed_q15(deterministic,alternate,a,b).unwrap(),2,i)==Some(relaxed_q15_word(deterministic,alternate,lane_extract(a,2,i).unwrap(),lane_extract(b,2,i).unwrap())),
{
    let x=lane_extract(a,2,i).unwrap();let y=lane_extract(b,2,i).unwrap();lemma_q15_word_relation(deterministic,alternate,x,y);
    lemma_vector_map_lane(a,b,2,|x:u64,y:u64|relaxed_q15_word(deterministic,alternate,x,y),i);
}
pub proof fn lemma_i16_lane_bytes(v:Seq<u8>,i:nat)
    requires lane_valid(v,2,i),
    ensures word_byte(lane_extract(v,2,i).unwrap(),0)==v[(2*i) as int],
        word_byte(lane_extract(v,2,i).unwrap(),1)==v[(2*i+1) as int],
{
    let s=2*i;let x=v[s as int];let y=v[(s+1) as int];let bits=(x as u64)|((y as u64)<<8u64);
    assert(le_byte(v,s,0)==((x as u64)<<0u64));assert(((x as u64)<<0u64)==x as u64)by(bit_vector);
    assert(le_byte(v,s,1)==((y as u64)<<8u64));assert(lane_extract(v,2,i)==Some(bits));
    assert(((bits>>0u64) as u8)==x&&((bits>>8u64) as u8)==y)by(bit_vector)requires bits==(x as u64)|((y as u64)<<8u64);
    assert(word_byte(bits,0)==((bits>>0u64) as u8));assert(word_byte(bits,1)==((bits>>8u64) as u8));
}
pub proof fn lemma_i16_vector_extensionality(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |i:nat|i<8==>lane_extract(a,2,i)==#[trigger] lane_extract(b,2,i),
    ensures a==b,
{
    assert(a =~= b)by{
        assert forall |j:int|0<=j<16 implies a[j]==#[trigger] b[j] by{
            let i=(j as nat)/2;lemma_lane_covers_byte(a,2,j as nat);lemma_lane_covers_byte(b,2,j as nat);
            assert(i<8&&2*i<=j<2*i+2);assert(j==2*i||j==2*i+1);
            assert(lane_extract(a,2,i)==lane_extract(b,2,i));lemma_i16_lane_bytes(a,i);lemma_i16_lane_bytes(b,i);
        }
    }
}
pub proof fn lemma_vec_relaxed_q15_total_unique(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures vec_relaxed_q15_allowed(deterministic,alternate,a,b,vec_relaxed_q15(deterministic,alternate,a,b).unwrap()),
        forall |out:Seq<u8>| #[trigger] vec_relaxed_q15_allowed(deterministic,alternate,a,b,out)==>Some(out)==vec_relaxed_q15(deterministic,alternate,a,b),
{
    let z=vec_relaxed_q15(deterministic,alternate,a,b).unwrap();lemma_vec_relaxed_q15_lane(deterministic,alternate,a,b,0);
    assert forall |i:nat|i<8 implies #[trigger] lane_extract(z,2,i)==Some(relaxed_q15_word(deterministic,alternate,lane_extract(a,2,i).unwrap(),lane_extract(b,2,i).unwrap())) by{lemma_vec_relaxed_q15_lane(deterministic,alternate,a,b,i);}
    assert forall |out:Seq<u8>| #[trigger] vec_relaxed_q15_allowed(deterministic,alternate,a,b,out) implies Some(out)==vec_relaxed_q15(deterministic,alternate,a,b) by{
        assert forall |i:nat|i<8 implies lane_extract(out,2,i)==#[trigger] lane_extract(z,2,i) by{
            assert(lane_extract(out,2,i)==Some(relaxed_q15_word(deterministic,alternate,lane_extract(a,2,i).unwrap(),lane_extract(b,2,i).unwrap())));
        }
        lemma_i16_vector_extensionality(out,z);
    }
}
pub proof fn lemma_vec_relaxed_q15_min_pair_choices()
    ensures vec_relaxed_q15(true,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))==Some(lane_splat(2,0x7fffu64)),
        vec_relaxed_q15(false,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))==Some(lane_splat(2,0x8000u64)),
        vec_relaxed_q15(true,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))!=vec_relaxed_q15(false,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64)),
{
    let a=lane_splat(2,0x8000u64);let b=lane_splat(2,0x7fffu64);
    lemma_splat_lane(2,0x8000u64,0);lemma_splat_lane(2,0x7fffu64,0);
    lemma_vec_relaxed_q15_lane(true,true,a,a,0);lemma_vec_relaxed_q15_lane(false,true,a,a,0);
    let standard=vec_relaxed_q15(true,true,a,a).unwrap();let alt=vec_relaxed_q15(false,true,a,a).unwrap();
    lemma_signed_encode(2,-32768);assert((-32768int)%65536==32768)by(compute_only);
    assert(lane_encode(2,-32768)==0x8000u64);assert(q15_min_pair(0x8000u64,0x8000u64));
    lemma_q15_word_relation(true,true,0x8000u64,0x8000u64);lemma_q15_word_relation(false,true,0x8000u64,0x8000u64);
    assert forall |i:nat|i<8 implies lane_extract(standard,2,i)==#[trigger] lane_extract(b,2,i) by{
        lemma_splat_lane(2,0x8000u64,i);lemma_splat_lane(2,0x7fffu64,i);lemma_vec_relaxed_q15_lane(true,true,a,a,i);
    }
    assert forall |i:nat|i<8 implies lane_extract(alt,2,i)==#[trigger] lane_extract(a,2,i) by{
        lemma_splat_lane(2,0x8000u64,i);lemma_vec_relaxed_q15_lane(false,true,a,a,i);
    }
    lemma_i16_vector_extensionality(standard,b);lemma_i16_vector_extensionality(alt,a);assert(a!=b);
}
}
