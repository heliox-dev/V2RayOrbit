//! Offline release checks. Lab output and the full release have distinct allowlists.
#![forbid(unsafe_code)]

mod archives;
mod inventory;
#[path = "../../release/versions.rs"]
mod mapping;

use ring::digest::{SHA256, digest};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Names = BTreeSet<String>;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FEEDS: &str = include_str!("../../release/feeds.json");
const SUMS: &str = "SHA256SUMS.txt";
const LOCAL: [(&str, &str, &str); 3] = [
    ("x86_64", "x86_64-unknown-linux-musl", "x86-64"),
    (
        "aarch64_generic",
        "aarch64-unknown-linux-musl",
        "ARMv8-A, AArch64",
    ),
    (
        "arm_cortex-a15_neon-vfpv4",
        "armv7-unknown-linux-musleabihf",
        "ARMv7-A Cortex-A15, NEON, VFPv4, hard float",
    ),
];

fn sha(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn unique(names: &mut Names, name: String) -> Result<()> {
    if !names.insert(name.clone()) {
        return Err(format!("duplicate asset {name}").into());
    }
    Ok(())
}

fn plan(lab: bool) -> Result<(Names, String)> {
    // Review changes to the complete set of branch/CPU pairs before updating this pin.
    if sha(FEEDS.as_bytes()) != "5d8a3ce3fcec82648379ea318a3b14045836e3652af726add4391f3224b6892e" {
        return Err("unreviewed OpenWrt feed snapshot".into());
    }
    let feeds: BTreeMap<String, (String, Vec<String>)> = serde_json::from_str(FEEDS)?;
    let versions = mapping::versions(VERSION)?;
    let mut names = Names::new();
    let mut rows = String::new();
    let mut built = BTreeSet::new();
    for (branch, (format, arches)) in feeds {
        if lab && !matches!(branch.as_str(), "24.10" | "25.12") {
            continue;
        }
        let mut seen = BTreeSet::new();
        for arch in arches {
            if !seen.insert(arch.clone()) {
                return Err("duplicate feed target".into());
            }
            if lab && !LOCAL.iter().any(|(a, _, _)| *a == arch) {
                continue;
            }
            let file = if matches!(arch.as_str(), "arc_arc700" | "arc_archs") {
                "Unavailable (no Rust Linux target for ARC)".to_owned()
            } else {
                let file = match format.as_str() {
                    "ipk" => format!("v2rayorbit_{}_{arch}.ipk", versions.ipk.replace('~', "-")),
                    "apk" => format!("v2rayorbit-{arch}-{}.apk", versions.apk),
                    _ => return Err("unknown package format".into()),
                };
                // Multiple branches may reuse exactly the same architecture and format.
                if built.insert((format.clone(), arch.clone())) {
                    unique(&mut names, file.clone())?
                }
                file
            };
            rows.push_str(&format!("| {branch} | {arch} | {file} |\n"));
        }
    }
    if built.len() != if lab { 6 } else { 86 } {
        return Err("missing or unmapped package targets".into());
    }
    for arch in ["x64", "x86", "arm64"] {
        if !lab || arch == "x64" {
            unique(
                &mut names,
                format!("V2RayOrbit-{VERSION}-windows-{arch}.zip"),
            )?;
        }
    }
    unique(&mut names, "OpenWrt.md".into())?;
    if lab {
        unique(&mut names, format!("V2RayOrbit-{VERSION}-source.tar.gz"))?;
        for name in [
            "LICENSE",
            "DEPENDENCIES.json",
            "THIRD-PARTY-NOTICES.txt",
            "RELEASE.md",
            "feeds.json",
            "RUST-LIBRARY.html",
        ] {
            unique(&mut names, name.into())?;
        }
    }
    Ok((names, rows))
}

fn checks(dir: &Path, lab: bool, sealed: bool) -> Result<String> {
    let (mut expected, rows) = plan(lab)?;
    let mut found = Names::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() || entry.metadata()?.len() == 0 {
            return Err("unexpected directory, link or empty file".into());
        }
        unique(
            &mut found,
            entry
                .file_name()
                .into_string()
                .map_err(|_| "invalid filename")?,
        )?;
    }
    if sealed {
        expected.insert(SUMS.into());
    }
    if let Some(name) = expected.difference(&found).next() {
        return Err(format!("missing {name}").into());
    }
    if let Some(name) = found.difference(&expected).next() {
        return Err(format!("unexpected {name}").into());
    }
    let table = fs::read_to_string(dir.join("OpenWrt.md"))?;
    let actual = table
        .split_once("|---|---|---|\n")
        .ok_or("missing target table")?
        .1;
    if actual != rows {
        return Err("unmapped target or incorrect asset table".into());
    }
    if lab && fs::read(dir.join("feeds.json"))? != FEEDS.as_bytes() {
        return Err("wrong feed snapshot".into());
    }
    expected.remove(SUMS);
    let mut sums = String::new();
    for name in expected {
        let hash = sha(&fs::read(dir.join(&name))?);
        sums.push_str(&format!("{hash}  {name}\n"));
    }
    Ok(sums)
}

