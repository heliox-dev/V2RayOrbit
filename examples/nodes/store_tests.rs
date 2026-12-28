use super::*;
use std::path::PathBuf;

const SAMPLE: &str = include_str!("../nodes.json");
const NEW: &[u8] =
    br#"{"id":"extra","host":"c.example.test","port":8443,"auth":{"trojan":"synthetic-extra"}}"#;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let mut random = [0; 12];
        SystemRandom::new().fill(&mut random).unwrap();
        let dir = std::env::temp_dir().join(format!("node-test-{random:x?}"));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture() -> State {
    State {
        current: parse(SAMPLE.as_bytes()).unwrap(),
        previous: None,
    }
}

#[test]
fn edits_selection_and_single_undo() {
    let mut s = fixture();
    modify(&mut s, &["add"], NEW).unwrap();
    assert_eq!(s.current.nodes.len(), 3);
    assert!(modify(&mut s, &["add"], NEW).is_err());
    modify(&mut s, &["select", "extra"], b"").unwrap();
    let edit = std::str::from_utf8(NEW)
        .unwrap()
        .replace("extra", "renamed")
        .replace("8443", "443");
    modify(&mut s, &["edit", "extra"], edit.as_bytes()).unwrap();
    assert_eq!(s.current.selected, "renamed");
    assert_eq!(s.current.nodes[2].port, 443);
    for args in [
        vec!["delete", "renamed"],
        vec!["delete", "renamed", "missing"],
        vec!["delete", "renamed", "renamed"],
        vec!["select", "unknown"],
    ] {
        assert!(modify(&mut s, &args, b"").is_err());
    }
    assert_eq!(s.current.nodes.len(), 3);
    modify(&mut s, &["delete", "renamed", "backup"], b"").unwrap();
    assert_eq!(s.current.selected, "backup");
    modify(&mut s, &["rollback"], b"").unwrap();
    assert_eq!(s.current.selected, "renamed");
    assert!(modify(&mut s, &["rollback"], b"").is_err());
    modify(&mut s, &["delete", "primary"], b"").unwrap();
    modify(&mut s, &["purge"], b"").unwrap();
    assert!(s.previous.is_none());
}

#[test]
fn encrypted_import_rejects_bad_password_and_tampering() {
    let tmp = Temp::new();
    let dir = &tmp.0;
    let data = format!("synthetic-only-passphrase\r\n{SAMPLE}");
    let pass = split_input(data.as_bytes()).unwrap().0;
    transact(dir, &["init"], data.as_bytes()).unwrap();
    assert!(transact(dir, &["init"], data.as_bytes()).is_err());
    let file = dir.join("nodes.vault");
    let bytes = fs::read(&file).unwrap();
    for secret in [
        "synthetic-test-only",
        "a.example.test",
        "12345678-",
        "primary",
    ] {
        assert!(!bytes.windows(secret.len()).any(|s| s == secret.as_bytes()));
    }
    assert!(transact(dir, &["select", "backup"], b"wrong-synthetic-passphrase\n").is_err());
    assert!(transact(dir, &["delete", "primary"], b"synthetic-only-passphrase\n").is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(
        unlock(&mut bytes.clone(), pass).unwrap().current.selected,
        "primary"
    );
    let mut bad = bytes;
    bad[HEADER] ^= 1;
    assert!(unlock(&mut bad, pass).is_err());
    assert!(unlock(&mut bad[..10], pass).is_err());
    assert!(split_input(b"short\n").is_err());
}

#[test]
fn interrupted_save_and_competing_writer() {
    let tmp = Temp::new();
    let dir = &tmp.0;
    let guard = lock(dir).unwrap();
    assert!(lock(dir).is_err());
    save(dir, b"original").unwrap();
    let mut file = create(&dir.join("nodes.vault.tmp")).unwrap();
    file.write_all(b"partial").unwrap();
    drop(file);
    drop(guard);
    let _next = lock(dir).unwrap();
    assert_eq!(fs::read(dir.join("nodes.vault")).unwrap(), b"original");
    save(dir, b"updated").unwrap();
    assert_eq!(fs::read(dir.join("nodes.vault")).unwrap(), b"updated");
}

#[cfg(unix)]
#[test]
fn private_modes_and_links() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let temp = Temp::new();
    let dir = &temp.0;
    let path = dir.join("nodes.vault");
    save(dir, b"contents").unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(private(&path, false).is_err());
    symlink(&path, dir.join("nodes.lock")).unwrap();
    assert!(lock(dir).is_err());
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(private(dir, true).is_err());
}
