use std::io::Write;
use std::{fs, io, path::Path};

/// Creates a directory with owner-only permissions on Unix (0700).
pub fn create_dir_all(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

/// Creates a regular file with owner-only permissions on Unix (0600).
pub fn create_file_private(path: &Path) -> io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
    }
}

pub fn write_all(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = create_file_private(path)?;
    file.write_all(contents)?;
    #[cfg(unix)]
    file.sync_all()?;
    Ok(())
}
