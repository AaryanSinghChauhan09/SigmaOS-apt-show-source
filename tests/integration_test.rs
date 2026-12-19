// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use apt_show_source::SourcesIndex;
use std::process::Command;

#[test]
fn sources_index_parses_stanza_and_resolves_binary() {
    // Arrange
    let sample = "\
Package: sigma-tool
Binary: sigma-tool, sigma-tool-cli
Version: 1.0-1
Section: utils
";

    // Act
    let idx = SourcesIndex::parse(sample).expect("parse Sources");

    // Assert
    assert_eq!(idx.names().len(), 1);
    assert!(!idx.get("sigma-tool").is_empty());
}

#[test]
fn cli_help_and_missing_command_exit_codes() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_apt-show-source");

    // Act
    let help = Command::new(bin).arg("--help").output().expect("help");
    let no_args = Command::new(bin).output().expect("no args");

    // Assert
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("names"));
    assert_eq!(no_args.status.code(), Some(2));
}
