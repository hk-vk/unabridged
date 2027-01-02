use std::path::PathBuf;

/// The folder all of the app's data lives in. `tools/install-preview.sh`
/// builds a second copy of the app under another name, so the two never
/// share a sign-in or a library.
const FOLDER: &str = match option_env!("UNABRIDGED_DATA_FOLDER") {
    Some(name) => name,
    None => "Better Audible",
};

/// Whether this is such a second copy.
#[cfg(target_os = "macos")]
pub const SECOND_COPY: bool = option_env!("UNABRIDGED_DATA_FOLDER").is_some();

fn environment(name: &str) -> anyhow::Result<PathBuf> {
    // The XDG spec ignores relative values; an empty one is relative too.
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| anyhow::anyhow!("{name} directory not found"))
}

/// Tests draw the whole app, which saves settings: keep them off this
/// computer's own. `UNABRIDGED_TEST_REAL_DATA=1` is for the manual tests that
/// want an already downloaded model.
#[cfg(test)]
fn scratch(name: &str) -> Option<PathBuf> {
    std::env::var_os("UNABRIDGED_TEST_REAL_DATA")
        .is_none()
        .then(|| {
            std::env::temp_dir()
                .join(format!("unabridged-tests-{}", std::process::id()))
                .join(name)
        })
}

pub fn support() -> anyhow::Result<PathBuf> {
    #[cfg(test)]
    if let Some(folder) = scratch("support") {
        return Ok(folder);
    }
    #[cfg(target_os = "macos")]
    let root = environment("HOME")?.join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let root = environment("APPDATA")?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = environment("XDG_DATA_HOME")
        .or_else(|_| environment("HOME").map(|p| p.join(".local/share")))?;
    Ok(root.join(FOLDER))
}

pub fn cache() -> anyhow::Result<PathBuf> {
    #[cfg(test)]
    if let Some(folder) = scratch("cache") {
        return Ok(folder);
    }
    #[cfg(target_os = "macos")]
    let root = environment("HOME")?.join("Library/Caches").join(FOLDER);
    #[cfg(target_os = "windows")]
    let root = environment("LOCALAPPDATA")?.join(FOLDER).join("Caches");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = environment("XDG_CACHE_HOME")
        .or_else(|_| environment("HOME").map(|p| p.join(".cache")))?
        .join(FOLDER);
    Ok(root)
}

/// Writes a file that only this person can read, such as a sign-in. It is
/// swapped in whole, so it is never half there.
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    name.push(format!(".new.{}.{count}", std::process::id()));
    let new = path.with_file_name(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&new)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&new, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}
