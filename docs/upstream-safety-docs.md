# Interoptopus 0.16.6 drops exported function documentation

Draft for human review. No issue or PR has been submitted.

With published `interoptopus = "=0.16.6"`, enabling `#[interoptopus::ffi]` on a documented public unsafe function makes Clippy report a missing Safety section. The otherwise identical function passes without the attribute. Reproduced with Rust 1.97.0.

```rust
/// Read a value through a caller-owned pointer.
///
/// # Safety
/// `input` must point to an initialized, readable `u32` for this call.
#[interoptopus::ffi]
pub unsafe fn read_value(input: *const u32) -> u32 {
    // SAFETY: The caller supplies the readable pointer required by the contract.
    unsafe { *input }
}
```

The [reproducer](../tests/fixtures/upstream-safety-docs/) uses a feature to enable the attribute on the same function:

```powershell
cargo clippy --manifest-path tests/fixtures/upstream-safety-docs/Cargo.toml --lib -- -D clippy::missing_safety_doc
cargo clippy --manifest-path tests/fixtures/upstream-safety-docs/Cargo.toml --lib --features ffi -- -D clippy::missing_safety_doc
```

The first command passes; the second fails with:

```text
error: unsafe function's docs are missing a `# Safety` section
```

In published `interoptopus_proc_impl` 0.16.6, `src/function/emit.rs`, `FunctionModel::emit_modified_function`, lines 24-35 intentionally filter out every `doc` attribute before emitting the exported function. The filter at line 30 includes `!path.is_ident("doc")`. The original documentation is separately extracted into Interoptopus metadata; it is not restored on the callable Rust function.

Suggested upstream change: retain `doc` attributes on the emitted function as well as keeping the inventory documentation. Remove the `doc` exclusion from `preserved_attrs` and add a regression check that an unsafe `#[ffi]` function retaining its Safety section passes Clippy with `-D clippy::missing_safety_doc`.

This is independent of the Delphi wrapper's macro-hygiene adjustment. That adjustment addresses an additional `E0425: cannot find value inventory in this scope` when the FFI function is emitted from `macro_rules!` panic-boundary code. Removing only that adjustment reproduced the compilation failure against 0.16.6; it is not a Safety-doc issue.
