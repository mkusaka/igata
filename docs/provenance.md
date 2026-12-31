# Attesting the locked WAT fixture

[Attest locked WAT fixture](../.github/workflows/provenance.yml) is a manual workflow restricted to the main branch. Dispatching it creates a seven-day Actions artifact and two GitHub artifact attestations. It does not publish a crate, push to a registry or create a release.

The build runs the locked `recipes/wat` tests on a GitHub-hosted Ubuntu runner with read-only repository access. It checks the compiled Wasm SHA-256 against both the checked-in recipe lock and the CycloneDX inventory. Only `guest.wasm`, `igata.lock` and `bom.cdx.json` cross the job boundary.

A separate GitHub-hosted job downloads those files without checking out or executing project code. Only this job can mint an OIDC token and write attestations. It signs build provenance and the CycloneDX predicate for the same Wasm subject. The inventory covers this fixture and its Wasm digest. It does not enumerate every build tool or certify that the guest is safe.

After downloading the artifact, verify provenance with the [GitHub CLI](https://cli.github.com/manual/gh_attestation_verify).

```sh
gh attestation verify guest.wasm --repo mkusaka/igata --signer-workflow mkusaka/igata/.github/workflows/provenance.yml
```

Inspect the source revision and workflow identity in the verification output before relying on the artifact. The input lock constrains the example guest. Runner images and the stable compiler channel may change independently.

## Local fixture evidence

Two [fresh offline current-source actual locked WAT replays](recipe-evidence/wat-provenance-local.json) passed native GCD (4,096 pairs each), ordinary Cargo package verification, exact Wasm/API/recipe and Cargo lock identity, MIT notice and minimal CycloneDX subject. The complete 16-member package bytes were identical, SHA-256 bd11a9c80fe7a75680e73f105f902e25dd0ac30311c5fbb64e644b37ad74883f. The changed owned input was refused with its prior generated tree/package unchanged; altered SBOM/subject digest checks were refused. This tests the inputs and mechanism, not an issued signature or verification of a signed attestation. The manual GitHub workflow has not been dispatched for actual attestation here.
