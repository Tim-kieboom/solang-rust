//! The peak memory of this process, from `getrusage`, declared here so that the harness needs no dependency.

/// The most memory this process has held at once, in KiB; `None` where it cannot be read.
pub fn peak_kib() -> Option<u64> {
    imp::peak_kib()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod imp {
    use std::os::raw::{c_int, c_long};

    #[repr(C)]
    struct TimeValue {
        seconds: c_long,
        microseconds: c_long,
    }

    /// `struct rusage`: two times, then fourteen `long`s, the first of which is the peak.
    #[repr(C)]
    struct ResourceUsage {
        user: TimeValue,
        system: TimeValue,
        max_resident: c_long,
        rest: [c_long; 13],
    }

    const RUSAGE_SELF: c_int = 0;

    unsafe extern "C" {
        fn getrusage(who: c_int, usage: *mut ResourceUsage) -> c_int;
    }

    pub(super) fn peak_kib() -> Option<u64> {
        let mut usage = ResourceUsage {
            user: TimeValue {
                seconds: 0,
                microseconds: 0,
            },
            system: TimeValue {
                seconds: 0,
                microseconds: 0,
            },
            max_resident: 0,
            rest: [0; 13],
        };
        // SAFETY: `usage` is a `struct rusage` that lives across the call, which only writes into it
        if unsafe { getrusage(RUSAGE_SELF, &mut usage) } != 0 {
            return None;
        }
        let peak = u64::try_from(usage.max_resident).ok()?;
        // Linux counts in KiB, macOS in bytes
        Some(if cfg!(target_os = "macos") {
            peak / 1024
        } else {
            peak
        })
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod imp {
    pub(super) fn peak_kib() -> Option<u64> {
        None
    }
}
