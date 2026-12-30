# Regenerating a crate

Igata accepts an empty output directory or a crate with its own versioned `.igata-generated` marker. A different marker, a nonempty unmarked directory or a symbolic link at a destination component causes generation to fail. Use resolved directory paths. On macOS the two standard temporary directory aliases are permitted as ancestors only after checking the system owner, exact link destination and resolved directories. The runner resolves the temporary root before creating its own private directory. Files unrelated to the emitted file set remain untouched, including custom tests and entry points. Old fragments from an earlier split configuration are left on disk deliberately. Only fragments referenced by the current crate participate in compilation. Generate into a fresh directory before packaging if stale fragments would be undesirable.

## Publication

1. Create an exclusive `.igata-writing` directory under the output root. A competing generation fails while it exists.
2. Compare emitted bytes in 16 KiB blocks, skipping identical files so Cargo can preserve build caches. Changed files are staged as soon as each chunk is emitted. The previous version is backed up using a hard link or a copy on filesystems without hard-link support.
3. Finish validation, lowering and manifest generation before replacing any output. Check paths again and create nested crate directories.
4. Rename changed files into place. On a publication error, reverse completed renames using backups and remove only files added by that operation. A failed rollback leaves staging files for manual recovery.

The stage uses the same filesystem as the output root. This avoids retaining the entire emitted source tree in memory. Peak extra disk space includes changed files and any backups that needed copies. The compiler writes ordinary function parts incrementally through a bounded buffer in the staging directory. It flushes each part before comparing it with the existing file and discards identical staged copies. Unchanged regeneration still performs validation, lowering, staging writes and comparisons. A full staging filesystem can cause it to fail before publication. Measure both first generation and regeneration with [the performance matrix](performance.md).

Each replacement is atomic on a typical local filesystem. Multiple file replacements are not a single atomic transaction. Readers must wait for the compiler to finish. Avoid sharing the output with untrusted writers. Path checks cannot prevent a separate process from changing directories between checks and filesystem operations. An abrupt process or machine failure can leave a partial commit and a staging directory. Confirm no writer is active and inspect the contents before manually recovering or generating into a new directory.

## Peak memory on the pinned Lua module

On Linux x86-64, a prototype based on `58606565` compared the original
in-memory buffers with staging writes. Both release compilers used
Rust 1.101.0 with LTO disabled. Each row covers nine pairs of full-module
translations into fresh directories, alternating which build ran first.
Peak RSS is the median from a small C launcher using `wait4`. The time
ratio is the median of staged time divided by original time within each
pair. One-minute load averages ranged from 3.68 to 4.55.

| Translator workers | Original peak KiB | Staged peak KiB | Staged RSS / Wasm | Time ratio |
|---|---:|---:|---:|---:|
| Default | 15,044 | 13,684 | 26.95× | 0.982 |
| Four | 12,956 | 11,612 | 22.87× | 0.889 |
| One | 10,752 | 9,000 | 17.72× | 1.062 |

Only the single-worker run met the initial 20× memory ceiling for Lua.
It took 6.2% longer in the paired comparison. Across 78 translations,
including three default-worker pairs each for MicroPython, QuickJS,
Graphviz and SQLite, output paths and file contents matched for every
build of the same input.

## Verification

`cargo test --test output` exercises late validation failure after the first split chunk, an invalid profile, a competing writer, symlink rejection on Unix, unrelated content, preserved modification times and hard-linked files. Library unit tests cover rollback across nested crates, identical streamed parts and rejection of an incomplete staged part.
