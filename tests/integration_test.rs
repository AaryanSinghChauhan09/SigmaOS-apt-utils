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
    let _ = std::fs::remove_dir_all(&dir);
}
