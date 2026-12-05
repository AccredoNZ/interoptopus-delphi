use super::*;
use std::fmt::Write;
use std::mem::{align_of, offset_of, size_of};

#[repr(C)]
struct Enclosing<T> {
    prefix: u8,
    payload: T,
}

fn layout<T>(out: &mut String, name: &str) {
    writeln!(
        out,
        "RUST {name} size={} alignment={} enclosing_value_offset={} enclosing_size={}",
        size_of::<T>(),
        align_of::<T>(),
        offset_of!(Enclosing<T>, payload),
        size_of::<Enclosing<T>>()
    )
    .unwrap();
    let mut enclosing = std::mem::MaybeUninit::<Enclosing<T>>::uninit();
    std::hint::black_box(&mut enclosing);
}

fn field(out: &mut String, name: &str, offset: usize) {
    writeln!(out, "FIELD {name} offset={offset}").unwrap();
}

fn result<T>(out: &mut String, name: &str, input: T) {
    layout::<ffi::Result<T, IxError>>(out, name);
    field(out, &format!("{name}.Tag"), 0);
    let ok: ffi::Result<T, IxError> = ffi::Ok(input);
    let err: ffi::Result<T, IxError> = ffi::Err(IxError::Invalid);
    if let ffi::Result::Ok(ref value) = ok {
        field(out, &format!("{name}.OkValue"), value as *const T as usize - &ok as *const _ as usize);
    }
    if let ffi::Result::Err(ref value) = err {
        field(out, &format!("{name}.ErrValue"), value as *const IxError as usize - &err as *const _ as usize);
    }
}

fn result_i32<T>(out: &mut String, name: &str, input: T) {
    layout::<ffi::Result<T, i32>>(out, name);
    field(out, &format!("{name}.Tag"), 0);
    let ok: ffi::Result<T, i32> = ffi::Ok(input);
    let err: ffi::Result<T, i32> = ffi::Err(17);
    if let ffi::Result::Ok(ref value) = ok {
        field(out, &format!("{name}.OkValue"), value as *const T as usize - &ok as *const _ as usize);
    }
    if let ffi::Result::Err(ref value) = err {
        field(out, &format!("{name}.ErrValue"), value as *const i32 as usize - &err as *const _ as usize);
    }
}

