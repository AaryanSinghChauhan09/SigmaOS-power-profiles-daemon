#![forbid(unsafe_code)]

//! SigmaOS-power-profiles-daemon — power profile CLI.
//!
//! Commands: get | set <power-saver|balanced|performance> | list | status

use sigmaos_power_profiles_daemon::{
    apply_profile, boost, current_profile, detect_backend, governor, platform_profile_choices,
    triggers, Backend, Profile,
};
use std::io::Write;
use std::process::ExitCode;

fn out(s: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{s}");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    match cmd {
        "get" => match current_profile() {
            Some(p) => {
                out(&p.to_string());
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("profile unknown (no readable backend)");
                ExitCode::FAILURE
            }
        },
        "set" => {
            let Some(name) = args.get(1) else {
                eprintln!("usage: sigmaos-power-profiles-daemon set <profile>");
                return ExitCode::from(2);
            };
            let Some(profile) = Profile::parse(name) else {
                eprintln!("unknown profile: {name}");
                return ExitCode::from(2);
            };
            match apply_profile(profile) {
                Ok(b) => {
                    out(&format!("profile set to {profile} via {b:?}"));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "list" => {
            for p in Profile::ALL {
                out(p.as_str());
            }
            ExitCode::SUCCESS
        }
        "status" => {
            out(&format!("backend: {:?}", detect_backend()));
            if let Some(p) = current_profile() {
                out(&format!("profile: {p}"));
            }
            let choices = platform_profile_choices();
            if !choices.is_empty() {
                out(&format!("platform_profile choices: {}", choices.join(", ")));
            }
            if detect_backend() == Backend::Unavailable {
                out("note: no writable backend on this host; set will fail");
            }
            ExitCode::SUCCESS
        }
        "boost" => match args.get(1).map(String::as_str) {
            None | Some("status") => match boost::boost_enabled() {
                Some(true) => {
                    out("boost: enabled");
                    ExitCode::SUCCESS
                }
                Some(false) => {
                    out("boost: disabled");
                    ExitCode::SUCCESS
                }
                None => {
                    out("boost: no knob on this host");
                    ExitCode::FAILURE
                }
            },
            Some("on") | Some("off") => {
                let enable = args[1] == "on";
                match boost::set_boost(enable) {
                    Ok(k) => {
                        out(&format!(
                            "boost {} via {}",
                            if enable { "on" } else { "off" },
                            k.display()
                        ));
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Some(other) => {
                eprintln!(
                    "usage: sigmaos-power-profiles-daemon boost [status|on|off] (got {other})"
                );
                ExitCode::from(2)
            }
        },
        "governors" => {
            let list = governor::available_governors();
            if list.is_empty() {
                out("no cpufreq governors readable on this host");
            } else {
                for g in &list {
                    out(g);
                }
            }
            match governor::current_governor() {
                Some(c) => out(&format!("current: {c}")),
                None => out("current: unknown"),
            }
            if let Some(d) = governor::scaling_driver() {
                out(&format!("driver: {d}"));
            }
            ExitCode::SUCCESS
        }
        "governor" => {
            let Some(name) = args.get(1) else {
                eprintln!("usage: sigmaos-power-profiles-daemon governor <name>");
                return ExitCode::from(2);
            };
            match governor::set_governor(name) {
                Ok(n) => {
                    out(&format!("governor set to {name} on {n} cpu(s)"));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "trigger" => {
            let Some(kind) = args.get(1).map(String::as_str) else {
                eprintln!("usage: sigmaos-power-profiles-daemon trigger <ac|battery|thermal>");
                return ExitCode::from(2);
            };
            let k = match kind {
                "ac" => triggers::TriggerKind::AcOnline,
                "battery" => triggers::TriggerKind::Battery,
                "thermal" => triggers::TriggerKind::Thermal,
                _ => {
                    eprintln!("unknown trigger: {kind}");
                    return ExitCode::from(2);
                }
            };
            // Stateless demo: apply the policy's profile for this trigger.
            let policy = triggers::TriggerPolicy::default();
            let profile = match k {
                triggers::TriggerKind::AcOnline => policy.on_ac,
                triggers::TriggerKind::Battery => policy.on_battery,
                triggers::TriggerKind::Thermal => policy.on_thermal,
            };
            out(&format!("trigger {kind} -> would select {profile}"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-power-profiles-daemon get | set <profile> | list | status | boost [status|on|off] | governors | governor <name> | trigger <ac|battery|thermal>");
            ExitCode::from(2)
        }
    }
}
