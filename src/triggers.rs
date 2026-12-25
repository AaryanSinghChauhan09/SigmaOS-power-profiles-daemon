// SPDX-License-Identifier: GPL-3.0-or-later
//! Automatic profile triggers — AC/battery/thermal events with
//! dwell-time hysteresis so profiles don't flap on transient events.

use crate::Profile;
use std::time::Duration;

/// What kind of trigger fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    /// Switched to AC power.
    AcOnline,
    /// Switched to battery.
    Battery,
    /// Thermal throttle threshold crossed.
    Thermal,
}

/// Policy deciding which profile a trigger selects.
#[derive(Debug, Clone)]
pub struct TriggerPolicy {
    /// Profile on AC power.
    pub on_ac: Profile,
    /// Profile on battery.
    pub on_battery: Profile,
    /// Profile under thermal pressure.
    pub on_thermal: Profile,
    /// Minimum time between automatic profile switches.
    pub dwell: Duration,
}

impl Default for TriggerPolicy {
    fn default() -> Self {
        Self {
            on_ac: Profile::Performance,
            on_battery: Profile::PowerSaver,
            on_thermal: Profile::PowerSaver,
            dwell: Duration::from_secs(30),
        }
    }
}

/// Stateful trigger engine: remembers last switch instant and applies
/// dwell hysteresis. `now` is injected so tests are deterministic.
#[derive(Debug)]
pub struct TriggerEngine {
    policy: TriggerPolicy,
    /// Last time the engine actually switched profiles.
    last_switch: Option<Duration>,
    /// Profile last selected by the engine.
    current: Option<Profile>,
}

impl TriggerEngine {
    /// Engine with default policy.
    pub fn new() -> Self {
        Self::with_policy(TriggerPolicy::default())
    }

    /// Engine with a custom policy.
    pub fn with_policy(policy: TriggerPolicy) -> Self {
        Self {
            policy,
            last_switch: None,
            current: None,
        }
    }

    /// Policy in effect.
    pub fn policy(&self) -> &TriggerPolicy {
        &self.policy
    }

    /// Currently selected profile (engine view).
    pub fn current(&self) -> Option<Profile> {
        self.current
    }

    /// Handle a trigger at time `now`. Returns `Some(profile)` when the
    /// engine decided to switch, `None` when suppressed by dwell time or
    /// when the desired profile equals the current one.
    pub fn on_trigger(&mut self, kind: TriggerKind, now: Duration) -> Option<Profile> {
        let desired = match kind {
            TriggerKind::AcOnline => self.policy.on_ac,
            TriggerKind::Battery => self.policy.on_battery,
            TriggerKind::Thermal => self.policy.on_thermal,
        };
        if self.current == Some(desired) {
            return None;
        }
        if let Some(last) = self.last_switch {
            if now.saturating_sub(last) < self.policy.dwell {
                return None;
            }
        }
        self.current = Some(desired);
        self.last_switch = Some(now);
        Some(desired)
    }

    /// Force-select a profile (e.g. user override), resetting dwell so a
    /// subsequent trigger can switch immediately if desired.
    pub fn override_profile(&mut self, profile: Profile) {
        self.current = Some(profile);
        self.last_switch = None;
    }
}

impl Default for TriggerEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_selects_performance_battery_selects_saver() {
        let mut e = TriggerEngine::new();
        let t = Duration::ZERO;
        assert_eq!(
            e.on_trigger(TriggerKind::AcOnline, t),
            Some(Profile::Performance)
        );
        // dwell suppresses immediate flip back
        assert_eq!(e.on_trigger(TriggerKind::Battery, t), None);
        // after dwell, battery applies
        let later = Duration::from_secs(31);
        assert_eq!(
            e.on_trigger(TriggerKind::Battery, later),
            Some(Profile::PowerSaver)
        );
    }

    #[test]
    fn same_profile_is_noop() {
        let mut e = TriggerEngine::new();
        let t = Duration::ZERO;
        e.on_trigger(TriggerKind::AcOnline, t);
        assert_eq!(e.on_trigger(TriggerKind::AcOnline, t), None);
    }

    #[test]
    fn dwell_boundary_is_inclusive() {
        let mut e = TriggerEngine::with_policy(TriggerPolicy {
            dwell: Duration::from_secs(10),
            ..Default::default()
        });
        e.on_trigger(TriggerKind::AcOnline, Duration::ZERO);
        // exactly at dwell: switch allowed (>= dwell)
        assert_eq!(
            e.on_trigger(TriggerKind::Battery, Duration::from_secs(10)),
            Some(Profile::PowerSaver)
        );
    }

    #[test]
    fn user_override_resets_dwell() {
        let mut e = TriggerEngine::new();
        e.on_trigger(TriggerKind::AcOnline, Duration::ZERO);
        e.override_profile(Profile::Balanced);
        // override cleared last_switch → battery applies immediately
        assert_eq!(
            e.on_trigger(TriggerKind::Battery, Duration::from_millis(1)),
            Some(Profile::PowerSaver)
        );
    }

    #[test]
    fn thermal_uses_its_own_profile() {
        let mut e = TriggerEngine::with_policy(TriggerPolicy {
            on_thermal: Profile::Balanced,
            dwell: Duration::ZERO,
            ..Default::default()
        });
        assert_eq!(
            e.on_trigger(TriggerKind::Thermal, Duration::ZERO),
            Some(Profile::Balanced)
        );
    }
}
