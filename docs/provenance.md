# Attesting the locked WAT fixture

[Attest locked WAT fixture](../.github/workflows/provenance.yml) is a manual workflow restricted to the main branch. Dispatching it creates a seven-day Actions artifact and two GitHub artifact attestations. It does not publish a crate, push to a registry or create a release.

The build runs the locked `recipes/wat` tests on a GitHub-hosted Ubuntu runner with read-only repository access. It checks the compiled Wasm SHA-256 against both the checked-in recipe lock and the CycloneDX inventory. Only `guest.wasm`, `igata.lock` and `bom.cdx.json` cross the job boundary.

A separate GitHub-hosted job downloads those files without checking out or executing project code. Only this job can mint an OIDC token and write attestations. It signs build provenance and the CycloneDX predicate for the same Wasm subject. The inventory covers this fixture and its Wasm digest. It does not enumerate every build tool or certify that the guest is safe.

After downloading the artifact, verify provenance with the [GitHub CLI](https://cli.github.com/manual/gh_attestation_verify).

```sh
gh attestation verify guest.wasm --repo mkusaka/igata --signer-workflow mkusaka/igata/.github/workflows/provenance.yml
```

Inspect the source revision and workflow identity in the verification output before relying on the artifact. The input lock constrains the example guest. Runner images and the stable compiler channel may change independently.
