# Interoptopus Delphi macros

The `service` procedural macro used by [interoptopus_delphi_types](https://crates.io/crates/interoptopus_delphi_types) for Delphi service panic boundaries.

Use `interoptopus_delphi_types::service`. It delegates service expansion to the published `interoptopus_proc_impl` 0.16.7 crate and adds Delphi panic companions. `interoptopus_delphi_types::ffi` re-exports the upstream `interoptopus::ffi` macro directly.

[Source and examples](https://github.com/AccredoNZ/interoptopus-delphi) · [API documentation](https://docs.rs/interoptopus_delphi_macros)

Licensed under MIT.

**Disclosure:** This project was developed with substantial AI assistance. AI-assisted contributions are accepted, but adherence to [Rust's LLM usage policy](https://forge.rust-lang.org/policies/llm-usage.html) is expected. Contributors must disclose AI use, understand and take responsibility for their changes, and communicate with maintainers in their own words.
