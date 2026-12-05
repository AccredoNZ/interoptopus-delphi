/// Read a value through a caller-owned pointer.
///
/// # Safety
/// `input` must point to an initialized, readable `u32` for this call.
#[interoptopus_delphi_macros::ffi]
pub unsafe fn read_value(input: *const u32) -> u32 {
    // SAFETY: The caller supplies the readable pointer required by the contract.
    unsafe { *input }
}

macro_rules! exported_function {
    ($name:ident) => {
        #[interoptopus_delphi_macros::ffi]
        pub fn $name(input: u32) -> u32 {
            input
        }
    };
}
exported_function!(macro_generated);

#[test]
fn documented_unsafe_export_is_callable() {
    let input = 42;
    // SAFETY: input remains initialized and readable for this call.
    assert_eq!(unsafe { read_value(&input) }, 42);
}

#[test]
fn macro_generated_export_registers() {
    use interoptopus::lang::function::FunctionInfo;
    let mut inventory = interoptopus::inventory::RustInventory::new();
    <macro_generated as FunctionInfo>::register(&mut inventory);
    assert!(inventory.functions.contains_key(&<macro_generated as FunctionInfo>::id()));
    assert_eq!(macro_generated(73), 73);
}
