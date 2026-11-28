use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Writes the helper executable into `dir` and returns its path.
///
/// Writes a temporary file and renames it over the old one, so this works even
/// while a helper from a previous, hard-killed server is still running the old
/// file (writing into a running executable fails with "text file busy").
pub fn install_helper(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = dir.join("tailcraft-helper");
    let tmp = dir.join("tailcraft-helper.tmp");
    fs::write(&tmp, bytes)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
    fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::install_helper;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    #[test]
    fn install_helper_replaces_running_binary() {
        let dir = std::env::temp_dir().join(format!("tailcraft-install-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let path = install_helper(&dir, b"#!/bin/sh\nsleep 5\n").unwrap();
        assert_eq!(path, dir.join("tailcraft-helper"));
        let mut running = Command::new(&path).spawn().unwrap();

        let new = b"#!/bin/sh\necho new\n";
        let again = install_helper(&dir, new).unwrap();
        assert_eq!(fs::read(&again).unwrap(), new);
        assert_eq!(fs::metadata(&again).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(!dir.join("tailcraft-helper.tmp").exists());

        let _ = running.kill();
        let _ = running.wait();
        let _ = fs::remove_dir_all(&dir);
    }
}
