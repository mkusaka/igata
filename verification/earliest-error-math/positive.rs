use vstd::prelude::*;
verus! {
pub type Error=(int,int); // zero-based ordinal, exact diagnostic token
pub type Row=(int,Option<int>);

pub open spec fn candidate(row:Row)->Option<Error> {
    match row.1 { Some(v)=>Some((row.0,v)), None=>None }
}
pub open spec fn ref_candidate(refs:Seq<Option<int>>,i:int)->Option<Error> {
    candidate((i,refs[i]))
}
pub open spec fn le(a:Option<Error>,b:Option<Error>)->bool {
    match (a,b) {
        (_,None)=>true,
        (None,Some(_))=>false,
        (Some(x),Some(y))=>x.0<=y.0,
    }
}
pub open spec fn min_select(a:Option<Error>,b:Option<Error>)->Option<Error> {
    if le(a,b) { a } else { b }
}
pub proof fn lemma_trans(a:Option<Error>,b:Option<Error>,c:Option<Error>)
    requires le(a,b),le(b,c)
    ensures le(a,c)
{
}
pub proof fn lemma_min(a:Option<Error>,b:Option<Error>)
    ensures le(min_select(a,b),a),le(min_select(a,b),b),
            min_select(a,b)==a || min_select(a,b)==b
{
}
pub open spec fn row_valid(refs:Seq<Option<int>>,row:Row)->bool {
    0<=row.0<refs.len() && row.1==refs[row.0]
}
pub open spec fn has_ordinal(rows:Seq<Row>,o:int,j:int)->bool {
    0<=j<rows.len() && rows[j].0==o
}
pub open spec fn covered(rows:Seq<Row>,o:int)->bool {
    exists|j:int| #[trigger] has_ordinal(rows,o,j)
}
pub open spec fn valid(refs:Seq<Option<int>>,rows:Seq<Row>)->bool {
    (forall|j:int| 0<=j<rows.len() ==> #[trigger] row_valid(refs,rows[j])) &&
    (forall|o:int| 0<=o<refs.len() ==> #[trigger] covered(rows,o)) &&
    (forall|o:int,j:int,k:int| #![trigger has_ordinal(rows,o,j),has_ordinal(rows,o,k)]
         has_ordinal(rows,o,j)&&has_ordinal(rows,o,k) ==> j==k)
}
pub open spec fn arrival_min(rows:Seq<Row>,n:nat)->Option<Error>
    decreases n
{
    if n==0 { None }
    else { min_select(arrival_min(rows,(n-1) as nat),candidate(rows[(n-1) as int])) }
}
pub open spec fn witness_row(rows:Seq<Row>,n:nat,best:Option<Error>,j:int)->bool {
    0<=j<n && candidate(rows[j])==best
}
pub open spec fn bound_row(rows:Seq<Row>,best:Option<Error>,j:int)->bool {
    le(best,candidate(rows[j]))
}
pub proof fn lemma_arrival_min(rows:Seq<Row>,n:nat)
    requires n<=rows.len()
    ensures arrival_min(rows,n).is_none() || exists|j:int| #[trigger] witness_row(rows,n,arrival_min(rows,n),j),
            forall|j:int| 0<=j<n ==> #[trigger] bound_row(rows,arrival_min(rows,n),j)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_arrival_min(rows,p);
        let a=arrival_min(rows,p);
        let b=candidate(rows[p as int]);
        let best=arrival_min(rows,n);
        lemma_min(a,b);
        if best.is_some() {
            if best==b {
                assert(witness_row(rows,n,best,p as int));
            } else {
                assert(best==a && a.is_some());
                let j=choose|j:int| #[trigger] witness_row(rows,p,a,j);
                assert(witness_row(rows,n,best,j));
            }
        }
        assert forall|j:int| 0<=j<n implies #[trigger] bound_row(rows,best,j) by {
            if j==p as int { assert(le(best,b)); }
            else {
                assert(bound_row(rows,a,j));
                lemma_trans(best,a,candidate(rows[j]));
            }
        }
    }
}
pub open spec fn reference_first(refs:Seq<Option<int>>,n:nat)->Option<Error>
    decreases n
{
    if n==0 { None }
    else {
        let prior=reference_first(refs,(n-1) as nat);
        if prior.is_some() { prior } else { ref_candidate(refs,(n-1) as int) }
    }
}
pub open spec fn exact_reference_error(refs:Seq<Option<int>>,n:nat,best:Option<Error>)->bool {
    match best {
        None=>true,
        Some(x)=>0<=x.0<n && ref_candidate(refs,x.0)==best,
    }
}
pub open spec fn bound_ref(refs:Seq<Option<int>>,best:Option<Error>,i:int)->bool {
    le(best,ref_candidate(refs,i))
}
pub proof fn lemma_reference_first(refs:Seq<Option<int>>,n:nat)
    requires n<=refs.len()
    ensures exact_reference_error(refs,n,reference_first(refs,n)),
            forall|i:int| 0<=i<n ==> #[trigger] bound_ref(refs,reference_first(refs,n),i)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_reference_first(refs,p);
        let a=reference_first(refs,p);
        let b=ref_candidate(refs,p as int);
        let best=reference_first(refs,n);
        if a.is_some() {
            assert(a.unwrap().0<p);
            assert(le(a,b));
            assert(best==a);
        } else {
            assert(best==b);
        }
        assert(best==min_select(a,b));
        lemma_min(a,b);
        assert(exact_reference_error(refs,n,best));
        assert forall|i:int| 0<=i<n implies #[trigger] bound_ref(refs,best,i) by {
            if i==p as int { assert(le(best,b)); }
            else {
                assert(bound_ref(refs,a,i));
                lemma_trans(best,a,ref_candidate(refs,i));
            }
        }
    }
}
pub proof fn lemma_same_exact_minimum(refs:Seq<Option<int>>,a:Option<Error>,b:Option<Error>)
    requires exact_reference_error(refs,refs.len(),a),exact_reference_error(refs,refs.len(),b),le(a,b),le(b,a)
    ensures a==b
{
    if a.is_some() {
        assert(b.is_some());
        assert(a.unwrap().0==b.unwrap().0);
    } else { assert(b.is_none()); }
}
pub proof fn lemma_arrival_independent(refs:Seq<Option<int>>,rows:Seq<Row>)
    requires valid(refs,rows)
    ensures arrival_min(rows,rows.len())==reference_first(refs,refs.len())
{
    let a=arrival_min(rows,rows.len());
    let b=reference_first(refs,refs.len());
    lemma_arrival_min(rows,rows.len());
    lemma_reference_first(refs,refs.len());
    if a.is_some() {
        let j=choose|j:int| #[trigger] witness_row(rows,rows.len(),a,j);
        assert(row_valid(refs,rows[j]));
        assert(a==ref_candidate(refs,rows[j].0));
        assert(exact_reference_error(refs,refs.len(),a));
        assert(bound_ref(refs,b,rows[j].0));
    }
    if b.is_some() {
        let o=b.unwrap().0;
        assert(covered(rows,o));
        let j=choose|j:int| #[trigger] has_ordinal(rows,o,j);
        assert(row_valid(refs,rows[j]));
        assert(candidate(rows[j])==b);
        assert(bound_row(rows,a,j));
    }
    lemma_same_exact_minimum(refs,a,b);
}
pub proof fn lemma_all_success(refs:Seq<Option<int>>,rows:Seq<Row>)
    requires valid(refs,rows), forall|i:int| 0<=i<refs.len() ==> #[trigger] refs[i]==None::<int>
    ensures arrival_min(rows,rows.len()).is_none()
{
    lemma_arrival_independent(refs,rows);
    lemma_reference_first(refs,refs.len());
    let a=reference_first(refs,refs.len());
    if a.is_some() {
        assert(refs[a.unwrap().0]==None::<int>);
        assert(ref_candidate(refs,a.unwrap().0)==None::<Error>);
    }
}
pub proof fn lemma_duplicate_invalid(refs:Seq<Option<int>>,rows:Seq<Row>,o:int,j:int,k:int)
    requires has_ordinal(rows,o,j),has_ordinal(rows,o,k),j!=k
    ensures !valid(refs,rows)
{
    if valid(refs,rows){ assert(j==k); }
}
pub proof fn lemma_missing_invalid(refs:Seq<Option<int>>,rows:Seq<Row>,o:int)
    requires 0<=o<refs.len(),forall|j:int| !#[trigger] has_ordinal(rows,o,j)
    ensures !valid(refs,rows)
{
    if valid(refs,rows){
        assert(covered(rows,o));
        let j=choose|j:int| #[trigger] has_ordinal(rows,o,j);
        assert(has_ordinal(rows,o,j));
    }
}
pub proof fn lemma_wrong_token_invalid(refs:Seq<Option<int>>,rows:Seq<Row>,j:int)
    requires 0<=j<rows.len(),0<=rows[j].0<refs.len(),rows[j].1!=refs[rows[j].0]
    ensures !valid(refs,rows)
{
    if valid(refs,rows){ assert(row_valid(refs,rows[j])); }
}
pub open spec fn witness_refs()->Seq<Option<int>> {
    seq![Some(7int),None::<int>,Some(99int),Some(42int)]
}
pub open spec fn witness_arrivals()->Seq<Row> {
    seq![(2int,Some(99int)),(3int,Some(42int)),(1int,None::<int>),(0int,Some(7int))]
}
pub proof fn lemma_nonvacuous()
    ensures valid(witness_refs(),witness_arrivals()),
            arrival_min(witness_arrivals(),4)==Some((0int,7int)),
            reference_first(witness_refs(),4)==Some((0int,7int))
{
    let r=witness_refs();let rows=witness_arrivals();
    assert forall|j:int| 0<=j<rows.len() implies #[trigger] row_valid(r,rows[j]) by {
        if j==0 { assert(rows[j].0==2); }
        else if j==1 { assert(rows[j].0==3); }
        else if j==2 { assert(rows[j].0==1); }
        else { assert(j==3); assert(rows[j].0==0); }
    }
    assert forall|o:int| 0<=o<r.len() implies #[trigger] covered(rows,o) by {
        if o==0 { assert(has_ordinal(rows,o,3)); }
        else if o==1 { assert(has_ordinal(rows,o,2)); }
        else if o==2 { assert(has_ordinal(rows,o,0)); }
        else { assert(o==3); assert(has_ordinal(rows,o,1)); }
    }
    assert forall|o:int,j:int,k:int| #![trigger has_ordinal(rows,o,j),has_ordinal(rows,o,k)]
         has_ordinal(rows,o,j)&&has_ordinal(rows,o,k) implies j==k by {
        if j==0 { assert(o==2); assert(k==0); }
        else if j==1 { assert(o==3); assert(k==1); }
        else if j==2 { assert(o==1); assert(k==2); }
        else { assert(j==3); assert(o==0); assert(k==3); }
    }
    assert(valid(r,rows));
    lemma_arrival_independent(r,rows);
    reveal_with_fuel(reference_first,5);
    assert(reference_first(r,4)==Some((0int,7int)));
}
} // verus
