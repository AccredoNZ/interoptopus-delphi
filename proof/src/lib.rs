//! Phase 1 raw declaration and layout proof inventory.
//!
//! The crate deliberately keeps conversion code out of this phase.  Every
//! registered item is a small deterministic probe that lets the generated
//! Delphi declarations be exercised after linking.

use interoptopus::inventory::RustInventory;
use interoptopus::{builtins_string, builtins_vec, builtins_wire, callback, constant, extra_type, ffi, function, guard, service};
use interoptopus_delphi_types::{ByteBool, Currency, LongBool, TDateTime, WordBool};
use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

static PANIC_BOUNDARY_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_ARITY_CALLS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_UNIT_CALLS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_UNIT_LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static PANIC_BOUNDARY_UNIT_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_UNIT_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);
static PANIC_BOUNDARY_UNIT_PROTOCOL_CALLS: AtomicU32 = AtomicU32::new(0);

struct PanicBoundaryGuard;
impl Drop for PanicBoundaryGuard {
    fn drop(&mut self) {
        PANIC_BOUNDARY_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct PanicBoundaryUnitGuard;
impl Drop for PanicBoundaryUnitGuard {
    fn drop(&mut self) {
        PANIC_BOUNDARY_UNIT_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_zero() -> i32 {
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        73
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_zero_panic() -> i32 {
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        std::panic::panic_any("zero-input diagnostic")
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pair(first: i32, second: i32) -> i32 {
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        if (first, second) == (9, 4) {
            std::panic::panic_any("ordered pair diagnostic")
        }
        first * 100 + second
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_five(first: i32, second: i32, third: i32, fourth: i32, fifth: i32) -> i32 {
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        if (first, second, third, fourth, fifth) == (9, 8, 7, 6, 5) {
            std::panic::panic_any("ordered five-input diagnostic")
        }
        first * 10_000 + second * 1_000 + third * 100 + fourth * 10 + fifth
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unsigned(input: u32) -> i32 {
        let _guard = PanicBoundaryGuard;
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => 101,
            2_147_483_647 => 202,
            2_147_483_648 => 303,
            u32::MAX => std::panic::panic_any(PanicBoundaryPayload { bytes: vec![0x75; 48] }),
            _ => -1,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_mixed(first: i32, second: u32, third: i32, fourth: u32, fifth: i32) -> i32 {
        let _guard = PanicBoundaryGuard;
        PANIC_BOUNDARY_ARITY_CALLS.fetch_add(1, Ordering::SeqCst);
        if (first, second, third, fourth, fifth) == (-7, 2_147_483_648, 11, u32::MAX, -13) {
            81_357
        } else if (first, second, third, fourth, fifth) == (9, u32::MAX, 7, 2_147_483_648, 5) {
            std::panic::panic_any(PanicBoundaryPayload { bytes: vec![0x6d; 48] })
        } else {
            -1
        }
    }
}

struct PanicBoundaryPayload {
    bytes: Vec<u8>,
}
impl Drop for PanicBoundaryPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        PANIC_BOUNDARY_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct PanicBoundaryUnitPayload {
    bytes: Vec<u8>,
}
impl Drop for PanicBoundaryUnitPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        PANIC_BOUNDARY_UNIT_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unit_zero() -> () {
        let _guard = PanicBoundaryUnitGuard;
        PANIC_BOUNDARY_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        PANIC_BOUNDARY_UNIT_LAST.store(700, Ordering::SeqCst);
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unit_zero_panic() -> () {
        let _guard = PanicBoundaryUnitGuard;
        PANIC_BOUNDARY_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        PANIC_BOUNDARY_UNIT_LAST.store(701, Ordering::SeqCst);
        std::panic::panic_any(PanicBoundaryUnitPayload { bytes: vec![0x6b; 96] })
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unit_pair(first: i32, second: i32) -> () {
        let _guard = PanicBoundaryUnitGuard;
        PANIC_BOUNDARY_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        PANIC_BOUNDARY_UNIT_LAST.store(first * 100 + second, Ordering::SeqCst);
        if (first, second) == (9, 4) {
            std::panic::panic_any("ordered unit pair diagnostic")
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unit_unsigned(input: u32) -> () {
        let _guard = PanicBoundaryUnitGuard;
        PANIC_BOUNDARY_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        let result = match input {
            0 => 1000,
            2_147_483_647 => 1001,
            2_147_483_648 => 1002,
            u32::MAX => 1003,
            _ => -1,
        };
        PANIC_BOUNDARY_UNIT_LAST.store(result, Ordering::SeqCst);
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_unit_mixed(first: i32, second: u32, third: i32, fourth: u32, fifth: i32) -> () {
        let _guard = PanicBoundaryUnitGuard;
        PANIC_BOUNDARY_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        if (first, second, third, fourth, fifth) == (-7, 2_147_483_648, 11, u32::MAX, -13) {
            PANIC_BOUNDARY_UNIT_LAST.store(81_357, Ordering::SeqCst);
        } else if (first, second, third, fourth, fifth) == (9, u32::MAX, 7, 2_147_483_648, 5) {
            std::panic::panic_any(PanicBoundaryUnitPayload { bytes: vec![0x6d; 48] })
        } else {
            PANIC_BOUNDARY_UNIT_LAST.store(-1, Ordering::SeqCst);
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary(input: i32) -> i32 {
        let _guard = PanicBoundaryGuard;
        match input {
            0 => 42,
            1 => std::panic::panic_any("static diagnostic"),
            2 => std::panic::panic_any(String::from("owned diagnostic")),
            3 => std::panic::panic_any(PanicBoundaryPayload { bytes: vec![0x5a; 128] }),
            4 => std::panic::panic_any(String::from("unicode diagnostic ☃")),
            5 => std::panic::panic_any(String::from("embedded\0nul")),
            6 => std::panic::panic_any("x".repeat(1100)),
            7 => std::panic::panic_any(String::new()),
            _ => input,
        }
    }
}

/// Returns deliberately malformed responses for generated protocol validation.
///
/// # Safety
/// Every non-null output pointer must be writable and pairwise distinct. When
/// capacity is nonzero, buffer must be writable for capacity bytes and disjoint
/// from all output pointers.
#[interoptopus_delphi_types::ffi]
pub unsafe fn proof_panic_boundary_protocol(mode: i32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
    if result_out.is_null() || written.is_null() || required_out.is_null() {
        return 4;
    }
    if capacity != 0 && buffer.is_null() {
        return 4;
    }
    unsafe {
        *result_out = -1;
        *written = 0;
        std::ptr::write_unaligned(required_out, 0);
        if capacity != 0 {
            *buffer = b'x';
        }
        match mode {
            0 => 9,
            1 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 1);
                0
            }
            2 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 2);
                1
            }
            3 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 1);
                2
            }
            4 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 2);
                3
            }
            5 => {
                *written = 1025;
                std::ptr::write_unaligned(required_out, 1025);
                1
            }
            _ => 9,
        }
    }
}

/// Returns deliberately malformed responses for unit panic-boundary validation.
///
/// # Safety
/// Every non-null output pointer must be writable and pairwise distinct. When
/// capacity is nonzero, buffer must be writable for capacity bytes and disjoint
/// from all output pointers.
#[interoptopus_delphi_types::ffi]
pub unsafe fn proof_panic_boundary_unit_protocol(mode: i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
    PANIC_BOUNDARY_UNIT_PROTOCOL_CALLS.fetch_add(1, Ordering::SeqCst);
    if written.is_null() || required_out.is_null() {
        return 4;
    }
    if capacity != 0 && buffer.is_null() {
        return 4;
    }
    // SAFETY: The caller contract requires writable, pairwise-distinct outputs and a disjoint buffer.
    unsafe {
        *written = 0;
        std::ptr::write_unaligned(required_out, 0);
        if capacity != 0 {
            *buffer = b'x';
        }
        match mode {
            0 => 9,
            1 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 1);
                0
            }
            2 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 2);
                1
            }
            3 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 1);
                2
            }
            4 => {
                *written = 1;
                std::ptr::write_unaligned(required_out, 2);
                3
            }
            5 => {
                *written = 1025;
                std::ptr::write_unaligned(required_out, 1025);
                1
            }
            _ => 9,
        }
    }
}

