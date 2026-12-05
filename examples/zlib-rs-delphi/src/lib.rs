//! Direct zlib-rs API calls exposed to Delphi through generated declarations.
#[cfg(delphi_allocator)]
mod allocator {
    include!(concat!(env!("RUST4DELPHI_ROOT"), "/src/allocator.rs"));
}

use interoptopus::inventory::RustInventory;
use interoptopus::{function, guard};
use interoptopus_delphi_types::ffi;

#[ffi]
pub fn zlib_compress_bound(input_len: usize) -> usize {
    zlib_rs::compress_bound(input_len)
}

/// Compress into storage owned by the caller. Returns a zlib status code.
///
/// # Safety
/// Non-null, nonempty buffers must be valid for their lengths and must not overlap.
/// A non-null `written` must point to writable storage disjoint from both buffers.
#[ffi]
pub unsafe fn zlib_compress(input: *const u8, input_len: usize, output: *mut u8, output_cap: usize, written: *mut usize) -> i32 {
    if written.is_null() || (input_len != 0 && input.is_null()) || (output_cap != 0 && output.is_null()) {
        return -2;
    }
    unsafe {
        *written = 0;
    }
    let input = if input_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(input, input_len) }
    };
    let output = if output_cap == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(output, output_cap) }
    };
    let (bytes, status) = zlib_rs::compress_slice(output, input, zlib_rs::DeflateConfig::default());
    unsafe {
        *written = bytes.len();
    }
    status as i32
}

/// Decompress into storage owned by the caller. Returns a zlib status code.
///
/// # Safety
/// Non-null, nonempty buffers must be valid for their lengths and must not overlap.
/// A non-null `written` must point to writable storage disjoint from both buffers.
#[ffi]
pub unsafe fn zlib_decompress(input: *const u8, input_len: usize, output: *mut u8, output_cap: usize, written: *mut usize) -> i32 {
    if written.is_null() || (input_len != 0 && input.is_null()) || (output_cap != 0 && output.is_null()) {
        return -2;
    }
    unsafe {
        *written = 0;
    }
    let input = if input_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(input, input_len) }
    };
    let output = if output_cap == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(output, output_cap) }
    };
    let (bytes, status) = zlib_rs::decompress_slice(output, input, zlib_rs::InflateConfig::default());
    unsafe {
        *written = bytes.len();
    }
    status as i32
}

pub fn ffi_inventory() -> RustInventory {
    RustInventory::new()
        .register(function!(zlib_compress_bound))
        .register(function!(zlib_compress))
        .register(function!(zlib_decompress))
        .register(guard!(ffi_inventory))
        .validate()
}

#[cfg(test)]
mod tests {
    use super::{zlib_compress, zlib_compress_bound, zlib_decompress};
    use std::ptr;

    #[test]
    fn round_trip_binary_buffers() {
        let source = b"Delphi calls Rust\0\xff";
        let mut compressed = vec![0; zlib_compress_bound(source.len())];
        let mut written = 0;
        // SAFETY: the source, destination and length output are valid disjoint buffers.
        let status = unsafe { zlib_compress(source.as_ptr(), source.len(), compressed.as_mut_ptr(), compressed.len(), &raw mut written) };
        assert_eq!(status, 0);
        assert!(written <= compressed.len());
        compressed.truncate(written);
        let mut restored = vec![0; source.len()];
        // SAFETY: the compressed input, restored output and length output are disjoint.
        let status = unsafe { zlib_decompress(compressed.as_ptr(), compressed.len(), restored.as_mut_ptr(), restored.len(), &raw mut written) };
        assert_eq!(status, 0);
        assert_eq!(written, source.len());
        assert_eq!(restored, source);
    }

    #[test]
    fn null_length_output_is_rejected() {
        // SAFETY: null pointers are accepted for empty buffers and rejected for written.
        unsafe {
            assert_eq!(zlib_compress(ptr::null(), 0, ptr::null_mut(), 0, ptr::null_mut()), -2);
            assert_eq!(zlib_decompress(ptr::null(), 0, ptr::null_mut(), 0, ptr::null_mut()), -2);
        }
    }
}
