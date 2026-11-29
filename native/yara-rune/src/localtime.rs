//! The computer's offset from UTC at a given moment, so message dates show local time.

use chrono::{Local, Offset, TimeZone};

/// Seconds to add to Unix time `secs` for local time then (0 if the zone cannot say).
pub fn offset(secs: i64) -> i64 {
    Local.timestamp_opt(secs, 0).single().map_or(0, |t| t.offset().fix().local_minus_utc() as i64)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// Agrees with `date` on this computer's zone, in winter and summer.
    #[test]
    fn matches_the_system_zone() {
        for secs in [1_782_000_000i64, 1_795_000_000] {
            let out = std::process::Command::new("date").args(["-d", &format!("@{secs}"), "+%z"]).output().unwrap();
            let z = String::from_utf8(out.stdout).unwrap();
            let (sign, hh, mm) = (if z.starts_with('-') { -1 } else { 1 }, z[1..3].parse::<i64>().unwrap(), z[3..5].parse::<i64>().unwrap());
            assert_eq!(super::offset(secs), sign * (hh * 3600 + mm * 60), "{z}");
        }
    }
}
