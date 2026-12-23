//! Atomic, private on-disk storage for the session map.
//!
//! `sessions.json` holds every signed-in reader's OAuth token, so it must never be
//! world-readable, and a crash or concurrent write must not leave a truncated file that
//! throws every session away on the next start.

use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Only the service user may read the token file, whatever the process umask is.
const SESSION_FILE_MODE: u32 = 0o600;

/// Writes `bytes` to a sibling temp file with mode `0600`, then renames it over `path`.
pub(super) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_path(path)?;
    let result = write_temp(&temp, bytes).and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "session path has no name"))?;
    let suffix = uuid::Uuid::new_v4();
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(".{suffix}.tmp"));
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(parent.join(temp_name))
}

fn write_temp(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(SESSION_FILE_MODE)
        .open(path)?;
    // The umask masks the open mode; setting it explicitly keeps the file private even
    // under a permissive umask.
    file.set_permissions(std::fs::Permissions::from_mode(SESSION_FILE_MODE))?;
    file.write_all(bytes)?;
    file.sync_all()
}
