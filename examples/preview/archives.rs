//! Inspect locally generated archives without running or extracting their entries.
use super::{LOCAL, Names, Result, VERSION, mapping, unique};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

fn tar() -> Command {
    Command::new(if cfg!(windows) { "tar" } else { "bsdtar" })
}

fn members(path: &Path, inner: Option<&str>, file: Option<&str>) -> Result<Vec<u8>> {
    let mut cmd = tar();
    cmd.arg(if file.is_some() { "-xOf" } else { "-tf" });
    let mut pipe = None;
    if let Some(inner) = inner {
        let mut outer = tar()
            .arg("-xOf")
            .arg(path)
            .arg(inner)
            .stdout(Stdio::piped())
            .spawn()?;
        cmd.arg("-")
            .stdin(outer.stdout.take().ok_or("missing tar stream")?);
        pipe = Some(outer);
    } else {
        cmd.arg(path);
    }
    if let Some(name) = file {
        cmd.arg(name);
    }
    let output = cmd.output()?;
    if let Some(mut outer) = pipe
        && !outer.wait()?.success()
    {
        return Err("invalid IPK".into());
    }
    if !output.status.success() {
        return Err(format!("cannot inspect {}", path.display()).into());
    }
    Ok(output.stdout)
}

fn exact(list: &[u8], allowed: &[&str]) -> Result<()> {
    let mut names = Names::new();
    for line in std::str::from_utf8(list)?.lines() {
        unique(&mut names, line.to_owned())?;
    }
    if names != allowed.iter().map(|s| s.to_string()).collect() {
        return Err("unexpected or missing archive members".into());
    }
    Ok(())
}

pub fn inspect(dir: &Path, source: &Path, bin: &Path) -> Result<()> {
    let prefix = format!("V2RayOrbit-{VERSION}");
    // Git uses the commit timestamp for archive entries. Match the complete source object.
    let archive = Command::new("git")
        .current_dir(source)
        .args([
            "archive",
            "--format=tar.gz",
            &format!("--prefix={prefix}/"),
            "HEAD",
        ])
        .output()?;
    if !archive.status.success()
        || archive.stdout != fs::read(dir.join(format!("{prefix}-source.tar.gz")))?
    {
        return Err("source archive differs from clean HEAD".into());
    }
    let zip = dir.join(format!("{prefix}-windows-x64.zip"));
    let files = [
        "v2rayorbit.exe",
        "examples/monitor.json",
        "LICENSE",
        "README.md",
        "SECURITY.md",
        "docs/openwrt.md",
        "docs/releases.md",
        "docs/verification.md",
    ];
    exact(&members(&zip, None, None)?, &files)?;
    for file in files {
        let expected = if file == "v2rayorbit.exe" {
            bin.join("windows-x64.exe")
        } else {
            source.join(file)
        };
        if members(&zip, None, Some(file))? != fs::read(expected)? {
            return Err(format!("Windows ZIP mismatch for {file}").into());
        }
    }
    let mut config: serde_json::Value =
        serde_json::from_slice(&fs::read(source.join("examples/monitor.json"))?)?;
    config["wan_file"] = "/var/run/v2rayorbit/wan".into();
    let version = mapping::versions(VERSION)?.ipk;
    for (arch, _, _) in LOCAL {
        let path = dir.join(format!(
            "v2rayorbit_{}_{arch}.ipk",
            version.replace('~', "-")
        ));
        let ctl = Some("./control.tar.gz");
        let data = Some("./data.tar.gz");
        exact(
            &members(&path, None, None)?,
            &["./debian-binary", "./control.tar.gz", "./data.tar.gz"],
        )?;
        exact(
            &members(&path, ctl, None)?,
            &[
                "./control",
                "./conffiles",
                "./postinst",
                "./postinst-pkg",
                "./prerm",
                "./postrm",
            ],
        )?;
        let control = String::from_utf8(members(&path, ctl, Some("./control"))?)?;
        for line in [
            format!("Version: {version}"),
            format!("Architecture: {arch}"),
            "Depends: xray-core, rpcd, jsonfilter".into(),
            "Package: v2rayorbit".into(),
        ] {
            if !control.lines().any(|s| s == line) {
                return Err("invalid IPK metadata".into());
            }
        }
        let hooks = source.join("openwrt/v2rayorbit/files");
        let payload = [
            ("./usr/bin/v2rayorbit", bin.join(arch)),
            ("./etc/init.d/v2rayorbit", hooks.join("init")),
            ("./etc/config/v2rayorbit", hooks.join("config")),
            ("./etc/hotplug.d/iface/96-v2rayorbit", hooks.join("iface")),
            ("./usr/libexec/rpcd/v2rayorbit", hooks.join("rpc")),
        ];
        let mut expected = vec![
            "./etc/",
            "./etc/config/",
            "./etc/init.d/",
            "./etc/hotplug.d/",
            "./etc/hotplug.d/iface/",
            "./usr/",
            "./usr/bin/",
            "./usr/libexec/",
            "./usr/libexec/rpcd/",
            "./etc/v2rayorbit.json",
        ];
        expected.extend(payload.iter().map(|p| p.0));
        exact(&members(&path, data, None)?, &expected)?;
        for (file, expected) in payload {
            if members(&path, data, Some(file))? != fs::read(expected)? {
                return Err(format!("IPK mismatch for {file}").into());
            }
        }
        let actual: serde_json::Value =
            serde_json::from_slice(&members(&path, data, Some("./etc/v2rayorbit.json"))?)?;
        if actual != config {
            return Err("unexpected packaged configuration".into());
        }
    }
    Ok(())
}

#[test]
fn rejects_hidden_files_and_duplicate_members() {
    for bad in [
        "monitor\nprivate.key\n",
        "monitor\nconfig.local.json\n",
        "monitor\nmonitor\n",
        "../monitor\n",
    ] {
        assert!(exact(bad.as_bytes(), &["monitor"]).is_err());
    }
}
