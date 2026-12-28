//! One encrypted transaction includes both generations. The lock is never renamed.
use super::{Auth, Catalog, LIMIT, Node, Result, parse, validate};
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, IsTerminal, Read, Write},
    num::NonZeroU32,
    path::Path,
};

const MAGIC: &[u8; 4] = b"V2N1";
const HEADER: usize = 4 + 16 + 12;
const MAX: u64 = LIMIT * 2 + 1024;
const INVALID: &str = "cannot unlock catalog";
const IO: &str = "private storage unavailable";
const USAGE: &str = "store DIR init | add | edit ID | select ID | delete ID [REPLACEMENT] | list | test XRAY | rollback | purge";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    current: Catalog,
    previous: Option<Catalog>,
}

fn key(password: &[u8], salt: &[u8]) -> Result<aead::LessSafeKey> {
    let mut bytes = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600_000).unwrap(),
        salt,
        password,
        &mut bytes,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes).map_err(|_| INVALID)?;
    bytes.fill(0);
    Ok(aead::LessSafeKey::new(key))
}

fn seal(state: &State, password: &[u8]) -> Result<Vec<u8>> {
    let mut header = [0; HEADER];
    header[..4].copy_from_slice(MAGIC);
    SystemRandom::new()
        .fill(&mut header[4..])
        .map_err(|_| "randomness unavailable")?;
    let nonce = aead::Nonce::try_assume_unique_for_key(&header[20..]).map_err(|_| INVALID)?;
    let mut data = serde_json::to_vec(state).map_err(|_| IO)?;
    key(password, &header[4..20])?
        .seal_in_place_append_tag(nonce, aead::Aad::from(header), &mut data)
        .map_err(|_| IO)?;
    if data.len() + HEADER > MAX as usize {
        return Err("catalog too large");
    }
    Ok([&header[..], &data].concat())
}

fn unlock(data: &mut [u8], password: &[u8]) -> Result<State> {
    if data.len() < HEADER + 16 || !data.starts_with(MAGIC) {
        return Err(INVALID);
    }
    let (header, body) = data.split_at_mut(HEADER);
    let nonce = aead::Nonce::try_assume_unique_for_key(&header[20..]).map_err(|_| INVALID)?;
    let plain = key(password, &header[4..20])?
        .open_in_place(nonce, aead::Aad::from(&header[..]), body)
        .map_err(|_| INVALID)?;
    let state: State = serde_json::from_slice(plain).map_err(|_| INVALID)?;
    validate(&state.current)?;
    if let Some(old) = &state.previous {
        validate(old)?;
    }
    Ok(state)
}

// The parent must be controlled by the administrator. Never follow a final symlink.
fn private(path: &Path, dir: bool) -> Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        _ => return Err(IO),
    };
    if (dir && !meta.is_dir()) || (!dir && !meta.is_file()) {
        return Err(IO);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 || (!dir && meta.nlink() != 1) {
            return Err(IO);
        }
        #[cfg(target_os = "linux")]
        if meta.uid() != fs::metadata("/proc/self").map_err(|_| IO)?.uid() {
            return Err(IO);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(IO);
        }
    }
    Ok(true)
}

fn create(path: &Path) -> Result<File> {
    let mut opts = OpenOptions::new();
    opts.create_new(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|_| IO)
}

fn lock(dir: &Path) -> Result<File> {
    if !private(dir, true)? {
        return Err("create a private directory first");
    }
    let path = dir.join("nodes.lock");
    let file = if private(&path, false)? {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|_| IO)?
    } else {
        create(&path)?
    };
    file.try_lock().map_err(|_| "catalog busy")?;
    Ok(file)
}

fn save(dir: &Path, data: &[u8]) -> Result<()> {
    let tmp = dir.join("nodes.vault.tmp");
    // A previous process may have stopped before its atomic rename.
    if private(&tmp, false)? {
        fs::remove_file(&tmp).map_err(|_| IO)?;
    }
    let mut f = create(&tmp)?;
    let result = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    if result
        .and_then(|_| fs::rename(&tmp, dir.join("nodes.vault")))
        .is_err()
    {
        let _ = fs::remove_file(tmp);
        return Err("save failed");
    }
    #[cfg(unix)]
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|_| "saved but directory sync failed")?;
    Ok(())
}

