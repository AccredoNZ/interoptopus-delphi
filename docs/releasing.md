# Release the Delphi crates

The backend is version 0.1.2. Its supporting types and macros remain at 0.1.1. They depend on published Interoptopus 0.16.7.

## Review

```console
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo doc --workspace --no-deps --locked
```

Run the [Win32 and Win64 acceptance proofs](../proof/README.md) and the [zlib example](../examples/zlib-rs-delphi/README.md) on both architectures.

Build and verify the backend archive against its published dependencies:

```console
cargo package -p interoptopus_delphi --locked
```

Review the package contents and normalized manifests. Upstream dependencies must resolve from crates.io; no upstream source is vendored or patched. All packages include their MIT license.

## Publish after approval

Publish the backend:

```console
cargo publish -p interoptopus_delphi --locked
```

When supporting crates change, publish their new versions before dependent crates. Existing published versions can be reused.

After publication, check docs.rs and submit the reviewed upstream website patch. Do not submit links to unpublished packages as if they were available.
