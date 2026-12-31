//! Conditional, mathematical caller-width obligations, not verification of native load.
#[path="w03_number.rs"] pub mod f16;
#[path="w03_discriminant.rs"] pub mod f7;
use vstd::prelude::*;
verus! {
pub open spec fn word(w:int)->bool { w==4 || w==8 }
pub open spec fn scalar(n:int)->bool {n==1 || n==2 || n==4 || n==8}
pub open spec fn valid(m:Seq<u8>,p:int,n:int)->bool {0<=p && 0<=n && n<=8 && p+n<=m.len()}
// Independent indexed-byte description: unrelated prefix/suffix bytes do not contribute.
pub open spec fn lanes(m:Seq<u8>,p:int,n:int)->Seq<u8>
    recommends valid(m,p,n),
{ Seq::new(8,|i:int| if i<n {m[p+i]} else {0u8}) }
pub open spec fn frame(m:Seq<u8>,p:int,n:int)->bool {
    valid(m,p,n) && m.subrange(p,p+n).len()<=8
      && f16::value(m.subrange(p,p+n))==f16::math::read64(lanes(m,p,n),0)
}
pub proof fn window(m:Seq<u8>,p:int,n:int)
    requires valid(m,p,n),
    ensures frame(m,p,n),
{
    let s=m.subrange(p,p+n);
    assert(f16::padded(s) =~= lanes(m,p,n));
}
pub proof fn tag(m:Seq<u8>,base:int,size:int,k:usize,n:usize)
    requires f7::variant_count_width(k,n),0<=base,n as int<=size,base+size<=m.len(),
    ensures frame(m,base,n as int), n==1 || n==2 || n==4,
{window(m,base,n as int);}
pub proof fn scalar_read(m:Seq<u8>,base:int,n:int)
    requires scalar(n),0<=base,base+n<=m.len(),
    ensures frame(m,base,n),
{window(m,base,n);}
pub proof fn descriptor(m:Seq<u8>,base:int,size:int,w:int)
    requires word(w),size==2*w,0<=base,base+size<=m.len(),
    ensures frame(m,base,w),frame(m,base+w,size-w),
      m.subrange(base,base+w)+m.subrange(base+w,base+size)==m.subrange(base,base+size),
      m.subrange(base,base+w).len()==m.subrange(base+w,base+size).len(),
{
    window(m,base,w);window(m,base+w,size-w);
    assert(m.subrange(base,base+w)+m.subrange(base+w,base+size) =~= m.subrange(base,base+size));
}
// Read-only frame noninterference at the mathematical byte level for each of the four call sites.
pub proof fn outside_irrelevant(a:Seq<u8>,b:Seq<u8>,p:int,n:int)
    requires valid(a,p,n),valid(b,p,n),
      forall|j:int| p<=j<p+n ==> #[trigger] a[j]==b[j],
    ensures f16::value(a.subrange(p,p+n))==f16::value(b.subrange(p,p+n)),
{
    let x=a.subrange(p,p+n);let y=b.subrange(p,p+n);
    assert forall|i:int| 0<=i<n implies #[trigger] x[i]==y[i] by {
        assert(a[p+i]==b[p+i]);assert(x[i]==a[p+i]);assert(y[i]==b[p+i]);
    }
    assert(x =~= y);
}
} // verus!
