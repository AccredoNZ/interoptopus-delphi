# Release the Delphi crates

The Delphi crates are version 0.1.0 and depend on published Interoptopus 0.16.6.

## Review

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo doc --workspace --no-deps --locked
```

Run the [Win32 and Win64 acceptance proofs](../proof/README.md) and the [zlib example](../examples/zlib-rs-delphi/README.md) on both architectures.

Build and verify all three archives together. Cargo supplies a temporary registry for the unpublished sibling packages:

```powershell
cargo package -p interoptopus_delphi_macros -p interoptopus_delphi_types -p interoptopus_delphi --locked
```

Review the package contents and normalized manifests. Upstream dependencies must resolve from crates.io; no upstream source is vendored or patched. All packages include their MIT license.

## Publish after approval

Publish in dependency order:

```powershell
cargo publish -p interoptopus_delphi_macros --locked
cargo publish -p interoptopus_delphi_types --locked
cargo publish -p interoptopus_delphi --locked
```

Wait for each package to become available in the registry before publishing its dependent. The types crate depends on the macros crate; the backend uses the types crate in its tests. Before initial publication, a registry-only dry run of a dependent cannot resolve an unpublished sibling. Verify those packages against the staged sibling packages without changing the release manifests.

After publication, check all three docs.rs builds, remove the first-release notice from the root README, and submit the reviewed upstream README and website patch. Do not submit links to unpublished packages as if they were available.
