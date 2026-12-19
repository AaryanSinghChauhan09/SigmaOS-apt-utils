// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! SigmaOS-apt-utils — query APT pinning preferences.
//!
//! Reads `/etc/apt/preferences` plus every file in
//! `/etc/apt/preferences.d/` (overridable with `--file PATH` and
//! `--no-defaults`). Commands:
//!   list            all pinning rules
//!   for <package>   rules matching a package
//!   pin <package>   the best-matching rule's priority

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apt_utils::Preferences;

const DEFAULT_PREFS: &str = "/etc/apt/preferences";
const DEFAULT_PREFS_D: &str = "/etc/apt/preferences.d";

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("apt-utils: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: apt-utils [--file PATH]... [--no-defaults] <command>\n\
         \n\
         commands:\n\
         \x20 list            list all pinning rules\n\
         \x20 for <package>   rules matching a package\n\
         \x20 pin <package>   effective priority for a package";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn read_sources(files: &[PathBuf], prefs_d: Option<&Path>) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for f in files {
        match std::fs::read_to_string(f) {
            Ok(t) => out.push((f.clone(), t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("apt-utils: warning: cannot read {}: {e}", f.display()),
        }
    }
    if let Some(dir) = prefs_d {
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            paths.sort();
            for p in paths {
                match std::fs::read_to_string(&p) {
                    Ok(t) => out.push((p, t)),
                    Err(e) => eprintln!("apt-utils: warning: cannot read {}: {e}", p.display()),
                }
            }
        }
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let mut no_defaults = false;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                i += 1;
                match args.get(i) {
                    Some(p) => files.push(PathBuf::from(p)),
                    None => usage(),
                }
            }
            "--no-defaults" => no_defaults = true,
            a => rest.push(a.to_string()),
        }
        i += 1;
    }

    let (sources, prefs_d) = if no_defaults || !files.is_empty() {
        (files, None)
    } else {
        (
            vec![PathBuf::from(DEFAULT_PREFS)],
            Some(Path::new(DEFAULT_PREFS_D)),
        )
    };

    // Preferences stanzas are self-contained, so concatenating sources
    // with a blank line between them merges cleanly.
    let mut merged_text = String::new();
    for (_, text) in read_sources(&sources, prefs_d) {
        merged_text.push_str(&text);
        merged_text.push('\n');
    }
    let prefs = match Preferences::parse(&merged_text) {
        Ok(p) => p,
        Err(e) => return fail(format!("cannot parse preferences: {e}")),
    };

    let (cmd, rest) = match rest.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => usage(),
    };
    match cmd {
        "list" => {
            for r in prefs.rules() {
                println!(
                    "Package: {}\nPin: {}\nPin-Priority: {}\n",
                    r.package, r.pin, r.priority
                );
            }
        }
        "for" | "pin" => {
            let pkg = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            if cmd == "for" {
                for r in prefs.for_package(pkg) {
                    println!("{} -> {} (priority {})", r.package, r.pin, r.priority);
                }
            } else {
                match prefs.best_for(pkg) {
                    Some(r) => println!("{}", r.priority),
                    None => println!("500"), // apt default priority
                }
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
