# Interoptopus Delphi

Generate Delphi declarations and wrappers for Rust APIs using [Interoptopus](https://github.com/ralfbiedert/interoptopus). Use [rust4delphi](https://github.com/AccredoNZ/rust4delphi) to statically link the Rust code into Win32 and Win64 Delphi applications, with no Rust DLL to distribute.

This repository contains the Delphi backend, its supporting Rust types and macros, and Delphi examples and tests. It depends on the published Interoptopus 0.16.6 crates.

## Example: zlib-rs

The [zlib-rs example](examples/zlib-rs-delphi/) wraps its direct Rust compression API, generates Pascal bindings, and builds and runs a Delphi application. To run this example, clone rust4delphi beside this checkout, then run:

```powershell
pwsh -NoProfile -File .\examples\zlib-rs-delphi\build.ps1 -Arch win64
```

Use `-Arch win32` for Win32 or `-KitRoot <path>` for another rust4delphi location. Requires Rust 1.97, Delphi, PowerShell 7 and MSVC Build Tools. The compiled Rust kit tools are the default.

## Generate bindings for your API

Add Interoptopus to the crate exposing your API, and the Delphi backend to your binding generator:

```toml
[dependencies]
interoptopus = { version = "=0.16.6", features = ["macros"] }
interoptopus_delphi = "0.1.0"
interoptopus_delphi_types = "0.1.0"
```

Register your exported functions and types in an Interoptopus inventory. Pass it to `DelphiBackend`; the example's [generator](examples/zlib-rs-delphi/generate.rs) shows the complete setup. The types crate supplies Delphi carriers and optional panic-boundary support. rust4delphi prepares the object, supplies runtime bindings and handles Win64 post-link merging.

## Crates

| Crate | Purpose | Documentation |
| --- | --- | --- |
| [interoptopus_delphi](https://crates.io/crates/interoptopus_delphi) | Pascal declarations and wrappers | [API](https://docs.rs/interoptopus_delphi) |
| [interoptopus_delphi_types](https://crates.io/crates/interoptopus_delphi_types) | Delphi carriers and panic boundaries | [API](https://docs.rs/interoptopus_delphi_types) |
| [interoptopus_delphi_macros](https://crates.io/crates/interoptopus_delphi_macros) | Supporting procedural macros | [API](https://docs.rs/interoptopus_delphi_macros) |

The first releases are being prepared; registry and docs links become available after publication.

## Support and limits

The backend is in development. See the [acceptance coverage and limits](proof/README.md) before choosing API shapes. Async APIs and managed elements inside vectors or slices are not supported. Wrapped map keys are also rejected.

Delphi 37 rejects COFF names longer than 255 bytes, including internal Rust symbols. rust4delphi aliases only names exceeding that limit and retains original names for debugging. See [symbols and stack traces](https://github.com/AccredoNZ/rust4delphi/blob/main/docs/technical.md#symbols-and-stack-traces).

## Development

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo doc --workspace --no-deps
```

The [upstream macro reproducers](tests/fixtures/upstream-safety-docs/) document two issues in published 0.16.6. Run `pwsh -NoProfile -File tests/test_upstream_macro_regressions.ps1` to check the published failures and passing Delphi fixes.

The [proof instructions](proof/README.md) cover native Win32 and Win64 tests. [Release preparation](docs/releasing.md) describes package verification and publication order.

**Disclosure:** This project was developed with substantial AI assistance. AI-assisted contributions are accepted, but adherence to [Rust's LLM usage policy](https://forge.rust-lang.org/policies/llm-usage.html) is expected. Contributors must disclose AI use, understand and take responsibility for their changes, and communicate with maintainers in their own words.

Licensed under [MIT](LICENSE.md). Delphi support is maintained by AccredoNZ independently of upstream Interoptopus.
