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

pub fn support() -> anyhow::Result<PathBuf> {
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
