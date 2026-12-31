use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
verus! {
proof fn wrong_none_collapses_empty()
    ensures decode((3nat,1nat,None,Seq::<nat>::empty()),encode((3nat,seq![7u8],Some(Seq::<u8>::empty()),Seq::<Bytes>::empty())))==Some((3nat,seq![7u8],Some(Seq::<u8>::empty()),Seq::<Bytes>::empty()))
{}
proof fn wrong_drop_empty_group()
    ensures decode((4nat,1nat,Some(0nat),seq![1nat]),encode(sample_payload()))==Some(sample_payload())
{}
proof fn wrong_field_length_same_total()
    ensures decode((3nat,2nat,Some(0nat),Seq::<nat>::empty()),encode(two_fields()))==Some(two_fields())
{}
proof fn wrong_truncated_file()
    ensures decode(shape(two_fields()),seq![7u8])==Some(two_fields())
{}
proof fn wrong_overlapping_offset()
    ensures recover(seq![99u8]+encode(two_fields()),(0nat,0nat,0nat,shape(two_fields()),2nat))==Some(two_fields())
{}
proof fn wrong_gapped_offset()
    ensures recover(seq![99u8]+encode(two_fields()),(0nat,0nat,2nat,shape(two_fields()),2nat))==Some(two_fields())
{}
proof fn wrong_duplicate_ordinal()
    ensures selection_ok(seq![(0nat,0nat,0nat,shape(two_fields()),2nat),(1nat,0nat,2nat,shape(two_fields()),2nat)],seq![0int,0int])
{}
proof fn wrong_reordered_ordinal()
    ensures selection_ok(seq![(0nat,0nat,0nat,shape(two_fields()),2nat),(1nat,0nat,2nat,shape(two_fields()),2nat)],seq![1int,0int])
{}
proof fn wrong_spool_masks_lower()
    ensures select_error(seq![None,Some(seq![9u8])],seq![Some(seq![3u8]),None])==Some((false,(0nat,seq![3u8])))
{}
}
