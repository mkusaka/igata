# Resolved typed-ref mixed SIMD extending loads

All six extending vector loads consume exactly one correctly typed memory32/64
address and read eight bytes. This proof composes the already verified SIMD
extending-load mathematics and the already verified resolved mixed-reference
frame. Their nested source types are distinct: a canonical source frame maps
the exact selected memory byte sequence to memory zero with the same raw
typed address, offset and PC. Both decoders agree on the admissible input and
effective address. The mathematical load and lane theorem are re-used unchanged.

On success the original top address is replaced by one valid vector; the
full original Store, heap, locals, opaque reference and raw float prefix are
unchanged, stack depth is unchanged, and PC advances once. OOB is the exact
eight-byte range trap and retains that original Store and heap; width/type/
selector or operand mismatch is Invalid in the resolved model.

A concrete admitted 64KiB selected memory (index 1) with decoy memory (index 0),
a resolved nullable reference and a raw float prefix distinguishes the last
eight byte boundary from a full sixteen-byte load. At address 65528 the first
selected byte 0x80 gives signed lane 0xff80 versus unsigned lane 0x80; the
full load traps. At 65529 the extending load traps. The ten explicit false
contracts exercise bounds, sign/zero, memory identity, PC, reference/float
prefix, full Store, trap and invalid boundaries.

Pinned Verus: 427/0 positive, 427/10 strict named postconditions. The two
imported module roots account for 202+218 rechecked obligations (not 420
unique new results); seven additional obligations observed. Initial 425/1
witness proof failure and exact proof-hint correction retained.

This is independent resolved source mathematics only. No actual compiler
validation/lowering, native representation or Instance/allocator/GC, resource
metering or whole runtime refinement is claimed. No ordinary Cargo dependency.
