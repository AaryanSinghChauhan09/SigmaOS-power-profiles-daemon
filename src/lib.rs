// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-power-profiles-daemon — SigmaOS power-profiles-daemon component SigmaOS-native component
//!
//! Lifecycle state machine: idle -> running -> stopped, fail-fast transitions.
//! Principles: single responsibility, fail-fast, defensive programming,
//! component isolation, stable API, deterministic tests.
#![forbid(unsafe_code)]

pub mod boost;
pub mod governor;
pub mod triggers;

use std::fmt;
/// Errors for `ServiceError` operations. Fail-fast: invalid input is rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    /// Service is already running
    AlreadyRunning,
    /// Service is not running
    NotRunning,
    /// Service name must not be empty
    EmptyName,
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => write!(f, "service is already running"),
            Self::NotRunning => write!(f, "service is not running"),
            Self::EmptyName => write!(f, "service name must not be empty"),
        }
    }
}

impl std::error::Error for ServiceError {}

/// Service lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    /// Created but never started.
    Idle,
    /// Currently running.
    Running,
    /// Started then stopped.
    Stopped,
}

/// A supervised service handle.
#[derive(Debug)]
pub struct Service {
    name: String,
    state: ServiceState,
}

impl Service {
    /// Create a service; fails fast on empty name.
    pub fn new(name: impl Into<String>) -> Result<Self, ServiceError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(ServiceError::EmptyName);
        }
        Ok(Self {
            name,
            state: ServiceState::Idle,
        })
    }

    /// Start the service.
    pub fn start(&mut self) -> Result<(), ServiceError> {
        match self.state {
            ServiceState::Running => Err(ServiceError::AlreadyRunning),
            ServiceState::Idle | ServiceState::Stopped => {
                self.state = ServiceState::Running;
                Ok(())
            }
        }
    }

    /// Stop the service.
    pub fn stop(&mut self) -> Result<(), ServiceError> {
        match self.state {
            ServiceState::Running => {
                self.state = ServiceState::Stopped;
                Ok(())
            }
            _ => Err(ServiceError::NotRunning),
        }
    }

    /// Current state.
    pub fn state(&self) -> ServiceState {
        self.state
    }

    /// Service name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Power profile as exposed by power-profiles-daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// power-saver
    PowerSaver,
    /// balanced (default)
    Balanced,
    /// performance
    Performance,
}

impl Profile {
    /// All profiles in daemon order.
    pub const ALL: [Profile; 3] = [Self::PowerSaver, Self::Balanced, Self::Performance];

    /// D-Bus/daemon profile name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    /// Parse a profile name; accepts daemon names and common aliases.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "power-saver" | "power_saver" | "powersave" | "eco" => Some(Self::PowerSaver),
            "balanced" | "balance" | "default" => Some(Self::Balanced),
            "performance" | "perf" | "turbo" => Some(Self::Performance),
            _ => None,
        }
    }
}

impl std::fmt::Display for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which kernel backend the daemon would drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// /sys/firmware/acpi/platform_profile (modern laptops)
    PlatformProfile,
    /// /sys/devices/system/cpu/cpu*/cpufreq scaling_governor + EPB
    CpuFreq,
    /// No writable backend — profile is recorded but not applied.
    Unavailable,
}

/// Detect the best available backend on this host.
pub fn detect_backend() -> Backend {
    if std::path::Path::new("/sys/firmware/acpi/platform_profile").exists() {
        Backend::PlatformProfile
    } else if std::path::Path::new("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").exists()
    {
        Backend::CpuFreq
    } else {
        Backend::Unavailable
    }
}

