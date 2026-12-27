//! Small, atomic files inside an owner-only runtime directory on tmpfs.
use super::Lease;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

const MAX_BYTES: u64 = 1024;

pub fn lock(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    file.try_lock()?;
    Ok(file)
}

pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let tmp = path.with_file_name(format!(
        "{}.{}.tmp",
        path.file_name().unwrap().to_string_lossy(),
        std::process::id()
    ));
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn load(path: &Path) -> io::Result<Lease> {
    let mut data = vec![];
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 <= MAX_BYTES
        && let Ok(lease) = serde_json::from_slice::<Lease>(&data)
        && lease.valid()
    {
        return Ok(lease);
    }
    Err(io::ErrorKind::InvalidData.into())
}

pub fn save(path: &Path, lease: &Lease) -> io::Result<()> {
    if !lease.valid() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    replace(path, &serde_json::to_vec(lease)?)
}
