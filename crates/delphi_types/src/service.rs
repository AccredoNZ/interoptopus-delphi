//! Bounded token slots for explicitly owned service state.

/// Reports why a bounded service slot operation could not proceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotError {
    /// A service already occupies the slot.
    Busy,
    /// The next positive token cannot be incremented safely.
    Exhausted,
    /// The supplied token does not identify the current service.
    InvalidToken,
    /// A prior call panicked, so the service cannot be called again.
    Poisoned,
}

impl std::fmt::Display for SlotError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Busy => "service slot is occupied",
            Self::Exhausted => "service token space is exhausted",
            Self::InvalidToken => "service token is invalid",
            Self::Poisoned => "service is poisoned",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for SlotError {}

#[derive(Debug)]
struct Entry<T> {
    token: i32,
    value: T,
    poisoned: bool,
}

/// Owns at most one explicitly disposed service under monotonically increasing tokens.
///
/// Tokens are scoped to this slot. The bounded fixture uses each token only on its
/// creating thread; this type does not enforce thread affinity or prevent reentrancy.
/// Callers must take each published value before its owning thread exits.
/// Dropping the slot normally drops any value it still owns. A thread-local owner
/// wrapped in `ManuallyDrop` will not receive that cleanup automatically.
#[derive(Debug)]
pub struct BoundedServiceSlot<T> {
    next_token: i32,
    entry: Option<Entry<T>>,
}

impl<T> BoundedServiceSlot<T> {
    /// Creates an empty slot whose first successful token is positive.
    pub const fn new() -> Self {
        Self { next_token: 1, entry: None }
    }

    /// Constructs and publishes one value, rejecting a busy slot without calling the constructor.
    ///
    /// Construction runs before token exhaustion is checked; an exhausted token is never
    /// published, and the newly constructed value is dropped before this returns.
    ///
    /// # Errors
    /// Returns [`SlotError::Busy`] when occupied or [`SlotError::Exhausted`] when no
    /// further positive token can be issued.
    ///
    /// # Panics
    /// The constructor's panic propagates without publishing a value or advancing the
    /// token. If the token space is exhausted, the newly constructed value is dropped;
    /// its destructor may panic, also without publication or token advancement.
    pub fn create(&mut self, constructor: impl FnOnce() -> T) -> Result<i32, SlotError> {
        if self.entry.is_some() {
            return Err(SlotError::Busy);
        }

        let value = constructor();
        let Some(next_token) = self.next_token.checked_add(1) else {
            drop(value);
            return Err(SlotError::Exhausted);
        };
        let token = self.next_token;
        self.next_token = next_token;
        self.entry = Some(Entry { token, value, poisoned: false });
        Ok(token)
    }

    /// Calls a matching live value and poisons it if the closure unwinds.
    ///
    /// Poisoning occurs before the closure runs. A normal return restores the live state,
    /// including when the returned value represents an application-level error.
    ///
    /// # Errors
    /// Returns [`SlotError::InvalidToken`] for an absent or stale token and
    /// [`SlotError::Poisoned`] after a previous unwinding call.
    ///
    /// # Panics
    /// The closure's panic propagates and leaves the entry poisoned. This method does
    /// not catch panics; an enclosing boundary may do so after the slot call unwinds.
    pub fn call<R>(&mut self, token: i32, call: impl FnOnce(&mut T) -> R) -> Result<R, SlotError> {
        let Some(entry) = self.entry.as_mut() else {
            return Err(SlotError::InvalidToken);
        };
        if token <= 0 || token != entry.token {
            return Err(SlotError::InvalidToken);
        }
        if entry.poisoned {
            return Err(SlotError::Poisoned);
        }

        entry.poisoned = true;
        let result = call(&mut entry.value);
        entry.poisoned = false;
        Ok(result)
    }

    /// Removes and returns the matching value, including a poisoned value.
    ///
    /// The slot no longer owns the value when it is returned, so callers can ensure
    /// its destructor runs after releasing any surrounding registry borrow.
    pub fn take(&mut self, token: i32) -> Option<T> {
        let entry = self.entry.as_ref()?;
        if token <= 0 || token != entry.token {
            return None;
        }
        self.entry.take().map(|entry| entry.value)
    }
}

impl<T> Default for BoundedServiceSlot<T> {
    fn default() -> Self {
        Self::new()
    }
}