/// Profiles the ACPI platform_profile knob advertises, if present.
pub fn platform_profile_choices() -> Vec<String> {
    std::fs::read_to_string("/sys/firmware/acpi/platform_profile_choices")
        .map(|t| t.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Current ACPI platform profile, if the knob exists.
pub fn platform_profile() -> Option<String> {
    std::fs::read_to_string("/sys/firmware/acpi/platform_profile")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Map a daemon Profile onto platform_profile choice strings.
fn to_platform_choice(p: Profile) -> &'static str {
    match p {
        Profile::PowerSaver => "low-power",
        Profile::Balanced => "balanced",
        Profile::Performance => "performance",
    }
}

/// Apply a profile via the detected backend. Returns Err with a reason
/// when no writable backend exists (VMs, desktops without the knobs).
pub fn apply_profile(profile: Profile) -> Result<Backend, String> {
    match detect_backend() {
        Backend::PlatformProfile => {
            let choices = platform_profile_choices();
            let want = to_platform_choice(profile);
            if !choices.is_empty() && !choices.iter().any(|c| c == want) {
                return Err(format!(
                    "platform_profile has no {:?} choice (has: {})",
                    want,
                    choices.join(", ")
                ));
            }
            std::fs::write("/sys/firmware/acpi/platform_profile", want)
                .map_err(|e| format!("platform_profile write failed: {e}"))?;
            Ok(Backend::PlatformProfile)
        }
        Backend::CpuFreq => {
            // power-profiles-daemon maps profiles onto cpufreq governor +
            // energy_performance_preference. Apply best-effort to all CPUs.
            let governor = match profile {
                Profile::PowerSaver => "powersave",
                Profile::Balanced => "schedutil",
                Profile::Performance => "performance",
            };
            // energy_performance_preference accepts: performance,
            // balance_performance, balance_power, power
            let epb = match profile {
                Profile::PowerSaver => "power",
                Profile::Balanced => "balance_power",
                Profile::Performance => "performance",
            };
            let mut applied = 0usize;
            let mut first_err = String::new();
            for cpu in std::fs::read_dir("/sys/devices/system/cpu")
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok())
            {
                let name = cpu.file_name();
                let n = name.to_string_lossy();
                if !n.starts_with("cpu") || !n[3..].chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let base = cpu.path().join("cpufreq");
                let g = base.join("scaling_governor");
                if g.exists() {
                    match std::fs::write(&g, governor) {
                        Ok(()) => applied += 1,
                        Err(e) if first_err.is_empty() => {
                            first_err = format!("{}: {e}", g.display());
                        }
                        Err(_) => {}
                    }
                }
                let _ = std::fs::write(base.join("energy_performance_preference"), epb);
            }
            if applied == 0 {
                return Err(format!("no cpufreq governors writable ({first_err})"));
            }
            Ok(Backend::CpuFreq)
        }
        Backend::Unavailable => Err(
            "no power backend (no platform_profile or cpufreq); profile not applied".to_string(),
        ),
    }
}

/// Read the currently applied profile, if discoverable.
pub fn current_profile() -> Option<Profile> {
    if let Some(p) = platform_profile() {
        // platform_profile values: low-power / balanced / performance
        return match p.as_str() {
            "low-power" => Some(Profile::PowerSaver),
            "balanced" => Some(Profile::Balanced),
            "performance" => Some(Profile::Performance),
            _ => None,
        };
    }
    // Fall back to cpufreq governor heuristic.
    if let Ok(g) = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    {
        return match g.trim() {
            "powersave" => Some(Profile::PowerSaver),
            "performance" => Some(Profile::Performance),
            _ => Some(Profile::Balanced),
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_transitions() {
        let mut s = Service::new("demo").unwrap();
        assert_eq!(s.state(), ServiceState::Idle);
        s.start().unwrap();
        assert_eq!(s.state(), ServiceState::Running);
        s.stop().unwrap();
        assert_eq!(s.state(), ServiceState::Stopped);
    }

    #[test]
    fn double_start_fails() {
        let mut s = Service::new("demo").unwrap();
        s.start().unwrap();
        assert_eq!(s.start(), Err(ServiceError::AlreadyRunning));
    }

    #[test]
    fn stop_when_idle_fails() {
        let mut s = Service::new("demo").unwrap();
        assert_eq!(s.stop(), Err(ServiceError::NotRunning));
    }

    #[test]
    fn empty_name_fails() {
        assert!(Service::new(" ").is_err());
    }
}

/// Backwards-compatible component handle (kept for existing callers/tests).
#[derive(Debug, Default)]
pub struct Component;

impl Component {
    /// Create the component handle.
    pub fn new() -> Self {
        Self
    }
}
