//! SigmaOS-power-profiles-daemon — power profile CLI.
//!
//! Commands: get | set <power-saver|balanced|performance> | list | status

use sigmaos_power_profiles_daemon::{
    apply_profile, current_profile, detect_backend, platform_profile_choices, Backend, Profile,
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
        _ => {
            eprintln!("usage: sigmaos-power-profiles-daemon get | set <profile> | list | status");
            ExitCode::from(2)
        }
    }
}
