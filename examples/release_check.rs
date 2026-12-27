//! Check a locally built monitor before starting a release matrix.
#![forbid(unsafe_code)]

use std::{env, path::Path, process::Command};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = env!("CARGO_PKG_NAME");

#[path = "../release/versions.rs"]
mod mapping;
use mapping::{Versions, versions};

fn candidate(tag: &str, recipe: &str, changes: &str) -> Result<Versions, &'static str> {
    if tag.strip_prefix('v').unwrap_or(tag) != VERSION {
        return Err("tag does not match Cargo.toml");
    }
    let mapped = versions(VERSION)?;
    for (field, value) in [
        ("PKG_NAME", NAME),
        ("PKG_VERSION", &mapped.recipe),
        ("PKG_RELEASE", "1"),
        ("PKG_LICENSE", env!("CARGO_PKG_LICENSE")),
    ] {
        let mut values = recipe.lines().filter_map(|line| {
            let (key, value) = line.split_once(":=")?;
            (key.trim() == field).then_some(value.trim())
        });
        if values.next() != Some(value) || values.next().is_some() {
            return Err("OpenWrt recipe does not match the candidate");
        }
    }
    if changes
        .lines()
        .find_map(|line| line.strip_prefix("## "))
        .and_then(|line| line.split_whitespace().next())
        != Some(VERSION)
    {
        return Err("first changelog entry does not match the candidate");
    }
    Ok(mapped)
}

fn check_binary(exe: &Path) -> Result<(), &'static str> {
    let result = Command::new(exe)
        .arg("--version")
        .output()
        .map_err(|_| "could not run the monitor")?;
    if !result.status.success() || !result.stderr.is_empty() || !matches_version(&result.stdout) {
        return Err("monitor --version failed or does not match Cargo.toml");
    }
    Ok(())
}

fn matches_version(stdout: &[u8]) -> bool {
    stdout == format!("{NAME} {VERSION}\n").as_bytes()
}

const RECIPE: &str = include_str!("../openwrt/v2rayorbit/Makefile");
const CHANGES: &str = include_str!("../CHANGELOG.md");

fn main() -> Result<(), &'static str> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (exe, tag) = match args.as_slice() {
        [exe] => (exe, VERSION),
        [exe, tag] => (exe, tag.as_str()),
        _ => return Err("usage: release_check MONITOR [TAG]"),
    };
    let mapped = candidate(tag, RECIPE, CHANGES)?;
    check_binary(Path::new(exe))?;
    println!("{NAME} {VERSION}  IPK {}  APK {}", mapped.ipk, mapped.apk);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_stale_or_ambiguous_binary_output() {
        let valid = format!("{NAME} {VERSION}\n");
        assert!(matches_version(valid.as_bytes()));
        for invalid in [
            String::new(),
            format!("other {VERSION}\n"),
            format!("{NAME} {VERSION}0\n"),
            valid.repeat(2),
        ] {
            assert!(!matches_version(invalid.as_bytes()));
        }
    }

    #[test]
    fn package_versions_match_release_fixtures() {
        for (input, ipk, apk) in [
            ("2.0.0", "2.0.0-1", "2.0.0-r1"),
            ("0.1.0-alpha.2", "0.1.0~alpha2-1", "0.1.0_alpha2-r1"),
            ("1.2.3-beta.10", "1.2.3~beta10-1", "1.2.3_beta10-r1"),
            ("2.0.0-rc.3", "2.0.0~rc3-1", "2.0.0_rc3-r1"),
        ] {
            let mapped = versions(input).unwrap();
            assert_eq!(mapped.ipk, ipk);
            assert_eq!(mapped.apk, apk);
        }
        for bad in [
            "latest",
            "1.0",
            "1.2.3-rc",
            "1.2.3-beta.01",
            "1.2.3+build",
            "1.2.3-dev.1",
        ] {
            assert!(versions(bad).is_err());
        }
    }

    #[test]
    fn require_exact_tag_and_current_metadata() {
        for tag in [VERSION.to_owned(), format!("v{VERSION}")] {
            candidate(&tag, RECIPE, CHANGES).unwrap();
        }
        for tag in ["", "v", &format!("vv{VERSION}"), &format!("{VERSION}0")] {
            assert!(candidate(tag, RECIPE, CHANGES).is_err());
        }
        for bad in [
            RECIPE.replace("PKG_VERSION:=", "PKG_VERSION:=9"),
            RECIPE.replace("PKG_RELEASE:=1", "PKG_RELEASE:=2"),
            format!("{RECIPE}\nPKG_NAME:=other"),
        ] {
            assert!(candidate(VERSION, &bad, CHANGES).is_err());
        }
        assert!(candidate(VERSION, RECIPE, "## 9.9.9").is_err());
    }
}
