# Proof runner coverage

| Check | Rust implementation |
| --- | --- |
| Generate, build, link and complete the Delphi host | `src/main.rs`: `generate`, `native_build`, `host` |
| Positive allocator counts and exact host markers | `balanced`, `FULL_MARKERS`, `src/panic_host.rs` |
| Panic, forwarding and service cleanup controls | `src/panic_host.rs`, including exit status 2 and exact diagnostics |
| Delphi sizes, field offsets and enclosing alignment | `src/checks.rs`: `delphi` |
| Model versus compiled Rust and compiler layout evidence | `src/checks.rs`: `rust`, `parse_sizes` |
| Exact registered exports, missing exports and attributed exclusions | `src/checks.rs`: `registration` |
| Rejected async generation, stale guards and missing allocator define | `src/main.rs`: `execute` |
| Linked-image corruption and runtime support | Native rust4delphi validator and runtime tests |
| Volume space preflight | `src/disk.rs` |

The default suite is `full`. Normal and panic-unwind runs have separate build
roots. Compiler layout evidence is refreshed before each generator run.

Unit tests reject missing or altered layout measurements, unregistered or missing
exports, empty exclusion sources, equal stale guards, unbalanced allocation counts
and invalid Pascal line endings. The architecture proofs also mutate a generated
field offset and require the layout validator to reject it.

The kit validates the original linker MAP and publishes its symbol metadata.
The async fixture must fail with `UnsupportedType("AsyncCallback<u32>")` and
leave no Pascal or layout output.