// The native pointer-service lane deliberately keeps ownership in the generated
// Box/Arc raw pointer. This thread-local table records only lifecycle state; it
// never substitutes a wrapper pointer for the service's public `S*` address.
const POINTER_SERVICE_CAPACITY: usize = 64;
/// Service-call status returned when a reentrant call or close finds an active call.
pub const POINTER_SERVICE_BUSY: u32 = 5;
/// Service-call status returned after an earlier method unwind poisoned the owner.
pub const POINTER_SERVICE_POISONED: u32 = 6;
/// Constructor status returned when all bounded same-thread slots are occupied.
pub const POINTER_SERVICE_FULL: u32 = 7;
/// Service-call status returned for an unregistered or mismatched pointer.
pub const POINTER_SERVICE_INVALID: u32 = 8;

/// Ownership policy used to reconstruct the raw service pointer at close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerServiceOwnership {
    /// The raw handle came from one `Box<T>` allocation.
    Unique,
    /// The raw handle represents one strong `Arc<T>` reference.
    Shared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerState {
    Vacant,
    Reserved,
    Live,
    Busy,
    Poisoned,
}

#[derive(Clone, Copy, Debug)]
struct PointerEntry {
    pointer: usize,
    generation: u64,
    state: PointerState,
    owner: PointerServiceOwnership,
}

impl PointerEntry {
    const VACANT: Self = Self { pointer: 0, generation: 0, state: PointerState::Vacant, owner: PointerServiceOwnership::Unique };
}

#[derive(Clone, Copy, Debug)]
struct PointerRegistry {
    entries: [PointerEntry; POINTER_SERVICE_CAPACITY],
    next_generation: u64,
}

impl PointerRegistry {
    const fn new() -> Self {
        Self { entries: [PointerEntry::VACANT; POINTER_SERVICE_CAPACITY], next_generation: 1 }
    }
}

thread_local! {
    static POINTER_SERVICES: std::cell::Cell<PointerRegistry> = const {
        std::cell::Cell::new(PointerRegistry::new())
    };
}

/// A reserved slot for a constructor that has not yet published its service pointer.
///
/// The reservation is acquired before user constructor code runs and is released
/// automatically unless [`commit`](Self::commit) succeeds.
#[derive(Debug)]
pub struct PointerServiceReservation {
    slot: usize,
    generation: u64,
    committed: bool,
}

/// Holds a unique service owner until the constructor boundary has fully returned.
#[derive(Debug)]
pub struct PendingUnique<T>(UniqueServiceOwner<T>);

#[repr(C)]
#[derive(Debug)]
struct PaddedService<T> {
    value: T,
    _marker: u8,
}

#[derive(Debug)]
enum UniqueServiceOwner<T> {
    Direct(Box<T>),
    Padded(Box<PaddedService<T>>),
}

#[derive(Debug)]
enum SharedServiceOwner<T> {
    Direct(std::sync::Arc<T>),
    Padded(std::sync::Arc<PaddedService<T>>),
}

impl<T> PendingUnique<T> {
    /// Places a newly constructed service in RAII ownership.
    pub fn new(value: T) -> Self {
        if std::mem::size_of::<T>() == 0 {
            Self(UniqueServiceOwner::Padded(Box::new(PaddedService { value, _marker: 0 })))
        } else {
            Self(UniqueServiceOwner::Direct(Box::new(value)))
        }
    }

    /// Returns the exact address that will become the public `*const T` handle.
    pub fn as_ptr(&self) -> *const T {
        match &self.0 {
            UniqueServiceOwner::Direct(owner) => owner.as_ref(),
            UniqueServiceOwner::Padded(owner) => std::ptr::addr_of!(owner.value),
        }
    }

    /// Transfers the Box into the public raw-pointer ownership contract.
    ///
    /// # Safety
    /// The pointer must first have been committed to the same thread's pointer-service registry.
    pub unsafe fn into_raw(self) -> *const T {
        match self.0 {
            UniqueServiceOwner::Direct(owner) => Box::into_raw(owner),
            UniqueServiceOwner::Padded(owner) => Box::into_raw(owner).cast::<T>(),
        }
    }
}

/// Holds a shared service owner until the constructor boundary has fully returned.
#[derive(Debug)]
pub struct PendingShared<T>(SharedServiceOwner<T>);

impl<T> PendingShared<T> {
    /// Places a newly constructed service in RAII ownership.
    pub fn new(value: T) -> Self {
        if std::mem::size_of::<T>() == 0 {
            Self(SharedServiceOwner::Padded(std::sync::Arc::new(PaddedService { value, _marker: 0 })))
        } else {
            Self(SharedServiceOwner::Direct(std::sync::Arc::new(value)))
        }
    }

