# Interoptopus Delphi backend

This crate generates Delphi declarations and wrappers from an Interoptopus inventory. It is written in Rust and can be built independently of the Delphi static-link kit.

The [rust4delphi kit](https://github.com/AccredoNZ/rust4delphi) prepares the Rust object for Delphi's static linker. The generated Pascal unit refers to that object; the backend does not depend on the kit at compile time.

The [zlib-rs example](https://github.com/AccredoNZ/interoptopus-delphi/tree/main/examples/zlib-rs-delphi) generates Delphi declarations, calls the direct Rust compression API, and builds a Win32 or Win64 EXE with one command.

## Target architectures

By default, a generated unit supports the generator's compiled architecture. Win64 generation needs no Win32 run. The unit rejects compilation for the other Delphi architecture.

For a unit shared by both architectures, pass the Win32 generation's `GeneratedBindings.guard` as `DelphiConfig.x86_guard` when generating on Win64.

## Delphi static-link symbol limit

DCC32 and DCC64 version `37.0.57242.3601` accept 255-byte ASCII COFF symbol names and reject 256-byte names with `E1028 Bad global symbol definition`. Length excludes the terminating NUL. This applies to internal Rust symbols as well as public entry points: short generated API names do not prevent a dependency's generic function names from exceeding the limit.

The rejection also occurs for unused symbols, with MAP generation disabled, and with an explicit Delphi external declaration. A standalone COFF reproducer confirms the same boundary on Win32 and Win64; Microsoft's linker accepts the identical objects with names up to 1,024 bytes. See rust4delphi's [report](https://github.com/AccredoNZ/rust4delphi/blob/main/docs/delphi-symbol-rejection.md) and [reproducer](https://github.com/AccredoNZ/rust4delphi/blob/main/tests/proofs/symbols.rs). Other Delphi versions and non-ASCII names were not tested.

rust4delphi leaves names of at most 255 bytes unchanged and aliases only longer names. It retains the original Rust names and standard LLVM demangled names for debugging. Add `--debug-symbols` to the example build for an automatically obtained map2pdb and a bound PDB. See the kit's [symbols and stack traces](https://github.com/AccredoNZ/rust4delphi/blob/main/docs/technical.md#symbols-and-stack-traces) and [mixed-stack proof](https://github.com/AccredoNZ/rust4delphi/blob/main/docs/mixed-stack-proof.md).

## Tests

From the workspace root, run `cargo test -p interoptopus_delphi -p interoptopus_delphi_types` with Rust 1.97.0.

The [Delphi host proof](https://github.com/AccredoNZ/interoptopus-delphi/blob/main/proof/README.md) builds the generated unit and links it into Win32 and Win64 Delphi executables.

**Disclosure:** This project was developed with substantial AI assistance. AI-assisted contributions are accepted, but adherence to [Rust's LLM usage policy](https://forge.rust-lang.org/policies/llm-usage.html) is expected. Contributors must disclose AI use, understand and take responsibility for their changes, and communicate with maintainers in their own words.
