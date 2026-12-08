# Interoptopus Delphi proof

Interoptopus Delphi generates Pascal declarations and wrappers from your Rust
API inventory. [rust4delphi](https://github.com/AccredoNZ/rust4delphi) handles
static linking and runtime support for Win32 and Win64 Delphi.

To use a Rust crate from Delphi, start with the runnable
[zlib-rs example](../examples/zlib-rs-delphi/README.md). For an existing Delphi
application, the kit's [project integration guide](https://github.com/AccredoNZ/rust4delphi/blob/main/docs/existing-project.md)
shows how to retain `.dproj` settings and run Win64 post-link merging and
validation before the project's post-build event.

This directory contains the backend's acceptance proofs and coverage details.

## Run the proofs

Clone [rust4delphi](https://github.com/AccredoNZ/rust4delphi) beside this checkout
or pass its path with `-KitRoot`. The driver builds its native tools and runs
its runtime tests from that checkout. Python 3 is
required for this repository's independent layout and registration checks.
Pass `-Rust4Delphi` to override the kit executable or `-Python` to select a Python interpreter.

The proof driver builds the Phase 1 raw declaration suite and the Phase 2
managed wrapper suite from the same registered proof inventory. It runs the
Rust static library, generated declarations, layout checks, registration
controls, generated host, and the kit gates as one acceptance run.

Run each target in a build root inside this checkout:

```powershell
pwsh -NoProfile -File .\proof\build-and-test.ps1 -Arch win64 -Suite full -DelphiAllocator -BuildRoot .\build-proof-win64
pwsh -NoProfile -File .\proof\build-and-test.ps1 -Arch win32 -Suite full -DelphiAllocator -BuildRoot .\build-proof-win32
```

For the panic-unwind proof:

```powershell
pwsh -NoProfile -File .\proof\build-and-test.ps1 -Arch win64 -Suite full -DelphiAllocator -PanicUnwind -BuildRoot .\build-proof-win64-unwind
pwsh -NoProfile -File .\proof\build-and-test.ps1 -Arch win32 -Suite full -DelphiAllocator -PanicUnwind -BuildRoot .\build-proof-win32-unwind
```

The declarations suite remains available with `-Suite declarations`. The
full host prints markers for AC4, AC5, AC6, AC8 and AC9, followed by positive
balanced Rust allocator counts. The driver rejects a missing marker or an
unbalanced count before writing `results/PASS.txt`.

Wire probes decode and transform values in Rust before re-encoding them, so
the host checks semantic values rather than only Delphi-side identity. The
malformed nested-map case truncates after one complete inner dictionary and
part of the next; the generated decoder's recursive cleanup is exercised by
the named malformed-buffer failure, while the final allocator line covers
Rust-owned allocations.

The proof inventory is in `proof/src/lib.rs`; the Delphi host is
`proof/host/ProofHost.dpr`. Named negative fixtures remain under
`proof/fixtures/` and their logs are written below the selected build root.

Callback coverage includes raw callbacks and named callbacks returning the
scalar `R8` and record-like `Currency` carriers. Managed callback payloads stay
outside the accepted inventory and remain explicit rejection cases. Record-key
coverage includes `RecordKey` and the transitive `OuterRecordKey` containing it,
with semantic equality, hashing, and padding checks.

The host reads the public `RustAllocationCount` and `RustDeallocationCount`
accessors. Its Delphi memory-manager controls cover `GetMem`, `AllocMem`,
`ReallocMem`, and `FreeMem`, including malformed nested-wire cleanup, the
prepared Vec/map allocation-failure case, and failure in the second owned string
conversion after the first Rust carrier has been created. These checks verify
Rust carrier release, Delphi temporary cleanup, balance restoration, and manager
restoration.

The ffi::Vec, Slice, and SliceMut boundary supports element types with
matching non-owning, bitwise-copyable Delphi and Rust representations,
including primitives and recursively raw scalar records. Nested managed or owned
elements such as ffi::String carriers are rejected explicitly; arbitrary
nested managed collections use Wire codecs.

Wire map keys must have stable Delphi equality and hashing. Record keys and
their nested record fields are supported. Enums with tuple payloads are
rejected recursively. Wrapped keys, including Option, Result, Vec, and Map
carriers, are rejected even when their payload is a record, because Delphi's
generated record comparison would include inactive payload bytes and carrier
padding.

Generated units carry a deterministic, architecture-independent regeneration
command in their header. The runner accepts --regeneration-command; the build
driver supplies the canonical win64 command with a placeholder build root so
Win32 and Win64 output can be compared without embedding local paths.

## Native declarations in custom integrations

The zlib-rs example delegates object preparation, dependency resolution, generated
runtime imports, linking and validation to the kit. Its generated Pascal unit
includes that build's `runtime.inc`; these steps run as part of the build command.

For a custom integration that supplies additional native declarations separately,
the runner accepts `--extra-native-declarations <file>`. A Rust runner can pass
the file's contents to `DelphiBackend::with_native_declarations`. Use declarations
from the same architecture and prepared object as the final unit. Keep each
declaration in one place: either the generated runtime include or the separate
declarations supplied to the generator.

## Explicit panic boundary

`interoptopus_delphi_types::panic_boundary!` creates an Interoptopus export for
supported by-value FFI inputs and either a supported FFI result or `()`. The
proof matrix covers `bool`, `u8`, `u16`, `u32`, `u64`, `usize`, `i8`, `i16`, `i32`,
`i64`, `isize`, `f32` and `f64`, plus same-bits carriers, records and array
fields, fieldless and payload enums, `Option` and `Result`, raw pointers and
function pointers, borrowed C strings and slices, mutable slices, owned strings
and vectors, Wire strings, managed `Result<String, Error>`, and named callbacks.
This matrix demonstrates supported Interoptopus FFI forms; it does not promise
support for arbitrary Rust types. Existing inventory validation and Delphi type
emission rules still apply. Inputs retain source order. Rust `bool` uses
canonical `true` and `false`; this contract does not describe Delphi `ByteBool`,
`WordBool` or `LongBool` raw representations. The proof checks float signed
zero, finite values, infinities and NaN classification; it does not claim to
preserve NaN payload bits. A value result appends `(*mut T, *mut u8, u32,
*mut u32, *mut u64) -> u32`, where `T` is the declared FFI result type. A unit
body omits the result pointer and appends `(*mut u8, u32, *mut u32, *mut u64) ->
u32`. Both use caller-owned bounded UTF-8 diagnostic outputs. The local
`extern "C"` boundary catches panics from the selected body, copies the payload
text or a fixed opaque fallback, and drops the payload before returning. A
panic while dropping the payload remains fatal at that boundary.

The Delphi generator emits the diagnostic wrapper only when
`DelphiConfig.panic_boundary_functions` explicitly names the exported Rust
function. It emits a typed function for a value result and a procedure for a unit
body. The wrapper uses a 1024-byte local buffer, returns normally on success,
and raises `EDelphiRustPanic` only after the Rust call returns. Malformed
protocol data raises `EDelphiRustPanicProtocol`. Default generation and
ordinary `ffi::Result` handling are unchanged. Inputs are moved into the catch
closure, including unused inputs. The result slot is written only on normal
return; managed result conversion occurs only after normal status, and consumed
owned inputs are released after the raw call. Mutable slice writes made before
a panic remain visible. The proof checks single invocation, result-slot
preservation, cleanup and recovery across its listed forms; it does not
establish rollback of external side effects or callback-context destructor
errors (the generated callback wrapper sets its optional destructor to nil).
The two-string fixture verifies cleanup when a valid second owned-string input
conversion fails before the raw call, after the first Rust carrier has been
created. The Wire fixtures verify malformed-result cleanup; they do not yet force
a valid-input pre-call Wire serialization failure after partial setup.
Token-service exports remain restricted to their existing exact `i32`
signatures and result pointers.

`DelphiConfig.token_service` can additionally opt in one bounded integer-token
adapter. Its create and dispose exports take one `i32`; its call export takes
the token and one `i32` mode. All three must already be explicit panic-boundary
opt-ins with an `i32` result, and none may be a registered native service member.
The generated class owns one positive token, clears it before disposal, and
raises `EDelphiRustService` for local closed calls.
Creation rejects nonpositive tokens with `EDelphiRustService`; disposal rejects
nonzero results with the same exception. Explicit `Close` reports a translated
Rust panic after consuming the token. `Destroy` suppresses only
`EDelphiRustPanic` and calls inherited destruction in `finally`. The proof runner
selects its fixture adapter with `--proof-token-service enabled`; generated
adapter acceptance remains gated separately, and this option does not enable
native service-member integration or establish acceptance by itself. Callers
must close each instance on the creating thread before that thread exits.
Concurrency, reentrancy, thread-exit cleanup and recovery are not established.

Apply `#[interoptopus_delphi_types::service]` to a synchronous service `impl`
that needs panic companions, in place of its ordinary `#[ffi]` attribute. It
accepts the ordinary `prefix` and `export = unique` options. The Delphi macro
uses upstream's ordinary expansion and adds companion exports to the service's
inventory registration. Upstream macro crates are unchanged. Free-function
`panic_boundary!` exports use a Delphi-owned wrapper around upstream expansion
to preserve safety documentation and registration identifier hygiene.

Native service companions use a separate explicit selection. The runner accepts
exact comma-separated `--panic-boundary-service <ServiceType,...>` names and
leaves `DelphiConfig.panic_boundary_services` empty when the option is omitted.
The proof build selects the callback-constructor, unique ZST and shared ZST
fixtures. The callback-raising constructor returns a Rust owner before Delphi
rethrows the callback exception, and its cleanup assertion checks one
destructor call and keeps that callback exception primary if Rust destruction
also panics. These fixtures do not by themselves establish every native service
ownership pattern.

`interoptopus_delphi_types::service::BoundedServiceSlot<T>` provides the
fixture's one-value token policy: busy creation skips the constructor, successful
creation issues increasing positive tokens, and exhausted tokens never publish
a value. A call poisons the value before invoking its closure and restores it
only after a normal return. `take` removes a matching value before returning it,
so callers can release a surrounding registry borrow before running `Drop`.
`SlotError` distinguishes busy, exhausted, invalid-token and poisoned calls.

The generated panic-unwind lane runs a fixture-only proof over this slot.
Callers MUST explicitly take and dispose each published token on its creating
thread before that thread exits. The host covers constructor and method panic
cleanup, disposal of poisoned state, destructor panic with consumed handles,
stale-handle rejection, and Delphi `finally` execution. Tokens are scoped to one
slot; the API does not establish concurrency, reentrancy, implicit thread-exit
cleanup, destructor safety, arbitrary service recovery, token reuse or rollback
of external side effects.