    /// Returns the exact address that will become the public `*const T` handle.
    pub fn as_ptr(&self) -> *const T {
        match &self.0 {
            SharedServiceOwner::Direct(owner) => std::sync::Arc::as_ptr(owner),
            SharedServiceOwner::Padded(owner) => &owner.value,
        }
    }

    /// Transfers the Arc into the public raw-pointer ownership contract.
    ///
    /// # Safety
    /// The pointer must first have been committed to the same thread's pointer-service registry.
    pub unsafe fn into_raw(self) -> *const T {
        match self.0 {
            SharedServiceOwner::Direct(owner) => std::sync::Arc::into_raw(owner),
            SharedServiceOwner::Padded(owner) => std::sync::Arc::into_raw(owner).cast::<T>(),
        }
    }
}

/// Reconstructs and drops the Box or Arc owner created by a panic-boundary constructor.
///
/// Zero-sized service values use a private non-zero-sized `repr(C)` allocation with the `S`
/// value at offset zero. This preserves an aligned `*const S` handle while giving each live
/// handle a unique address. Non-zero-sized service values retain direct Box/Arc ownership.
///
/// # Safety
/// `pointer` must be the unconsumed pointer published by the matching panic-boundary
/// constructor, and `ownership` must match that constructor's Box or Arc policy.
///
/// # Panics
/// The service's destructor may unwind. Call this from the generated destructor boundary so
/// the unwind is contained after the registry has consumed the handle.
pub unsafe fn drop_pointer_owner<T>(pointer: *const T, ownership: PointerServiceOwnership) {
    if std::mem::size_of::<T>() == 0 {
        match ownership {
            PointerServiceOwnership::Unique => unsafe {
                // SAFETY: the caller supplies the still-live pointer from PendingUnique<T>; for
                // zero-sized T that pointer is the first field of its PaddedService allocation.
                drop(Box::from_raw(pointer.cast::<PaddedService<T>>().cast_mut()));
            },
            PointerServiceOwnership::Shared => unsafe {
                // SAFETY: the caller supplies one live raw Arc strong reference from
                // PendingShared<T>; for zero-sized T the allocation is PaddedService<T>.
                drop(std::sync::Arc::from_raw(pointer.cast::<PaddedService<T>>()));
            },
        }
    } else {
        match ownership {
            PointerServiceOwnership::Unique => unsafe {
                // SAFETY: the caller supplies the still-live direct Box<T> pointer from
                // PendingUnique<T>.
                drop(Box::from_raw(pointer.cast_mut()));
            },
            PointerServiceOwnership::Shared => unsafe {
                // SAFETY: the caller supplies one live direct Arc<T> strong reference from
                // PendingShared<T>.
                drop(std::sync::Arc::from_raw(pointer));
            },
        }
    }
}

/// Reserves one bounded same-thread pointer-service slot before constructor code runs.
///
/// The current registry allows 64 live or reserved handles in total per thread across all
/// opted-in service types. Ordinary Box/Arc allocations keep distinct live non-zero-sized
/// service pointers from aliasing entries of other types; passing a pointer to the wrong
/// service export remains outside its unsafe caller contract.
///
/// # Errors
/// Returns [`POINTER_SERVICE_FULL`] when all 64 slots are occupied or reserved.
pub fn reserve_pointer_service() -> Result<PointerServiceReservation, u32> {
    POINTER_SERVICES.with(|registry| {
        let mut state = registry.get();
        let Some(slot) = state.entries.iter().position(|entry| entry.state == PointerState::Vacant) else {
            return Err(POINTER_SERVICE_FULL);
        };
        let generation = state.next_generation;
        let Some(next_generation) = generation.checked_add(1) else {
            return Err(POINTER_SERVICE_FULL);
        };
        state.next_generation = next_generation;
        state.entries[slot] = PointerEntry { pointer: 0, generation, state: PointerState::Reserved, owner: PointerServiceOwnership::Unique };
        registry.set(state);
        Ok(PointerServiceReservation { slot, generation, committed: false })
    })
}

