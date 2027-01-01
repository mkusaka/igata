# F06 supplementary Verus-TLA API and application scope

Source-only public inventory at the existing official [Verus-TLA pin ff97d67](https://github.com/anvil-verifier/verus-tla/tree/ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8) (package 0.1.2) and Igata public ledger `69e5a51771a0f514ec62baf9db2da21d39e879ef20884dbe7ff39273275a36f3`. This supplements the general capability and additional-methods audits; it does not repeat, rerun or enlarge their accepted proof results.

The official [README](https://github.com/anvil-verifier/verus-tla/blob/ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8/README.md) describes temporal definitions, proof rules and state machines. Its three examples (mutex, resource version, CAS loop) are not among the eight exact library-source/document identities in the existing [upstream 145/0 receipt](../../verification/tla/upstream_initial_evidence.json); there is no Igata example execution or native application proof implied. The five pinned public Rust files and README were independently read and rehashed to their existing identities:

| File | Bytes | SHA-256 | Lexically declared public functions |
|---|---:|---|---|
| `README.md` | 2,388 | `a6299a58c57265cbf3cfac95f839a1738ac1c0c093d2bc57a5414f06888fbc4f` | overview |
| `src/lib.rs` | 157 | `ed4787969ae22f38bb3574c521301f138d1fcf89843d17d4f0bdd4f400319763` | four public modules |
| `src/defs.rs` | 10,226 | `f38651f1bfa643cbd0a26a88b8c77bb058cdfed52791f80928f3bb767d18e874` | 33 spec |
| `src/action.rs` | 2,197 | `354860507cea3339e1b1411a225065ebbb45b9ee3f1202623a1fd902ea32b164` | 3 spec, 1 proof |
| `src/state_machine.rs` | 2,488 | `425082b856cfa164f8eb1206f97bddb779b17061c0cf8282bd70bf37e22fda83` | 3 spec |
| `src/rules.rs` | 145,654 | `89233b0f855cce72f90ed9ea2f97a54220c155c9904ef838fc99d2e4a9e7217a` | 2 spec, 96 proof |

The literal named `pub ... spec fn` / `pub ... proof fn` census, including methods, does not expand macros, private functions or implicit library facts. Its 41 spec and 97 proof declarations are not proof obligations, measured use by Igata, or an alternative count for the historical 145 verified units.

## Capability groups and Igata application status

| Upstream pinned capabilities | Public Igata evidence and limits |
|---|---|
| Executions, head/next/suffix, state/action lifting, temporal connectives, valid/entails, stable and temporal quantifiers | **Used within named abstract models:** worker/wait Init and Next, temporal invariants and monotonic actions. The general extent of the API used is not determined from receipts. |
| Safety rules: invariant induction (`init_invariant`), implication and strengthening, stable-state lemmas | **Scoped actual:** worker and distinguished waiter safety across admitted abstract transitions. Exact use of every auxiliary rule is unconfirmed. |
| Weak fairness, enabling, `wf1` / `wf1_variant`, leads-to and eventuality composition | **Scoped actual:** explicit generalized weak fairness and `wf1_variant` for notification/ready-to-return progress; rank proof has useful-service and ready-poll progress premises. Valid stalled traces separate unconditional claims. No native scheduling fairness or clock progress follows. |
| Strong/generalized strong fairness, hyperfairness, `can_enable`, `hf1`; action compose/repeat/star; dynamic finite-domain, lattice, well-founded and iterative ESR lemmas | **Specific Igata use unconfirmed:** listed upstream declarations and rules exist; not all are shown in the public application receipts. A named rank theorem does not establish which other upstream rank/ESR rules were used. |
| Generic `Action`, `StateMachine`, `NetworkStateMachine` preconditions/transitions/results | **Direct API use unconfirmed** from public application status. No network authority or native concurrent implementation is established by an abstract state-machine type. |
| Stutter and refinement boundary | **Partial application, not an unavailable-feature claim:** admitted worker/wait models explicitly allow stuttering and demonstrate no unconditional progress; two Reply field fragments have historical conditional projection proofs. No general stuttering-invariance, complete native refinement or TLA+ model-checker/TLC run is established here. |

The named application evidence remains in [worker](../../verification/tla/worker_protocol.md), [Reply](../../verification/tla/worker_reply.md), [wait](../../verification/tla/wait_protocol.md) and the [public rank-proof status](../execution-status.md#formal-verification-acceptance); historical counts must not be added across shared upstream or base proofs. The still-unproved native mutex/Condvar/Waker and atomic visibility, all-waiter identities/interleavings, real clock/host/scheduler progress, multi-request/async resource behavior and complete implementation refinement remain separate. Do not infer a native guarantee from model fairness or start a different scope to bypass a held one.

No Igata private model source, held material, example verification, new model, solver run, ordinary execution, dependency or workflow is supplied by this census. No new proof credit or activation follows.