#[ffi]
pub fn proof_panic_boundary_unit_protocol_calls() -> u32 {
    PANIC_BOUNDARY_UNIT_PROTOCOL_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_unit_calls() -> u32 {
    PANIC_BOUNDARY_UNIT_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_unit_last() -> i32 {
    PANIC_BOUNDARY_UNIT_LAST.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_unit_guard_drops() -> u32 {
    PANIC_BOUNDARY_UNIT_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_unit_payload_drops() -> u32 {
    PANIC_BOUNDARY_UNIT_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_guard_drops() -> u32 {
    PANIC_BOUNDARY_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_payload_drops() -> u32 {
    PANIC_BOUNDARY_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_is_panicking() -> bool {
    std::thread::panicking()
}

#[ffi]
pub fn proof_panic_boundary_arity_calls() -> u32 {
    PANIC_BOUNDARY_ARITY_CALLS.load(Ordering::SeqCst)
}

mod compiler_layout;
#[rustfmt::skip]
#[path = "kit/stack.rs"]
mod kit;
mod service_disposal;

pub use service_disposal::{
    CallbackCtorService, SharedZstService, UniqueZstService, proof_callback_ctor_service_drops, proof_callback_ctor_service_live, proof_opaque_pointer_echo,
    proof_service_body_calls, proof_service_buffer_drops, proof_service_call, proof_service_create, proof_service_dispose, proof_service_drops,
    proof_shared_zst_service_drops, proof_unique_zst_service_drops,
};

pub fn compiler_layout_report() -> String {
    compiler_layout::report()
}

#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R1 {
    pub bytes: [u8; 1],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R2 {
    pub bytes: [u8; 2],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R3 {
    pub bytes: [u8; 3],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R4 {
    pub bytes: [u8; 4],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R5 {
    pub bytes: [u8; 5],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R6 {
    pub bytes: [u8; 6],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R7 {
    pub bytes: [u8; 7],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R8 {
    pub bytes: [u8; 8],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R12 {
    pub bytes: [u8; 12],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R16 {
    pub bytes: [u8; 16],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R24 {
    pub bytes: [u8; 24],
}
#[ffi]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct R32 {
    pub bytes: [u8; 32],
}

#[ffi]
pub struct Pair {
    pub a: i32,
    pub b: i32,
}

#[ffi]
pub struct FloatPair {
    pub first: f32,
    pub second: f64,
}

#[ffi]
pub struct FixedArray {
    pub values: [u32; 4],
}

#[ffi]
pub struct SliceCarrier {
    pub data: *const u8,
    pub len: u64,
}

#[ffi]
pub struct OwnedCarrier {
    pub data: *mut u8,
    pub len: u64,
    pub capacity: u64,
}

#[ffi]
pub enum Fieldless {
    Zero,
    One,
    Two,
}

#[ffi]
pub enum Payload {
    Empty,
    Number(u32),
    Pair(u64),
}

#[ffi]
pub enum IxError {
    Negative,
    Invalid,
}

#[ffi(opaque)]
pub struct OpaqueHandle {
    input: u32,
}

#[ffi(service)]
pub struct ProbeService {
    input: u32,
}

#[ffi]
impl ProbeService {
    pub fn world() -> ffi::Result<Self, IxError> {
        ffi::Ok(Self { input: 42 })
    }

    pub fn from_input(input: u32) -> ffi::Result<Self, IxError> {
        ffi::Ok(Self { input })
    }

    pub fn create(input: u32) -> ffi::Result<Self, IxError> {
        ffi::Ok(Self { input })
    }

    pub fn get_input(&self) -> u32 {
        self.input
    }

    pub fn try_value(&self, mode: u32) -> ffi::Result<u32, IxError> {
        SERVICE_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
        match mode {
            0 => ffi::Err(IxError::Invalid),
            2 => ffi::Result::Panic,
            3 => ffi::Result::Null,
            _ => ffi::Ok(self.input + mode),
        }
    }
}

static SERVICE_CALL_COUNT: AtomicU32 = AtomicU32::new(0);

#[ffi]
pub fn proof_service_call_count_reset() {
    SERVICE_CALL_COUNT.store(0, Ordering::SeqCst);
}

#[ffi]
pub fn proof_service_call_count() -> u32 {
    SERVICE_CALL_COUNT.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

#[ffi]
pub fn proof_panic() {
    panic!("intentional Rust panic from Delphi integration test");
}

#[ffi]
pub fn proof_r1(input: R1, tag: u32) -> R1 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r2(input: R2, tag: u32) -> R2 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r3(input: R3, tag: u32) -> R3 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r4(input: R4, tag: u32) -> R4 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r5(input: R5, tag: u32) -> R5 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r6(input: R6, tag: u32) -> R6 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r7(input: R7, tag: u32) -> R7 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r12(input: R12, tag: u32) -> R12 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r16(input: R16, tag: u32) -> R16 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r24(input: R24, tag: u32) -> R24 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}
#[ffi]
pub fn proof_r32(input: R32, tag: u32) -> R32 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    input
}

#[ffi]
pub fn proof_bytes(seed: u8, tag: u32) -> R8 {
    LAST_TAG.store(tag, std::sync::atomic::Ordering::Relaxed);
    R8 { bytes: std::array::from_fn(|i| seed.wrapping_add(i as u8)) }
}

#[ffi]
pub const PROOF_MAGIC: u32 = 0xA90_1756;

#[ffi]
pub fn proof_pair(input: Pair) -> Pair {
    Pair { a: input.b, b: input.a }
}

#[ffi]
pub fn proof_float(input: FloatPair) -> FloatPair {
    FloatPair { first: input.first + 1.0, second: input.second + 1.0 }
}

#[ffi]
pub fn proof_fixed_array(input: FixedArray) -> FixedArray {
    input
}

#[ffi]
pub fn proof_fieldless(input: Fieldless) -> Fieldless {
    input
}

#[ffi]
pub fn proof_payload(input: Payload) -> Payload {
    input
}

#[ffi]
pub fn proof_slice(input: ffi::Slice<u8>) -> u64 {
    input.as_slice().iter().map(|item| u64::from(*item)).sum()
}

static CSTR_OUTPUT: &[u8] = "Kōwhai café 東京\0".as_bytes();

#[ffi]
pub fn proof_cstr_output() -> ffi::CStrPtr<'static> {
    unsafe { ffi::CStrPtr::from_cstr(CStr::from_bytes_with_nul_unchecked(CSTR_OUTPUT)) }
}

static SLICE_OUTPUT: [u8; 3] = [4, 5, 6];

#[ffi]
pub fn proof_slice_output() -> ffi::Slice<'static, u8> {
    ffi::Slice::from_slice(&SLICE_OUTPUT)
}

static mut SLICE_MUT_OUTPUT: [u8; 3] = [7, 8, 9];

/// Returns the mutable slice fixture.
///
/// # Safety
/// The caller must provide exclusive access to the fixture buffer for as long
/// as the returned carrier is live. The carrier must not be used concurrently
/// with another carrier returned by this function.
#[interoptopus_delphi_types::ffi]
pub unsafe fn proof_slice_mut_output() -> ffi::SliceMut<'static, u8> {
    let data = std::ptr::addr_of_mut!(SLICE_MUT_OUTPUT).cast::<u8>();
    let slice = unsafe { std::slice::from_raw_parts_mut(data, 3) };
    ffi::SliceMut::from_slice(slice)
}

#[ffi]
pub fn proof_str(input: ffi::CStrPtr) -> u64 {
    input.as_str().map_or(0, |text| text.chars().count() as u64)
}

#[ffi]
pub fn proof_option(input: ffi::Option<u32>) -> ffi::Option<u32> {
    input
}

#[ffi]
pub fn proof_result(input: u32) -> ffi::Result<u32, IxError> {
    if input == 0 { ffi::Err(IxError::Invalid) } else { ffi::Ok(input) }
}

callback!(ProofCallback(input: u32));
callback!(ReturningCallback(input: u32) -> u32);
callback!(NamedR8Callback(input: u32) -> R8);
callback!(NamedCurrencyCallback(input: u32) -> Currency);

#[ffi]
pub fn proof_callback(callback: ProofCallback, input: u32) {
    callback.call(input);
}

struct CallbackDropGuard;

impl Drop for CallbackDropGuard {
    fn drop(&mut self) {
        CALLBACK_DROP_COUNT.fetch_add(1, Ordering::SeqCst);
    }
}

static CALLBACK_DROP_COUNT: AtomicU32 = AtomicU32::new(0);
static CALLBACK_RESULT: AtomicU32 = AtomicU32::new(0);
static CALLBACK_PAIR_FIRST_RESULT: AtomicU32 = AtomicU32::new(0);
static CALLBACK_PAIR_SECOND_RESULT: AtomicU32 = AtomicU32::new(0);
static NAMED_R8_VALID: AtomicU32 = AtomicU32::new(0);
static NAMED_CURRENCY_VALID: AtomicU32 = AtomicU32::new(0);

#[ffi]
pub fn proof_callback_drop_reset() {
    CALLBACK_DROP_COUNT.store(0, Ordering::SeqCst);
    CALLBACK_RESULT.store(0, Ordering::SeqCst);
    CALLBACK_PAIR_FIRST_RESULT.store(0, Ordering::SeqCst);
    CALLBACK_PAIR_SECOND_RESULT.store(0, Ordering::SeqCst);
    NAMED_R8_VALID.store(0, Ordering::SeqCst);
    NAMED_CURRENCY_VALID.store(0, Ordering::SeqCst);
}

#[ffi]
pub fn proof_callback_drop_count() -> u32 {
    CALLBACK_DROP_COUNT.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_callback_result() -> u32 {
    CALLBACK_RESULT.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_callback_pair_first_result() -> u32 {
    CALLBACK_PAIR_FIRST_RESULT.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_callback_pair_second_result() -> u32 {
    CALLBACK_PAIR_SECOND_RESULT.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_named_r8_valid() -> u32 {
    NAMED_R8_VALID.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_named_currency_valid() -> u32 {
    NAMED_CURRENCY_VALID.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_callback_drop(callback: ReturningCallback, input: u32) -> u32 {
    let _guard = CallbackDropGuard;
    let result = callback.call(input);
    CALLBACK_RESULT.store(result, Ordering::SeqCst);
    result
}

#[ffi]
pub fn proof_callback_repeat(callback: ReturningCallback, input: u32) -> u32 {
    let _guard = CallbackDropGuard;
    let first = callback.call(input);
    let second = callback.call(input.wrapping_add(1));
    let result = first.wrapping_add(second);
    CALLBACK_RESULT.store(result, Ordering::SeqCst);
    result
}

#[ffi]
pub fn proof_callback_pair(first: ReturningCallback, second: ReturningCallback, input: u32) -> u32 {
    let _guard = CallbackDropGuard;
    let first_result = first.call(input);
    CALLBACK_PAIR_FIRST_RESULT.store(first_result, Ordering::SeqCst);
    let second_result = second.call(input.wrapping_add(1));
    CALLBACK_PAIR_SECOND_RESULT.store(second_result, Ordering::SeqCst);
    let result = first_result.wrapping_add(second_result);
    CALLBACK_RESULT.store(result, Ordering::SeqCst);
    result
}

#[ffi]
pub fn proof_named_callback_shapes(r8: NamedR8Callback, currency: NamedCurrencyCallback, tag: u32) -> u32 {
    let _guard = CallbackDropGuard;
    NAMED_R8_VALID.store(0, Ordering::SeqCst);
    NAMED_CURRENCY_VALID.store(0, Ordering::SeqCst);
    let r8_value = r8.call(tag);
    let expected_r8 = R8 { bytes: [0x44, 0x33, 0x22, 0x11, 0xA5, 0x5A, 0xC3, 0x3C] };
    let r8_valid = r8_value.bytes == expected_r8.bytes;
    NAMED_R8_VALID.store(u32::from(r8_valid), Ordering::SeqCst);
    let currency_value = currency.call(tag);
    let expected_currency = Currency::new(-123_456_789_012_345);
    let currency_valid = currency_value == expected_currency;
    NAMED_CURRENCY_VALID.store(u32::from(currency_valid), Ordering::SeqCst);
    let result = u32::from(r8_valid && currency_valid);
    CALLBACK_RESULT.store(result, Ordering::SeqCst);
    result
}

#[ffi]
pub fn proof_handle(input: u32) -> *mut OpaqueHandle {
    Box::into_raw(Box::new(OpaqueHandle { input }))
}

/// Reads the value stored in an opaque handle.
///
/// # Safety
/// `input` must be null or point to a live `OpaqueHandle` allocated by
/// [`fn@proof_handle`]. The pointed-to handle must remain valid for the duration
/// of this call.
#[interoptopus_delphi_types::ffi]
pub unsafe fn proof_handle_value(input: *const OpaqueHandle) -> u32 {
    unsafe { input.as_ref().map_or(0, |handle| handle.input) }
}

/// Destroys an opaque handle.
///
/// # Safety
/// `input` must be null or a pointer returned by [`fn@proof_handle`] that has not
/// already been destroyed. No other code may access the handle after this call.
#[interoptopus_delphi_types::ffi]
pub unsafe fn proof_handle_destroy(input: *mut OpaqueHandle) {
    if !input.is_null() {
        unsafe {
            drop(Box::from_raw(input));
        }
    }
}

#[ffi]
pub fn proof_same_bits_currency(input: i64) -> i64 {
    input
}

#[ffi]
pub fn proof_same_bits_datetime(input: f64) -> f64 {
    input
}

#[ffi]
pub fn proof_same_bits_byte_bool(input: u8) -> u8 {
    input
}

#[ffi]
pub fn proof_same_bits_word_bool(input: u16) -> u16 {
    input
}

#[ffi]
pub fn proof_same_bits_long_bool(input: u32) -> u32 {
    input
}

#[ffi]
pub fn proof_currency(input: Currency) -> Currency {
    input
}
#[ffi]
pub fn proof_datetime(input: TDateTime) -> TDateTime {
    input
}
#[ffi]
pub fn proof_byte_bool(input: ByteBool) -> ByteBool {
    input
}
#[ffi]
pub fn proof_word_bool(input: WordBool) -> WordBool {
    input
}
#[ffi]
pub fn proof_long_bool(input: LongBool) -> LongBool {
    input
}

#[ffi]
pub fn proof_vec(input: ffi::Vec<u32>) -> ffi::Vec<u32> {
    input
}

#[ffi]
pub fn proof_vec_i32(input: ffi::Vec<i32>) -> ffi::Vec<i32> {
    let mut value = input.into_vec();
    for item in &mut value {
        *item += 10;
    }
    ffi::Vec::from_vec(value)
}

#[ffi(packed)]
pub struct PackedRecord {
    pub octet: u8,
    pub number: u32,
}

#[ffi(transparent)]
pub struct TransparentRecord {
    pub number: u32,
}

#[ffi]
#[repr(C, align(8))]
pub struct AlignedRecord {
    pub bytes: [u8; 8],
}

#[ffi]
pub struct SameBitsRecord {
    pub currency: Currency,
    pub date: TDateTime,
    pub byte_flag: ByteBool,
    pub word_flag: WordBool,
    pub long_flag: LongBool,
}

#[ffi]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireNested {
    pub title: String,
    pub values: Vec<i32>,
    pub maybe: Option<String>,
}

#[ffi]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecordKey {
    pub code: u32,
    pub flag: u8,
}

#[ffi]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OuterRecordKey {
    pub inner: RecordKey,
    pub trailing: u16,
}

#[ffi]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WireSameBits {
    pub currency: Currency,
    pub date: TDateTime,
    pub byte_flag: ByteBool,
    pub word_flag: WordBool,
    pub long_flag: LongBool,
}

#[ffi]
pub fn proof_aligned(input: AlignedRecord) -> AlignedRecord {
    input
}
#[ffi]
pub fn proof_same_bits_record(input: SameBitsRecord) -> SameBitsRecord {
    input
}

#[ffi]
pub struct Primitives {
    pub u8_value: u8,
    pub i8_value: i8,
    pub u16_value: u16,
    pub i16_value: i16,
    pub u32_value: u32,
    pub i32_value: i32,
    pub u64_value: u64,
    pub i64_value: i64,
    pub usize_value: usize,
    pub isize_value: isize,
    pub f32_value: f32,
    pub f64_value: f64,
    pub bool_value: ffi::Bool,
    pub char_value: ffi::CChar,
}

#[ffi]
pub fn proof_primitives(input: Primitives) -> Primitives {
    input
}
#[ffi]
pub fn proof_packed(input: PackedRecord) -> PackedRecord {
    input
}
#[ffi]
pub fn proof_transparent(input: TransparentRecord) -> TransparentRecord {
    input
}
#[ffi]
pub fn proof_function_pointer(callback: extern "C" fn(u32) -> u32, input: u32) -> u32 {
    callback(input)
}
#[ffi]
pub fn proof_void_function_pointer(callback: extern "C" fn(u32), input: u32) {
    callback(input);
}
#[ffi]
pub fn proof_slice_mut(mut input: ffi::SliceMut<u8>) {
    for byte in input.as_slice_mut() {
        *byte = byte.wrapping_add(1);
    }
}
#[ffi]
pub fn proof_string(input: ffi::String) -> ffi::String {
    input
}
#[ffi]
pub fn proof_wire(input: interoptopus::wire::Wire<u32>) -> interoptopus::wire::Wire<u32> {
    input
}
#[ffi]
pub fn proof_result_tag(tag: u32) -> ffi::Result<u32, IxError> {
    match tag {
        0 => ffi::Ok(42),
        1 => ffi::Err(IxError::Invalid),
        2 => ffi::Result::Panic,
        _ => ffi::Result::Null,
    }
}

#[ffi]
pub fn proof_wire_string(mut input: interoptopus::wire::Wire<String>) -> interoptopus::wire::Wire<String> {
    let mut value = input.unwire();
    value.push_str("::rust");
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_vec(mut input: interoptopus::wire::Wire<Vec<i32>>) -> interoptopus::wire::Wire<Vec<i32>> {
    let mut value = input.unwire();
    for item in &mut value {
        *item += 10;
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_map(mut input: interoptopus::wire::Wire<HashMap<String, Vec<i32>>>) -> interoptopus::wire::Wire<HashMap<String, Vec<i32>>> {
    let mut value = input.unwire();
    for items in value.values_mut() {
        for item in items {
            *item += 10;
        }
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_vec_map(mut input: interoptopus::wire::Wire<Vec<HashMap<String, i32>>>) -> interoptopus::wire::Wire<Vec<HashMap<String, i32>>> {
    let mut value = input.unwire();
    for map in &mut value {
        for item in map.values_mut() {
            *item += 10;
        }
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_vec_map_output() -> interoptopus::wire::Wire<Vec<HashMap<String, i32>>> {
    PREPARED_VEC_MAP.lock().unwrap().take().expect("prepared Vec map output")
}

type PreparedVecMap = interoptopus::wire::Wire<Vec<HashMap<String, i32>>>;

static PREPARED_VEC_MAP: Mutex<Option<PreparedVecMap>> = Mutex::new(None);

#[ffi]
pub fn proof_wire_vec_map_prepare() {
    let first = HashMap::new();
    let mut second = HashMap::new();
    second.insert("second".to_string(), 2);
    *PREPARED_VEC_MAP.lock().unwrap() = Some(interoptopus::wire::Wire::from(vec![first, second]));
}

#[ffi]
pub fn proof_wire_nested_map(
    mut input: interoptopus::wire::Wire<HashMap<String, HashMap<String, i32>>>,
) -> interoptopus::wire::Wire<HashMap<String, HashMap<String, i32>>> {
    let mut value = input.unwire();
    for inner in value.values_mut() {
        for item in inner.values_mut() {
            *item += 1;
        }
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_option(mut input: interoptopus::wire::Wire<Option<String>>) -> interoptopus::wire::Wire<Option<String>> {
    let value = input.unwire().map(|mut text| {
        text.push_str("::rust");
        text
    });
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_nested(mut input: interoptopus::wire::Wire<WireNested>) -> interoptopus::wire::Wire<WireNested> {
    let mut value = input.unwire();
    value.title.push_str("::rust");
    for item in &mut value.values {
        *item += 1;
    }
    if let Some(text) = &mut value.maybe {
        text.push_str("::rust");
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_record_map(mut input: interoptopus::wire::Wire<HashMap<RecordKey, i32>>) -> interoptopus::wire::Wire<HashMap<RecordKey, i32>> {
    let mut value = input.unwire();
    for item in value.values_mut() {
        *item += 100;
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_outer_record_map(mut input: interoptopus::wire::Wire<HashMap<OuterRecordKey, i32>>) -> interoptopus::wire::Wire<HashMap<OuterRecordKey, i32>> {
    let mut value = input.unwire();
    for item in value.values_mut() {
        *item += 100;
    }
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_wire_same_bits(mut input: interoptopus::wire::Wire<WireSameBits>) -> interoptopus::wire::Wire<WireSameBits> {
    let value = input.unwire();
    assert_eq!(value.currency.get(), -1_234_567);
    assert_eq!(value.date.get(), 45_200.25);
    assert_eq!(value.byte_flag.get(), 2);
    assert_eq!(value.word_flag.get(), 0x1234);
    assert_eq!(value.long_flag.get(), 0x1234_5678);
    interoptopus::wire::Wire::from(value)
}

#[ffi]
pub fn proof_result_string(input: u32) -> ffi::Result<ffi::String, IxError> {
    match input {
        0 => ffi::Err(IxError::Invalid),
        1 => ffi::Ok(ffi::String::from_string("Kōwhai café 東京".to_string())),
        2 => ffi::Result::Panic,
        _ => ffi::Result::Null,
    }
}

#[ffi]
pub fn proof_result_wire(input: u32) -> ffi::Result<interoptopus::wire::Wire<WireNested>, IxError> {
    match input {
        0 => ffi::Ok(interoptopus::wire::Wire::from(WireNested { title: "Kōwhai café 東京".to_string(), values: vec![1, -2, 3], maybe: Some("ok".to_string()) })),
        1 => ffi::Err(IxError::Invalid),
        2 => ffi::Result::Panic,
        _ => ffi::Result::Null,
    }
}

#[ffi]
pub fn proof_wire_malformed() -> interoptopus::wire::Wire<WireNested> {
    let mut value = interoptopus::wire::Wire::from(WireNested { title: "Kōwhai café 東京".to_string(), values: vec![1, -2, 3], maybe: Some(String::new()) });
    let base = &mut value as *mut _ as *mut u8;
    unsafe {
        let len = base.add(std::mem::size_of::<*mut u8>()) as *mut i32;
        *len = (*len).saturating_sub(1);
    }
    value
}

#[ffi]
pub fn proof_wire_nested_map_malformed() -> interoptopus::wire::Wire<HashMap<String, HashMap<String, i32>>> {
    let mut first = HashMap::new();
    first.insert("one".to_string(), 1);
    first.insert("two".to_string(), 2);
    let mut second = HashMap::new();
    second.insert("two".to_string(), 2);
    second.insert("three".to_string(), 3);
    let mut outer = HashMap::new();
    outer.insert("first".to_string(), first);
    outer.insert("second".to_string(), second);
    let mut value = interoptopus::wire::Wire::from(outer);
    let base = &mut value as *mut _ as *mut u8;
    unsafe {
        let data = *(base as *mut *mut u8);
        let len = *(base.add(std::mem::size_of::<*mut u8>()) as *mut i32) as usize;
        let bytes = std::slice::from_raw_parts(data, len);
        let read_u32 = |bytes: &[u8], offset: &mut usize| {
            let result = u32::from_le_bytes(bytes[*offset..*offset + 4].try_into().unwrap());
            *offset += 4;
            result as usize
        };
        let read_string = |bytes: &[u8], offset: &mut usize| -> String {
            let size = read_u32(bytes, offset);
            let value = String::from_utf8(bytes[*offset..*offset + size].to_vec()).unwrap();
            *offset += size;
            value
        };
        let mut offset = 0;
        let count = read_u32(bytes, &mut offset);
        assert_eq!(count, 2);
        let mut first_child_end = 0;
        let mut second_first_pair_end = 0;
        let mut second_partial_pair_start = 0;
        for outer_index in 0..count {
            let _outer_key = read_string(bytes, &mut offset);
            let inner_count = read_u32(bytes, &mut offset);
            assert_eq!(inner_count, 2);
            for inner_index in 0..inner_count {
                if outer_index == 1 && inner_index == 1 {
                    second_partial_pair_start = offset;
                }
                let _inner_key = read_string(bytes, &mut offset);
                offset += 4;
                if outer_index == 0 && inner_index == 1 {
                    first_child_end = offset;
                }
                if outer_index == 1 && inner_index == 0 {
                    second_first_pair_end = offset;
                }
            }
        }
        assert!(first_child_end > 0);
        assert!(second_first_pair_end > 0);
        assert_eq!(second_partial_pair_start, second_first_pair_end);
        assert!(second_partial_pair_start + 1 < len);
        *(base.add(std::mem::size_of::<*mut u8>()) as *mut i32) = (second_partial_pair_start + 1) as i32;
    }
    value
}

#[cfg(feature = "stale-api")]
#[ffi]
pub fn proof_api_added(input: u32) -> u32 {
    input
}

#[cfg(feature = "unregistered-export")]
#[ffi]
pub fn proof_omitted_export(input: u32) -> u32 {
    input
}

#[cfg(feature = "async-type")]
#[ffi]
pub fn proof_async(callback: interoptopus::pattern::asynk::AsyncCallback<u32>) {
    let _ = callback;
}

static LAST_TAG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[ffi]
pub fn proof_last_tag() -> u32 {
    LAST_TAG.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn ffi_inventory() -> RustInventory {
    let mut inventory = RustInventory::new();
    let _ = inventory
        .register(builtins_string!())
        .register(builtins_vec!(u32))
        .register(builtins_vec!(i32))
        .register(builtins_wire!())
        .register(function!(proof_add))
        .register(function!(proof_panic_boundary))
        .register(function!(proof_panic_boundary_zero))
        .register(function!(proof_panic_boundary_zero_panic))
        .register(function!(proof_panic_boundary_pair))
        .register(function!(proof_panic_boundary_five))
        .register(function!(proof_panic_boundary_unsigned))
        .register(function!(proof_panic_boundary_mixed))
        .register(function!(proof_panic_boundary_unit_zero))
        .register(function!(proof_panic_boundary_unit_zero_panic))
        .register(function!(proof_panic_boundary_unit_pair))
        .register(function!(proof_panic_boundary_unit_unsigned))
        .register(function!(proof_panic_boundary_unit_mixed))
        .register(function!(proof_panic_boundary_unit_protocol))
        .register(function!(proof_panic_boundary_unit_calls))
        .register(function!(proof_panic_boundary_unit_last))
        .register(function!(proof_panic_boundary_unit_guard_drops))
        .register(function!(proof_panic_boundary_unit_payload_drops))
        .register(function!(proof_panic_boundary_unit_protocol_calls))
        .register(function!(proof_panic_boundary_protocol))
        .register(function!(proof_panic_boundary_guard_drops))
        .register(function!(proof_panic_boundary_payload_drops))
        .register(function!(proof_panic_boundary_is_panicking))
        .register(function!(proof_panic_boundary_arity_calls))
        .register(function!(proof_service_create))
        .register(function!(proof_service_call))
        .register(function!(proof_service_dispose))
        .register(function!(proof_service_body_calls))
        .register(function!(proof_service_drops))
        .register(function!(proof_service_buffer_drops))
        .register(function!(proof_callback_ctor_service_drops))
        .register(function!(proof_callback_ctor_service_live))
        .register(function!(proof_unique_zst_service_drops))
        .register(function!(proof_shared_zst_service_drops))
        .register(function!(proof_opaque_pointer_echo))
        .register(service!(CallbackCtorService))
        .register(service!(UniqueZstService))
        .register(service!(SharedZstService))
        .register(function!(proof_last_tag))
        .register(function!(proof_panic))
        .register(function!(proof_r1))
        .register(function!(proof_r2))
        .register(function!(proof_r3))
        .register(function!(proof_r4))
        .register(function!(proof_r5))
        .register(function!(proof_r6))
        .register(function!(proof_r7))
        .register(function!(proof_r12))
        .register(function!(proof_r16))
        .register(function!(proof_r24))
        .register(function!(proof_r32))
        .register(function!(proof_bytes))
        .register(extra_type!(R1))
        .register(extra_type!(R2))
        .register(extra_type!(R3))
        .register(extra_type!(R4))
        .register(extra_type!(R5))
        .register(extra_type!(R6))
        .register(extra_type!(R7))
        .register(extra_type!(R8))
        .register(extra_type!(R12))
        .register(extra_type!(R16))
        .register(extra_type!(R24))
        .register(extra_type!(R32))
        .register(extra_type!(WireNested))
        .register(extra_type!(RecordKey))
        .register(extra_type!(OuterRecordKey))
        .register(extra_type!(WireSameBits))
        .register(extra_type!(ReturningCallback))
        .register(extra_type!(NamedR8Callback))
        .register(extra_type!(NamedCurrencyCallback))
        .register(constant!(PROOF_MAGIC))
        .register(function!(proof_pair))
        .register(function!(proof_float))
        .register(function!(proof_fixed_array))
        .register(function!(proof_fieldless))
        .register(function!(proof_payload))
        .register(function!(proof_slice))
        .register(function!(proof_cstr_output))
        .register(function!(proof_slice_output))
        .register(function!(proof_slice_mut_output))
        .register(function!(proof_str))
        .register(function!(proof_option))
        .register(function!(proof_result))
        .register(function!(proof_callback))
        .register(function!(proof_callback_drop_reset))
        .register(function!(proof_callback_drop_count))
        .register(function!(proof_callback_result))
        .register(function!(proof_callback_pair_first_result))
        .register(function!(proof_callback_pair_second_result))
        .register(function!(proof_callback_drop))
        .register(function!(proof_callback_repeat))
        .register(function!(proof_callback_pair))
        .register(function!(proof_named_r8_valid))
        .register(function!(proof_named_currency_valid))
        .register(function!(proof_named_callback_shapes))
        .register(function!(proof_service_call_count_reset))
        .register(function!(proof_service_call_count))
        .register(function!(proof_handle))
        .register(function!(proof_handle_value))
        .register(function!(proof_handle_destroy))
        .register(function!(proof_same_bits_currency))
        .register(function!(proof_same_bits_datetime))
        .register(function!(proof_same_bits_byte_bool))
        .register(function!(proof_same_bits_word_bool))
        .register(function!(proof_same_bits_long_bool))
        .register(function!(proof_currency))
        .register(function!(proof_datetime))
        .register(function!(proof_byte_bool))
        .register(function!(proof_word_bool))
        .register(function!(proof_long_bool))
        .register(function!(proof_vec))
        .register(function!(proof_vec_i32))
        .register(function!(proof_primitives))
        .register(function!(proof_aligned))
        .register(function!(proof_same_bits_record))
        .register(function!(proof_packed))
        .register(function!(proof_transparent))
        .register(function!(proof_function_pointer))
        .register(function!(proof_void_function_pointer))
        .register(function!(proof_slice_mut))
        .register(function!(proof_string))
        .register(function!(proof_wire))
        .register(function!(proof_wire_string))
        .register(function!(proof_wire_vec))
        .register(function!(proof_wire_map))
        .register(function!(proof_wire_vec_map))
        .register(function!(proof_wire_vec_map_output))
        .register(function!(proof_wire_vec_map_prepare))
        .register(function!(proof_wire_nested_map))
        .register(function!(proof_wire_nested_map_malformed))
        .register(function!(proof_wire_option))
        .register(function!(proof_wire_nested))
        .register(function!(proof_wire_record_map))
        .register(function!(proof_wire_outer_record_map))
        .register(function!(proof_wire_same_bits))
        .register(function!(proof_wire_malformed))
        .register(function!(proof_result_string))
        .register(function!(proof_result_wire))
        .register(function!(proof_result_tag))
        .register(service!(ProbeService))
        .register(function!(proof_panic_boundary_scalar_bool))
        .register(function!(proof_panic_boundary_scalar_u8))
        .register(function!(proof_panic_boundary_scalar_u16))
        .register(function!(proof_panic_boundary_scalar_u32))
        .register(function!(proof_panic_boundary_scalar_u64))
        .register(function!(proof_panic_boundary_scalar_usize))
        .register(function!(proof_panic_boundary_scalar_i8))
        .register(function!(proof_panic_boundary_scalar_i16))
        .register(function!(proof_panic_boundary_scalar_i32))
        .register(function!(proof_panic_boundary_scalar_i64))
        .register(function!(proof_panic_boundary_scalar_isize))
        .register(function!(proof_panic_boundary_scalar_f32))
        .register(function!(proof_panic_boundary_scalar_f64))
        .register(function!(proof_panic_boundary_scalar_mixed))
        .register(function!(proof_panic_boundary_scalar_unit_mixed))
        .register(function!(proof_panic_boundary_scalar_unit_panic))
        .register(function!(proof_panic_boundary_scalar_panic_bool))
        .register(function!(proof_panic_boundary_scalar_panic_u8))
        .register(function!(proof_panic_boundary_scalar_panic_u16))
        .register(function!(proof_panic_boundary_scalar_panic_u32))
        .register(function!(proof_panic_boundary_scalar_panic_u64))
        .register(function!(proof_panic_boundary_scalar_panic_usize))
        .register(function!(proof_panic_boundary_scalar_panic_i8))
        .register(function!(proof_panic_boundary_scalar_panic_i16))
        .register(function!(proof_panic_boundary_scalar_panic_i32))
        .register(function!(proof_panic_boundary_scalar_panic_i64))
        .register(function!(proof_panic_boundary_scalar_panic_isize))
        .register(function!(proof_panic_boundary_scalar_panic_f32))
        .register(function!(proof_panic_boundary_scalar_panic_f64))
        .register(function!(proof_panic_boundary_scalar_normal_calls))
        .register(function!(proof_panic_boundary_scalar_mixed_calls))
        .register(function!(proof_panic_boundary_scalar_panic_calls))
        .register(function!(proof_panic_boundary_scalar_unit_calls))
        .register(function!(proof_panic_boundary_scalar_unit_panic_calls))
        .register(function!(proof_panic_boundary_scalar_guard_drops))
        .register(function!(proof_panic_boundary_scalar_unit_guard_drops))
        .register(function!(proof_panic_boundary_scalar_payload_drops))
        .register(function!(proof_panic_boundary_scalar_unit_payload_drops))
        .register(function!(proof_panic_boundary_scalar_unit_last))
        .register(function!(proof_panic_boundary_samebits_currency))
        .register(function!(proof_panic_boundary_samebits_datetime))
        .register(function!(proof_panic_boundary_samebits_byte_bool))
        .register(function!(proof_panic_boundary_samebits_word_bool))
        .register(function!(proof_panic_boundary_samebits_long_bool))
        .register(function!(proof_panic_boundary_samebits_record))
        .register(function!(proof_panic_boundary_pod_r1))
        .register(function!(proof_panic_boundary_pod_r8))
        .register(function!(proof_panic_boundary_pod_r12))
        .register(function!(proof_panic_boundary_pod_r16))
        .register(function!(proof_panic_boundary_pod_r24))
        .register(function!(proof_panic_boundary_pod_r32))
        .register(function!(proof_panic_boundary_pod_fixed_array))
        .register(function!(proof_panic_boundary_pod_fieldless))
        .register(function!(proof_panic_boundary_pod_payload))
        .register(function!(proof_panic_boundary_pod_option))
        .register(function!(proof_panic_boundary_pod_result))
        .register(function!(proof_panic_boundary_broad_calls))
        .register(function!(proof_panic_boundary_broad_guard_drops))
        .register(function!(proof_panic_boundary_broad_payload_drops))
        .register(function!(proof_panic_boundary_matrix_cstr_input))
        .register(function!(proof_panic_boundary_matrix_cstr_output))
        .register(function!(proof_panic_boundary_matrix_slice_input))
        .register(function!(proof_panic_boundary_matrix_slice_output))
        .register(function!(proof_panic_boundary_matrix_slice_mut))
        .register(function!(proof_panic_boundary_matrix_pointer))
        .register(function!(proof_panic_boundary_matrix_string))
        .register(function!(proof_panic_boundary_matrix_vec))
        .register(function!(proof_panic_boundary_matrix_wire_string))
        .register(function!(proof_panic_boundary_matrix_result_string))
        .register(function!(proof_panic_boundary_matrix_callback))
        .register(function!(proof_panic_boundary_matrix_fnptr))
        .register(function!(proof_panic_boundary_matrix_calls))
        .register(function!(proof_panic_boundary_matrix_guard_drops))
        .register(function!(proof_panic_boundary_matrix_payload_drops))
        .register(function!(proof_panic_boundary_wire_nested))
        .register(function!(proof_panic_boundary_wire_vec_map))
        .register(function!(proof_panic_boundary_wire_option))
        .register(function!(proof_panic_boundary_wire_same_bits))
        .register(function!(proof_panic_boundary_wire_record_key))
        .register(function!(proof_panic_boundary_wire_malformed))
        .register(function!(proof_panic_boundary_setup_two_strings))
        .register(function!(proof_panic_boundary_setup_two_strings_calls))
        .register(function!(proof_panic_boundary_wire_calls))
        .register(function!(proof_panic_boundary_wire_guard_drops))
        .register(function!(proof_panic_boundary_wire_payload_drops))
        .register(guard!(ffi_inventory));
    #[cfg(feature = "stale-api")]
    let _ = inventory.register(function!(proof_api_added));
    #[cfg(feature = "registered-export")]
    let _ = inventory.register(function!(proof_omitted_export));
    #[cfg(feature = "async-type")]
    let _ = inventory.register(function!(proof_async));
    inventory.validate()
}

#[cfg(test)]
mod panic_boundary_registration_tests {
    use super::ffi_inventory;

    #[test]
    fn macro_generated_boundary_registers_its_full_pointer_signature() {
        assert!(super::compiler_layout_report().contains("RUST bool size="));
        let inventory = ffi_inventory();
        let function = inventory
            .functions
            .values()
            .find(|function| function.name == "proof_panic_boundary")
            .expect("macro-generated panic boundary function");
        assert_eq!(function.signature.arguments.len(), 6);
        assert_eq!(
            function.signature.arguments.iter().map(|argument| argument.name.as_str()).collect::<Vec<_>>(),
            ["input", "result_out", "buffer", "capacity", "written", "required_out"]
        );
        let protocol = inventory
            .functions
            .values()
            .find(|function| function.name == "proof_panic_boundary_protocol")
            .expect("raw panic protocol control function");
        assert_eq!(protocol.signature.arguments.len(), 6);

        let mut result = 0;
        let mut buffer = [0u8; 8];
        let mut written = u32::MAX;
        let mut required = u64::MAX;
        let guard_drops = super::proof_panic_boundary_guard_drops();
        let status = unsafe { super::proof_panic_boundary(0, &mut result, buffer.as_mut_ptr(), buffer.len() as u32, &mut written, &mut required) };
        assert_eq!(status, 0);
        assert_eq!(result, 42);
        assert_eq!((written, required), (0, 0));
        assert_eq!(super::proof_panic_boundary_guard_drops(), guard_drops + 1);
        assert!(!super::proof_panic_boundary_is_panicking());

        for (name, expected_arguments) in [("proof_panic_boundary_zero", 5), ("proof_panic_boundary_pair", 7), ("proof_panic_boundary_five", 10)] {
            let function = inventory
                .functions
                .values()
                .find(|function| function.name == name)
                .expect("additional macro-generated panic boundary");
            assert_eq!(function.signature.arguments.len(), expected_arguments);
        }
        let status = unsafe { super::proof_panic_boundary_pair(3, 4, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(status, 0);
        assert_eq!(result, 304);
        result = 888;
        let mut diagnostic = [0u8; 64];
        let status = unsafe { super::proof_panic_boundary_pair(9, 4, &mut result, diagnostic.as_mut_ptr(), diagnostic.len() as u32, &mut written, &mut required) };
        assert_eq!(status, interoptopus_delphi_types::panic::PANIC_BOUNDARY_CAUGHT);
        assert_eq!(result, 888);
        assert_eq!((written, required), (23, 23));
        assert_eq!(&diagnostic[..written as usize], b"ordered pair diagnostic");
        assert!(!super::proof_panic_boundary_is_panicking());
    }
}

static SCALAR_NORMAL_CALLS: AtomicU32 = AtomicU32::new(0);
static SCALAR_MIXED_CALLS: AtomicU32 = AtomicU32::new(0);
static SCALAR_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
static SCALAR_UNIT_CALLS: AtomicU32 = AtomicU32::new(0);
static SCALAR_UNIT_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
static SCALAR_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static SCALAR_UNIT_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static SCALAR_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);
static SCALAR_UNIT_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);
static SCALAR_UNIT_LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

struct ScalarGuard;
impl Drop for ScalarGuard {
    fn drop(&mut self) {
        SCALAR_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct ScalarUnitGuard;
impl Drop for ScalarUnitGuard {
    fn drop(&mut self) {
        SCALAR_UNIT_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct ScalarPayload {
    bytes: Vec<u8>,
}
impl Drop for ScalarPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        SCALAR_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct ScalarUnitPayload {
    bytes: Vec<u8>,
}
impl Drop for ScalarUnitPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        SCALAR_UNIT_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

fn panic_scalar_result() -> ! {
    let _guard = ScalarGuard;
    SCALAR_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
    std::panic::panic_any(ScalarPayload { bytes: vec![0x73; 48] })
}

fn panic_scalar_unit() -> ! {
    let _guard = ScalarUnitGuard;
    SCALAR_UNIT_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
    std::panic::panic_any(ScalarUnitPayload { bytes: vec![0x75; 48] })
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_bool(input: bool) -> bool {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        !input
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_u8(input: u8) -> u8 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => u8::MAX,
            u8::MAX => 0,
            128 => 127,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_u16(input: u16) -> u16 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => u16::MAX,
            u16::MAX => 0,
            32768 => 32767,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_u32(input: u32) -> u32 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => u32::MAX,
            2_147_483_647 => 2_147_483_648,
            2_147_483_648 => 2_147_483_647,
            u32::MAX => 0,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_u64(input: u64) -> u64 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => u64::MAX,
            u64::MAX => 0,
            0x8000_0000_0000_0000 => 0x8000_0000_0000_0001,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_usize(input: usize) -> usize {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            0 => usize::MAX,
            usize::MAX => 0,
            value if value == usize::MAX / 2 + 1 => usize::MAX / 2 + 2,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_i8(input: i8) -> i8 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            i8::MIN => i8::MAX,
            i8::MAX => i8::MIN,
            -1 => 0,
            0 => -1,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_i16(input: i16) -> i16 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            i16::MIN => i16::MAX,
            i16::MAX => i16::MIN,
            -1 => 0,
            0 => -1,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_i32(input: i32) -> i32 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            i32::MIN => i32::MAX,
            i32::MAX => i32::MIN,
            -1 => 0,
            0 => -1,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_i64(input: i64) -> i64 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            i64::MIN => i64::MAX,
            i64::MAX => i64::MIN,
            -1 => 0,
            0 => -1,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_isize(input: isize) -> isize {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input {
            isize::MIN => isize::MAX,
            isize::MAX => isize::MIN,
            -1 => 0,
            0 => -1,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_f32(input: f32) -> f32 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input.to_bits() {
            0x0000_0000 => f32::from_bits(0x8000_0000),
            0x8000_0000 => 0.0,
            0x3f80_0000 => f32::from_bits(0x3f80_0001),
            0x7f80_0000 => f32::NEG_INFINITY,
            0xff80_0000 => f32::INFINITY,
            bits if f32::from_bits(bits).is_nan() => f32::NAN,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_f64(input: f64) -> f64 {
        let _guard = ScalarGuard;
        SCALAR_NORMAL_CALLS.fetch_add(1, Ordering::SeqCst);
        match input.to_bits() {
            0x0000_0000_0000_0000 => f64::from_bits(0x8000_0000_0000_0000),
            0x8000_0000_0000_0000 => 0.0,
            0x3ff0_0000_0000_0000 => f64::from_bits(0x3ff0_0000_0000_0001),
            0x7ff0_0000_0000_0000 => f64::NEG_INFINITY,
            0xfff0_0000_0000_0000 => f64::INFINITY,
            bits if f64::from_bits(bits).is_nan() => f64::NAN,
            _ => input,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_mixed(
        single: f32,
        signed_32: i32,
        double_64: f64,
        wide_unsigned: u64,
        flag: bool,
        byte_8: u8,
        word: u16,
        cardinal: u32,
        native_unsigned: usize,
        short_signed: i8,
        small_signed: i16,
        wide_signed: i64,
        native_signed: isize,
    ) -> i32 {
        let _guard = ScalarGuard;
        SCALAR_MIXED_CALLS.fetch_add(1, Ordering::SeqCst);
        if single.to_bits() == 1.25_f32.to_bits()
            && signed_32 == -123_456_789
            && double_64.to_bits() == (-9.5_f64).to_bits()
            && wide_unsigned == 0x8123_4567_89ab_cdef
            && flag
            && byte_8 == 0xa5
            && word == 0x1234
            && cardinal == 0x89ab_cdef
            && native_unsigned == 0x7654_3210
            && short_signed == -101
            && small_signed == -12_345
            && wide_signed == -0x0123_4567_89ab_cdef
            && native_signed == -1_234_567
        {
            324_508_639
        } else {
            -1
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_unit_mixed(
        single: f32,
        signed_32: i32,
        double_64: f64,
        wide_unsigned: u64,
        flag: bool,
        byte_8: u8,
        word: u16,
        cardinal: u32,
        native_unsigned: usize,
        short_signed: i8,
        small_signed: i16,
        wide_signed: i64,
        native_signed: isize,
    ) -> () {
        let _guard = ScalarUnitGuard;
        SCALAR_UNIT_CALLS.fetch_add(1, Ordering::SeqCst);
        let expected = single.to_bits() == 1.25_f32.to_bits()
            && signed_32 == -123_456_789
            && double_64.to_bits() == (-9.5_f64).to_bits()
            && wide_unsigned == 0x8123_4567_89ab_cdef
            && flag
            && byte_8 == 0xa5
            && word == 0x1234
            && cardinal == 0x89ab_cdef
            && native_unsigned == 0x7654_3210
            && short_signed == -101
            && small_signed == -12_345
            && wide_signed == -0x0123_4567_89ab_cdef
            && native_signed == -1_234_567;
        SCALAR_UNIT_LAST.store(if expected { 20_261_103 } else { -1 }, Ordering::SeqCst);
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_unit_panic() -> () {
        panic_scalar_unit()
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_bool() -> bool { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_u8() -> u8 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_u16() -> u16 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_u32() -> u32 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_u64() -> u64 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_usize() -> usize { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_i8() -> i8 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_i16() -> i16 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_i32() -> i32 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_i64() -> i64 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_isize() -> isize { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_f32() -> f32 { panic_scalar_result() }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_scalar_panic_f64() -> f64 { panic_scalar_result() }
}

#[ffi]
pub fn proof_panic_boundary_scalar_normal_calls() -> u32 {
    SCALAR_NORMAL_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_mixed_calls() -> u32 {
    SCALAR_MIXED_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_panic_calls() -> u32 {
    SCALAR_PANIC_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_unit_calls() -> u32 {
    SCALAR_UNIT_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_unit_panic_calls() -> u32 {
    SCALAR_UNIT_PANIC_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_guard_drops() -> u32 {
    SCALAR_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_unit_guard_drops() -> u32 {
    SCALAR_UNIT_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_payload_drops() -> u32 {
    SCALAR_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_unit_payload_drops() -> u32 {
    SCALAR_UNIT_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_scalar_unit_last() -> i32 {
    SCALAR_UNIT_LAST.load(Ordering::SeqCst)
}
static BROAD_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
static BROAD_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static BROAD_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);

struct BroadPanicGuard;
impl Drop for BroadPanicGuard {
    fn drop(&mut self) {
        BROAD_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct BroadPanicPayload {
    bytes: Vec<u8>,
}
impl Drop for BroadPanicPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.bytes));
        BROAD_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

fn broad_panic() -> ! {
    std::panic::panic_any(BroadPanicPayload { bytes: vec![0x91; 64] })
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_currency(input: Currency, panic_now: bool) -> Currency {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        Currency::new(input.get().wrapping_add(17))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_datetime(input: TDateTime, panic_now: bool) -> TDateTime {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        TDateTime::new(f64::from_bits(input.get().to_bits() ^ 1))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_byte_bool(input: ByteBool, panic_now: bool) -> ByteBool {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        ByteBool::new(input.get().wrapping_add(1))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_word_bool(input: WordBool, panic_now: bool) -> WordBool {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        WordBool::new(input.get() ^ 0x8001)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_long_bool(input: LongBool, panic_now: bool) -> LongBool {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        LongBool::new(input.get() ^ 0x8000_0001)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_samebits_record(input: SameBitsRecord, panic_now: bool) -> SameBitsRecord {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.currency = Currency::new(input.currency.get().wrapping_add(17));
        input.date = TDateTime::new(f64::from_bits(input.date.get().to_bits() ^ 1));
        input.byte_flag = ByteBool::new(input.byte_flag.get().wrapping_add(1));
        input.word_flag = WordBool::new(input.word_flag.get() ^ 0x8001);
        input.long_flag = LongBool::new(input.long_flag.get() ^ 0x8000_0001);
        input
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r1(input: R1, panic_now: bool) -> R1 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] = input.bytes[0].wrapping_add(1);
        input
    }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r8(input: R8, panic_now: bool) -> R8 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] ^= 0xa5;
        input.bytes[7] ^= 0x5a;
        input
    }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r12(input: R12, panic_now: bool) -> R12 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] ^= 0xa5;
        input.bytes[11] ^= 0x5a;
        input
    }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r16(input: R16, panic_now: bool) -> R16 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] ^= 0xa5;
        input.bytes[15] ^= 0x5a;
        input
    }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r24(input: R24, panic_now: bool) -> R24 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] ^= 0xa5;
        input.bytes[23] ^= 0x5a;
        input
    }
}
interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_r32(input: R32, panic_now: bool) -> R32 {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        input.bytes[0] ^= 0xa5;
        input.bytes[31] ^= 0x5a;
        input
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_fixed_array(input: FixedArray, panic_now: bool) -> FixedArray {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        if panic_now { broad_panic(); }
        for (index, value) in input.values.iter_mut().enumerate() {
            *value = value.wrapping_add(index as u32 + 1);
        }
        input
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_fieldless(input: Fieldless, panic_now: bool) -> Fieldless {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        match input {
            Fieldless::Zero => Fieldless::One,
            Fieldless::One => Fieldless::Two,
            Fieldless::Two => Fieldless::Zero,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_payload(input: Payload, panic_now: bool) -> Payload {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        match input {
            Payload::Empty => Payload::Number(0x1234_5678),
            Payload::Number(value) => Payload::Pair(u64::from(value) + 0x1_0000_0000),
            Payload::Pair(_) => Payload::Empty,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_option(input: ffi::Option<u32>, panic_now: bool) -> ffi::Option<u32> {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        match input {
            ffi::Option::Some(value) => ffi::Option::Some(value.wrapping_add(100)),
            ffi::Option::None => ffi::Option::Some(2026),
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_pod_result(input: ffi::Result<u32, IxError>, panic_now: bool) -> ffi::Result<u32, IxError> {
        let _guard = BroadPanicGuard;
        BROAD_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { broad_panic(); }
        match input {
            ffi::Ok(value) => ffi::Ok(value.wrapping_add(100)),
            ffi::Err(error) => ffi::Err(error),
            ffi::Result::Panic => ffi::Result::Panic,
            ffi::Result::Null => ffi::Result::Null,
        }
    }
}

#[ffi]
pub fn proof_panic_boundary_broad_calls() -> u32 {
    BROAD_PANIC_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_broad_guard_drops() -> u32 {
    BROAD_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_broad_payload_drops() -> u32 {
    BROAD_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

static MATRIX_CALLS: AtomicU32 = AtomicU32::new(0);
static MATRIX_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static MATRIX_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);

struct MatrixGuard;
impl Drop for MatrixGuard {
    fn drop(&mut self) {
        MATRIX_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct MatrixPanicPayload(Vec<u8>);
impl Drop for MatrixPanicPayload {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.0));
        MATRIX_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

fn matrix_panic() -> ! {
    std::panic::panic_any(MatrixPanicPayload(vec![0x93; 64]))
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_cstr_input(input: ffi::CStrPtr, panic_now: bool) -> u64 {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        input.as_str().map_or(0, |text| text.chars().count() as u64)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_cstr_output(panic_now: bool) -> ffi::CStrPtr<'static> {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        ffi::CStrPtr::from_cstr(CStr::from_bytes_with_nul_unchecked(CSTR_OUTPUT))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_slice_input(input: ffi::Slice<u8>, panic_now: bool) -> u64 {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        input.as_slice().iter().map(|item| u64::from(*item)).sum()
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_slice_output(panic_now: bool) -> ffi::Slice<'static, u8> {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        ffi::Slice::from_slice(&SLICE_OUTPUT)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_slice_mut(input: ffi::SliceMut<u8>, panic_now: bool) -> () {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        let mut input = input;
        for byte in input.as_slice_mut() {
            *byte = byte.wrapping_add(1);
        }
        if panic_now { matrix_panic(); }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_pointer(input: *mut OpaqueHandle, panic_now: bool) -> *mut OpaqueHandle {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        input
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_string(input: ffi::String, panic_now: bool) -> ffi::String {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        let mut value = input.into_string();
        value.push_str("::rust");
        ffi::String::from_string(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_vec(input: ffi::Vec<u32>, panic_now: bool) -> ffi::Vec<u32> {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        let mut value = input.into_vec();
        for (index, item) in value.iter_mut().enumerate() {
            *item = item.wrapping_add(index as u32 + 1);
        }
        ffi::Vec::from_vec(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_wire_string(input: interoptopus::wire::Wire<String>, panic_now: bool) -> interoptopus::wire::Wire<String> {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        let mut input = input;
        let mut value = input.unwire();
        value.push_str("::rust");
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_result_string(mode: u32, panic_now: bool) -> ffi::Result<ffi::String, IxError> {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        match mode {
            0 => ffi::Ok(ffi::String::from_string("managed ok: Kōwhai café 東京".to_string())),
            1 => ffi::Err(IxError::Invalid),
            2 => ffi::Result::Panic,
            _ => ffi::Result::Null,
        }
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_callback(callback: NamedCurrencyCallback, input: u32, panic_after: bool) -> ffi::String {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = callback.call(input);
        if panic_after { matrix_panic(); }
        ffi::String::from_string("callback result cleanup".to_string())
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_matrix_fnptr(callback: extern "C" fn(u32) -> u32, panic_now: bool) -> extern "C" fn(u32) -> u32 {
        let _guard = MatrixGuard;
        MATRIX_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { matrix_panic(); }
        callback
    }
}

#[ffi]
pub fn proof_panic_boundary_matrix_calls() -> u32 {
    MATRIX_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_matrix_guard_drops() -> u32 {
    MATRIX_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_matrix_payload_drops() -> u32 {
    MATRIX_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

static WIRE_PANIC_CALLS: AtomicU32 = AtomicU32::new(0);
static WIRE_PANIC_GUARD_DROPS: AtomicU32 = AtomicU32::new(0);
static WIRE_PANIC_PAYLOAD_DROPS: AtomicU32 = AtomicU32::new(0);

struct WirePanicGuard;
impl Drop for WirePanicGuard {
    fn drop(&mut self) {
        WIRE_PANIC_GUARD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct WirePanicPayload(Vec<u8>);
impl Drop for WirePanicPayload {
    fn drop(&mut self) {
        self.0.clear();
        WIRE_PANIC_PAYLOAD_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

fn wire_panic() -> ! {
    std::panic::panic_any(WirePanicPayload(vec![0xA7; 64]))
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_nested(input: interoptopus::wire::Wire<HashMap<String, Vec<i32>>>, panic_now: bool) -> interoptopus::wire::Wire<HashMap<String, Vec<i32>>> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut input = input;
        let mut value = input.unwire();
        for (key, items) in &mut value {
            for (index, item) in items.iter_mut().enumerate() {
                *item = item.wrapping_add(key.len() as i32 + index as i32 + 1);
            }
        }
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_vec_map(input: interoptopus::wire::Wire<Vec<HashMap<String, i32>>>, panic_now: bool) -> interoptopus::wire::Wire<Vec<HashMap<String, i32>>> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut input = input;
        let mut value = input.unwire();
        for (map_index, map) in value.iter_mut().enumerate() {
            for (key, item) in map {
                *item = item.wrapping_add(map_index as i32 + key.len() as i32);
            }
        }
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_option(input: interoptopus::wire::Wire<Option<String>>, panic_now: bool) -> interoptopus::wire::Wire<Option<String>> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut input = input;
        let value = input.unwire().map(|mut text| {
            text.push_str("::panic-proof");
            text
        });
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_same_bits(input: interoptopus::wire::Wire<WireSameBits>, panic_now: bool) -> interoptopus::wire::Wire<WireSameBits> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut input = input;
        let value = input.unwire();
        if value.currency.get() != -1_234_567 || value.date.get() != 45_200.25 ||
            value.byte_flag.get() != 2 || value.word_flag.get() != 0x1234 ||
            value.long_flag.get() != 0x1234_5678 {
            std::panic::panic_any("same-bits Wire input mismatch");
        }
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_record_key(input: interoptopus::wire::Wire<HashMap<RecordKey, i32>>, panic_now: bool) -> interoptopus::wire::Wire<HashMap<RecordKey, i32>> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut input = input;
        let mut value = input.unwire();
        for (key, item) in &mut value {
            *item = item.wrapping_add(key.code as i32 + i32::from(key.flag));
        }
        interoptopus::wire::Wire::from(value)
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_wire_malformed(panic_now: bool) -> interoptopus::wire::Wire<WireNested> {
        let _guard = WirePanicGuard;
        WIRE_PANIC_CALLS.fetch_add(1, Ordering::SeqCst);
        if panic_now { wire_panic(); }
        let mut value = interoptopus::wire::Wire::from(WireNested {
            title: "decode must fail".to_string(),
            values: vec![1, -2, 3],
            maybe: Some("owned text".to_string()),
        });
        let base = &mut value as *mut _ as *mut u8;
        let len = base.add(std::mem::size_of::<*mut u8>()) as *mut i32;
        *len = (*len).saturating_sub(1);
        value
    }
}

#[ffi]
pub fn proof_panic_boundary_wire_calls() -> u32 {
    WIRE_PANIC_CALLS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_wire_guard_drops() -> u32 {
    WIRE_PANIC_GUARD_DROPS.load(Ordering::SeqCst)
}

#[ffi]
pub fn proof_panic_boundary_wire_payload_drops() -> u32 {
    WIRE_PANIC_PAYLOAD_DROPS.load(Ordering::SeqCst)
}

static SETUP_TWO_STRINGS_CALLS: AtomicU32 = AtomicU32::new(0);

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_panic_boundary_setup_two_strings(first: ffi::String, second: ffi::String) -> u32 {
        let _strings = (first, second);
        SETUP_TWO_STRINGS_CALLS.fetch_add(1, Ordering::SeqCst);
        384
    }
}

#[ffi]
pub fn proof_panic_boundary_setup_two_strings_calls() -> u32 {
    SETUP_TWO_STRINGS_CALLS.load(Ordering::SeqCst)
}
