/// Read a value through a caller-owned pointer.
///
/// # Safety
/// `input` must point to an initialized, readable `u32` for this call.
#[cfg_attr(feature = "ffi", interoptopus::ffi)]
pub unsafe fn read_value(input: *const u32) -> u32 {
    // SAFETY: The caller supplies the readable pointer required by the contract.
    unsafe { *input }
}

#[cfg(feature = "macro-generated")]
macro_rules! exported_function {
    ($name:ident) => {
        #[interoptopus::ffi]
        pub fn $name(input: u32) -> u32 { input }
    };
}
#[cfg(feature = "macro-generated")]
exported_function!(macro_generated);
