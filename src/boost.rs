// SPDX-License-Identifier: GPL-3.0-or-later
//! Turbo/boost control via the cpufreq `no_turbo` knob.
//!
//! Layouts handled:
//! - intel_pstate: `/sys/devices/system/cpu/intel_pstate/no_turbo`
//! - amd-pstate:   `/sys/devices/system/cpu/amd-pstate/status` exposes
//!   boost via `boost` file on newer kernels; fall back to per-policy
//!   `no_turbo` where present.
//! - generic:      `/sys/devices/system/cpu/cpufreq/boost`

use std::path::{Path, PathBuf};

/// Files that may carry the no_turbo knob, in probe order.
const CANDIDATES: &[&str] = &[
    "devices/system/cpu/intel_pstate/no_turbo",
    "devices/system/cpu/amd-pstate/no_turbo",
    "devices/system/cpu/cpufreq/boost",
];

fn sys_root() -> PathBuf {
    PathBuf::from("/sys")
}

/// Locate the first existing boost knob under `root` (defaults to `/sys`).
fn find_knob(root: &Path) -> Option<PathBuf> {
    CANDIDATES.iter().map(|c| root.join(c)).find(|p| p.exists())
}

/// Current boost state: `Some(true)` = boost enabled, `Some(false)` =
/// disabled, `None` = no knob on this host.
pub fn boost_enabled() -> Option<bool> {
    boost_enabled_at(&sys_root())
}

/// `boost_enabled` against an arbitrary sysfs root (tests).
pub fn boost_enabled_at(root: &Path) -> Option<bool> {
    let knob = find_knob(root)?;
    let v = std::fs::read_to_string(&knob).ok()?;
    // no_turbo: 0 = boost on, 1 = boost off. cpufreq/boost: 1 = on, 0 = off.
    let n: i64 = v.trim().parse().ok()?;
    let boost_semantics = knob.ends_with("cpufreq/boost");
    Some(if boost_semantics { n != 0 } else { n == 0 })
}

/// Set boost state. Returns the knob path used, or an error string.
pub fn set_boost(enabled: bool) -> Result<PathBuf, String> {
    set_boost_at(&sys_root(), enabled)
}

/// `set_boost` against an arbitrary sysfs root (tests).
pub fn set_boost_at(root: &Path, enabled: bool) -> Result<PathBuf, String> {
    let knob = find_knob(root)
        .ok_or_else(|| "no boost knob (intel_pstate/amd-pstate/cpufreq boost)".to_string())?;
    let boost_semantics = knob.ends_with("cpufreq/boost");
    let value = if boost_semantics {
        if enabled {
            "1"
        } else {
            "0"
        }
    } else if enabled {
        "0"
    } else {
        "1"
    };
    std::fs::write(&knob, value).map_err(|e| format!("{}: {e}", knob.display()))?;
    Ok(knob)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knob_tree(root: &Path, rel: &str, contents: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, contents).unwrap();
    }

    #[test]
    fn reads_no_turbo_semantics() {
        let dir = tempfile::tempdir().unwrap();
        knob_tree(dir.path(), "devices/system/cpu/intel_pstate/no_turbo", "0");
        assert_eq!(boost_enabled_at(dir.path()), Some(true));
        std::fs::write(
            dir.path().join("devices/system/cpu/intel_pstate/no_turbo"),
            "1",
        )
        .unwrap();
        assert_eq!(boost_enabled_at(dir.path()), Some(false));
    }

    #[test]
    fn boost_knob_has_inverted_semantics() {
        let dir = tempfile::tempdir().unwrap();
        knob_tree(dir.path(), "devices/system/cpu/cpufreq/boost", "0");
        assert_eq!(boost_enabled_at(dir.path()), Some(false));
        std::fs::write(dir.path().join("devices/system/cpu/cpufreq/boost"), "1").unwrap();
        assert_eq!(boost_enabled_at(dir.path()), Some(true));
    }

    #[test]
    fn set_writes_correct_value() {
        let dir = tempfile::tempdir().unwrap();
        knob_tree(dir.path(), "devices/system/cpu/intel_pstate/no_turbo", "0");
        set_boost_at(dir.path(), false).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("devices/system/cpu/intel_pstate/no_turbo"))
                .unwrap(),
            "1"
        );
    }

    #[test]
    fn missing_knob_is_none_and_err() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(boost_enabled_at(dir.path()), None);
        assert!(set_boost_at(dir.path(), true).is_err());
    }

    #[test]
    fn probe_order_prefers_intel_pstate() {
        let dir = tempfile::tempdir().unwrap();
        knob_tree(dir.path(), "devices/system/cpu/intel_pstate/no_turbo", "0");
        knob_tree(dir.path(), "devices/system/cpu/cpufreq/boost", "1");
        // intel_pstate wins; "0" under no_turbo means boost ON.
        assert_eq!(boost_enabled_at(dir.path()), Some(true));
    }
}
