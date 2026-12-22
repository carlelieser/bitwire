//! Time since the machine started, counting while it sleeps or is
//! suspended: `CLOCK_BOOTTIME` on Linux, `mach_continuous_time` on Apple
//! systems, the interrupt time on Windows.

use std::time::Duration;

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn since_boot() -> Duration {
    timespec(rustix::time::clock_gettime(rustix::time::ClockId::Boottime))
}

/// Elsewhere `CLOCK_MONOTONIC`, which the BSDs count through sleep.
#[cfg(all(
    unix,
    not(any(target_os = "linux", target_os = "android", target_vendor = "apple"))
))]
pub(crate) fn since_boot() -> Duration {
    timespec(rustix::time::clock_gettime(rustix::time::ClockId::Monotonic))
}

#[cfg(all(unix, not(target_vendor = "apple")))]
fn timespec(time: rustix::time::Timespec) -> Duration {
    let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
    let nanos = u32::try_from(time.tv_nsec).unwrap_or(0);
    Duration::new(seconds, nanos)
}

#[cfg(target_vendor = "apple")]
#[allow(unsafe_code, reason = "the Mach clock calls have no safe binding")]
pub(crate) fn since_boot() -> Duration {
    #[repr(C)]
    #[derive(Default)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn mach_continuous_time() -> u64;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }
    let mut timebase = Timebase::default();
    // SAFETY: neither call reads memory; the second writes only `timebase`.
    let (ticks, status) = unsafe { (mach_continuous_time(), mach_timebase_info(&raw mut timebase)) };
    let is_known = status == 0 && timebase.denom != 0;
    let (numer, denom) = if is_known {
        (timebase.numer, timebase.denom)
    } else {
        (1, 1)
    };
    let nanos = u128::from(ticks) * u128::from(numer) / u128::from(denom);
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the interrupt time has no safe binding")]
pub(crate) fn since_boot() -> Duration {
    let mut hundreds_of_nanos = 0_u64;
    // SAFETY: writes the count to the local it is given, nothing else.
    unsafe { windows_sys::Win32::System::WindowsProgramming::QueryInterruptTime(&raw mut hundreds_of_nanos) };
    Duration::from_nanos(hundreds_of_nanos.saturating_mul(100))
}
