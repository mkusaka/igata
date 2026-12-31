# Independent float width unary relation projected step

Instantiate the verified f64x2.promote_low_f32x4 and f32x4.demote_f64x2_zero source values into the generic `UnaryRelationFrame<S>`. Valid vector, total witness, all allowed ordinary outcomes accepted, unique and wrong proposed values rejected under the existing deterministic/non-NaN consumed input cut. Different admitted results produce distinct Next states. Ordered source operand and exact result, pc/prefix/locals/arbitrary Store preservation; invalid shape distinct from rejected choice. Upper-source independence and high-output zeros come from the imported value proof. No actual emitted/native/mixed scalar frame, runtime choices/fuel/trap, or full compiler proof.

Pinned Verus 465/0 positive (454 width and five generic unary prior obligations rechecked, six observed additions), 465/6 strict intended false postconditions without warnings.
