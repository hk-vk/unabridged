//! Updates on Windows and Linux, where Sparkle doesn't run. Once a day (and on
//! "Check for Updates…") the latest GitHub release is asked for this
//! platform's installer: Windows' per-user setup `.exe`, or Linux's tarball.
//! A newer one is downloaded in the background and kept only when its
//! Ed25519 signature matches the key Sparkle uses on macOS. It installs on
//! "Restart to Update", or when the app quits.
//!
//! Only copies that installer or `tools/install.sh` put in place update
//! themselves; a development build or a distribution's package doesn't.
// macOS compiles this only for its tests; Sparkle updates the app there.
#![cfg_attr(target_os = "macos", allow(dead_code))]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;

const LATEST_RELEASE: &str = "https://api.github.com/repos/hk-vk/unabridged/releases/latest";
/// Sparkle's public key: release assets are signed with its private half.
const PUBLIC_KEY: &str = include_str!("../../../assets/macos/sparkle-public-key.txt");

/// Where releases are read from. A build with the `update-test` feature reads
/// `UNABRIDGED_UPDATE_FEED` and `UNABRIDGED_UPDATE_KEY` instead, to rehearse
/// an update against a local feed signed with a throwaway key; release
/// builds never have it.
fn feed() -> (String, String) {
    #[cfg(feature = "update-test")]
    if let (Ok(feed), Ok(key)) = (
        std::env::var("UNABRIDGED_UPDATE_FEED"),
        std::env::var("UNABRIDGED_UPDATE_KEY"),
    ) {
        return (feed, key);
    }
    (LATEST_RELEASE.into(), PUBLIC_KEY.trim().into())
}
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Downloading {
        version: String,
        progress: f32,
    },
    /// Downloaded and verified, waiting for a restart.
    Ready {
        version: String,
        file: PathBuf,
    },
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State {
    STATE.lock().map_or(State::Idle, |state| state.clone())
}

/// The version waiting for a restart, once downloaded and verified.
pub fn ready_version() -> Option<String> {
    match state() {
        State::Ready { version, .. } => Some(version),
        _ => None,
    }
}

fn set(state: State) {
    if let Ok(mut current) = STATE.lock() {
        *current = state;
    }
}

/// Whether this copy was installed the way updates replace it.
pub fn supported() -> bool {
    install_root().is_some()
}

/// Windows: the folder with the installer's uninstaller in it.
/// Linux: `…/unabridged.app`, holding `bin/unabridged`.
fn install_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let dir = exe.parent()?;
    if cfg!(windows) {
        return dir
            .join("unins000.exe")
            .is_file()
            .then(|| dir.to_path_buf());
    }
    let root = dir.parent()?;
    (dir.file_name()? == "bin" && root.file_name()? == "unabridged.app").then(|| root.to_path_buf())
}

/// This platform's release asset for `version`.
fn asset_name(version: &str) -> String {
    if cfg!(windows) {
        format!("Unabridged-{version}-windows-x64-setup.exe")
    } else {
        format!(
            "Unabridged-{version}-linux-{}.tar.gz",
            std::env::consts::ARCH
        )
    }
}

