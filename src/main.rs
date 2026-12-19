// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! SigmaOS-apt-show-source — query a Debian `Sources` index.
//!
//! `apt-show-source [--file PATH|-] <command>`:
//!   names            list source package names
//!   show <name>      show one source package record
//!   bin <name>       find the source package for a binary name
//!
//! Input defaults to stdin when --file is omitted or `-`.

use std::io::Read;
use std::process::ExitCode;

use apt_show_source::SourcesIndex;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("apt-show-source: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: apt-show-source [--file PATH|-] <command>\n\
         \n\
         commands:\n\
         \x20 names            list source package names\n\
         \x20 show <name>      show a source package record\n\
         \x20 bin <name>       source package of a binary package";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn print_pkg(p: &apt_show_source::SourcePkg) {
    println!("Package: {}", p.package);
    println!("Version: {}", p.version);
    if !p.directory.is_empty() {
        println!("Directory: {}", p.directory);
    }
    if !p.maintainer.is_empty() {
        println!("Maintainer: {}", p.maintainer);
    }
    if !p.homepage.is_empty() {
        println!("Homepage: {}", p.homepage);
    }
    if !p.binaries.is_empty() {
        println!("Binaries: {}", p.binaries.join(" "));
    }
    for f in &p.files {
        println!(" {} {} {} {} {}", f.name, f.size, f.md5, f.sha1, f.sha256);
    }
    println!();
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let mut file: Option<String> = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--file" {
            i += 1;
            match args.get(i) {
                Some(p) => file = Some(p.clone()),
                None => usage(),
            }
        } else {
            rest.push(args[i].clone());
        }
        i += 1;
    }
    let (cmd, rest) = match rest.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => usage(),
    };

    let text = match file.as_deref() {
        Some(path) if path != "-" => match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => return fail(format!("cannot read {path}: {e}")),
        },
        _ => {
            let mut buf = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
                return fail(format!("cannot read stdin: {e}"));
            }
            buf
        }
    };
    let index = match SourcesIndex::parse(&text) {
        Ok(i) => i,
        Err(e) => return fail(e),
    };

    match cmd {
        "names" => {
            for n in index.names() {
                println!("{n}");
            }
        }
        "show" => {
            let name = match rest.first() {
                Some(n) => n,
                None => usage(),
            };
            let pkgs = index.get(name);
            if pkgs.is_empty() {
                return fail(format!("source package not found: {name}"));
            }
            for p in pkgs {
                print_pkg(p);
            }
        }
        "bin" => {
            let name = match rest.first() {
                Some(n) => n,
                None => usage(),
            };
            match index.source_of_binary(name) {
                Some(p) => print_pkg(p),
                None => return fail(format!("no source for binary package: {name}")),
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
