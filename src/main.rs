// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! SigmaOS-apt-utils — query APT pinning preferences & sort deb822 package indexes.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apt_utils::Preferences;

const DEFAULT_PREFS: &str = "/etc/apt/preferences";
const DEFAULT_PREFS_D: &str = "/etc/apt/preferences.d";

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("apt-utils: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str =
    "usage: apt-utils [--file PATH]... [--no-defaults] [--json] [--version] <command>\n\
         \n\
         commands:\n\
         \x20 list            list all pinning rules\n\
         \x20 for <package>   rules matching a package\n\
         \x20 pin <package>   effective priority for a package\n\
         \x20 sortpkgs <FILE> sort deb822 Packages/Sources stanzas by Package/Version";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn json_esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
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

fn stanza_field(stanza: &str, key: &str) -> String {
    for line in stanza.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(key) {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

fn sort_deb822_stanzas(raw: &str) -> String {
    let mut stanzas: Vec<&str> = raw
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    stanzas.sort_by(|a, b| {
        let pa = stanza_field(a, "Package");
        let pb = stanza_field(b, "Package");
        pa.cmp(&pb)
            .then_with(|| stanza_field(a, "Version").cmp(&stanza_field(b, "Version")))
    });
    if stanzas.is_empty() {
        String::new()
    } else {
        format!("{}\n", stanzas.join("\n\n"))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("sigmaos-apt-utils {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let mut files: Vec<PathBuf> = Vec::new();
    let mut no_defaults = false;
    let mut json = false;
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
            "--json" => json = true,
            a => rest.push(a.to_string()),
        }
        i += 1;
    }

    let (cmd, rest) = match rest.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => usage(),
    };

    if cmd == "sortpkgs" {
        let Some(path) = rest.first() else {
            usage();
        };
        let raw = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => return fail(format!("cannot read {path}: {e}")),
        };
        print!("{}", sort_deb822_stanzas(&raw));
        return ExitCode::SUCCESS;
    }

    let (sources, prefs_d) = if no_defaults || !files.is_empty() {
        (files, None)
    } else {
        (
            vec![PathBuf::from(DEFAULT_PREFS)],
            Some(Path::new(DEFAULT_PREFS_D)),
        )
    };

    let mut merged_text = String::new();
    for (_, text) in read_sources(&sources, prefs_d) {
        merged_text.push_str(&text);
        merged_text.push('\n');
    }
    let prefs = match Preferences::parse(&merged_text) {
        Ok(p) => p,
        Err(e) => return fail(format!("cannot parse preferences: {e}")),
    };

    match cmd {
        "list" => {
            if json {
                let items: Vec<String> = prefs
                    .rules()
                    .iter()
                    .map(|r| {
                        format!(
                            "{{\"package\":\"{}\",\"pin\":\"{}\",\"priority\":{}}}",
                            json_esc(&r.package),
                            json_esc(&r.pin),
                            r.priority
                        )
                    })
                    .collect();
                println!("{{\"rules\":[{}]}}", items.join(","));
            } else {
                for r in prefs.rules() {
                    println!(
                        "Package: {}\nPin: {}\nPin-Priority: {}\n",
                        r.package, r.pin, r.priority
                    );
                }
            }
        }
        "for" | "pin" => {
            let pkg = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            if cmd == "for" {
                let rules = prefs.for_package(pkg);
                if json {
                    let items: Vec<String> = rules
                        .iter()
                        .map(|r| {
                            format!(
                                "{{\"package\":\"{}\",\"pin\":\"{}\",\"priority\":{}}}",
                                json_esc(&r.package),
                                json_esc(&r.pin),
                                r.priority
                            )
                        })
                        .collect();
                    println!(
                        "{{\"package\":\"{}\",\"rules\":[{}]}}",
                        json_esc(pkg),
                        items.join(",")
                    );
                } else {
                    for r in rules {
                        println!("{} -> {} (priority {})", r.package, r.pin, r.priority);
                    }
                }
            } else {
                let prio = prefs.best_for(pkg).map(|r| r.priority).unwrap_or(500);
                if json {
                    println!("{{\"package\":\"{}\",\"priority\":{prio}}}", json_esc(pkg));
                } else {
                    println!("{prio}");
                }
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
