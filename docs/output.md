# Regenerating a crate

Igata accepts an empty output directory or a crate with its own versioned `.igata-generated` marker. A different marker, a nonempty unmarked directory or a symbolic link at a destination component causes generation to fail. Use resolved directory paths. On macOS the two standard temporary directory aliases are permitted as ancestors only after checking the system owner, exact link destination and resolved directories. The runner resolves the temporary root before creating its own private directory. Files unrelated to the emitted file set remain untouched, including custom tests and entry points. Old fragments from an earlier split configuration are left on disk deliberately. Only fragments referenced by the current crate participate in compilation. Generate into a fresh directory before packaging if stale fragments would be undesirable.

## Publication

1. Create an exclusive `.igata-writing` directory under the output root. A competing generation fails while it exists.
2. Compare emitted bytes in 16 KiB blocks, skipping identical files so Cargo can preserve build caches. Changed files are staged as soon as each chunk is emitted. The previous version is backed up using a hard link or a copy on filesystems without hard-link support.
3. Finish validation, lowering and manifest generation before replacing any output. Check paths again and create nested crate directories.
4. Rename changed files into place. On a publication error, reverse completed renames using backups and remove only files added by that operation. A failed rollback leaves staging files for manual recovery.

The stage uses the same filesystem as the output root. This avoids retaining the entire emitted source tree in memory. Peak extra disk space includes changed files and any backups that needed copies. The unchanged path still performs validation, lowering and comparisons. Measure both first generation and regeneration with [the performance matrix](performance.md).

Each replacement is atomic on a typical local filesystem. Multiple file replacements are not a single atomic transaction. Readers must wait for the compiler to finish. Avoid sharing the output with untrusted writers. Path checks cannot prevent a separate process from changing directories between checks and filesystem operations. An abrupt process or machine failure can leave a partial commit and a staging directory. Confirm no writer is active and inspect the contents before manually recovering or generating into a new directory.

## Verification

`cargo test --test output` exercises late validation failure after the first split chunk, an invalid profile, a competing writer, symlink rejection on Unix, unrelated content, preserved modification times and hard-linked files. The library unit test also removes a staged file before publication to exercise rollback across nested crates.
