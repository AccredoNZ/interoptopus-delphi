//! Fixture-only bounded service disposal proof.

use interoptopus::{callback, ffi};
use interoptopus_delphi_types::service::{BoundedServiceSlot, SlotError};
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering};

static BODY_CALLS: AtomicU32 = AtomicU32::new(0);
static SERVICE_DROPS: AtomicU32 = AtomicU32::new(0);
static BUFFER_DROPS: AtomicU32 = AtomicU32::new(0);
static CALLBACK_CTOR_DROPS: AtomicU32 = AtomicU32::new(0);
static CALLBACK_CTOR_LIVE: AtomicU32 = AtomicU32::new(0);
static UNIQUE_ZST_DROPS: AtomicU32 = AtomicU32::new(0);
static SHARED_ZST_DROPS: AtomicU32 = AtomicU32::new(0);
static SHARED_ZST_PANIC_ON_DROP: AtomicU32 = AtomicU32::new(0);

#[ffi(service)]
pub struct UniqueZstService;

impl Drop for UniqueZstService {
    fn drop(&mut self) {
        UNIQUE_ZST_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

#[interoptopus_delphi_types::service]
impl UniqueZstService {
    pub fn create() -> ffi::Result<Self, i32> {
        ffi::Ok(Self)
    }

    pub fn read_value(&mut self) -> u32 {
        41
    }

    pub fn panic_method(&mut self) {
        std::panic::panic_any("unique ZST method diagnostic");
    }
}

#[ffi]
pub fn proof_unique_zst_service_drops() -> u32 {
    UNIQUE_ZST_DROPS.load(Ordering::SeqCst)
}

#[ffi(service)]
pub struct SharedZstService;

impl Drop for SharedZstService {
    fn drop(&mut self) {
        SHARED_ZST_DROPS.fetch_add(1, Ordering::SeqCst);
        if SHARED_ZST_PANIC_ON_DROP.swap(0, Ordering::SeqCst) != 0 {
            std::panic::panic_any("shared ZST destructor diagnostic");
        }
    }
}

#[interoptopus_delphi_types::service]
impl SharedZstService {
    pub fn create() -> ffi::Result<Self, i32> {
        ffi::Ok(Self)
    }

    pub fn read_value(&self) -> ffi::Result<u32, super::IxError> {
        ffi::Ok(73)
    }

    pub fn with_mode(&self, mode: u32) -> ffi::Result<u32, super::IxError> {
        match mode {
            0 => ffi::Ok(73),
            1 => ffi::Err(super::IxError::Invalid),
            2 => ffi::Result::Panic,
            _ => ffi::Result::Null,
        }
    }

    pub fn arm_drop_panic(&self) {
        SHARED_ZST_PANIC_ON_DROP.store(1, Ordering::SeqCst);
    }

    pub fn invoke_callback(&self, callback: ServiceCreationCallback) {
        callback.call(73);
    }
}

#[ffi]
pub fn proof_shared_zst_service_drops() -> u32 {
    SHARED_ZST_DROPS.load(Ordering::SeqCst)
}

#[interoptopus::ffi]
pub fn proof_opaque_pointer_echo(handle: *mut super::OpaqueHandle) -> *mut super::OpaqueHandle {
    handle
}

callback!(ServiceCreationCallback(input: u32));

#[ffi(service)]
pub struct CallbackCtorService {
    input: u32,
    panic_on_drop: bool,
}

impl Drop for CallbackCtorService {
    fn drop(&mut self) {
        CALLBACK_CTOR_DROPS.fetch_add(1, Ordering::SeqCst);
        CALLBACK_CTOR_LIVE.fetch_sub(1, Ordering::SeqCst);
        if self.panic_on_drop {
            std::panic::panic_any("callback constructor cleanup destructor diagnostic");
        }
    }
}

#[interoptopus_delphi_types::service]
impl CallbackCtorService {
    pub fn create(input: u32, on_create: ServiceCreationCallback) -> ffi::Result<Self, i32> {
        on_create.call(input);
        CALLBACK_CTOR_LIVE.fetch_add(1, Ordering::SeqCst);
        ffi::Ok(Self { input, panic_on_drop: input == u32::MAX })
    }

    pub fn get_input(&self) -> u32 {
        self.input
    }

    pub fn increment(&mut self, amount: u32, panic_now: bool) -> u32 {
        self.input = self.input.wrapping_add(amount);
        if panic_now {
            std::panic::panic_any("callback constructor service method diagnostic");
        }
        self.input
    }

    pub fn invoke_callback(&mut self, callback: ServiceCreationCallback) {
        callback.call(self.input);
    }
}

#[interoptopus::ffi]
pub fn proof_callback_ctor_service_drops() -> u32 {
    CALLBACK_CTOR_DROPS.load(Ordering::SeqCst)
}

#[interoptopus::ffi]
pub fn proof_callback_ctor_service_live() -> u32 {
    CALLBACK_CTOR_LIVE.load(Ordering::SeqCst)
}

struct OwnedBuffer(Vec<u8>);

impl Drop for OwnedBuffer {
    fn drop(&mut self) {
        BUFFER_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

struct Service {
    bytes: OwnedBuffer,
    panic_on_drop: bool,
}

impl Drop for Service {
    fn drop(&mut self) {
        SERVICE_DROPS.fetch_add(1, Ordering::SeqCst);
        if self.panic_on_drop {
            std::panic::panic_any("service destructor diagnostic");
        }
    }
}

struct Registry {
    slot: BoundedServiceSlot<Service>,
}

impl Registry {
    const fn new() -> Self {
        Self { slot: BoundedServiceSlot::new() }
    }

    fn create(&mut self, mode: i32) -> i32 {
        self.slot
            .create(|| {
                let bytes = OwnedBuffer(vec![7; 128]);
                if mode == 1 {
                    std::panic::panic_any("service constructor diagnostic");
                }
                Service { bytes, panic_on_drop: mode == 2 }
            })
            .unwrap_or_else(|error| match error {
                SlotError::Busy => -2,
                SlotError::Exhausted => -3,
                SlotError::InvalidToken | SlotError::Poisoned => {
                    unreachable!("create only returns busy or exhausted errors")
                }
            })
    }

    fn call(&mut self, token: i32, mode: i32) -> i32 {
        self.slot
            .call(token, |service| {
                BODY_CALLS.fetch_add(1, Ordering::SeqCst);
                service.bytes.0[0] = service.bytes.0[0].wrapping_add(1);
                if mode == 1 {
                    std::panic::panic_any("service method diagnostic");
                }
                i32::from(service.bytes.0[0])
            })
            .unwrap_or_else(|error| match error {
                SlotError::InvalidToken => -1,
                SlotError::Poisoned => -2,
                SlotError::Busy | SlotError::Exhausted => {
                    unreachable!("call only returns token validation errors")
                }
            })
    }

    fn take(&mut self, token: i32) -> Option<Service> {
        self.slot.take(token)
    }
}

thread_local! {
    // ManuallyDrop prevents TLS teardown from implicitly dropping service values.
    // Handles stay on one thread and must be explicitly disposed; reentrancy is unsupported.
    static REGISTRY: ManuallyDrop<RefCell<Registry>> = const {
        ManuallyDrop::new(RefCell::new(Registry::new()))
    };
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_service_create(mode: i32) -> i32 {
        REGISTRY.with(|registry| registry.borrow_mut().create(mode))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_service_call(token: i32, mode: i32) -> i32 {
        REGISTRY.with(|registry| registry.borrow_mut().call(token, mode))
    }
}

interoptopus_delphi_types::panic_boundary! {
    pub fn proof_service_dispose(token: i32) -> i32 {
        let service = REGISTRY.with(|registry| registry.borrow_mut().take(token));
        if let Some(service) = service {
            drop(service);
            0
        } else {
            -1
        }
    }
}

#[interoptopus::ffi]
pub fn proof_service_body_calls() -> u32 {
    BODY_CALLS.load(Ordering::SeqCst)
}

#[interoptopus::ffi]
pub fn proof_service_drops() -> u32 {
    SERVICE_DROPS.load(Ordering::SeqCst)
}

#[interoptopus::ffi]
pub fn proof_service_buffer_drops() -> u32 {
    BUFFER_DROPS.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::Registry;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn stale_tokens_never_alias_a_later_service() {
        let _lock = TEST_LOCK.lock().expect("service tests are not poisoned");
        let mut registry = Registry::new();
        let first = registry.create(0);
        assert!(first > 0);
        assert_eq!(registry.call(first, 0), 8);
        drop(registry.take(first).expect("first service exists"));
        assert_eq!(registry.call(first, 0), -1);

        let second = registry.create(0);
        assert!(second > first);
        assert_eq!(registry.call(first, 0), -1);
        assert!(registry.take(first).is_none());
        assert_eq!(registry.call(second, 0), 8);
        drop(registry.take(second).expect("second service exists"));
    }

    #[test]
    fn method_changes_state_before_a_panic() {
        let _lock = TEST_LOCK.lock().expect("service tests are not poisoned");
        let mut registry = Registry::new();
        let token = registry.create(0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| registry.call(token, 1)));
        assert!(result.is_err());
        assert_eq!(registry.call(token, 0), -2);
        let service = registry.take(token).expect("poisoned service remains disposable");
        assert_eq!(service.bytes.0[0], 8, "mutation remains after the method panic");
        drop(service);
    }

    #[test]
    fn constructor_and_destructor_panics_do_not_publish_or_reuse_handles() {
        let _lock = TEST_LOCK.lock().expect("service tests are not poisoned");
        let mut registry = Registry::new();
        let buffer_drops = super::BUFFER_DROPS.load(Ordering::SeqCst);
        let constructor = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| registry.create(1)));
        assert!(constructor.is_err());
        assert_eq!(registry.call(1, 0), -1);
        assert_eq!(super::BUFFER_DROPS.load(Ordering::SeqCst), buffer_drops + 1);

        let token = registry.create(2);
        let service = registry.take(token).expect("service is removed before Drop");
        let service_drops = super::SERVICE_DROPS.load(Ordering::SeqCst);
        let buffer_drops = super::BUFFER_DROPS.load(Ordering::SeqCst);
        assert!(std::panic::catch_unwind(|| drop(service)).is_err());
        assert_eq!(registry.call(token, 0), -1);
        assert_eq!(super::SERVICE_DROPS.load(Ordering::SeqCst), service_drops + 1);
        assert_eq!(super::BUFFER_DROPS.load(Ordering::SeqCst), buffer_drops + 1);
        let fresh = registry.create(0);
        assert!(fresh > token);
        drop(registry.take(fresh).expect("fresh service exists"));
    }
}