fn verify(dir: &Path, lab: bool) -> Result<()> {
    // Canonical sorted lines bind each digest to one safe, independently derived name.
    let actual = checks(dir, lab, true)?;
    if fs::read(dir.join(SUMS))? != actual.as_bytes() {
        return Err("checksum mismatch or noncanonical manifest".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    const USAGE: &str = "usage: preview inventory-full DIR CLEAN_SOURCE TARGETS_JSON | prepare-lab DIR CLEAN_SOURCE BIN | seal-lab DIR | verify-lab DIR | verify-full DIR";
    match args.as_slice() {
        [cmd, output, source, targets] if cmd == "inventory-full" => {
            inventory::hosted(Path::new(output), Path::new(source), Path::new(targets))?;
        }
        [cmd, output, source, bin] if cmd == "prepare-lab" => {
            let dir = Path::new(output);
            if dir.join(SUMS).exists() {
                return Err("already sealed".into());
            }
            archives::inspect(dir, Path::new(source), Path::new(bin))?;
            inventory::prepare(dir, Path::new(source))?;
            let (_, rows) = plan(true)?;
            fs::write(dir.join("feeds.json"), FEEDS)?;
            let mut table = String::from(
                "# OpenWrt lab packages\n\nUnsigned. Match the exact architecture on the tested guest release. See RELEASE.md for limits.\n\n",
            );
            for (arch, _, cpu) in LOCAL {
                table.push_str(&format!("- `{arch}` requires {cpu}.\n"));
            }
            table.push_str("\n| Branch | Architecture | File |\n|---|---|---|\n");
            table.push_str(&rows);
            fs::write(dir.join("OpenWrt.md"), table)?;
        }
        [cmd, output] if cmd == "seal-lab" => {
            let dir = Path::new(output);
            let sums = checks(dir, true, false)?;
            fs::write(dir.join(SUMS), sums)?;
            verify(dir, true)?;
        }
        [cmd, output] if cmd == "verify-lab" || cmd == "verify-full" => {
            verify(Path::new(output), cmd == "verify-lab")?;
        }
        _ => return Err(USAGE.into()),
    }
    println!("{} passed", args[0]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_and_lab_are_distinct() {
        assert_eq!(plan(false).unwrap().0.len(), 90);
        assert_eq!(plan(true).unwrap().0.len(), 15);
        let mut names = Names::new();
        unique(&mut names, "duplicate.apk".into()).unwrap();
        assert!(unique(&mut names, "duplicate.apk".into()).is_err());
    }

    #[test]
    fn reject_invalid_previews() -> Result<()> {
        let root = env::temp_dir().join(format!("preview-{}", std::process::id()));
        fs::create_dir(&root)?;
        for lab in [true, false] {
            let dir = root.join(if lab { "lab" } else { "full" });
            fs::create_dir(&dir)?;
            let (names, rows) = plan(lab)?;
            for name in &names {
                fs::write(dir.join(name), "fixture")?;
            }
            if lab {
                fs::write(dir.join("feeds.json"), FEEDS)?;
            }
            let table = dir.join("OpenWrt.md");
            let good = format!("|---|---|---|\n{rows}");
            fs::write(&table, &good)?;
            let manifest = checks(&dir, lab, false)?;
            let sums = dir.join(SUMS);
            fs::write(&sums, &manifest)?;
            verify(&dir, lab)?;
            assert!(verify(&dir, !lab).is_err());
            fs::write(&sums, manifest.repeat(2))?;
            assert!(verify(&dir, lab).is_err());
            fs::write(&sums, manifest)?;
            let pkg = dir.join(names.iter().find(|n| n.ends_with(".ipk")).unwrap());
            fs::write(&pkg, "tampered")?;
            assert!(
                verify(&dir, lab)
                    .unwrap_err()
                    .to_string()
                    .contains("checksum")
            );
            fs::remove_file(&pkg)?;
            assert!(
                verify(&dir, lab)
                    .unwrap_err()
                    .to_string()
                    .contains("missing")
            );
            fs::write(&pkg, "fixture")?;
            for name in ["private.key", "config.local.json", "extra.ipk"] {
                fs::write(dir.join(name), "fixture")?;
                assert!(
                    verify(&dir, lab)
                        .unwrap_err()
                        .to_string()
                        .contains("unexpected")
                );
                fs::remove_file(dir.join(name))?;
            }
            fs::write(&table, good.replace("x86_64", "unknown"))?;
            assert!(
                verify(&dir, lab)
                    .unwrap_err()
                    .to_string()
                    .contains("unmapped")
            );
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