/// Checks now and then once a day, for the life of the app.
pub fn start() {
    if !supported() {
        return;
    }
    std::thread::spawn(|| {
        // Whatever an earlier launch downloaded is installed or stale by now.
        if let Ok(support) = crate::paths::support() {
            let _ = std::fs::remove_dir_all(support.join("Updates"));
        }
        loop {
            check_now();
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

/// "Check for Updates…": checks on its own thread unless one is under way.
pub fn check() {
    if matches!(
        state(),
        State::Checking | State::Downloading { .. } | State::Ready { .. }
    ) {
        return;
    }
    std::thread::spawn(check_now);
}

fn check_now() {
    if matches!(state(), State::Downloading { .. } | State::Ready { .. }) {
        return;
    }
    set(State::Checking);
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|runtime| runtime.block_on(fetch_update()));
    set(match result {
        Ok(Some((version, file))) => State::Ready { version, file },
        Ok(None) => State::UpToDate,
        Err(error) => State::Failed(format!("{error:#}")),
    });
    // The rehearsal presses "Restart to Update" itself.
    #[cfg(feature = "update-test")]
    if std::env::var_os("UNABRIDGED_UPDATE_AUTORESTART").is_some() && restart_to_update().is_ok() {
        std::process::exit(0);
    }
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The newer release's installer, downloaded and verified, or `None` when
/// this copy is current or the release has no file for this platform yet.
async fn fetch_update() -> Result<Option<(String, PathBuf)>> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Unabridged/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .build()?;
    let (feed, key) = feed();
    let release: Release = serde_json::from_slice(
        &client
            .get(feed)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )?;
    let version = release.tag_name.trim_start_matches('v').to_string();
    if !newer(&version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let name = asset_name(&version);
    let url = |name: &str| {
        release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| asset.browser_download_url.clone())
    };
    // The release is published before its Windows and Linux files finish
    // building: until both are there, there's nothing to update to.
    let (Some(file_url), Some(signature_url)) = (url(&name), url(&format!("{name}.sig"))) else {
        return Ok(None);
    };
    let signature = client
        .get(signature_url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let mut response = client.get(file_url).send().await?.error_for_status()?;
    let total = response.content_length().unwrap_or(0);
    let mut bytes = Vec::with_capacity(total as usize);
    while let Some(chunk) = response.chunk().await? {
        bytes.extend_from_slice(&chunk);
        if total > 0 {
            set(State::Downloading {
                version: version.clone(),
                progress: bytes.len() as f32 / total as f32,
            });
        }
    }
    verify(&key, &bytes, &signature).context("The update's signature didn't match")?;
    let directory = crate::paths::support()?.join("Updates");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory)?;
    let file = directory.join(&name);
    std::fs::write(&file, bytes)?;
    Ok(Some((version, file)))
}

/// Whether `candidate` is a later version than `current`.
fn newer(candidate: &str, current: &str) -> bool {
    match (
        semver::Version::parse(candidate),
        semver::Version::parse(current),
    ) {
        (Ok(candidate), Ok(current)) => candidate > current,
        _ => false,
    }
}

/// Checks a base64 Ed25519 `signature` of `bytes` against the base64 `key`.
fn verify(key: &str, bytes: &[u8], signature: &str) -> Result<()> {
    let engine = base64::engine::general_purpose::STANDARD;
    let key = engine.decode(key.trim())?;
    let signature = engine.decode(signature.trim())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(bytes, &signature)
        .map_err(|_| anyhow::anyhow!("bad signature"))
}

/// "Restart to Update": starts installing the downloaded update and, once
/// it's in place, the new version. The caller quits right after.
pub fn restart_to_update() -> Result<()> {
    let State::Ready { file, .. } = state() else {
        bail!("No update is ready");
    };
    install(&file, true)?;
    set(State::Idle);
    Ok(())
}

/// When the app quits with an update downloaded, installs it, so the next
/// launch is the new version.
pub fn install_on_quit() {
    if let State::Ready { file, .. } = state() {
        let _ = install(&file, false);
    }
}

#[cfg(windows)]
fn install(file: &Path, relaunch: bool) -> Result<()> {
    install_root().context("This copy doesn't update itself")?;
    let mut command = std::process::Command::new(file);
    command.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    if relaunch {
        command.arg("/RELAUNCH=1");
    }
    // The installer closes this app (CloseApplications=force) if it's still
    // running when it gets to the files.
    command.spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn install(file: &Path, relaunch: bool) -> Result<()> {
    let root = install_root().context("This copy doesn't update itself")?;
    replace_app(file, &root)?;
    let _ = std::fs::remove_file(file);
    if relaunch {
        // Started after a moment, once this process has let go of its windows.
        std::process::Command::new("sh")
            .arg("-c")
            .arg("sleep 1; exec \"$0\"")
            .arg(root.join("bin/unabridged"))
            .spawn()?;
    }
    Ok(())
}

/// Unpacks the tarball `file` beside `root` (`…/unabridged.app`) and swaps
/// it in, putting the old copy back if the swap fails.
#[cfg(not(windows))]
fn replace_app(file: &Path, root: &Path) -> Result<()> {
    let parent = root.parent().context("No install folder")?;
    let staging = parent.join("unabridged.app.new");
    let previous = parent.join("unabridged.app.old");
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&previous);
    std::fs::create_dir_all(&staging)?;
    let status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(file)
        .arg("-C")
        .arg(&staging)
        .status()?;
    anyhow::ensure!(status.success(), "Couldn't unpack the update");
    let unpacked = staging.join("unabridged.app");
    anyhow::ensure!(
        unpacked.join("bin/unabridged").is_file(),
        "The update is missing the app"
    );
    // The running binary stays valid after its file is replaced.
    std::fs::rename(root, &previous)?;
    if let Err(error) = std::fs::rename(&unpacked, root) {
        let _ = std::fs::rename(&previous, root);
        return Err(error.into());
    }
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&previous);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_later_versions_count() {
        assert!(newer("0.3.3", "0.3.2"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(!newer("0.3.2", "0.3.2"));
        assert!(!newer("0.3.1", "0.3.2"));
        assert!(!newer("garbage", "0.3.2"));
    }

    #[test]
    fn only_a_signature_from_the_key_passes() {
        use ring::signature::KeyPair;
        let engine = base64::engine::general_purpose::STANDARD;
        let pkcs8 =
            ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                .unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let key = engine.encode(pair.public_key().as_ref());
        let signature = engine.encode(pair.sign(b"installer").as_ref());
        assert!(verify(&key, b"installer", &signature).is_ok());
        assert!(verify(&key, b"tampered", &signature).is_err());
        assert!(verify(PUBLIC_KEY, b"installer", &signature).is_err());
        assert!(verify(&key, b"installer", "not base64").is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn an_update_replaces_the_app_folder() {
        let dir = std::env::temp_dir().join(format!("unabridged-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let build = dir.join("build/unabridged.app/bin");
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("unabridged"), "new").unwrap();
        let tarball = dir.join("update.tar.gz");
        assert!(
            std::process::Command::new("tar")
                .arg("-czf")
                .arg(&tarball)
                .arg("-C")
                .arg(dir.join("build"))
                .arg("unabridged.app")
                .status()
                .unwrap()
                .success()
        );
        let root = dir.join("local/unabridged.app");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/unabridged"), "old").unwrap();
        std::fs::write(root.join("stale"), "").unwrap();

        replace_app(&tarball, &root).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("bin/unabridged")).unwrap(),
            "new"
        );
        assert!(!root.join("stale").exists());
        assert!(!dir.join("local/unabridged.app.old").exists());
        assert!(!dir.join("local/unabridged.app.new").exists());

        // A tarball without the app leaves the installed copy alone.
        std::fs::write(dir.join("empty"), "").unwrap();
        assert!(replace_app(&dir.join("empty"), &root).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("bin/unabridged")).unwrap(),
            "new"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn assets_are_named_like_the_release_workflow_names_them() {
        let name = asset_name("1.2.3");
        if cfg!(windows) {
            assert_eq!(name, "Unabridged-1.2.3-windows-x64-setup.exe");
        } else {
            assert_eq!(
                name,
                format!("Unabridged-1.2.3-linux-{}.tar.gz", std::env::consts::ARCH)
            );
        }
    }
}
