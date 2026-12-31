# Independent typed SIMD integer unary and average projection

The earlier independent abs/neg/popcnt and rounded unsigned average values connect to a typed `SimdFrame`. Unary consumes one valid vector, average two ordered vectors. Valid output replaces those consumed arguments by one valid vector, advances pc once and preserves stack prefix, locals and Store. Invalid input type/shape or inadmissible operator width is Invalid. No actual native/emitted frame, fuel, trap or whole compiler proof.

Pinned Verus 213/0 positive (208 earlier obligations rechecked, five observed additions), 213/6 exact intended false contracts, no other errors.
