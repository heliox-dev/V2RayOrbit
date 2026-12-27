//! Prepare a fresh OpenWrt SDK package directory on the build host.
use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

fn architecture(data: &[u8]) -> io::Result<&'static str> {
    let bad = || io::Error::new(ErrorKind::InvalidData, "invalid or unsupported Linux ELF");
    if data.len() < 64 || &data[..4] != b"\x7fELF" || data[5] != 1 {
        return Err(bad());
    }
    let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let arch = match (word(18), data[4]) {
        (183, 2) => "aarch64",
        (62, 2) => "x86_64",
        // Require EABI5. The recipe matches the float ABI with the SDK.
        (40, 1) if data[39] == 5 => match data[37] & 6 {
            4 => "arm-hard",
            2 => "arm-soft",
            _ => return Err(bad()),
        },
        _ => return Err(bad()),
    };
    let (offset, index, min_size) = if data[4] == 2 {
        (u64::from_le_bytes(data[32..40].try_into().unwrap()), 54, 56)
    } else {
        (
            u32::from_le_bytes(data[28..32].try_into().unwrap()) as u64,
            42,
            32,
        )
    };
    let start = usize::try_from(offset).map_err(|_| bad())?;
    let size = usize::from(word(index));
    let count = usize::from(word(index + 2));
    if count == 0 || size < min_size || start < index + 4 {
        return Err(bad());
    }
    let end = start.checked_add(size * count).ok_or_else(bad)?;
    let table = data.get(start..end).ok_or_else(bad)?;
    if table
        .chunks_exact(size)
        .any(|p| p[..4] == 3u32.to_le_bytes())
    {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "ELF has a dynamic interpreter",
        ));
    }
    Ok(arch)
}

fn stage(binary: &Path, dest: &Path) -> io::Result<()> {
    let bytes = fs::read(binary)?;
    let arch = architecture(&bytes)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("openwrt/v2rayorbit");
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(dest)?;
    fs::create_dir(dest.join("files"))?;
    for name in [
        "Makefile",
        "files/config",
        "files/init",
        "files/rpc",
        "files/iface",
    ] {
        fs::copy(root.join(name), dest.join(name))?;
    }
    let dir = dest.join("stage");
    fs::create_dir_all(dir.join(arch))?;
    fs::write(dir.join(arch).join("v2rayorbit"), bytes)?;
    let mut config: serde_json::Value = serde_json::from_str(include_str!("monitor.json"))?;
    config["wan_file"] = "/var/run/v2rayorbit/wan".into();
    fs::write(
        dir.join("monitor.json"),
        serde_json::to_string_pretty(&config)? + "\n",
    )?;
    println!("Staged {arch} at {}", dest.display());
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [binary, dest] = args.as_slice() else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "usage: stage BINARY NEW_PACKAGE_DIR",
        ));
    };
    stage(binary, dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header(machine: u16, class: u8) -> Vec<u8> {
        let mut bytes = vec![0; 128];
        bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
        bytes[4] = class;
        bytes[18..20].copy_from_slice(&machine.to_le_bytes());
        if class == 2 {
            bytes[32] = 64;
            bytes[54] = 56;
            bytes[56] = 1;
        } else {
            bytes[36..40].copy_from_slice(&0x0500_0400u32.to_le_bytes());
            bytes[28] = 64;
            bytes[42] = 32;
            bytes[44] = 1;
        }
        bytes[64] = 1;
        bytes
    }
    #[test]
    fn supported_machines() {
        for (m, c, arch) in [(183, 2, "aarch64"), (40, 1, "arm-hard"), (62, 2, "x86_64")] {
            assert_eq!(architecture(&header(m, c)).unwrap(), arch);
        }
    }
    #[test]
    fn arm_float_abi() {
        let mut bytes = header(40, 1);
        bytes[37] = 2;
        assert_eq!(architecture(&bytes).unwrap(), "arm-soft");
        for (flags, version) in [(0, 5), (6, 5), (4, 4)] {
            (bytes[37], bytes[39]) = (flags, version);
            assert!(architecture(&bytes).is_err());
        }
    }
    #[test]
    fn recipe_version_matches_cargo() {
        let version = match env!("CARGO_PKG_VERSION").split_once('-') {
            Some((base, pre)) => {
                format!("{base}$(if $(CONFIG_USE_APK),_,~){}", pre.replace('.', ""))
            }
            None => env!("CARGO_PKG_VERSION").to_owned(),
        };
        let recipe = include_str!("../openwrt/v2rayorbit/Makefile");
        assert!(recipe.contains(&format!("\nPKG_VERSION:={version}\n")));
    }
    #[test]
    fn reject_bad_inputs() {
        let mut dynamic = header(62, 2);
        dynamic[64] = 3;
        let mut overflow = header(183, 2);
        overflow[32..40].fill(255);
        let mut wrong_endian = header(40, 1);
        wrong_endian[5] = 2;
        for data in [
            b"MZ".to_vec(),
            header(183, 2)[..70].to_vec(),
            header(183, 1),
            dynamic,
            header(8, 2),
            overflow,
            wrong_endian,
        ] {
            assert!(architecture(&data).is_err());
        }
    }
    #[test]
    fn disabled_and_never_overwrite() -> io::Result<()> {
        let dir = env::temp_dir().join(format!("orbit-stage-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let exe = dir.join("monitor");
        let pkg = dir.join("sdk/package/v2rayorbit");
        fs::write(&exe, header(183, 2))?;
        stage(&exe, &pkg)?;
        assert!(fs::read_to_string(pkg.join("files/config"))?.contains("option enabled '0'"));
        assert_eq!(
            fs::read(pkg.join("stage/aarch64/v2rayorbit"))?,
            fs::read(&exe)?
        );
        let cfg: serde_json::Value =
            serde_json::from_slice(&fs::read(pkg.join("stage/monitor.json"))?)?;
        assert_eq!(cfg["wan_file"], "/var/run/v2rayorbit/wan");
        assert_eq!(
            stage(&exe, &pkg).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        fs::remove_dir_all(dir)
    }
}
