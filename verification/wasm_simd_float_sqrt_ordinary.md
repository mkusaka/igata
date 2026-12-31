# Exact ordinary SIMD sqrt lane uniqueness control

The previously verified independent SIMD sqrt lane model proves ordinary non-NaN lane equality for all valid inputs. The original transparent deliberately false negative reached rlimit and was not accepted. This separate cut proves opaque premise and result predicates precisely equal to the unchanged original ordinary non-NaN admissibility and lane-bit equality. It reveals the definitions to call the existing full theorem, proves an admitted output witness, and proves concrete non-vacuity for a zero-vector lane.

Actual Verus **414 verified, 0 errors, exit 0** (409 previous SIMD sqrt obligations rechecked, five new), strict negative **414 verified, one intended false postcondition, exit 1**, no unrelated errors. Together with the independently replayed four basic controls, five intended logical negative properties now have accepted controls; the original resource-limited run remains unaccepted historical evidence.

This proves the same independent source lane logic, neither native/generated SIMD nor full whole-vector unary/whole-runtime/compiler refinement. No ordinary Cargo/runtime changes. Registry min414 positive/one intended negative.
