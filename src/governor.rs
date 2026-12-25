// SPDX-License-Identifier: GPL-3.0-or-later
//! cpufreq governor inspection and control.
//!
//! Reads `/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors`
//! and `scaling_governor`, and writes the governor across all online CPUs.

use std::path::{Path, PathBuf};

fn sys_root() -> PathBuf {
    PathBuf::from("/sys")
}

fn cpu0_cpufreq(root: &Path) -> PathBuf {
    root.join("devices/system/cpu/cpu0/cpufreq")
}

/// Governors advertised by the scaling driver (cpu0), empty if unreadable.
pub fn available_governors() -> Vec<String> {
    available_governors_at(&sys_root())
}

/// `available_governors` against an arbitrary sysfs root (tests).
pub fn available_governors_at(root: &Path) -> Vec<String> {
    std::fs::read_to_string(cpu0_cpufreq(root).join("scaling_available_governors"))
        .map(|t| t.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Governor currently set on cpu0, if readable.
pub fn current_governor() -> Option<String> {
    current_governor_at(&sys_root())
}

/// `current_governor` against an arbitrary sysfs root (tests).
pub fn current_governor_at(root: &Path) -> Option<String> {
    std::fs::read_to_string(cpu0_cpufreq(root).join("scaling_governor"))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Scaling driver name (e.g. `intel_pstate`, `acpi-cpufreq`), if present.
pub fn scaling_driver() -> Option<String> {
    std::fs::read_to_string(sys_root().join("devices/system/cpu/cpu0/cpufreq/scaling_driver"))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Set `governor` on every cpuN/cpufreq that lists it as available.
/// Returns (applied_count, first_error). Fails fast semantics: caller
/// decides whether partial application is acceptable.
pub fn set_governor(governor: &str) -> Result<usize, String> {
    set_governor_at(&sys_root(), governor)
}

/// `set_governor` against an arbitrary sysfs root (tests).
pub fn set_governor_at(root: &Path, governor: &str) -> Result<usize, String> {
    if governor.trim().is_empty() {
        return Err("empty governor name".to_string());
    }
    let cpu_dir = root.join("devices/system/cpu");
    let mut applied = 0usize;
    let mut first_err = String::new();
    for cpu in std::fs::read_dir(&cpu_dir)
        .map_err(|e| format!("{}: {e}", cpu_dir.display()))?
        .filter_map(|e| e.ok())
    {
        let name = cpu.file_name();
        let n = name.to_string_lossy();
        if !n.starts_with("cpu") || !n[3..].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let knob = cpu.path().join("cpufreq/scaling_governor");
        if !knob.exists() {
            continue;
        }
        let avail_path = knob.with_file_name("scaling_available_governors");
        if avail_path.exists() {
            let avail = std::fs::read_to_string(&avail_path).unwrap_or_default();
            if !avail.split_whitespace().any(|g| g == governor) {
                if first_err.is_empty() {
                    first_err = format!(
                        "{}: governor {governor:?} not in available list",
                        knob.display()
                    );
                }
                continue;
            }
        }
        match std::fs::write(&knob, governor) {
            Ok(()) => applied += 1,
            Err(e) if first_err.is_empty() => first_err = format!("{}: {e}", knob.display()),
            Err(_) => {}
        }
    }
    if applied == 0 {
        return Err(if first_err.is_empty() {
            "no cpufreq knobs found".to_string()
        } else {
            first_err
        });
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_cpu(root: &Path, cpu: &str, avail: &str, current: &str) {
        let d = root.join(format!("devices/system/cpu/{cpu}/cpufreq"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("scaling_available_governors"), avail).unwrap();
        std::fs::write(d.join("scaling_governor"), current).unwrap();
    }

    #[test]
    fn lists_and_reads_governor() {
        let dir = tempfile::tempdir().unwrap();
        mk_cpu(
            dir.path(),
            "cpu0",
            "powersave performance schedutil",
            "schedutil",
        );
        assert_eq!(
            available_governors_at(dir.path()),
            vec!["powersave", "performance", "schedutil"]
        );
        assert_eq!(
            current_governor_at(dir.path()).as_deref(),
            Some("schedutil")
        );
    }

    #[test]
    fn set_governor_applies_to_all_cpus() {
        let dir = tempfile::tempdir().unwrap();
        mk_cpu(dir.path(), "cpu0", "powersave performance", "powersave");
        mk_cpu(dir.path(), "cpu1", "powersave performance", "powersave");
        mk_cpu(dir.path(), "cpu2", "powersave performance", "powersave");
        // non-cpu entries must be skipped
        let bogus = dir.path().join("devices/system/cpu/cpufreq");
        std::fs::create_dir_all(&bogus).unwrap();
        assert_eq!(set_governor_at(dir.path(), "performance").unwrap(), 3);
        for c in ["cpu0", "cpu1", "cpu2"] {
            assert_eq!(
                std::fs::read_to_string(
                    dir.path()
                        .join(format!("devices/system/cpu/{c}/cpufreq/scaling_governor"))
                )
                .unwrap(),
                "performance"
            );
        }
    }

    #[test]
    fn rejects_governor_not_advertised() {
        let dir = tempfile::tempdir().unwrap();
        mk_cpu(dir.path(), "cpu0", "powersave", "powersave");
        assert!(set_governor_at(dir.path(), "performance").is_err());
    }

    #[test]
    fn empty_tree_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_governor_at(dir.path(), "powersave").is_err());
        assert!(available_governors_at(dir.path()).is_empty());
        assert_eq!(current_governor_at(dir.path()), None);
    }

    #[test]
    fn empty_name_rejected() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_governor_at(dir.path(), "  ").is_err());
    }
}