impl PointerServiceReservation {
    /// Commits the actual Box/Arc service address after constructor containment returns normally.
    ///
    /// # Safety
    /// `pointer` must be the stable non-null address owned by the pending Box or Arc. The owner
    /// must remain alive until this method succeeds and must then be transferred to raw ownership.
    pub unsafe fn commit<T>(mut self, pointer: *const T, ownership: PointerServiceOwnership) -> Result<(), u32> {
        if pointer.is_null() {
            return Err(POINTER_SERVICE_INVALID);
        }
        let pointer = pointer as usize;
        let result = POINTER_SERVICES.with(|registry| {
            let mut state = registry.get();
            if state
                .entries
                .iter()
                .any(|entry| matches!(entry.state, PointerState::Live | PointerState::Busy | PointerState::Poisoned) && entry.pointer == pointer)
            {
                return Err(POINTER_SERVICE_INVALID);
            }
            let Some(entry) = state.entries.get_mut(self.slot) else {
                return Err(POINTER_SERVICE_INVALID);
            };
            if entry.state != PointerState::Reserved || entry.generation != self.generation {
                return Err(POINTER_SERVICE_INVALID);
            }
            entry.pointer = pointer;
            entry.owner = ownership;
            entry.state = PointerState::Live;
            registry.set(state);
            Ok(())
        });
        if result.is_ok() {
            self.committed = true;
        }
        result
    }
}

impl Drop for PointerServiceReservation {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        POINTER_SERVICES.with(|registry| {
            let mut state = registry.get();
            if let Some(entry) = state.entries.get_mut(self.slot)
                && entry.state == PointerState::Reserved
                && entry.generation == self.generation
            {
                *entry = PointerEntry::VACANT;
                registry.set(state);
            }
        });
    }
}

fn begin_pointer_call(pointer: *const ()) -> Result<(usize, u64), u32> {
    if pointer.is_null() {
        return Err(POINTER_SERVICE_INVALID);
    }
    POINTER_SERVICES.with(|registry| {
        let mut state = registry.get();
        let Some((slot, entry)) = state
            .entries
            .iter_mut()
            .enumerate()
            .find(|(_, entry)| entry.pointer == pointer as usize && entry.state != PointerState::Vacant)
        else {
            return Err(POINTER_SERVICE_INVALID);
        };
        let result = match entry.state {
            PointerState::Live => {
                entry.state = PointerState::Busy;
                Ok((slot, entry.generation))
            }
            PointerState::Busy => Err(POINTER_SERVICE_BUSY),
            PointerState::Poisoned => Err(POINTER_SERVICE_POISONED),
            PointerState::Reserved | PointerState::Vacant => Err(POINTER_SERVICE_INVALID),
        };
        registry.set(state);
        result
    })
}

fn finish_pointer_call(slot: usize, generation: u64, poisoned: bool) -> Result<(), u32> {
    POINTER_SERVICES.with(|registry| {
        let mut state = registry.get();
        let Some(entry) = state.entries.get_mut(slot) else {
            return Err(POINTER_SERVICE_INVALID);
        };
        if entry.generation != generation || entry.state != PointerState::Busy {
            return Err(POINTER_SERVICE_INVALID);
        }
        entry.state = if poisoned { PointerState::Poisoned } else { PointerState::Live };
        registry.set(state);
        Ok(())
    })
}

