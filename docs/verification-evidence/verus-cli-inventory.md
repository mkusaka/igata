# Pinned Verus command-line surface (F06)

This is a source inventory, not an experiment or proof count. The [pinned CLI declaration](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/rust_verify/src/config.rs#L329-L493) is 35,562 bytes (Git blob `8dacd4590d22c5f6df454b5aadfe7c20c0f7c739`, SHA-256 `2581e757823b6f257bbac341bbc5a093a57168a57df9459df2e469df1314d7b9`). It complements the [guide and Rust support matrix](verus-capability-inventory.md); it does not enumerate every verifier attribute, standard-library item, compiler flag, or downstream combination.

| Status | Declared fields (long options without the leading `--`, except `-V`) |
| --- | --- |
| Explicitly observed (7) | version, export, import, no-cheating, multiple-errors, compile, num-threads |
| Incompatible with no-cheating upstream (11) | verify-root, verify-module, verify-only-module, verify-function, no-lifetime, no-trait-conflicts, no-erasure-check, no-check-drops, is-vstd, is-core, is-stdlib-outside-of-core |
| Not proof evidence in their own right (3) | no-verify, build-sst, no-auto-recommends-check |
| Outside current vstd-importing approach or deprecated (2) | no-vstd, no-external-by-default |
| Not explicitly attested in the selected receipts (17) | time, time-expanded, output-json, rlimit, smt-option, expand-errors, log-dir, log-all, log, triggers, triggers-mode, profile, profile-all, trace, no-report-long-running, record, -V |

The 40 fields are 39 long options and one short experimental selector. Recorded witness examples are the [chain verifier](../../verification/verify_chain.py) and its [35/0, two 34/1 receipt](../../verification/chain_no_cheating_evidence.json), the [LE helper](../../verification/w03_number_evidence.json), its [compiler/export and source-free import](../../verification/w03_number_sidecar_evidence.json), and the [temporal proof receipt](../../verification/tla/wait_notify_rank_evidence.json). The last row means “not explicitly requested in these witnesses,” not “never used anywhere.” An implicit default, runtime warning or elapsed time is not an explicit flag. Rust compiler arguments such as `--crate-type`, `--crate-name`, `--extern`, `-L` and `-o` belong to a different layer.

Nested option tables in the same source define 14 logging selectors (lines 71–89), five trigger modes (96–111), twelve experimental keys (113–153), and three Cargo bridge values (582–616). They are not 34 more top-level options or successful proofs. The upstream incompatibility checks are at lines 904–929: in addition to the eleven long options they reject two experimental keys. More detailed axiom-usage reporting could help explain dependencies; the experimental public-API safety check is not a substitute for runtime refinement. Neither was run for this inventory. Ordinary Cargo was not changed.
