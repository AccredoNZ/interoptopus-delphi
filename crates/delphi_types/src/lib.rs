//! Rust carriers whose layout matches a Delphi RTL type.
//!
//! These wrappers carry representation only. They do not apply Delphi's
//! Currency scaling, date conversion, or Boolean normalization rules.

pub use interoptopus::ffi;
pub use interoptopus_delphi_macros::service;

pub mod panic;
pub mod service;

use interoptopus::inventory::{Inventory, TypeId};
use interoptopus::lang::meta::{Docs, Emission, Visibility};
use interoptopus::lang::types::{Primitive, Type, TypeInfo, TypeKind, WireIO};
use interoptopus::wire::SerializationError;
use std::io::{Read, Write};

macro_rules! delphi_bits {
    ($name:ident, $inner:ty, $primitive:expr) => {
        #[repr(transparent)]
        #[derive(Copy, Clone, Debug, Default, PartialEq)]
        pub struct $name(pub $inner);

        impl $name {
            pub const fn new(value: $inner) -> Self {
                Self(value)
            }
            pub const fn get(self) -> $inner {
                self.0
            }
        }

        unsafe impl TypeInfo for $name {
            const WIRE_SAFE: bool = <$inner as TypeInfo>::WIRE_SAFE;
            const RAW_SAFE: bool = <$inner as TypeInfo>::RAW_SAFE;
            const ASYNC_SAFE: bool = <$inner as TypeInfo>::ASYNC_SAFE;
            const SERVICE_SAFE: bool = <$inner as TypeInfo>::SERVICE_SAFE;
            const SERVICE_CTOR_SAFE: bool = <$inner as TypeInfo>::SERVICE_CTOR_SAFE;

            fn id() -> TypeId {
                TypeId::new(interoptopus::inventory::hash_str(stringify!($name)))
            }
            fn kind() -> TypeKind {
                TypeKind::Primitive($primitive)
            }
            fn ty() -> Type {
                Type { name: stringify!($name).to_string(), visibility: Visibility::Public, docs: Docs::empty(), emission: Emission::External, kind: Self::kind() }
            }
            fn register(inventory: &mut impl Inventory) {
                <$inner as TypeInfo>::register(inventory);
                inventory.register_type(Self::id(), Self::ty());
            }
        }

        unsafe impl WireIO for $name {
            fn write(&self, out: &mut impl Write) -> Result<(), SerializationError> {
                <$inner as WireIO>::write(&self.0, out)
            }
            fn read(input: &mut impl Read) -> Result<Self, SerializationError> {
                Ok(Self(<$inner as WireIO>::read(input)?))
            }
            fn live_size(&self) -> usize {
                <$inner as WireIO>::live_size(&self.0)
            }
        }
    };
}

delphi_bits!(Currency, i64, Primitive::I64);
delphi_bits!(TDateTime, f64, Primitive::F64);
delphi_bits!(ByteBool, u8, Primitive::U8);
delphi_bits!(WordBool, u16, Primitive::U16);
delphi_bits!(LongBool, u32, Primitive::U32);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn carriers_keep_delphi_widths_and_wire_bits() {
        assert_eq!(std::mem::size_of::<Currency>(), 8);
        assert_eq!(std::mem::size_of::<TDateTime>(), 8);
        assert_eq!(std::mem::size_of::<ByteBool>(), 1);
        assert_eq!(std::mem::size_of::<WordBool>(), 2);
        assert_eq!(std::mem::size_of::<LongBool>(), 4);
        let value = Currency::new(-1_234_567);
        let mut bytes = Vec::new();
        value.write(&mut bytes).expect("wire write");
        assert_eq!(Currency::read(&mut Cursor::new(bytes)).expect("wire read"), value);
    }
}
