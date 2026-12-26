// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use std::process::Command;

#[test]
fn cli_help_and_pin_priority_from_file() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_apt-utils");
    let dir = std::env::temp_dir().join(format!(
        "sigmaos-apt-utils-it-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let prefs = dir.join("preferences");
    std::fs::write(
        &prefs,
        "Package: sigma-core\nPin: release a=trixie\nPin-Priority: 990\n",
    )
    .unwrap();

    // Act
    let help = Command::new(bin).arg("--help").output().expect("help");
    let pin = Command::new(bin)
        .args(["--file", prefs.to_str().unwrap(), "pin", "sigma-core"])
        .output()
        .expect("pin");
    let def = Command::new(bin)
        .args(["--no-defaults", "pin", "unlisted-pkg"])
        .output()
        .expect("default pin");

    // Assert
    assert!(help.status.success());
    assert!(
        pin.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&pin.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&pin.stdout).trim(), "990");
    assert_eq!(String::from_utf8_lossy(&def.stdout).trim(), "500");

    let idx = dir.join("Packages");
    std::fs::write(
        &idx,
        "Package: zlib1g\nVersion: 1:1.3\n\nPackage: apt\nVersion: 2.9\n",
    )
    .unwrap();
    let ver = Command::new(bin).arg("--version").output().unwrap();
    let json_pin = Command::new(bin)
        .args([
            "--file",
            prefs.to_str().unwrap(),
            "--json",
            "pin",
            "sigma-core",
        ])
        .output()
        .unwrap();
    let sorted = Command::new(bin)
        .args(["sortpkgs", idx.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("sigmaos-apt-utils"));
    assert!(json_pin.status.success());
    assert!(String::from_utf8_lossy(&json_pin.stdout).contains("\"priority\":990"));
    assert!(sorted.status.success());
    let sorted_txt = String::from_utf8_lossy(&sorted.stdout);
    assert!(sorted_txt.starts_with("Package: apt"));
    let _ = std::fs::remove_dir_all(&dir);
}
