use std::{
    fs::{self, Metadata, OpenOptions},
    io::Read as _,
    os::unix::fs::{MetadataExt as _, OpenOptionsExt as _},
    path::Path,
};

use anyhow::Context as _;

const MAX_BYTES: u64 = 1 << 20;

/// Read a file that only the server's owner can have written
///
/// The file and its directory must belong to the server user and not be writable by anyone
/// else, and the file must not be a symlink.
pub(crate) fn read_private_file(path: &Path, what: &str) -> anyhow::Result<String> {
    let euid = rustix::process::geteuid().as_raw();
    let check = |meta: &Metadata, what: &Path| -> anyhow::Result<()> {
        anyhow::ensure!(
            meta.uid() == euid && meta.mode() & 0o022 == 0,
            "{} must be owned by the server user and not writable by others",
            what.display()
        );
        Ok(())
    };

    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    check(&fs::metadata(parent).with_context(|| format!("{what} directory"))?, parent)?;

    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)
        .with_context(|| format!("failed to open {what} file `{}`", path.display()))?;
    let meta = file.metadata()?;
    anyhow::ensure!(meta.is_file(), "{} is not a regular file", path.display());
    check(&meta, path)?;
    anyhow::ensure!(meta.len() <= MAX_BYTES, "{} is too large", path.display());

    let mut contents = String::new();
    file.read_to_string(&mut contents)
        .with_context(|| format!("failed to read `{}`", path.display()))?;
    Ok(contents)
}
