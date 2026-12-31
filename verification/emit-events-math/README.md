# Abstract direct and buffered emission events

A valid emission event has direct nonempty fragment groups or buffered tokens, not both with nonempty content. Direct groups append as contiguous parts in group order after the existing emitted prefix; buffered fragments append to the specified pending class. When both classes flush, cold precedes hot. Empty buffers are never emitted as files.

For every exact abstract token, its multiplicity in emitted parts plus pending cold and hot equals the input event-prefix multiplicity. Repeated tokens are retained, all parts nonempty, and final explicit boundary empties both buffers. Direct groups can intentionally overtake older same-class pending buffered fragments, so universal original input flatten order is *not* asserted.

Pinned Verus actual 16/0 and 16/5 exact intended failed postconditions, unrelated zero: direct overtaking denied, incorrect hot/cold order, removed duplicate, emitted empty file and nonempty final pending. Exact raw logs and source hashes are in receipt.

Pure conditional event mathematics, not proof of actual String byte counts, threshold decisions, source/event extraction, writer/IO/failure/cancellation, actual emitted artifacts or performance.
