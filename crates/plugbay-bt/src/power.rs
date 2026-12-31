//! The difference between boot time and uptime changes on suspend, not on NTP
//! adjustments. Neither Rust's Instant nor the wall clock alone can tell us this.
use std::time::Duration;

#[derive(Clone, Copy, Default)]
pub(crate) struct SuspendTime(Option<Duration>);

impl SuspendTime {
    pub(crate) fn sample() -> Self {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            #[cfg(target_os = "macos")]
            let (boot, up) = (libc::CLOCK_MONOTONIC_RAW, libc::CLOCK_UPTIME_RAW);
            #[cfg(target_os = "linux")]
            let (boot, up) = (libc::CLOCK_BOOTTIME, libc::CLOCK_MONOTONIC);
            fn read(id: libc::clockid_t) -> Option<Duration> {
                let mut ts = libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                // SAFETY: valid clock ID and writable timespec; inspect only on success.
                if unsafe { libc::clock_gettime(id, &mut ts) } != 0 {
                    return None;
                }
                let seconds = u64::try_from(ts.tv_sec).ok()?;
                let nanos = u32::try_from(ts.tv_nsec)
                    .ok()
                    .filter(|n| *n < 1_000_000_000)?;
                Some(Duration::new(seconds, nanos))
            }
            let before = read(up);
            let boot = read(boot);
            let after = read(up);
            Self(
                before
                    .zip(boot)
                    .zip(after)
                    .and_then(|((before, boot), after)| Self::offset(boot, before, after)),
            )
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Self::default()
    }

    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    fn offset(boot: Duration, before: Duration, after: Duration) -> Option<Duration> {
        let elapsed = after.checked_sub(before)?;
        // Discard a sample interrupted by scheduling or sleep. Otherwise the
        // time between clock reads could be mistaken for a suspend interval.
        (elapsed <= Duration::from_millis(10)).then(|| boot.saturating_sub(before + elapsed / 2))
    }

    pub(crate) fn resumed(self, current: Self) -> bool {
        self.0
            .zip(current.0)
            .is_some_and(|(before, after)| after.saturating_sub(before) >= Duration::from_secs(1))
    }

    #[cfg(test)]
    pub(crate) fn synthetic(seconds: u64) -> Self {
        Self(Some(Duration::from_secs(seconds)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suspend_uses_clock_difference_and_ignores_delayed_or_unavailable_samples() {
        let secs = Duration::from_secs;
        assert_eq!(
            SuspendTime::offset(secs(110), secs(100), secs(100)),
            Some(secs(10))
        );
        assert_eq!(SuspendTime::offset(secs(110), secs(100), secs(102)), None);
        assert_eq!(SuspendTime::offset(secs(110), secs(102), secs(100)), None);
        assert!(!SuspendTime::default().resumed(SuspendTime::synthetic(301)));
        assert!(!SuspendTime::synthetic(301).resumed(SuspendTime::synthetic(1)));
        assert!(SuspendTime::synthetic(1).resumed(SuspendTime::synthetic(301)));
    }
}
