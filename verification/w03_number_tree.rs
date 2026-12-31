//! Independently checked finite layout table and arbitrary selected read path.
//! All positions here are mathematical integers; this is not native Rust layout verification.
#[path="w03_number_callers.rs"] pub mod leaf;
use vstd::prelude::*;
verus! {
pub enum Kind {Unit, Scalar, Pair, Product(Seq<int>,Seq<int>,Seq<int>), Sum(Seq<int>,int,int)}
pub struct Node {pub kind:Kind,pub size:int,pub al:int}
pub open spec fn alg(a:int)->bool {a==1 || a==2 || a==4 || a==8}
pub open spec fn pad(x:int,a:int,y:int)->bool {x>=0 && a>0 && x<=y<x+a && y%a==0}
pub open spec fn tag_bytes(k:nat)->int {if k<=256 {1} else if k<=65536 {2} else {4}}
// Product evidence stores starts and prefix ends. No field-within-parent conclusion occurs here.
pub open spec fn field(t:Seq<Node>,i:int,c:Seq<int>,s:Seq<int>,e:Seq<int>,k:int)->bool {
  0<=k<c.len() && s.len()==c.len() && e.len()==c.len()+1 &&
  0<=c[k]<i<t.len() && alg(t[c[k]].al) && t[c[k]].size>=0 &&
  t[c[k]].al<=t[i].al && pad(e[k],t[c[k]].al,s[k]) && e[k+1]==s[k]+t[c[k]].size
}
pub open spec fn arm(t:Seq<Node>,i:int,c:Seq<int>,big:int,k:int)->bool {
  0<=k<c.len() && 0<=c[k]<i<t.len() && alg(t[c[k]].al) && t[c[k]].al<=t[i].al &&
  0<=t[c[k]].size<=big
}
pub open spec fn good(t:Seq<Node>,w:int,i:int)->bool {
  0<=i<t.len() && leaf::word(w) && alg(t[i].al) && t[i].size>=0 && match t[i].kind {
    Kind::Unit => t[i].size==0 && t[i].al==1,
    Kind::Scalar => leaf::scalar(t[i].size) && t[i].al==t[i].size,
    Kind::Pair => t[i].size==2*w && t[i].al==w,
    Kind::Product(c,s,e) => s.len()==c.len() && e.len()==c.len()+1 && e[0]==0 &&
      (forall|k:int| 0<=k<c.len() ==> #[trigger] field(t,i,c,s,e,k)) &&
      (t[i].al==1 || exists|k:int| 0<=k<c.len() && t[#[trigger] c[k]].al==t[i].al) &&
      pad(e[c.len() as int],t[i].al,t[i].size),
    Kind::Sum(c,big,rounded) => tag_bytes(c.len())<=t[i].al && big>=0 &&
      (forall|k:int| 0<=k<c.len() ==> #[trigger] arm(t,i,c,big,k)) &&
      (t[i].al==tag_bytes(c.len()) || exists|k:int| 0<=k<c.len() && t[#[trigger] c[k]].al==t[i].al) &&
      (big==0 || exists|k:int| 0<=k<c.len() && t[#[trigger] c[k]].size==big) &&
      pad(big,t[i].al,rounded) && t[i].size==t[i].al+rounded,
  }
}
pub open spec fn edge(t:Seq<Node>,i:int,k:int,j:int,d:int)->bool {
  0<=i<t.len() && match t[i].kind {
    Kind::Product(c,s,e) => 0<=k<c.len() && k<s.len() && j==c[k] && d==s[k],
    Kind::Sum(c,b,r) => 0<=k<c.len() && j==c[k] && d==t[i].al,
    _=>false,
  }
}
pub proof fn prefix(t:Seq<Node>,i:int,c:Seq<int>,s:Seq<int>,e:Seq<int>,k:int,h:int)
  requires 0<=k<=h<=c.len(),e.len()==c.len()+1,
    forall|j:int| 0<=j<c.len() ==> #[trigger] field(t,i,c,s,e,j),
  ensures e[k]<=e[h],
  decreases h-k,
{
  if k<h { prefix(t,i,c,s,e,k,h-1); assert(field(t,i,c,s,e,h-1)); }
}
pub proof fn aligned(p:int,a:int,d:int,b:int)
  requires alg(a),alg(b),b<=a,p%a==0,d%b==0,
  ensures (p+d)%b==0,
{
  use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod,lemma_fundamental_div_mod_converse};
  let q=p/a;let z=d/b;let k=a/b;
  lemma_fundamental_div_mod(p,a);lemma_fundamental_div_mod(d,b);lemma_fundamental_div_mod(a,b);
  assert(a%b==0) by {
    if a==1 {} else if a==2 { if b==1 {} else {} }
    else if a==4 {if b==1 {} else if b==2 {} else {}}
    else {if b==1 {} else if b==2 {} else if b==4 {} else {}}
  }
  assert(q*a==p && z*b==d && k*b==a);
  assert((q*k+z)*b==p+d) by(nonlinear_arith) requires q*a==p, z*b==d, k*b==a;
  lemma_fundamental_div_mod_converse(p+d,b,q*k+z,0);
}
pub proof fn child(t:Seq<Node>,w:int,i:int,p:int,k:int,j:int,d:int)
  requires good(t,w,i),edge(t,i,k,j,d),p%t[i].al==0,
  ensures 0<=j<i,0<=d, d+t[j].size<=t[i].size,(p+d)%t[j].al==0,
    t[i].kind is Sum ==> d>=match t[i].kind {Kind::Sum(c,_,_)=>tag_bytes(c.len()),_=>0},
{
  match t[i].kind {
    Kind::Product(c,s,e)=>{assert(field(t,i,c,s,e,k));prefix(t,i,c,s,e,k+1,c.len() as int);
      aligned(p,t[i].al,d,t[j].al);}
    Kind::Sum(c,b,r)=>{assert(arm(t,i,c,b,k));
      aligned(p,t[i].al,0,t[j].al);
      aligned(t[i].al,t[i].al,0,t[j].al);
      aligned(p,t[i].al,d,t[j].al);}
    _=>{},
  }
}
pub open spec fn node_at(t:Seq<Node>,w:int,id:Seq<int>,k:int)->bool {
  0<=k<id.len() && good(t,w,id[k])
}
pub open spec fn link_at(t:Seq<Node>,id:Seq<int>,base:Seq<int>,choice:Seq<int>,k:int)->bool {
  0<=k<choice.len() && k+1<id.len() && k+1<base.len() && edge(t,id[k],choice[k],id[k+1],base[k+1]-base[k])
}
pub open spec fn path(t:Seq<Node>,w:int,id:Seq<int>,base:Seq<int>,choice:Seq<int>)->bool {
  id.len()>0 && base.len()==id.len() && choice.len()+1==id.len() &&
   (forall|k:int| 0<=k<id.len() ==> #[trigger] node_at(t,w,id,k)) &&
   (forall|k:int| 0<=k<choice.len() ==> #[trigger] link_at(t,id,base,choice,k)) &&
   base[0]>=0 && good(t,w,id[0]) && base[0]%t[id[0]].al==0
}
pub proof fn visit(t:Seq<Node>,w:int,id:Seq<int>,base:Seq<int>,choice:Seq<int>,k:int)
  requires path(t,w,id,base,choice),0<=k<id.len(),
  ensures base[0]<=base[k],base[k]+t[id[k]].size<=base[0]+t[id[0]].size,
    base[k]%t[id[k]].al==0,id[k]+k<=id[0],
  decreases k,
{
  assert(node_at(t,w,id,k));
  if k>0 {
    visit(t,w,id,base,choice,k-1);assert(node_at(t,w,id,k-1));assert(link_at(t,id,base,choice,k-1));
    child(t,w,id[k-1],base[k-1],choice[k-1],id[k],base[k]-base[k-1]);
  }
}
pub enum Read {Scalar,Tag,Head,Tail}
pub open spec fn site(q:Node,w:int,r:Read,d:int,n:int)->bool {
  match (q.kind,r) {
    (Kind::Scalar,Read::Scalar) => d==0 && n==q.size,
    (Kind::Sum(c,b,r),Read::Tag) => d==0 && n==tag_bytes(c.len()),
    (Kind::Pair,Read::Head) => d==0 && n==w,
    (Kind::Pair,Read::Tail) => d==w && n==q.size-w,
    _=>false,
  }
}
pub proof fn read_on_path(m:Seq<u8>,t:Seq<Node>,w:int,id:Seq<int>,base:Seq<int>,choice:Seq<int>,
                          k:int,r:Read,d:int,n:int)
  requires path(t,w,id,base,choice),0<=k<id.len(),base[0]+t[id[0]].size<=m.len(),site(t[id[k]],w,r,d,n),
  ensures 1<=n<=8,base[0]<=base[k]+d,base[k]+d+n<=base[0]+t[id[0]].size,
    leaf::frame(m,base[k]+d,n),
{
  visit(t,w,id,base,choice,k);assert(node_at(t,w,id,k));
  match t[id[k]].kind {
    Kind::Sum(c,b,u)=>{assert(1<=tag_bytes(c.len())<=4);}
    _=>{},
  }
  leaf::window(m,base[k]+d,n);
}

// Non-vacuity: Product(Bool, Sum(Bool, Pair)) with the second arm selected.
// A concrete path to the pair's tail yields root bytes [12,16).
pub open spec fn example()->Seq<Node> {
  seq![Node{kind:Kind::Scalar,size:1,al:1},Node{kind:Kind::Pair,size:8,al:4},
      Node{kind:Kind::Sum(seq![0int,1int],8,8),size:12,al:4},
      Node{kind:Kind::Product(seq![0int,2int],seq![0int,4int],seq![0int,1int,16int]),size:16,al:4}]
}
pub proof fn example_path()
  ensures path(example(),4,seq![3int,2int,1int],seq![0int,4int,8int],seq![1int,1int]),
{
  let t=example();let c=seq![0int,1int];let f=seq![0int,2int];let s=seq![0int,4int];let e=seq![0int,1int,16int];
  assert(good(t,4,0));assert(good(t,4,1));
  assert forall|k:int| 0<=k<2 implies #[trigger] arm(t,2,c,8,k) by {if k==0 {} else {assert(k==1);}}
  assert(c[1]==1 && t[c[1]].al==4 && t[c[1]].size==8);
  assert(good(t,4,2));
  assert forall|k:int| 0<=k<2 implies #[trigger] field(t,3,f,s,e,k) by {if k==0 {} else {assert(k==1);}}
  assert(f[1]==2 && t[f[1]].al==4);assert(good(t,4,3));
  let ids=seq![3int,2int,1int];let b=seq![0int,4int,8int];let cs=seq![1int,1int];
  assert forall|k:int| 0<=k<ids.len() implies #[trigger] node_at(t,4,ids,k) by {if k==0 {} else if k==1 {} else {assert(k==2);}}
  assert forall|k:int| 0<=k<cs.len() implies #[trigger] link_at(t,ids,b,cs,k) by {if k==0 {} else {assert(k==1);}}
}
pub proof fn example_tail(m:Seq<u8>)
  requires m.len()>=16,
  ensures leaf::frame(m,12,4),
{
  example_path();
  read_on_path(m,example(),4,seq![3int,2int,1int],seq![0int,4int,8int],seq![1int,1int],2,Read::Tail,4,4);
}
} // verus!
