//! Four false string-lift priority/remaining-budget claims.
mod w03_string_lift;
use w03_string_lift::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_range_failure_refunds_charge()
    ensures model(Seq::empty(),0,1,true,2,5).1==5,
{ assert(model(Seq::empty(),0,1,true,2,5).0==Stage::RangeOob); }
proof fn incorrect_short_budget_checks_range_first()
    ensures model(Seq::empty(),0,1,true,2,3).0==Stage::RangeOob,
{ assert(model(Seq::empty(),0,1,true,2,3).1==3); }
proof fn incorrect_wide_size_overflow_reports_charge()
    ensures model(Seq::empty(),0,usize::MAX,true,2,0).0==Stage::ChargeLimit,
{ assert(usize::MAX>0); }
proof fn incorrect_bad_utf16_refunds_charge()
    ensures model(seq![0u8,0xd8u8],0,1,true,2,5).1==5,
{
    let s=seq![0u8,0xd8u8]; utf::truncated(s);
    assert(utf::unit::high(utf::word(s,0).unwrap()));
    assert(model(s,0,1,true,2,5).0==Stage::BadText);
}
} // verus!
