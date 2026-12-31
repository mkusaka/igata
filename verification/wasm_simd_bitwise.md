# Independent standard v128 bitwise values

All standard v128 not, and, or, xor and andnot results are exact at every byte index of their valid 16-byte inputs. Not is an involution, andnot composes and with the second input's complement, self-and/or is unchanged, self-xor/andnot is zero, and De Morgan holds for vectors. No emitted/native code, frame/fuel, or complete compiler proof.

Pinned Verus 190/0 positive (182 earlier obligations rechecked, eight observed additions), 191/6 strict intended false postconditions. The negative andnot fixture contains one additional verified concrete bit-vector obligation, not an extra rejected obligation.
