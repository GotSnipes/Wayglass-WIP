//! Keep local profile data under the user's absolute roaming data directory.
use std::{
    ffi::OsStr,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const PROFILE: &str = "profile.json";
static NEXT: AtomicU64 = AtomicU64::new(0);

fn directory(root: Option<&OsStr>) -> io::Result<PathBuf> {
    root.map(Path::new)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("Wayglass Community"))
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Invalid roaming data directory."))
}

fn check(meta: Metadata, dir: bool) -> io::Result<()> {
    let expected_type = if dir { meta.is_dir() } else { meta.is_file() };
    if !expected_type || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn open(path: &Path, dir: bool) -> io::Result<File> {
    check(fs::symlink_metadata(path)?, dir)?;
    // Open the entry itself even if replaced since the path check. Keep the
    // directory open without delete sharing through the entire operation.
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    check(file.metadata()?, dir)?;
    Ok(file)
}

pub(super) fn load(limit: u64) -> io::Result<Option<crate::Profile>> {
    load_in(&directory(std::env::var_os("APPDATA").as_deref())?, limit)
}

fn load_in(dir: &Path, limit: u64) -> io::Result<Option<crate::Profile>> {
    let _guard = match open(dir, true) {
        Ok(guard) => guard,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let file = match open(&dir.join(PROFILE), false) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let size = file.metadata()?.len();
    let bytes = read_bounded(file, size, limit).ok_or(ErrorKind::InvalidData)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| ErrorKind::InvalidData.into())
}

#[cfg(test)]
fn read_in(dir: &Path, limit: u64) -> Option<Vec<u8>> {
    let _guard = open(dir, true).ok()?;
    let file = open(&dir.join(PROFILE), false).ok()?;
    let size = file.metadata().ok()?.len();
    read_bounded(file, size, limit)
}

fn read_bounded(input: impl Read, size: u64, limit: u64) -> Option<Vec<u8>> {
    if size >= limit {
        return None;
    }
    // A concurrent writer can grow the file after the metadata check.
    let mut bytes = Vec::new();
    input.take(limit).read_to_end(&mut bytes).ok()?;
    ((bytes.len() as u64) < limit).then_some(bytes)
}

pub(super) fn save(bytes: &[u8]) -> io::Result<()> {
    save_profile(&directory(std::env::var_os("APPDATA").as_deref())?, bytes)
}

// Do not replace a damaged, incompatible or inaccessible profile with defaults.
fn save_profile(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    load_in(dir, crate::Profile::SIZE_LIMIT)?;
    save_in(dir, bytes)
}

fn check_target(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => check(meta, false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn save_in(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let _guard = open(dir, true)?;
    let target = dir.join(PROFILE);
    check_target(&target)?;
    for _ in 0..32 {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".profile-{}-{id}.tmp", std::process::id()));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&temp)
        {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = written
            .and_then(|_| check_target(&target))
            .and_then(|_| fs::rename(&temp, &target));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        return result;
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_relative_appdata_never_uses_the_launch_folder() {
        assert!(directory(None).is_err());
        for root in ["", "   ", ".", "relative", r"C:relative", r"\relative"] {
            assert!(directory(Some(OsStr::new(root))).is_err());
        }
    }

    #[test]
    fn growth_after_metadata_check_never_reads_past_the_limit() {
        let mut bytes = &b"larger"[..];
        assert!(read_bounded(&mut bytes, 2, 4).is_none());
        assert_eq!(bytes, b"er");
    }

    #[test]
    fn isolated_profile_is_bounded_and_failed_replacement_leaves_no_temp() {
        let root = std::env::temp_dir().join(format!(
            "wayglass-storage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let dir = directory(Some(root.as_os_str())).unwrap();
        let target = dir.join(PROFILE);
        assert!(read_in(&dir, 10).is_none() && !dir.exists());
        save_in(&dir, b"first").unwrap();
        save_in(&dir, b"next").unwrap();
        assert_eq!(read_in(&dir, 5).unwrap(), b"next");
        assert!(read_in(&dir, 4).is_none());
        let valid = crate::Profile::default().encoded().unwrap();
        for invalid in [
            b"bad".to_vec(),
            br#"{"review":{"title":"partial"}}"#.to_vec(),
            vec![32; crate::Profile::SIZE_LIMIT as usize],
        ] {
            fs::write(&target, &invalid).unwrap();
            assert_eq!(
                save_profile(&dir, &valid).unwrap_err().kind(),
                ErrorKind::InvalidData
            );
            assert_eq!(fs::read(&target).unwrap(), invalid);
        }
        fs::write(&target, &valid).unwrap();
        save_profile(&dir, &valid).unwrap();
        let exclusive = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        let previous = load_in(&dir, crate::Profile::SIZE_LIMIT);
        assert!(previous.is_err());
        drop(exclusive);
        let mut profile = crate::Profile::loaded_or(previous, Default::default);
        profile.league = "Standard".into();
        assert!(profile.encoded().is_err());
        assert_eq!(fs::read(&target).unwrap(), valid);
        assert!(crate::Profile::loaded_or(Ok(None), Default::default)
            .encoded()
            .is_ok());
        fs::write(&target, b"next").unwrap();
        let lock = open(&target, false).unwrap();
        assert!(save_in(&dir, b"blocked").is_err());
        drop(lock);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(fs::read(&target).unwrap(), b"next");
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        assert!(save_in(&dir, b"blocked").is_err());
        assert!(read_in(&dir, 10).is_none());
        fs::remove_dir(&target).unwrap();
        // Creating Windows symlinks requires a privilege on some machines.
        // Exercise both reparse guards when the test account has it.
        let other = root.join("other.json");
        fs::write(&other, b"private").unwrap();
        if std::os::windows::fs::symlink_file(&other, &target).is_ok() {
            assert!(read_in(&dir, 10).is_none());
            assert!(save_in(&dir, b"blocked").is_err());
            fs::remove_file(&target).unwrap();
        }
        fs::remove_file(other).unwrap();
        fs::remove_dir(&dir).unwrap();
        let other_dir = root.join("other");
        fs::create_dir(&other_dir).unwrap();
        if std::os::windows::fs::symlink_dir(&other_dir, &dir).is_ok() {
            assert!(save_in(&dir, b"blocked").is_err());
            fs::remove_dir(&dir).unwrap();
        }
        fs::remove_dir(other_dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