pub fn report() -> String {
    let mut out = String::new();
    macro_rules! record {
        ($ty:ty, $name:expr, $($member:ident),*) => {
            layout::<$ty>(&mut out, $name);
            $(field(&mut out, concat!($name, ".", stringify!($member)), offset_of!($ty, $member));)*
        }
    }
    record!(R1, "R1", bytes);
    record!(R2, "R2", bytes);
    record!(R3, "R3", bytes);
    record!(R4, "R4", bytes);
    record!(R5, "R5", bytes);
    record!(R6, "R6", bytes);
    record!(R7, "R7", bytes);
    record!(R8, "R8", bytes);
    record!(R12, "R12", bytes);
    record!(R16, "R16", bytes);
    record!(R24, "R24", bytes);
    record!(R32, "R32", bytes);
    record!(Pair, "Pair", a, b);
    record!(FloatPair, "FloatPair", first, second);
    record!(FixedArray, "FixedArray", values);
    record!(PackedRecord, "PackedRecord", octet, number);
    record!(TransparentRecord, "TransparentRecord", number);
    record!(AlignedRecord, "AlignedRecord", bytes);
    record!(SameBitsRecord, "SameBitsRecord", currency, date, byte_flag, word_flag, long_flag);
    record!(RecordKey, "RecordKey", code, flag);
    record!(OuterRecordKey, "OuterRecordKey", inner, trailing);
    record!(WireSameBits, "WireSameBits", currency, date, byte_flag, word_flag, long_flag);
    record!(
        Primitives,
        "Primitives",
        u8_value,
        i8_value,
        u16_value,
        i16_value,
        u32_value,
        i32_value,
        u64_value,
        i64_value,
        usize_value,
        isize_value,
        f32_value,
        f64_value,
        bool_value,
        char_value
    );
    layout::<Payload>(&mut out, "Payload");
    field(&mut out, "Payload.Tag", 0);
    let number = Payload::Number(1);
    let pair = Payload::Pair(1);
    if let Payload::Number(ref item) = number {
        field(&mut out, "Payload.NumberValue", item as *const u32 as usize - &number as *const _ as usize);
    }
    if let Payload::Pair(ref item) = pair {
        field(&mut out, "Payload.PairValue", item as *const u64 as usize - &pair as *const _ as usize);
    }
    layout::<ffi::Option<u32>>(&mut out, "Option<u32>");
    field(&mut out, "Option<u32>.Tag", 0);
    let option = ffi::Option::Some(1u32);
    if let ffi::Option::Some(ref item) = option {
        field(&mut out, "Option<u32>.Value", item as *const u32 as usize - &option as *const _ as usize);
    }
    result(&mut out, "Result<u32, IxError>", 1u32);
    result(&mut out, "Result<String, IxError>", ffi::String::from_string(String::new()));
    result(&mut out, "Result<*const T, IxError>", std::ptr::null::<ProbeService>());
    result_i32(&mut out, "Result<*const T, i32>", std::ptr::null::<ProbeService>());
    result(&mut out, "Result<Wire<WireNested>, IxError>", interoptopus::wire::Wire::from(WireNested { title: String::new(), values: Vec::new(), maybe: None }));
    macro_rules! scalar {
        ($ty:ty, $name:expr) => {
            layout::<$ty>(&mut out, $name);
        };
    }
    scalar!(u8, "u8");
    scalar!(i8, "i8");
    scalar!(u16, "u16");
    scalar!(i16, "i16");
    scalar!(u32, "u32");
    scalar!(i32, "i32");
    scalar!(u64, "u64");
    scalar!(i64, "i64");
    scalar!(usize, "usize");
    scalar!(isize, "isize");
    scalar!(f32, "f32");
    scalar!(f64, "f64");
    scalar!(bool, "bool");
    scalar!(ffi::Bool, "Bool");
    scalar!(ffi::CChar, "CChar");
    scalar!(std::ffi::c_void, "c_void");
    scalar!(*const u8, "*const T");
    scalar!(*mut u8, "*mut T");
    scalar!(ffi::CStrPtr, "CStrPtr");
    scalar!(interoptopus::pattern::guard::Version, "Version");
    scalar!(Currency, "Currency");
    scalar!(TDateTime, "TDateTime");
    scalar!(ByteBool, "ByteBool");
    scalar!(WordBool, "WordBool");
    scalar!(LongBool, "LongBool");
    scalar!(Fieldless, "Fieldless");
    scalar!(IxError, "IxError");
    scalar!(ffi::Slice<u8>, "Slice<u8>");
    scalar!(ffi::SliceMut<u8>, "SliceMut<u8>");
    scalar!(ffi::String, "String");
    scalar!(ffi::Vec<u32>, "Vec<u32>");
    scalar!(ffi::Vec<i32>, "Vec<i32>");
    scalar!(ProofCallback, "ProofCallback");
    scalar!(ReturningCallback, "ReturningCallback");
    scalar!(NamedR8Callback, "NamedR8Callback");
    scalar!(NamedCurrencyCallback, "NamedCurrencyCallback");
    scalar!(service_disposal::ServiceCreationCallback, "ServiceCreationCallback");
    scalar!(interoptopus::wire::Wire<u32>, "Wire<u32>");
    scalar!(interoptopus::wire::Wire<String>, "Wire<String>");
    scalar!(interoptopus::wire::Wire<Vec<i32>>, "Wire<Vec<i32>>");
    scalar!(interoptopus::wire::Wire<Option<String>>, "Wire<Option<String>>");
    scalar!(interoptopus::wire::Wire<HashMap<RecordKey, i32>>, "Wire<HashMap<RecordKey, i32>>");
    scalar!(interoptopus::wire::Wire<HashMap<String, Vec<i32>>>, "Wire<HashMap<String, Vec<i32>>>");
    scalar!(interoptopus::wire::Wire<Vec<HashMap<String, i32>>>, "Wire<Vec<HashMap<String, i32>>>");
    scalar!(interoptopus::wire::Wire<HashMap<String, HashMap<String, i32>>>, "Wire<HashMap<String, HashMap<String, i32>>>");
    scalar!(interoptopus::wire::Wire<WireNested>, "Wire<WireNested>");
    scalar!(interoptopus::wire::Wire<WireSameBits>, "Wire<WireSameBits>");
    scalar!(interoptopus::wire::Wire<HashMap<OuterRecordKey, i32>>, "Wire<HashMap<OuterRecordKey, i32>>");
    scalar!(extern "C" fn(u32) -> u32, "extern \"C\" fn(u32) -> u32");
    scalar!(extern "C" fn(u32), "extern \"C\" fn(u32) -> ()");
    macro_rules! array {
        ($ty:ty, $name:expr) => {
            layout::<$ty>(&mut out, $name);
        };
    }
    array!([u8; 1], "[u8; 1]");
    array!([u8; 2], "[u8; 2]");
    array!([u8; 3], "[u8; 3]");
    array!([u8; 4], "[u8; 4]");
    array!([u8; 5], "[u8; 5]");
    array!([u8; 6], "[u8; 6]");
    array!([u8; 7], "[u8; 7]");
    array!([u8; 8], "[u8; 8]");
    array!([u8; 12], "[u8; 12]");
    array!([u8; 16], "[u8; 16]");
    array!([u8; 24], "[u8; 24]");
    array!([u8; 32], "[u8; 32]");
    array!([u32; 4], "[u32; 4]");
    out
}