fn clear_diagnostics(buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> bool {
    if written.is_null() || required.is_null() || (capacity != 0 && buffer.is_null()) {
        return false;
    }
    unsafe {
        *written = 0;
        std::ptr::write_unaligned(required, 0);
    }
    true
}

/// Clears a service boundary's diagnostic outputs before a lifecycle refusal is returned.
///
/// # Safety
/// `written` and `required` must be writable and pairwise disjoint. When capacity is nonzero,
/// `buffer` must point to that many writable bytes and be disjoint from both outputs.
pub unsafe fn prepare_diagnostics(buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> bool {
    clear_diagnostics(buffer, capacity, written, required)
}

/// Contains a service method while holding its pointer entry Busy through closure cleanup.
///
/// # Safety
/// The output and diagnostic pointers must satisfy [`crate::panic::contain_value`]. `body` must
/// access the service represented by `instance` only on this thread and only for this call.
pub unsafe fn contain_pointer_method<T>(
    instance: *const (),
    body: impl FnOnce() -> T,
    result_out: *mut T,
    buffer: *mut u8,
    capacity: u32,
    written: *mut u32,
    required: *mut u64,
) -> u32 {
    if !clear_diagnostics(buffer, capacity, written, required) || result_out.is_null() {
        return crate::panic::PANIC_BOUNDARY_INVALID;
    }
    let (slot, generation) = match begin_pointer_call(instance) {
        Ok(call) => call,
        Err(status) => return status,
    };
    let status = unsafe { crate::panic::contain_value(body, result_out, buffer, capacity, written, required) };
    let poisoned = matches!(status, crate::panic::PANIC_BOUNDARY_CAUGHT | crate::panic::PANIC_BOUNDARY_TRUNCATED | crate::panic::PANIC_BOUNDARY_OPAQUE);
    if finish_pointer_call(slot, generation, poisoned).is_err() {
        POINTER_SERVICE_INVALID
    } else {
        status
    }
}

/// Unit-returning counterpart to [`contain_pointer_method`].
///
/// # Safety
/// Diagnostic pointers must satisfy [`crate::panic::contain_unit`]. `body` must access the
/// service represented by `instance` only on this thread and only for this call.
pub unsafe fn contain_pointer_method_unit(instance: *const (), body: impl FnOnce(), buffer: *mut u8, capacity: u32, written: *mut u32, required: *mut u64) -> u32 {
    if !clear_diagnostics(buffer, capacity, written, required) {
        return crate::panic::PANIC_BOUNDARY_INVALID;
    }
    let (slot, generation) = match begin_pointer_call(instance) {
        Ok(call) => call,
        Err(status) => return status,
    };
    let status = unsafe { crate::panic::contain_unit(body, buffer, capacity, written, required) };
    let poisoned = matches!(status, crate::panic::PANIC_BOUNDARY_CAUGHT | crate::panic::PANIC_BOUNDARY_TRUNCATED | crate::panic::PANIC_BOUNDARY_OPAQUE);
    if finish_pointer_call(slot, generation, poisoned).is_err() {
        POINTER_SERVICE_INVALID
    } else {
        status
    }
}

fn take_pointer_owner(pointer: *const (), expected: PointerServiceOwnership) -> Result<(), u32> {
    if pointer.is_null() {
        return Err(POINTER_SERVICE_INVALID);
    }
    POINTER_SERVICES.with(|registry| {
        let mut state = registry.get();
        let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.pointer == pointer as usize && entry.state != PointerState::Vacant)
        else {
            return Err(POINTER_SERVICE_INVALID);
        };
        if entry.owner != expected {
            return Err(POINTER_SERVICE_INVALID);
        }
        match entry.state {
            PointerState::Live | PointerState::Poisoned => *entry = PointerEntry::VACANT,
            PointerState::Busy => return Err(POINTER_SERVICE_BUSY),
            PointerState::Reserved | PointerState::Vacant => return Err(POINTER_SERVICE_INVALID),
        }
        registry.set(state);
        Ok(())
    })
}

/// Removes a pointer owner before invoking its destructor under panic containment.
///
/// Status 0 through 3 means the owner was consumed, including when its destructor panicked.
/// Busy or invalid refusal leaves the owner registered. Invalid pointers are outside the safe
/// foreign-caller contract; the registry never guesses that such a refusal consumed ownership.
///
/// # Safety
/// `pointer` must be a live unique Box or one raw Arc strong reference as described by `shared`.
/// Diagnostic pointers must satisfy [`crate::panic::contain_unit`]. `destroy` must reconstruct
/// and drop exactly that owner after this function has removed its registry entry.
pub unsafe fn contain_pointer_drop(
    pointer: *const (),
    ownership: PointerServiceOwnership,
    destroy: impl FnOnce(),
    buffer: *mut u8,
    capacity: u32,
    written: *mut u32,
    required: *mut u64,
) -> u32 {
    if !clear_diagnostics(buffer, capacity, written, required) {
        return crate::panic::PANIC_BOUNDARY_INVALID;
    }
    if let Err(status) = take_pointer_owner(pointer, ownership) {
        return status;
    }
    unsafe { crate::panic::contain_unit(destroy, buffer, capacity, written, required) }
}

#[cfg(test)]
mod tests {
    use super::{
        BoundedServiceSlot, POINTER_SERVICE_BUSY, POINTER_SERVICE_FULL, POINTER_SERVICE_INVALID, POINTER_SERVICE_POISONED, PendingShared, PendingUnique,
        PointerServiceOwnership, SlotError, contain_pointer_drop, contain_pointer_method, drop_pointer_owner, reserve_pointer_service,
    };
    use std::sync::atomic::{AtomicU32, Ordering};

    struct DropCount<'a>(&'a AtomicU32);

    impl Drop for DropCount<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn busy_constructor_is_not_called_and_stale_tokens_do_not_alias() {
        let mut slot = BoundedServiceSlot::new();
        let first = slot.create(|| 7).expect("first service is published");
        let mut constructed = false;
        assert_eq!(
            slot.create(|| {
                constructed = true;
                8
            }),
            Err(SlotError::Busy)
        );
        assert!(!constructed, "busy creation skips its constructor");
        assert_eq!(slot.call(0, |_| 0), Err(SlotError::InvalidToken));
        assert_eq!(slot.call(-1, |_| 0), Err(SlotError::InvalidToken));
        assert_eq!(slot.call(first + 1, |_| 0), Err(SlotError::InvalidToken));
        assert_eq!(
            slot.call(first, |value| {
                *value += 1;
                Err::<i32, ()>(())
            }),
            Ok(Err(()))
        );
        assert_eq!(slot.call(first, |value| *value), Ok(8));
        assert_eq!(slot.take(first), Some(8));
        assert_eq!(slot.call(first, |_| 0), Err(SlotError::InvalidToken));
        let second = slot.create(|| 9).expect("second service is published");
        assert!(second > first);
        assert_eq!(slot.call(first, |_| 0), Err(SlotError::InvalidToken));
    }

    #[test]
    fn unwinding_call_keeps_mutation_and_poison_until_take() {
        let mut slot = BoundedServiceSlot::new();
        let body_calls = AtomicU32::new(0);
        let token = slot.create(|| 7).expect("service is published");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            slot.call(token, |value| {
                body_calls.fetch_add(1, Ordering::SeqCst);
                *value += 1;
                std::panic::panic_any("slot test panic");
            })
        }));
        assert!(result.is_err());
        assert_eq!(
            slot.call(token, |_| {
                body_calls.fetch_add(1, Ordering::SeqCst);
                0
            }),
            Err(SlotError::Poisoned)
        );
        assert_eq!(body_calls.load(Ordering::SeqCst), 1);
        assert_eq!(slot.take(token), Some(8));
    }

    #[test]
    fn constructor_panic_publishes_nothing() {
        let mut slot = BoundedServiceSlot::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| slot.create(|| -> u8 { std::panic::panic_any("constructor test panic") })));
        assert!(result.is_err());
        assert_eq!(slot.call(1, |_| ()), Err(SlotError::InvalidToken));
        assert_eq!(slot.create(|| 4), Ok(1));
    }

    #[test]
    fn exhaustion_drops_the_constructed_value_without_publishing() {
        let drops = AtomicU32::new(0);
        let mut slot = BoundedServiceSlot::new();
        slot.next_token = i32::MAX;
        assert_eq!(slot.create(|| DropCount(&drops)), Err(SlotError::Exhausted));
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert_eq!(slot.call(i32::MAX, |_| ()), Err(SlotError::InvalidToken));
    }

    #[test]
    fn take_removes_value_before_panicking_drop_and_allows_recovery() {
        struct PanickingDrop<'a> {
            _field: DropCount<'a>,
            panic: bool,
        }
        impl Drop for PanickingDrop<'_> {
            fn drop(&mut self) {
                if self.panic {
                    std::panic::panic_any("drop test panic");
                }
            }
        }

        let drops = AtomicU32::new(0);
        let mut slot = BoundedServiceSlot::new();
        let token = slot
            .create(|| PanickingDrop { _field: DropCount(&drops), panic: true })
            .expect("service is published");
        let value = slot.take(token).expect("matching value is removed");
        assert_eq!(slot.call(0, |_| ()), Err(SlotError::InvalidToken));
        assert_eq!(slot.call(-1, |_| ()), Err(SlotError::InvalidToken));
        assert_eq!(slot.call(token, |_| ()), Err(SlotError::InvalidToken));
        assert!(std::panic::catch_unwind(|| drop(value)).is_err());
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert_eq!(slot.create(|| PanickingDrop { _field: DropCount(&drops), panic: false }), Ok(token + 1));
    }

    #[test]
    fn pointer_registry_is_bounded_and_reservations_release_on_drop() {
        let reservations: Vec<_> = (0..64).map(|_| reserve_pointer_service().expect("each bounded slot can be reserved")).collect();
        assert_eq!(reserve_pointer_service().err(), Some(POINTER_SERVICE_FULL));
        drop(reservations);
        assert!(reserve_pointer_service().is_ok());
    }

    #[test]
    fn pending_owner_drops_if_constructor_containment_unwinds() {
        let drops = AtomicU32::new(0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _pending = PendingUnique::new(DropCount(&drops));
            std::panic::panic_any("constructor argument cleanup test");
        }));
        assert!(result.is_err());
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn pointer_method_is_busy_during_reentry_and_result_tags_are_values() {
        let value = Box::new(1_u32);
        let pointer = Box::into_raw(value);
        let reservation = reserve_pointer_service().expect("slot is available");
        unsafe { reservation.commit(pointer, PointerServiceOwnership::Unique).expect("pointer is registered") };

        let mut outer_result = 0_u32;
        let mut inner_result = 0_u32;
        let mut written = 0_u32;
        let mut required = 0_u64;
        let mut inner_written = 0_u32;
        let mut inner_required = 0_u64;
        let inner_status = std::cell::Cell::new(0);
        let inner_drop_status = std::cell::Cell::new(0);
        let status = unsafe {
            contain_pointer_method(
                pointer.cast(),
                || {
                    inner_status.set(contain_pointer_method(
                        pointer.cast(),
                        || 99_u32,
                        &mut inner_result,
                        std::ptr::null_mut(),
                        0,
                        &mut inner_written,
                        &mut inner_required,
                    ));
                    inner_drop_status.set(contain_pointer_drop(
                        pointer.cast(),
                        PointerServiceOwnership::Unique,
                        || unreachable!("busy owner must not be dropped"),
                        std::ptr::null_mut(),
                        0,
                        &mut inner_written,
                        &mut inner_required,
                    ));
                    3_u32 // Mirrors an ordinary Result::Panic tag value.
                },
                &mut outer_result,
                std::ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        assert_eq!(outer_result, 3);
        assert_eq!(inner_status.get(), POINTER_SERVICE_BUSY);
        assert_eq!(inner_drop_status.get(), POINTER_SERVICE_BUSY);
        let status = unsafe {
            contain_pointer_drop(pointer.cast(), PointerServiceOwnership::Unique, || drop(Box::from_raw(pointer)), std::ptr::null_mut(), 0, &mut written, &mut required)
        };
        assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
    }

    #[test]
    fn method_panic_poisoning_and_panicking_drop_consume_exactly_once() {
        struct PanickingDrop<'a> {
            field: DropCount<'a>,
        }
        impl Drop for PanickingDrop<'_> {
            fn drop(&mut self) {
                let _ = &self.field;
                std::panic::panic_any("service destructor panic");
            }
        }

        let drops = AtomicU32::new(0);
        let pointer = Box::into_raw(Box::new(PanickingDrop { field: DropCount(&drops) }));
        let reservation = reserve_pointer_service().expect("slot is available");
        unsafe { reservation.commit(pointer, PointerServiceOwnership::Unique).expect("pointer is registered") };
        let mut result = 0_u32;
        let mut diagnostic = [0_u8; 64];
        let mut written = 0_u32;
        let mut required = 0_u64;
        let panic_status = unsafe {
            contain_pointer_method(
                pointer.cast(),
                || std::panic::panic_any("method panic"),
                &mut result,
                diagnostic.as_mut_ptr(),
                diagnostic.len() as u32,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(panic_status, crate::panic::PANIC_BOUNDARY_CAUGHT);
        let poisoned = unsafe { contain_pointer_method(pointer.cast(), || 7_u32, &mut result, std::ptr::null_mut(), 0, &mut written, &mut required) };
        assert_eq!(poisoned, POINTER_SERVICE_POISONED);
        let dropped = unsafe {
            contain_pointer_drop(
                pointer.cast(),
                PointerServiceOwnership::Unique,
                || drop(Box::from_raw(pointer)),
                diagnostic.as_mut_ptr(),
                diagnostic.len() as u32,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(dropped, crate::panic::PANIC_BOUNDARY_CAUGHT);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        let stale = unsafe {
            contain_pointer_drop(
                pointer.cast(),
                PointerServiceOwnership::Unique,
                || unreachable!("stale owner must not be reconstructed"),
                std::ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(stale, POINTER_SERVICE_INVALID);
    }

    #[test]
    fn shared_pending_owner_preserves_the_arc_service_address() {
        let drops = AtomicU32::new(0);
        let pending = PendingShared::new(DropCount(&drops));
        let pointer = pending.as_ptr();
        let reservation = reserve_pointer_service().expect("slot is available");
        unsafe { reservation.commit(pointer, PointerServiceOwnership::Shared).expect("shared pointer is registered") };
        let raw = unsafe { pending.into_raw() };
        assert_eq!(raw, pointer);
        let mut written = 0_u32;
        let mut required = 0_u64;
        let status = unsafe {
            contain_pointer_drop(
                raw.cast(),
                PointerServiceOwnership::Shared,
                || drop(std::sync::Arc::from_raw(raw)),
                std::ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn zero_sized_unique_services_have_distinct_s_handles_and_drop_once() {
        static DROPS: AtomicU32 = AtomicU32::new(0);
        struct ZeroUnique;
        impl ZeroUnique {
            fn value(&self) -> u32 {
                41
            }
        }
        impl Drop for ZeroUnique {
            fn drop(&mut self) {
                DROPS.fetch_add(1, Ordering::SeqCst);
            }
        }

        DROPS.store(0, Ordering::SeqCst);
        let first = PendingUnique::new(ZeroUnique);
        let second = PendingUnique::new(ZeroUnique);
        let first_ptr = first.as_ptr();
        let second_ptr = second.as_ptr();
        assert_ne!(first_ptr, second_ptr);
        let first_slot = reserve_pointer_service().expect("first slot is available");
        let second_slot = reserve_pointer_service().expect("second slot is available");
        unsafe {
            first_slot.commit(first_ptr, PointerServiceOwnership::Unique).expect("first ZST pointer is unique");
            second_slot.commit(second_ptr, PointerServiceOwnership::Unique).expect("second ZST pointer is unique");
        }
        let first_ptr = unsafe { first.into_raw() };
        let second_ptr = unsafe { second.into_raw() };
        let mut first_result = 0;
        let mut second_result = 0;
        let mut written = 0;
        let mut required = 0;
        for (pointer, result) in [(first_ptr, &mut first_result), (second_ptr, &mut second_result)] {
            let status = unsafe { contain_pointer_method(pointer.cast(), || (&*pointer).value(), result, std::ptr::null_mut(), 0, &mut written, &mut required) };
            assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        }
        assert_eq!((first_result, second_result), (41, 41));
        for pointer in [first_ptr, second_ptr] {
            let status = unsafe {
                contain_pointer_drop(
                    pointer.cast(),
                    PointerServiceOwnership::Unique,
                    || drop_pointer_owner(pointer, PointerServiceOwnership::Unique),
                    std::ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            };
            assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        }
        assert_eq!(DROPS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn zero_sized_shared_services_have_distinct_s_handles_and_drop_once() {
        static DROPS: AtomicU32 = AtomicU32::new(0);
        struct ZeroShared;
        impl ZeroShared {
            fn value(&self) -> u32 {
                73
            }
        }
        impl Drop for ZeroShared {
            fn drop(&mut self) {
                DROPS.fetch_add(1, Ordering::SeqCst);
            }
        }

        DROPS.store(0, Ordering::SeqCst);
        let first = PendingShared::new(ZeroShared);
        let second = PendingShared::new(ZeroShared);
        let first_ptr = first.as_ptr();
        let second_ptr = second.as_ptr();
        assert_ne!(first_ptr, second_ptr);
        let first_slot = reserve_pointer_service().expect("first slot is available");
        let second_slot = reserve_pointer_service().expect("second slot is available");
        unsafe {
            first_slot
                .commit(first_ptr, PointerServiceOwnership::Shared)
                .expect("first shared ZST pointer is unique");
            second_slot
                .commit(second_ptr, PointerServiceOwnership::Shared)
                .expect("second shared ZST pointer is unique");
        }
        let first_ptr = unsafe { first.into_raw() };
        let second_ptr = unsafe { second.into_raw() };
        let mut first_result = 0;
        let mut second_result = 0;
        let mut written = 0;
        let mut required = 0;
        for (pointer, result) in [(first_ptr, &mut first_result), (second_ptr, &mut second_result)] {
            let status = unsafe { contain_pointer_method(pointer.cast(), || (&*pointer).value(), result, std::ptr::null_mut(), 0, &mut written, &mut required) };
            assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        }
        assert_eq!((first_result, second_result), (73, 73));
        for pointer in [first_ptr, second_ptr] {
            let status = unsafe {
                contain_pointer_drop(
                    pointer.cast(),
                    PointerServiceOwnership::Shared,
                    || drop_pointer_owner(pointer, PointerServiceOwnership::Shared),
                    std::ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            };
            assert_eq!(status, crate::panic::PANIC_BOUNDARY_NORMAL);
        }
        assert_eq!(DROPS.load(Ordering::SeqCst), 2);
    }
}
