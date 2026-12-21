//! Replaces the operating system's randomness and clocks inside a simulated run.
//!
//! `HashMap`, `rand`, `std::time` and most libraries end up in these C functions. Every run gets
//! a new thread, so what one run changes here never reaches another run or the test around it.

#![expect(
    unsafe_code,
    reason = "a C function can only be replaced by an unsafe one with the same name"
)]

use core::cell::{Cell, RefCell};
use core::slice;
use core::time::Duration;
use libc::{c_int, clockid_t, timespec};
use rand::rngs::SmallRng;
use rand::{RngCore, SeedableRng};

const DAYS_FROM_1970_TO_2026: u64 = 20_454;
const START: Duration = Duration::from_hours(24 * DAYS_FROM_1970_TO_2026);

thread_local! {
    static RNG: RefCell<Option<SmallRng>> = const { RefCell::new(None) };
    static CLOCK: Cell<Option<Duration>> = const { Cell::new(None) };
}

pub(crate) fn simulate(seed: u64) {
    RNG.set(Some(SmallRng::seed_from_u64(seed)));
    CLOCK.set(Some(START));
}

pub(crate) fn is_simulated() -> bool {
    CLOCK.get().is_some()
}

pub(crate) fn set_elapsed(elapsed: Duration) {
    CLOCK.set(CLOCK.get().max(Some(START + elapsed)));
}

fn read_clock(clock: clockid_t) -> Option<timespec> {
    if ![libc::CLOCK_REALTIME, libc::CLOCK_MONOTONIC, STD_INSTANT].contains(&clock) {
        return None;
    }
    let now = CLOCK.get()? + Duration::from_nanos(1);
    CLOCK.set(Some(now));
    Some(timespec {
        tv_sec: now.as_secs().try_into().ok()?,
        tv_nsec: now.subsec_nanos().into(),
    })
}

unsafe fn fill_if_simulated(buffer: *mut u8, len: usize) -> bool {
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

#[unsafe(no_mangle)]
unsafe extern "C" fn clock_gettime(clock: clockid_t, now: *mut timespec) -> c_int {
    if let Some(simulated) = read_clock(clock) {
        // SAFETY: the C contract makes `now` valid for writing a `timespec`.
        unsafe { now.write(simulated) };
        0
    } else {
        // SAFETY: the arguments are passed on unchanged.
        unsafe { real::clock_gettime(clock, now) }
    }
}

#[cfg(target_os = "linux")]
const STD_INSTANT: clockid_t = libc::CLOCK_BOOTTIME;

#[cfg(target_os = "linux")]
mod real {
    use super::{c_int, clockid_t, fill_if_simulated, timespec};

    pub(super) unsafe fn clock_gettime(clock: clockid_t, now: *mut timespec) -> c_int {
        let failed =
            // SAFETY: the arguments are unchanged. This enters the kernel, not the function above.
            unsafe { libc::syscall(libc::SYS_clock_gettime, clock, now) };
        c_int::try_from(failed).unwrap_or(-1)
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn getrandom(buffer: *mut u8, len: usize, flags: u32) -> isize {
        let filled =
            // SAFETY: the C contract makes `buffer` valid for `len` bytes.
            unsafe { fill_if_simulated(buffer, len) };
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
const STD_INSTANT: clockid_t = libc::CLOCK_UPTIME_RAW;

#[cfg(target_os = "macos")]
mod real {
    use super::{Duration, c_int, clockid_t, fill_if_simulated, timespec};

    unsafe extern "C" {
        safe fn clock_gettime_nsec_np(clock: clockid_t) -> u64;
    }

    pub(super) unsafe fn clock_gettime(clock: clockid_t, now: *mut timespec) -> c_int {
        let real = Duration::from_nanos(clock_gettime_nsec_np(clock));
        let (Ok(tv_sec), false) = (real.as_secs().try_into(), real.is_zero()) else {
            return -1;
        };
        let real = timespec {
            tv_sec,
            tv_nsec: real.subsec_nanos().into(),
        };
        // SAFETY: the C contract makes `now` valid for writing a `timespec`.
        unsafe { now.write(real) };
        0
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn getentropy(buffer: *mut u8, len: usize) -> c_int {
        // SAFETY: the C contract makes `buffer` valid for `len` bytes.
        unsafe { random_bytes(buffer, len) }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn CCRandomGenerateBytes(buffer: *mut u8, len: usize) -> c_int {
        // SAFETY: the C contract makes `buffer` valid for `len` bytes.
        unsafe { random_bytes(buffer, len) }
    }

    unsafe fn random_bytes(buffer: *mut u8, len: usize) -> c_int {
        let filled =
            // SAFETY: both callers pass on their contract, that `buffer` is valid for `len` bytes.
            unsafe { fill_if_simulated(buffer, len) };
        if !filled {
            // SAFETY: as above. `arc4random_buf` calls neither function replaced here.
            unsafe { libc::arc4random_buf(buffer.cast(), len) };
        }
        0
    }
}
