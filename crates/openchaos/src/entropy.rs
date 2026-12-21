//! Replaces the operating system's randomness inside a simulated run.
//!
//! `HashMap`, `rand` and most libraries read these C functions once per thread. Every run gets a
//! new thread, so seeding them here makes all of those repeat.

#![expect(
    unsafe_code,
    reason = "a C function can only be replaced by an unsafe one with the same name"
)]

use core::cell::RefCell;
use core::slice;
use rand::rngs::SmallRng;
use rand::{RngCore, SeedableRng};

thread_local! {
    static RNG: RefCell<Option<SmallRng>> = const { RefCell::new(None) };
}

pub(crate) fn seed(seed: u64) {
    RNG.set(Some(SmallRng::seed_from_u64(seed)));
}

pub(crate) fn is_seeded() -> bool {
    RNG.with_borrow(Option::is_some)
}

unsafe fn fill_if_seeded(buffer: *mut u8, len: usize) -> bool {
    RNG.with_borrow_mut(|rng| {
        if let Some(rng) = rng
            && len > 0
        {
            let bytes =
                // SAFETY: the C contract makes `buffer` valid for `len` bytes, so it is not null.
                unsafe { slice::from_raw_parts_mut(buffer, len) };
            rng.fill_bytes(bytes);
        }
        rng.is_some()
    })
}

#[cfg(target_os = "linux")]
mod replaced {
    use super::fill_if_seeded;

    #[unsafe(no_mangle)]
    unsafe extern "C" fn getrandom(buffer: *mut u8, len: usize, flags: u32) -> isize {
        let filled =
            // SAFETY: the C contract makes `buffer` valid for `len` bytes.
            unsafe { fill_if_seeded(buffer, len) };
        if filled {
            return isize::try_from(len).unwrap_or(isize::MAX);
        }
        let got =
            // SAFETY: the arguments are unchanged. This enters the kernel, not this function.
            unsafe { libc::syscall(libc::SYS_getrandom, buffer, len, flags) };
        isize::try_from(got).unwrap_or(-1)
    }
}

#[cfg(target_os = "macos")]
mod replaced {
    use super::fill_if_seeded;

    #[unsafe(no_mangle)]
    unsafe extern "C" fn getentropy(buffer: *mut u8, len: usize) -> i32 {
        // SAFETY: the C contract makes `buffer` valid for `len` bytes.
        unsafe { random_bytes(buffer, len) }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn CCRandomGenerateBytes(buffer: *mut u8, len: usize) -> i32 {
        // SAFETY: the C contract makes `buffer` valid for `len` bytes.
        unsafe { random_bytes(buffer, len) }
    }

    unsafe fn random_bytes(buffer: *mut u8, len: usize) -> i32 {
        let filled =
            // SAFETY: both callers pass on their contract, that `buffer` is valid for `len` bytes.
            unsafe { fill_if_seeded(buffer, len) };
        if !filled {
            // SAFETY: as above. `arc4random_buf` calls neither function replaced here.
            unsafe { libc::arc4random_buf(buffer.cast(), len) };
        }
        0
    }
}
