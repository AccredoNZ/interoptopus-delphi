pub const PANIC_BOUNDARY_NORMAL: u32 = 0;
pub const PANIC_BOUNDARY_CAUGHT: u32 = 1;
pub const PANIC_BOUNDARY_TRUNCATED: u32 = 2;
pub const PANIC_BOUNDARY_OPAQUE: u32 = 3;
pub const PANIC_BOUNDARY_INVALID: u32 = 4;

/// Runs a value-returning body once and contains any panic in its bounded diagnostic outputs.
///
/// A normal result is moved into `value` without being dropped by Rust. Panics
/// leave `value` untouched and destroy their payload before returning. A panic
/// while destroying the payload remains fatal at the enclosing C boundary.
///
/// # Safety
/// `value`, `written`, and `required` must be valid writable pointers and
/// pairwise disjoint. `value` must point to storage for a `T` and must not
/// currently contain a live `T`; if the body returns normally, ownership of its
/// result is transferred into that storage. When capacity is nonzero, `buffer`
/// must provide that many writable bytes and be disjoint from every output
/// pointer. A null buffer is valid only when capacity is zero.
pub unsafe fn contain_value<T>(body: impl FnOnce() -> T, value: *mut T, buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> u32 {
    if written.is_null() || required.is_null() {
        return PANIC_BOUNDARY_INVALID;
    }
    unsafe {
        *written = 0;
        std::ptr::write_unaligned(required, 0);
    }
    if value.is_null() || (capacity != 0 && buffer.is_null()) {
        return PANIC_BOUNDARY_INVALID;
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(result) => {
            unsafe {
                std::ptr::write_unaligned(value, result);
            }
            PANIC_BOUNDARY_NORMAL
        }
        Err(payload) => {
            let (message, opaque) = if let Some(value) = payload.downcast_ref::<&'static str>() {
                (*value, false)
            } else if let Some(value) = payload.downcast_ref::<String>() {
                (value.as_str(), false)
            } else {
                ("<non-string panic payload>", true)
            };
            let bytes = message.as_bytes();
            let required_len = bytes.len() as u64;
            let mut copied = bytes.len().min(capacity as usize);
            while !message.is_char_boundary(copied) {
                copied -= 1;
            }
            if copied != 0 {
                unsafe {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, copied);
                }
            }
            let truncated = copied != bytes.len();
            drop(payload);
            unsafe {
                *written = copied as u32;
                std::ptr::write_unaligned(required, required_len);
            }
            if truncated {
                PANIC_BOUNDARY_TRUNCATED
            } else if opaque {
                PANIC_BOUNDARY_OPAQUE
            } else {
                PANIC_BOUNDARY_CAUGHT
            }
        }
    }
}

