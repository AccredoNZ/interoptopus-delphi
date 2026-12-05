# Call zlib-rs from Delphi

This example compresses and decompresses a Delphi byte array with the direct Rust API of [zlib-rs](https://github.com/trifectatechfoundation/zlib-rs). Interoptopus generates the Delphi declarations. [rust4delphi](https://github.com/AccredoNZ/rust4delphi) links the Rust code into the Delphi EXE.

## Build and run

Install Rust 1.97.0 with the `i686-pc-windows-msvc` and `x86_64-pc-windows-msvc` targets, Delphi, PowerShell 7, and MSVC Build Tools. Clone `rust4delphi` beside this repository. The compiled Rust preparation tools are built and reused automatically.

From this repository's root:

```powershell
pwsh -NoProfile -File .\examples\zlib-rs-delphi\build.ps1 -Arch win64
```

Use `-Arch win32` for Win32. Add `-Tool Python` for the interpreted preparation tools, which require Python 3. Add `-DebugSymbols` for a bound PDB. Pass `-KitRoot`, `-Studio`, `-MsvcTools`, or `-Python` to select your installed paths. The default tool paths select Delphi 37.0 and MSVC 14.29. The optional Python path defaults to Python 3.14.

The command generates the bindings, builds the Rust library, links Delphi, and runs the application. It prints:

```text
Hello from Delphi and zlib-rs
Compressed 29 bytes into 37 bytes
```

The EXE is `build-zlib-rs-delphi/win64/ZlibDemo-linked.exe` or `build-zlib-rs-delphi/win32/ZlibDemo.exe`. A matching `.map` beside the EXE contains readable Rust function names; `.symbols.json` retains their correspondence to the linked symbols. Build output and logs stay under `build-zlib-rs-delphi/`; the generator cache stays under `target/delphi-zlib-example/`.

## Call the generated functions

The complete caller is [delphi/ZlibDemo.dpr](delphi/ZlibDemo.dpr). Its compression call is:

```pascal
uses System.SysUtils, ZlibRs;

Source := TEncoding.UTF8.GetBytes('Hello from Delphi and zlib-rs');
SetLength(Compressed, zlib_compress_bound(Length(Source)));
if zlib_compress(PRust_Byte(Source), Length(Source), PRust_Byte(Compressed),
    Length(Compressed), @Written) <> 0 then
  raise Exception.Create('Compression failed');
SetLength(Compressed, Written);
```

`Source` and `Compressed` are `TBytes`; `Written` is `NativeUInt`. Delphi owns both buffers. The Rust wrapper calls `zlib_rs::compress_slice` and returns its status, with zero indicating success. Decompression takes a destination buffer and reports the number of bytes written in the same way. The demonstration knows the original size and allocates that much destination storage.

## Adapt it to another Rust API

[src/lib.rs](src/lib.rs) exports the Rust functions and registers them in `ffi_inventory`. [generate.rs](generate.rs) uses that inventory to write `ZlibRs.pas`. Replace the wrapper bodies and exported signatures with the functions you need, and register each export in the inventory. Rebuild to regenerate the Delphi declarations. The kit derives the archive name from Cargo metadata. If you rename the crate, update its Rust path in the generator; if you rename the `zlib_compress` entry export, update `-EntrySymbol` in `build.ps1`.

The generated unit initializes the Rust imports, thread-local storage support, and API guard before Delphi calls Rust. The build uses rust4delphi's allocator adapter, so internal Rust allocations use Delphi's memory manager. The Win64 build also merges and validates Rust's unwind metadata. These steps are part of the build command.

The generator runs for Win32 before Win64 to obtain the target-specific API guard required by the backend. The script handles those runs. The kit compiles the application library once for the selected target with `panic=abort`.

For zlib's C API, see the [rust4delphi zlib-rs example](https://github.com/AccredoNZ/rust4delphi/tree/main/examples/zlib-rs), which also exposes the direct Rust API. For optional panic translation and service ownership behavior, see the [Delphi support documentation](../../proof/README.md#explicit-panic-boundary).
