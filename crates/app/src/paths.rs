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