/// Runs an `i32` body with the same diagnostic and payload cleanup contract as [`contain_value`].
///
/// # Safety
/// The output pointers must be valid for writes and pairwise distinct. When
/// capacity is nonzero, buffer must point to that many writable bytes and be
/// disjoint from every output pointer.
pub unsafe fn contain_i32(body: impl FnOnce() -> i32, value: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> u32 {
    unsafe { contain_value(body, value, buffer, capacity, written, required) }
}

/// Runs a unit-returning body with the same diagnostic and payload cleanup contract as [`contain_i32`].
///
/// # Safety
/// The output pointers must be valid for writes and pairwise distinct. When
/// capacity is nonzero, buffer must point to that many writable bytes and be
/// disjoint from every output pointer.
pub unsafe fn contain_unit(body: impl FnOnce(), buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> u32 {
    let mut unused_result = 0;
    unsafe {
        // SAFETY: the caller's diagnostic pointer contract is forwarded unchanged, and
        // the local result pointer refers to a live, writable stack value.
        contain_i32(
            || {
                body();
                0
            },
            &mut unused_result,
            buffer,
            capacity,
            written,
            required,
        )
    }
}

/// Generates an Interoptopus export with a contained, caller-buffer panic diagnostic ABI.
/// The backend accepts supported FFI inputs and results through this contained ABI.
/// Inputs cannot use names reserved by the generated diagnostic ABI.
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn unsupported(input: i128) -> i32 { input as i32 }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn unsupported_later(first: i32, second: i128) -> i32 { first + second as i32 }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn reserved(required_out: i32) -> i32 { required_out }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn reserved_later(first: i32, required_out: i32) -> i32 { first + required_out }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn unsupported_unit_input(input: i128) -> () { let _ = input; }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn unsupported_unit_later(first: u32, second: i128) -> () { let _ = (first, second); }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn reserved_unit_input(required_out: i32) -> () { let _ = required_out; }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn unsupported_unit_result() -> i128 { 1 }
/// }
/// ```
///
/// ```compile_fail
/// interoptopus_delphi_types::panic_boundary! {
///     pub fn wrong_unit_body() -> () { 1 }
/// }
/// ```
#[macro_export]
macro_rules! panic_boundary {
    ($vis:vis fn $name:ident($($args:ident : $arg_type:ty),* $(,)?) -> () { $($body:tt)* }) => {
        $crate::panic_boundary!(@check_names [] [$vis] [$name] [$($args : $arg_type),*] [$($body)*] []);
    };
    ($vis:vis fn $name:ident($($args:ident : $arg_type:ty),* $(,)?) -> $result_type:ty { $($body:tt)* }) => {
        $crate::panic_boundary!(@check_names [$result_type] [$vis] [$name] [$($args : $arg_type),*] [$($body)*] []);
    };
    (@check_names [] [$vis:vis] [$name:ident] [] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        $crate::panic_boundary!(@emit_unit [$vis] [$name] [$($checked : $checked_type,)*] [$($body)*]);
    };
    (@check_names [$result_type:ty] [$vis:vis] [$name:ident] [] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        $crate::panic_boundary!(@emit_value [$result_type] [$vis] [$name] [$($checked : $checked_type,)*] [$($body)*]);
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [result_out : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [buffer : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [capacity : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [written : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [required_out : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [required : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [panic_boundary_inner : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        compile_error!("panic_boundary input name is reserved by its diagnostic ABI");
    };
    (@check_names [$($result_type:ty)?] [$vis:vis] [$name:ident] [$head:ident : $head_type:ty $(, $tail:ident : $tail_type:ty)* $(,)?] [$($body:tt)*] [$($checked:ident : $checked_type:ty,)*]) => {
        $crate::panic_boundary!(@check_names [$($result_type)?] [$vis] [$name] [$($tail : $tail_type),*] [$($body)*] [$($checked : $checked_type,)* $head : $head_type,]);
    };
    (@emit_value [$result_type:ty] [$vis:vis] [$name:ident] [$($args:ident : $arg_type:ty,)*] [$($body:tt)*]) => {
        /// # Safety
        /// `result_out` must point to storage for one output value that has no live value.
        /// The caller owns that value after normal status; panic status leaves it untouched.
        /// All output pointers must be valid, pairwise distinct and non-overlapping.
        /// A non-null buffer must provide `capacity` writable bytes.
        #[$crate::ffi]
        $vis unsafe fn $name(
            $($args: $arg_type,)*
            result_out: *mut $result_type,
            buffer: *mut u8,
            capacity: u32,
            written: *mut u32,
            required_out: *mut u64,
        ) -> u32 {
            extern "C" fn panic_boundary_inner(
                $($args: $arg_type,)*
                result_out: *mut $result_type,
                buffer: *mut u8,
                capacity: u32,
                written: *mut u32,
                required_out: *mut u64,
            ) -> u32 {
                // SAFETY: the exported function's output-pointer contract is forwarded unchanged.
                unsafe { $crate::panic::contain_value(move || { let ($($args,)*) = ($($args,)*); $($body)* }, result_out, buffer, capacity, written, required_out) }
            }
            panic_boundary_inner($($args,)* result_out, buffer, capacity, written, required_out)
        }
    };
    (@emit_unit [$vis:vis] [$name:ident] [$($args:ident : $arg_type:ty,)*] [$($body:tt)*]) => {
        /// # Safety
        /// All output pointers must be valid, pairwise distinct and non-overlapping.
        /// A non-null buffer must provide `capacity` writable bytes.
        #[$crate::ffi]
        $vis unsafe fn $name(
            $($args: $arg_type,)*
            buffer: *mut u8,
            capacity: u32,
            written: *mut u32,
            required_out: *mut u64,
        ) -> u32 {
            extern "C" fn panic_boundary_inner(
                $($args: $arg_type,)*
                buffer: *mut u8,
                capacity: u32,
                written: *mut u32,
                required_out: *mut u64,
            ) -> u32 {
                // SAFETY: the exported function retains contain_unit's documented pointer contract.
                unsafe { $crate::panic::contain_unit(move || { let ($($args,)*) = ($($args,)*); $($body)* }, buffer, capacity, written, required_out) }
            }
            panic_boundary_inner($($args,)* buffer, capacity, written, required_out)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static MACRO_CALLS: AtomicU32 = AtomicU32::new(0);
    static UNSIGNED_MACRO_CALLS: AtomicU32 = AtomicU32::new(0);
    static UNIT_CALLS: AtomicU32 = AtomicU32::new(0);
    static UNIT_LAST: AtomicU32 = AtomicU32::new(0);
    static UNSIGNED_UNIT_CALLS: AtomicU32 = AtomicU32::new(0);
    static UNSIGNED_UNIT_LAST: AtomicU32 = AtomicU32::new(0);
    static SCALAR_MACRO_CALLS: AtomicU32 = AtomicU32::new(0);
    static SCALAR_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
    static SCALAR_UNIT_CALLS: AtomicU32 = AtomicU32::new(0);
    static SCALAR_UNIT_LAST: AtomicU32 = AtomicU32::new(0);
    static UNIT_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
    static UNIT_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);

    macro_rules! scalar_boundary_probe {
        ($name:ident, $value_type:ty) => {
            crate::panic_boundary! {
                pub fn $name(input: $value_type) -> $value_type {
                    SCALAR_MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
                    input
                }
            }
        };
    }

    scalar_boundary_probe!(scalar_bool_probe, bool);
    scalar_boundary_probe!(scalar_u8_probe, u8);
    scalar_boundary_probe!(scalar_u16_probe, u16);
    scalar_boundary_probe!(scalar_u32_probe, u32);
    scalar_boundary_probe!(scalar_u64_probe, u64);
    scalar_boundary_probe!(scalar_usize_probe, usize);
    scalar_boundary_probe!(scalar_i8_probe, i8);
    scalar_boundary_probe!(scalar_i16_probe, i16);
    scalar_boundary_probe!(scalar_i32_probe, i32);
    scalar_boundary_probe!(scalar_i64_probe, i64);
    scalar_boundary_probe!(scalar_isize_probe, isize);
    scalar_boundary_probe!(scalar_f32_probe, f32);
    scalar_boundary_probe!(scalar_f64_probe, f64);

    crate::panic_boundary! {
        pub fn scalar_panic_probe(input: u64) -> u64 {
            SCALAR_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
            let _ = input;
            std::panic::panic_any(String::from("scalar failure"));
        }
    }

    crate::panic_boundary! {
        pub fn scalar_mixed_probe(
            input_bool: bool,
            input_u8: u8,
            input_u16: u16,
            input_u32: u32,
            input_u64: u64,
            input_usize: usize,
            input_i8: i8,
            input_i16: i16,
            input_i32: i32,
            input_i64: i64,
            input_isize: isize,
            input_f32: f32,
            input_f64: f64,
        ) -> i32 {
            SCALAR_MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
            if (input_bool, input_u8, input_u16, input_u32, input_u64, input_usize,
                input_i8, input_i16, input_i32, input_i64, input_isize)
                == (true, 253, 60_001, u32::MAX - 1, u64::MAX - 1, 123,
                    -12, -1234, -123_456, -12_345_678, -12345)
                && input_f32.to_bits() == 1.25_f32.to_bits()
                && input_f64.to_bits() == (-2.5_f64).to_bits()
            {
                95
            } else {
                -1
            }
        }
    }

    crate::panic_boundary! {
        pub fn scalar_mixed_unit_probe(
            input_bool: bool,
            input_u8: u8,
            input_u16: u16,
            input_u32: u32,
            input_u64: u64,
            input_usize: usize,
            input_i8: i8,
            input_i16: i16,
            input_i32: i32,
            input_i64: i64,
            input_isize: isize,
            input_f32: f32,
            input_f64: f64,
        ) -> () {
            SCALAR_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
            let forwarded = (input_bool, input_u8, input_u16, input_u32, input_u64, input_usize,
                input_i8, input_i16, input_i32, input_i64, input_isize)
                == (true, 253, 60_001, u32::MAX - 1, u64::MAX - 1, 123,
                    -12, -1234, -123_456, -12_345_678, -12345)
                && input_f32.to_bits() == 1.25_f32.to_bits()
                && input_f64.to_bits() == (-2.5_f64).to_bits();
            SCALAR_UNIT_LAST.store(u32::from(forwarded), Ordering::SeqCst);
        }
    }

    struct UnitPayload;

    impl Drop for UnitPayload {
        fn drop(&mut self) {
            UNIT_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    crate::panic_boundary! {
        pub fn zero_input_probe() -> i32 {
            MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
            73
        }
    }

    crate::panic_boundary! {
        pub fn ordered_input_probe(first: i32, second: i32, third: i32, fourth: i32, fifth: i32) -> i32 {
            MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
            first * 10000 + second * 1000 + third * 100 + fourth * 10 + fifth
        }
    }

    crate::panic_boundary! {
        pub fn unsigned_input_probe(input: u32) -> i32 {
            UNSIGNED_MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
            if input == u32::MAX { 91 } else { -1 }
        }
    }

    crate::panic_boundary! {
        pub fn mixed_input_probe(first: i32, second: u32, third: i32, fourth: u32, fifth: i32) -> i32 {
            UNSIGNED_MACRO_CALLS.fetch_add(1, Ordering::SeqCst);
            if (first, second, third, fourth, fifth) == (-7, 2_147_483_648, 11, u32::MAX, -13) { 81_357 } else { -1 }
        }
    }

    crate::panic_boundary! {
        pub fn zero_unit_probe() -> () {
            UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        }
    }

    crate::panic_boundary! {
        pub fn ordered_unit_probe(first: i32, second: i32) -> () {
            UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
            UNIT_LAST.store((first * 100 + second) as u32, Ordering::SeqCst);
        }
    }

    crate::panic_boundary! {
        pub fn unsigned_unit_probe(input: u32) -> () {
            UNSIGNED_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
            let result = if input == u32::MAX { 91 } else { -1 };
            UNSIGNED_UNIT_LAST.store(result as u32, Ordering::SeqCst);
        }
    }

    crate::panic_boundary! {
        pub fn mixed_unit_probe(first: i32, second: u32, third: i32, fourth: u32, fifth: i32) -> () {
            UNSIGNED_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
            let result = if (first, second, third, fourth, fifth) == (-7, 2_147_483_648, 11, u32::MAX, -13) { 81_357 } else { -1 };
            UNSIGNED_UNIT_LAST.store(result as u32, Ordering::SeqCst);
        }
    }

    crate::panic_boundary! {
        pub fn panic_unit_probe() -> () {
            UNIT_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
            std::panic::panic_any(UnitPayload);
        }
    }

    crate::panic_boundary! {
        pub fn normal_after_panic_unit_probe() -> () {
            UNIT_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn assert_scalar_boundary_roundtrip<T: Copy + std::fmt::Debug + PartialEq>(
        invoke: unsafe extern "C-unwind" fn(T, *mut T, *mut u8, u32, *mut u32, *mut u64) -> u32,
        input: T,
    ) {
        let mut result = input;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe { invoke(input, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(result, input);
        assert_eq!((written, required), (0, 0));
    }

    #[test]
    fn macro_accepts_and_forwards_every_supported_scalar() {
        use interoptopus::lang::types::{Primitive, TypeKind};

        let inventory = interoptopus::inventory::RustInventory::new()
            .register(interoptopus::function!(scalar_bool_probe))
            .register(interoptopus::function!(scalar_u8_probe))
            .register(interoptopus::function!(scalar_u16_probe))
            .register(interoptopus::function!(scalar_u32_probe))
            .register(interoptopus::function!(scalar_u64_probe))
            .register(interoptopus::function!(scalar_usize_probe))
            .register(interoptopus::function!(scalar_i8_probe))
            .register(interoptopus::function!(scalar_i16_probe))
            .register(interoptopus::function!(scalar_i32_probe))
            .register(interoptopus::function!(scalar_i64_probe))
            .register(interoptopus::function!(scalar_isize_probe))
            .register(interoptopus::function!(scalar_f32_probe))
            .register(interoptopus::function!(scalar_f64_probe))
            .register(interoptopus::function!(scalar_panic_probe))
            .register(interoptopus::function!(scalar_mixed_probe))
            .register(interoptopus::function!(scalar_mixed_unit_probe))
            .validate();

        let scalar_names = [
            "scalar_bool_probe",
            "scalar_u8_probe",
            "scalar_u16_probe",
            "scalar_u32_probe",
            "scalar_u64_probe",
            "scalar_usize_probe",
            "scalar_i8_probe",
            "scalar_i16_probe",
            "scalar_i32_probe",
            "scalar_i64_probe",
            "scalar_isize_probe",
            "scalar_f32_probe",
            "scalar_f64_probe",
        ];
        let expected = [
            Primitive::Bool,
            Primitive::U8,
            Primitive::U16,
            Primitive::U32,
            Primitive::U64,
            Primitive::Usize,
            Primitive::I8,
            Primitive::I16,
            Primitive::I32,
            Primitive::I64,
            Primitive::Isize,
            Primitive::F32,
            Primitive::F64,
        ];
        for (name, primitive) in scalar_names.into_iter().zip(expected) {
            let function = inventory
                .functions
                .values()
                .find(|function| function.name == name)
                .expect("scalar panic-boundary function");
            let Some(TypeKind::ReadWritePointer(result)) = inventory.types.get(&function.signature.arguments[1].ty).map(|ty| &ty.kind) else {
                panic!("scalar panic-boundary result pointer was not retained");
            };
            assert!(matches!(
                inventory.types.get(result).map(|ty| &ty.kind),
                Some(TypeKind::Primitive(actual)) if *actual == primitive
            ));
        }

        let calls_before = SCALAR_MACRO_CALLS.load(Ordering::SeqCst);
        assert_scalar_boundary_roundtrip(scalar_bool_probe, true);
        assert_scalar_boundary_roundtrip(scalar_u8_probe, 253);
        assert_scalar_boundary_roundtrip(scalar_u16_probe, 60_001);
        assert_scalar_boundary_roundtrip(scalar_u32_probe, u32::MAX);
        assert_scalar_boundary_roundtrip(scalar_u64_probe, u64::MAX);
        assert_scalar_boundary_roundtrip(scalar_usize_probe, usize::MAX);
        assert_scalar_boundary_roundtrip(scalar_i8_probe, i8::MIN);
        assert_scalar_boundary_roundtrip(scalar_i16_probe, i16::MIN);
        assert_scalar_boundary_roundtrip(scalar_i32_probe, i32::MIN);
        assert_scalar_boundary_roundtrip(scalar_i64_probe, i64::MIN);
        assert_scalar_boundary_roundtrip(scalar_isize_probe, isize::MIN);
        assert_scalar_boundary_roundtrip(scalar_f32_probe, 1.25);
        assert_scalar_boundary_roundtrip(scalar_f64_probe, -2.5);

        let mut result = -1;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe {
            scalar_mixed_probe(
                true,
                253,
                60_001,
                u32::MAX - 1,
                u64::MAX - 1,
                123,
                -12,
                -1234,
                -123_456,
                -12_345_678,
                -12345,
                1.25,
                -2.5,
                &mut result,
                std::ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(result, 95);
        assert_eq!(SCALAR_MACRO_CALLS.load(Ordering::SeqCst), calls_before + 14);

        let mut panic_result = u64::MAX;
        let mut panic_bytes = [0; 32];
        let mut panic_written = u32::MAX;
        let mut panic_required = u64::MAX;
        let panic_before = SCALAR_PANIC_CALLS.load(Ordering::SeqCst);
        let status = unsafe { scalar_panic_probe(7, &mut panic_result, panic_bytes.as_mut_ptr(), panic_bytes.len() as u32, &mut panic_written, &mut panic_required) };
        assert_eq!(status, PANIC_BOUNDARY_CAUGHT);
        assert_eq!(panic_result, u64::MAX);
        assert_eq!(SCALAR_PANIC_CALLS.load(Ordering::SeqCst), panic_before + 1);
        assert_eq!(&panic_bytes[..panic_written as usize], b"scalar failure");
        assert_eq!(panic_required, 14);

        let unit_before = SCALAR_UNIT_CALLS.load(Ordering::SeqCst);
        let mut unit_written = u32::MAX;
        let mut unit_required = u64::MAX;
        let status = unsafe {
            scalar_mixed_unit_probe(
                true,
                253,
                60_001,
                u32::MAX - 1,
                u64::MAX - 1,
                123,
                -12,
                -1234,
                -123_456,
                -12_345_678,
                -12345,
                1.25,
                -2.5,
                std::ptr::null_mut(),
                0,
                &mut unit_written,
                &mut unit_required,
            )
        };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(SCALAR_UNIT_CALLS.load(Ordering::SeqCst), unit_before + 1);
        assert_eq!(SCALAR_UNIT_LAST.load(Ordering::SeqCst), 1);
        assert_eq!((unit_written, unit_required), (0, 0));
    }

    #[test]
    fn macro_accepts_zero_and_ordered_multiple_i32_inputs() {
        let inventory = interoptopus::inventory::RustInventory::new()
            .register(interoptopus::function!(zero_input_probe))
            .register(interoptopus::function!(ordered_input_probe))
            .validate();
        assert_eq!(inventory.functions.len(), 2);

        let mut result = -1;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let before = MACRO_CALLS.load(Ordering::SeqCst);
        let status = unsafe { zero_input_probe(&mut result, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(result, 73);
        assert_eq!(MACRO_CALLS.load(Ordering::SeqCst), before + 1);

        let status = unsafe { ordered_input_probe(1, 2, 3, 4, 5, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(result, 12_345);
        assert_eq!(MACRO_CALLS.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn macro_preserves_unsigned_and_mixed_inputs_for_both_results() {
        use interoptopus::lang::types::{Primitive, TypeKind};

        let inventory = interoptopus::inventory::RustInventory::new()
            .register(interoptopus::function!(unsigned_input_probe))
            .register(interoptopus::function!(mixed_input_probe))
            .register(interoptopus::function!(unsigned_unit_probe))
            .register(interoptopus::function!(mixed_unit_probe))
            .validate();
        for name in ["unsigned_input_probe", "unsigned_unit_probe"] {
            let function = inventory.functions.values().find(|function| function.name == name).unwrap();
            assert!(matches!(inventory.types.get(&function.signature.arguments[0].ty).map(|ty| &ty.kind), Some(TypeKind::Primitive(Primitive::U32))));
        }
        for name in ["mixed_input_probe", "mixed_unit_probe"] {
            let function = inventory.functions.values().find(|function| function.name == name).unwrap();
            let types = function.signature.arguments[..5]
                .iter()
                .map(|argument| inventory.types.get(&argument.ty).map(|ty| &ty.kind))
                .collect::<Vec<_>>();
            assert!(matches!(types[0], Some(TypeKind::Primitive(Primitive::I32))));
            assert!(matches!(types[1], Some(TypeKind::Primitive(Primitive::U32))));
            assert!(matches!(types[2], Some(TypeKind::Primitive(Primitive::I32))));
            assert!(matches!(types[3], Some(TypeKind::Primitive(Primitive::U32))));
            assert!(matches!(types[4], Some(TypeKind::Primitive(Primitive::I32))));
        }

        let mut result = -1;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        assert_eq!(unsafe { unsigned_input_probe(u32::MAX, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required,) }, PANIC_BOUNDARY_NORMAL);
        assert_eq!(result, 91);
        assert_eq!(
            unsafe { mixed_input_probe(-7, 2_147_483_648, 11, u32::MAX, -13, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required,) },
            PANIC_BOUNDARY_NORMAL
        );
        assert_eq!(result, 81_357);
        assert_eq!(UNSIGNED_MACRO_CALLS.load(Ordering::SeqCst), 2);

        assert_eq!(unsafe { unsigned_unit_probe(u32::MAX, std::ptr::null_mut(), 0, &mut written, &mut required,) }, PANIC_BOUNDARY_NORMAL);
        assert_eq!(UNSIGNED_UNIT_LAST.load(Ordering::SeqCst), 91);
        assert_eq!(unsafe { mixed_unit_probe(-7, 2_147_483_648, 11, u32::MAX, -13, std::ptr::null_mut(), 0, &mut written, &mut required,) }, PANIC_BOUNDARY_NORMAL);
        assert_eq!(UNSIGNED_UNIT_LAST.load(Ordering::SeqCst), 81_357);
        assert_eq!(UNSIGNED_UNIT_CALLS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn unit_macro_accepts_zero_and_ordered_multiple_i32_inputs() {
        let inventory = interoptopus::inventory::RustInventory::new()
            .register(interoptopus::function!(zero_unit_probe))
            .register(interoptopus::function!(ordered_unit_probe))
            .validate();
        assert_eq!(inventory.functions.len(), 2);

        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let before = UNIT_CALLS.load(Ordering::SeqCst);
        let status = unsafe { zero_unit_probe(std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!((written, required), (0, 0));

        let status = unsafe { ordered_unit_probe(12, 34, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(UNIT_LAST.load(Ordering::SeqCst), 1234);
        assert_eq!(UNIT_CALLS.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn unit_macro_contains_panics_drops_payload_and_allows_later_calls() {
        let inventory = interoptopus::inventory::RustInventory::new()
            .register(interoptopus::function!(panic_unit_probe))
            .register(interoptopus::function!(normal_after_panic_unit_probe))
            .validate();
        assert_eq!(inventory.functions.len(), 2);
        assert!(inventory.functions.values().any(|function| function.name == "panic_unit_probe"));
        assert!(inventory.functions.values().any(|function| function.name == "normal_after_panic_unit_probe"));

        let mut bytes = [0u8; 64];
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let before = UNIT_PANIC_CALLS.load(Ordering::SeqCst);
        let drops_before = UNIT_PAYLOAD_DROPS.load(Ordering::SeqCst);
        let status = unsafe { panic_unit_probe(bytes.as_mut_ptr(), bytes.len() as u32, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_OPAQUE);
        assert_eq!(UNIT_PANIC_CALLS.load(Ordering::SeqCst), before + 1);
        assert_eq!(UNIT_PAYLOAD_DROPS.load(Ordering::SeqCst), drops_before + 1);
        assert_eq!(&bytes[..written as usize], b"<non-string panic payload>");
        assert_eq!(required, written as u64);

        let status = unsafe { normal_after_panic_unit_probe(std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(UNIT_PANIC_CALLS.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn normal_call_clears_lengths_and_runs_once() {
        let calls = AtomicU32::new(0);
        let mut value = -1;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe {
            contain_i32(
                || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    42
                },
                &mut value,
                std::ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, PANIC_BOUNDARY_NORMAL);
        assert_eq!(value, 42);
        assert_eq!((written, required), (0, 0));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn invalid_buffer_resets_outputs_without_running_body() {
        let calls = AtomicU32::new(0);
        let mut value = -1;
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe {
            contain_i32(
                || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    42
                },
                &mut value,
                std::ptr::null_mut(),
                1,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, PANIC_BOUNDARY_INVALID);
        assert_eq!((written, required), (0, 0));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn panic_payload_is_dropped_before_return() {
        static DROPS: AtomicU32 = AtomicU32::new(0);
        let calls = AtomicU32::new(0);
        struct Payload;
        impl Drop for Payload {
            fn drop(&mut self) {
                DROPS.fetch_add(1, Ordering::SeqCst);
            }
        }

        let mut value = -1;
        let mut bytes = [0u8; 64];
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe {
            contain_i32(
                || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    std::panic::panic_any(Payload)
                },
                &mut value,
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, PANIC_BOUNDARY_OPAQUE);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
        assert_eq!(&bytes[..written as usize], b"<non-string panic payload>");
    }

    #[test]
    fn empty_string_panic_is_a_valid_diagnostic() {
        let mut value = 0;
        let mut bytes = [0u8; 1];
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let status = unsafe { contain_i32(|| std::panic::panic_any(String::new()), &mut value, bytes.as_mut_ptr(), bytes.len() as u32, &mut written, &mut required) };
        assert_eq!(status, PANIC_BOUNDARY_CAUGHT);
        assert_eq!((written, required), (0, 0));
    }

    #[test]
    fn truncation_stops_on_utf8_boundary() {
        let mut value = 0;
        let mut bytes = [0u8; 20];
        let mut written = 0;
        let mut required = 0;
        let status = unsafe {
            contain_i32(|| std::panic::panic_any(String::from("unicode diagnostic ☃")), &mut value, bytes.as_mut_ptr(), bytes.len() as u32, &mut written, &mut required)
        };
        assert_eq!(status, PANIC_BOUNDARY_TRUNCATED);
        assert_eq!((written, required), (19, 22));
        assert_eq!(&bytes[..written as usize], b"unicode diagnostic ");
    }
}