fn modify(state: &mut State, args: &[&str], body: &[u8]) -> Result<()> {
    let mut next = state.current.clone();
    let index = |id: &str| {
        state
            .current
            .nodes
            .iter()
            .position(|n| n.id == id)
            .ok_or("node missing")
    };
    match args {
        ["add"] | ["edit", _] => {
            let node: Node = serde_json::from_slice(body).map_err(|_| "invalid node format")?;
            if args.len() == 1 {
                next.nodes.push(node)
            } else {
                let i = index(args[1])?;
                if next.selected == args[1] {
                    next.selected = node.id.clone();
                }
                next.nodes[i] = node;
            }
        }
        ["select", id] => {
            index(id)?;
            next.selected = id.to_string();
        }
        ["delete", id] | ["delete", id, _] => {
            let i = index(id)?;
            if next.selected == *id {
                let replacement = args.get(2).ok_or("replacement required")?;
                next.selected = replacement.to_string();
            } else if args.len() != 2 {
                return Err("unexpected replacement");
            }
            next.nodes.remove(i);
        }
        ["rollback"] | ["purge"] => {
            let previous = state.previous.take().ok_or("no previous version")?;
            if args[0] == "rollback" {
                state.current = previous;
            }
            return Ok(());
        }
        _ => return Err(USAGE),
    }
    validate(&next)?;
    if serde_json::to_vec(&next).map_err(|_| IO)?.len() > LIMIT as usize {
        return Err("catalog too large");
    }
    state.previous = Some(std::mem::replace(&mut state.current, next));
    Ok(())
}

fn transact(dir: &Path, args: &[&str], input: &[u8]) -> Result<()> {
    let (password, body) = split_input(input)?;
    if !matches!(args, ["init"] | ["add"] | ["edit", _])
        && !body.iter().all(u8::is_ascii_whitespace)
    {
        return Err("unexpected input");
    }
    let _guard = lock(dir)?;
    let path = dir.join("nodes.vault");
    let exists = private(&path, false)?;
    let state = if args == ["init"] {
        if exists {
            return Err("already initialized");
        }
        State {
            current: parse(body)?,
            previous: None,
        }
    } else {
        if !exists {
            return Err("catalog missing");
        }
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|_| IO)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        if bytes.len() as u64 > MAX {
            return Err(INVALID);
        }
        let mut state = unlock(&mut bytes, password)?;
        match args {
            ["list"] => {
                for n in &state.current.nodes {
                    let protocol = match n.auth {
                        Auth::Vless(_) => "vless",
                        Auth::Trojan(_) => "trojan",
                    };
                    println!(
                        "{} {} {}",
                        if n.id == state.current.selected {
                            "*"
                        } else {
                            "-"
                        },
                        n.id,
                        protocol
                    );
                }
                return Ok(());
            }
            ["test", core] => {
                let chosen = state
                    .current
                    .nodes
                    .iter()
                    .find(|n| n.id == state.current.selected)
                    .ok_or(INVALID)?;
                super::test(Path::new(core), chosen)?;
                println!("Xray accepted selected profile");
                return Ok(());
            }
            _ => modify(&mut state, args, body)?,
        }
        state
    };
    save(dir, &seal(&state, password)?)?;
    println!("catalog saved");
    Ok(())
}

fn split_input(input: &[u8]) -> Result<(&[u8], &[u8])> {
    let end = input
        .iter()
        .position(|&b| b == b'\n')
        .ok_or("missing passphrase line")?;
    let password = input[..end].strip_suffix(b"\r").unwrap_or(&input[..end]);
    let body = &input[end + 1..];
    if !(16..=256).contains(&password.len())
        || password.iter().all(u8::is_ascii_whitespace)
        || body.len() > LIMIT as usize
    {
        return Err("invalid passphrase or input length");
    }
    Ok((password, body))
}

pub(super) fn run(dir: &Path, args: &[OsString]) -> Result<()> {
    if io::stdin().is_terminal() {
        return Err("pipe private input through stdin");
    }
    let args = args
        .iter()
        .map(|s| s.to_str().ok_or(USAGE))
        .collect::<Result<Vec<_>>>()?;
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(LIMIT + 259)
        .read_to_end(&mut input)
        .map_err(|_| "cannot read input")?;
    let result = transact(dir, &args, &input);
    input.fill(0);
    result
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
