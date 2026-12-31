# Independent typed SIMD reduction step

The previously verified any_true, all_true and bitmask source values connect to a projected typed `SimdFrame`. A valid vector operand and admitted opcode width are replaced by precisely `Int(Value::I32(result))`; the stack prefix/length, locals and Store are preserved and pc advances once. Empty, malformed vector, wrong scalar operand or invalid width is invalid. No actual generated/native execution, runtime frame/trap/fuel, or generalized compiler proof.

Pinned Verus 212/0 positive (209 earlier obligations rechecked, three observed additions), 212/6 strict false postconditions. The initial unmatched closing delimiter had no solver result, retained by digest; only one closing parenthesis corrected.
