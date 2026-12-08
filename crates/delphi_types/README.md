# Interoptopus Delphi types

Delphi-compatible carrier types and opt-in panic boundaries for [interoptopus_delphi](https://crates.io/crates/interoptopus_delphi).

Provides same-bits representations for `Currency`, `TDateTime`, `ByteBool`, `WordBool`, and `LongBool`. These wrappers preserve representation; they do not perform scaling, date conversion, or Boolean normalization.

The `ffi` and `service` macros and `panic_boundary!` helper support catching a Rust panic before returning to Delphi. A Rust panic must not unwind through a Delphi frame.

See the [zlib-rs example](https://github.com/AccredoNZ/interoptopus-delphi/tree/main/examples/zlib-rs-delphi) for application setup and [API documentation](https://docs.rs/interoptopus_delphi_types).

Uses published Interoptopus 0.16.7. Licensed under MIT.

**Disclosure:** This project was developed with substantial AI assistance. AI-assisted contributions are accepted, but adherence to [Rust's LLM usage policy](https://forge.rust-lang.org/policies/llm-usage.html) is expected. Contributors must disclose AI use, understand and take responsibility for their changes, and communicate with maintainers in their own words.
