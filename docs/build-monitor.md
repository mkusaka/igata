# Recipe source drift

The **Recipe source drift** workflow runs on Tuesdays at 04:23 UTC and on manual dispatch against `main`. Look in the Actions job summary for the pinned revision and observed default-branch commit of each recipe using a public GitHub source. A different commit can represent ordinary development, a different release line or a rewritten branch. The monitor does not determine ancestry, release freshness or vulnerability status.

One GitHub-hosted Ubuntu job checks out the repository with read-only contents permission and credential persistence disabled. No repository secrets are required. The script reads TOML without evaluating build commands. It sends one anonymous SHA request per distinct supported GitHub repository, with a 12-second timeout and redirects disabled. Local recipes are skipped, including those with checksum-only source tables. A Git revision must be a TOML string. No external project is checked out, built or executed. Neither recipes nor lock files change.

## Run locally

Use Python 3.11 or newer. No packages are required.

```sh
python3 scripts/test_upstream.py
python3 scripts/upstream.py --fixture tests/fixtures/upstream.json
python3 scripts/upstream.py
```

The first two commands work offline. The fixture maps `owner/repository` names to synthetic or recorded SHA values. Omitted repositories produce an unavailable row. Fixture mode labels the report and never attempts a live lookup. The scheduled report always uses live data.

A differing commit is informational and does not fail CI. Unavailable rows can mean a timeout, rate limit, inaccessible repository or malformed response. Retry later before drawing conclusions. Unsupported URLs, invalid revisions and malformed manifests receive separate labels. Script or test failures still fail the job.

When considering a change, inspect upstream history and release notes, review any source or toolchain differences, update the exact revision deliberately and run the [recipe build and tests](build.md). Review regenerated locks, artifact digests and benchmark results before accepting the change.
