# Upstream Interoptopus macro reproducers

Both cases use only published Interoptopus 0.16.6. Run from the repository root.

The control passes:

```powershell
cargo clippy --manifest-path tests/fixtures/upstream-safety-docs/Cargo.toml --lib -- -D clippy::missing_safety_doc
```

The Safety-doc case fails with `clippy::missing_safety_doc`:

```powershell
cargo clippy --manifest-path tests/fixtures/upstream-safety-docs/Cargo.toml --lib --features ffi -- -D clippy::missing_safety_doc
```

The independent macro-hygiene case fails with `E0425` for `inventory`:

```powershell
cargo check --manifest-path tests/fixtures/upstream-safety-docs/Cargo.toml --features macro-generated
```
