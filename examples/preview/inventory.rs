use super::{LOCAL, Result, VERSION, sha};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn run(source: &Path, tool: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(tool).current_dir(source).args(args).output()?;
    if !output.status.success() {
        return Err(format!("{tool} failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[derive(Serialize)]
struct Crate {
    name: String,
    version: String,
    license: String,
    targets: BTreeSet<String>,
    #[serde(skip)]
    root: PathBuf,
}

fn notices(packages: &BTreeMap<String, Crate>) -> Result<String> {
    let mut text = String::from(
        "Cargo dependency notices, including build and test dependencies. See RUST-LIBRARY.html for the Rust standard library.\n",
    );
    for package in packages.values() {
        let Crate {
            name,
            version,
            license,
            root,
            ..
        } = package;
        text.push_str(&format!("\n===== {name} {version} ({license}) =====\n"));
        let mut files = Vec::new();
        for item in fs::read_dir(root)? {
            let item = item?;
            let file = item.file_name().to_string_lossy().to_ascii_uppercase();
            if item.file_type()?.is_file()
                && ["LICENSE", "LICENCE", "COPYING", "NOTICE"]
                    .iter()
                    .any(|prefix| file.starts_with(prefix))
            {
                files.push(item.path());
            }
        }
        // The codec shares tonic's MIT license and authors but omits the text in its crate.
        if files.is_empty() && name == "tonic-prost" && license == "MIT" {
            let tonic = packages
                .values()
                .find(|p| p.name == "tonic" && p.version == *version && p.license == "MIT")
                .ok_or("missing matching tonic license")?;
            files.push(tonic.root.join("LICENSE"));
        }
        if files.is_empty() {
            return Err(format!("missing license text for {name} {version}").into());
        }
        files.sort();
        for file in files {
            text.push_str(&fs::read_to_string(file)?);
            text.push('\n');
        }
    }
    Ok(text)
}

pub fn prepare(dir: &Path, source: &Path) -> Result<()> {
    collect(
        dir,
        source,
        LOCAL.iter().map(|t| t.1).chain(["x86_64-pc-windows-gnu"]),
    )
}

fn matrix(text: &str) -> Result<BTreeMap<String, String>> {
    let rows: BTreeMap<String, String> = serde_json::from_str(text)?;
    let unique: BTreeSet<_> = rows.values().collect();
    let windows = ["i686", "x86_64", "aarch64"];
    if rows.len() != 19
        || unique.len() != 19
        || rows.values().filter(|v| v.contains("-linux-")).count() != 16
        || windows
            .iter()
            .any(|arch| !unique.contains(&format!("{arch}-pc-windows-msvc")))
    {
        return Err("incomplete or duplicate hosted targets".into());
    }
    Ok(rows)
}

pub fn hosted(dir: &Path, source: &Path, targets: &Path) -> Result<()> {
    let rows = matrix(&fs::read_to_string(targets)?)?;
    fs::create_dir(dir)?;
    collect(dir, source, rows.values().map(String::as_str))?;
    fs::write(
        dir.join("TARGETS.json"),
        serde_json::to_string_pretty(&rows)? + "\n",
    )?;
    Ok(())
}

fn collect<'a>(dir: &Path, source: &Path, targets: impl Iterator<Item = &'a str>) -> Result<()> {
    if !run(source, "git", &["status", "--porcelain"])?.is_empty() {
        return Err("prepare from a clean checkout".into());
    }
    let commit = run(source, "git", &["rev-parse", "HEAD"])?;
    let mut packages = BTreeMap::new();
    for target in targets {
        let data: Value = serde_json::from_str(&run(
            source,
            "cargo",
            &[
                "metadata",
                "--locked",
                "--offline",
                "--format-version",
                "1",
                "--filter-platform",
                target,
            ],
        )?)?;
        let mut matched = false;
        for pkg in data["packages"]
            .as_array()
            .ok_or("missing dependency list")?
        {
            if pkg["source"].is_null() {
                if pkg["name"] != "v2rayorbit" || pkg["version"] != VERSION {
                    return Err("unexpected local package".into());
                }
                matched = true;
                continue;
            }
            let root = Path::new(pkg["manifest_path"].as_str().ok_or("missing manifest")?)
                .parent()
                .ok_or("missing crate directory")?;
            let entry = packages
                .entry(pkg["id"].as_str().ok_or("no crate id")?.to_owned())
                .or_insert(Crate {
                    name: pkg["name"].as_str().ok_or("no crate name")?.to_owned(),
                    version: pkg["version"].as_str().ok_or("no version")?.to_owned(),
                    license: pkg["license"].as_str().ok_or("no license")?.to_owned(),
                    targets: BTreeSet::new(),
                    root: root.to_owned(),
                });
            entry.targets.insert(target.to_owned());
        }
        if !matched {
            return Err("missing monitor".into());
        }
    }
    let inventory = json!({
        "commit":commit, "version":VERSION,
        "rustc":run(source,"rustc",&["-V"])?,
        "cargo":run(source,"cargo",&["-V"])?,
        "lockfile_sha256":sha(&fs::read(source.join("Cargo.lock"))?),
        "scope":"Cargo resolution per target including build and test dependencies. See Cargo.lock for registry checksums.",
        "openwrt_runtime":["xray-core","rpcd","jsonfilter"],
        "packages":packages.values().collect::<Vec<_>>(),
    });
    let sysroot = PathBuf::from(run(source, "rustc", &["--print", "sysroot"])?);
    fs::copy(
        sysroot.join("share/doc/rust/COPYRIGHT-library.html"),
        dir.join("RUST-LIBRARY.html"),
    )?;
    fs::copy(source.join("LICENSE"), dir.join("LICENSE"))?;
    fs::write(dir.join("THIRD-PARTY-NOTICES.txt"), notices(&packages)?)?;
    fs::write(
        dir.join("DEPENDENCIES.json"),
        serde_json::to_string_pretty(&inventory)? + "\n",
    )?;
    println!("{} crates from {commit}", packages.len());
    Ok(())
}

#[test]
fn require_all_distinct_platforms() {
    let mut rows: BTreeMap<_, _> = (0..16)
        .map(|i| (i.to_string(), format!("cpu{i}-linux-musl")))
        .collect();
    for arch in ["i686", "x86_64", "aarch64"] {
        rows.insert(arch.into(), format!("{arch}-pc-windows-msvc"));
    }
    let check = |r: &BTreeMap<String, String>| matrix(&serde_json::to_string(r).unwrap());
    assert!(check(&rows).is_ok());
    rows.insert("1".into(), rows["0"].clone());
    assert!(check(&rows).is_err());
    rows.remove("1");
    assert!(check(&rows).is_err());
}
