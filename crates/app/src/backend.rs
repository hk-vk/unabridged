//! Account and library operations, run away from GPUI's main thread.

use crate::sync::Connection;
pub use audible::api::podcast::{EpisodeCursor, EpisodeOrder};
use audible::{
    Audible, AudibleClient, auth::LoginSession, credentials::CredentialStore, models::LibraryItem,
};
use std::sync::Arc;

const PROFILE: &str = "default";

// Keep credential storage access to the beginning of a session and to real
// credential changes. Reads from older Keychain sign-ins can show a macOS
// access prompt, so:
// * a successful read is cached for the session;
// * a failed or cancelled read is remembered too, so background work (progress
//   sync, chapters) does not ask again; an explicit restore clears it;
// * a refreshed access token is kept in memory only. The refresh token stays
//   valid, so the next launch refreshes again instead of rewriting the item.
struct SessionStore {
    inner: Arc<dyn CredentialStore>,
    state: std::sync::Mutex<SessionState>,
}

#[derive(Default)]
struct SessionState {
    loaded: std::collections::HashMap<String, Option<audible::credentials::Credentials>>,
    failed: std::collections::HashMap<String, String>,
}

impl SessionStore {
    fn new(inner: Arc<dyn CredentialStore>) -> Self {
        Self {
            inner,
            state: Default::default(),
        }
    }

    fn state(&self) -> audible::Result<std::sync::MutexGuard<'_, SessionState>> {
        self.state
            .lock()
            .map_err(|_| audible::Error::CredentialStore("session store lock failed".into()))
    }

    /// Forgets a failed read so the next load asks the Keychain again.
    fn retry(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.failed.clear();
        }
    }
}

/// Whether `new` differs from `old` only in the short-lived access token.
fn only_access_token_changed(
    old: &audible::credentials::Credentials,
    new: &audible::credentials::Credentials,
) -> bool {
    let mut old = old.clone();
    old.access_token = new.access_token.clone();
    old.access_token_expires = new.access_token_expires;
    &old == new
}

impl CredentialStore for SessionStore {
    fn load(&self, profile: &str) -> audible::Result<Option<audible::credentials::Credentials>> {
        let mut state = self.state()?;
        if let Some(value) = state.loaded.get(profile) {
            return Ok(value.clone());
        }
        if let Some(message) = state.failed.get(profile) {
            return Err(audible::Error::CredentialStore(message.clone()));
        }
        match self.inner.load(profile) {
            Ok(value) => {
                state.loaded.insert(profile.to_owned(), value.clone());
                Ok(value)
            }
            Err(error) => {
                state.failed.insert(profile.to_owned(), error.to_string());
                Err(error)
            }
        }
    }

    fn save(
        &self,
        profile: &str,
        credentials: &audible::credentials::Credentials,
    ) -> audible::Result<()> {
        let mut state = self.state()?;
        let unchanged = matches!(
            state.loaded.get(profile),
            Some(Some(old)) if only_access_token_changed(old, credentials)
        );
        if !unchanged && let Err(error) = self.inner.save(profile, credentials) {
            state.loaded.remove(profile);
            return Err(error);
        }
        state.failed.remove(profile);
        state
            .loaded
            .insert(profile.to_owned(), Some(credentials.clone()));
        Ok(())
    }

    fn delete(&self, profile: &str) -> audible::Result<()> {
        let mut state = self.state()?;
        if let Err(error) = self.inner.delete(profile) {
            state.loaded.remove(profile);
            return Err(error);
        }
        state.failed.remove(profile);
        state.loaded.insert(profile.to_owned(), None);
        Ok(())
    }
}

/// The process-wide session store.
fn session() -> &'static Arc<SessionStore> {
    static STORE: std::sync::OnceLock<Arc<SessionStore>> = std::sync::OnceLock::new();
    STORE.get_or_init(|| {
        #[cfg(target_os = "macos")]
        let inner: Arc<dyn CredentialStore> = Arc::new(MovedFromKeychain {
            file: audible::credentials::FileStore::new(credentials_directory()),
            keychain: audible::credentials::KeychainStore::new(),
        });
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let inner: Arc<dyn CredentialStore> =
            Arc::new(audible::credentials::FileStore::new(credentials_directory()));
        #[cfg(target_os = "linux")]
        let inner: Arc<dyn CredentialStore> = match keyring_sign_in() {
            Some(store) => store.clone(),
            None => Arc::new(audible::credentials::FileStore::new(credentials_directory())),
        };
        Arc::new(SessionStore::new(inner))
    })
}

/// The store behind [`session`], or `None` in tests. The keyring is the
/// listener's own whatever folder is used, so a test keeps to its scratch
/// folder, or it would use the real sign-in.
#[cfg(target_os = "linux")]
fn keyring_sign_in() -> Option<&'static Arc<MovedToKeyring>> {
    static STORE: std::sync::OnceLock<Option<Arc<MovedToKeyring>>> = std::sync::OnceLock::new();
    STORE
        .get_or_init(|| {
            (!cfg!(test)).then(|| {
                Arc::new(MovedToKeyring {
                    file: Arc::new(audible::credentials::FileStore::new(credentials_directory())),
                    keyring: Arc::new(audible::credentials::SecretServiceStore::new()),
                    running: Box::new(audible::credentials::SecretServiceStore::available),
                    signed_out: credentials_directory().join("signed-out"),
                    held: Default::default(),
                })
            })
        })
        .as_ref()
}

/// Where to keep a sign-in the keyring did not take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SignInPlace {
    Keyring,
    File,
}

/// Whether the sign-in is only in memory because the keyring did not take it.
/// The listener is asked before it goes into a file, which any program they
/// run can read.
pub fn sign_in_unsaved() -> bool {
    #[cfg(target_os = "linux")]
    return keyring_sign_in().is_some_and(|store| store.has_unsaved());
    #[cfg(not(target_os = "linux"))]
    false
}

/// Saves a sign-in that is only in memory where the listener chose.
pub fn save_sign_in(place: SignInPlace) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    if let Some(store) = keyring_sign_in() {
        store.save_unsaved(PROFILE, place)?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = place;
    Ok(())
}

/// Where private-file sign-ins are kept: on macOS because the Keychain does
/// not trust the app's self-signed identity and asks after every rebuild or
/// update, and on Linux only when the listener chose it over a keyring that
/// could not be used, or an older version left it.
fn credentials_directory() -> std::path::PathBuf {
    crate::paths::support()
        .expect("Application data directory not found")
        .join("Credentials")
}

/// The file store, which moves a sign-in saved by older versions out of the
/// Keychain the first time it is read (one last access prompt).
#[cfg(target_os = "macos")]
struct MovedFromKeychain {
    file: audible::credentials::FileStore,
    keychain: audible::credentials::KeychainStore,
}

#[cfg(target_os = "macos")]
impl CredentialStore for MovedFromKeychain {
    fn load(&self, profile: &str) -> audible::Result<Option<audible::credentials::Credentials>> {
        if let Some(credentials) = self.file.load(profile)? {
            return Ok(Some(credentials));
        }
        // The Keychain item is the main app's.
        if crate::paths::SECOND_COPY {
            return Ok(None);
        }
        let Some(credentials) = self.keychain.load(profile)? else {
            return Ok(None);
        };
        self.file.save(profile, &credentials)?;
        let _ = self.keychain.delete(profile);
        Ok(Some(credentials))
    }

    fn save(
        &self,
        profile: &str,
        credentials: &audible::credentials::Credentials,
    ) -> audible::Result<()> {
        self.file.save(profile, credentials)
    }

    fn delete(&self, profile: &str) -> audible::Result<()> {
        self.file.delete(profile)?;
        if crate::paths::SECOND_COPY {
            return Ok(());
        }
        self.keychain.delete(profile)
    }
}

/// The sign-in on Linux: in the desktop keyring. One it does not take stays in
/// memory until the listener says where to keep it; it never goes into a file
/// unasked.
///
/// A file is there because the listener chose it or an older version left it.
/// It is newer than what the keyring holds, so it wins, and it moves into the
/// keyring at the next read that can.
#[cfg(target_os = "linux")]
struct MovedToKeyring {
    file: Arc<dyn CredentialStore>,
    keyring: Arc<dyn CredentialStore>,
    /// Whether a keyring runs: it can start or stop while the app is open.
    running: Box<dyn Fn() -> bool + Send + Sync>,
    /// An empty file that is there when what the keyring still holds is to be
    /// removed, not used: it could not be reached at a sign-out, or for a newer
    /// sign-in.
    signed_out: std::path::PathBuf,
    held: std::sync::Mutex<Held>,
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Held {
    /// The device whose sign-in is saved. Another one is a new sign-in.
    saved: Option<audible::auth::DeviceSerial>,
    /// A new sign-in that is only in memory.
    unsaved: Option<audible::credentials::Credentials>,
}

#[cfg(target_os = "linux")]
impl MovedToKeyring {
    fn held(&self) -> audible::Result<std::sync::MutexGuard<'_, Held>> {
        self.held
            .lock()
            .map_err(|_| audible::Error::CredentialStore("keyring store lock failed".into()))
    }

    fn has_unsaved(&self) -> bool {
        self.held().is_ok_and(|held| held.unsaved.is_some())
    }

    fn save_unsaved(&self, profile: &str, place: SignInPlace) -> audible::Result<()> {
        let mut held = self.held()?;
        let Some(credentials) = &held.unsaved else {
            return Ok(());
        };
        match place {
            SignInPlace::Keyring => self.save_to_keyring(profile, credentials)?,
            SignInPlace::File => self.file.save(profile, credentials)?,
        }
        held.saved = Some(credentials.device_serial.clone());
        held.unsaved = None;
        Ok(())
    }

    fn keyring(&self) -> audible::Result<&Arc<dyn CredentialStore>> {
        if (self.running)() {
            Ok(&self.keyring)
        } else {
            Err(audible::Error::CredentialStore(
                "no keyring is running".into(),
            ))
        }
    }

    /// Saves to the keyring. The file goes last: until then it still wins.
    fn save_to_keyring(
        &self,
        profile: &str,
        credentials: &audible::credentials::Credentials,
    ) -> audible::Result<()> {
        self.keyring()?.save(profile, credentials)?;
        self.clear_signed_out()?;
        self.file.delete(profile)
    }

    /// Removes what the keyring holds, and then the marker asking for it.
    fn clear_keyring(&self, profile: &str) -> audible::Result<()> {
        self.keyring()?.delete(profile)?;
        self.clear_signed_out()
    }

    fn mark_signed_out(&self) -> audible::Result<()> {
        crate::paths::write_private(&self.signed_out, b"").map_err(marker_error)
    }

    fn clear_signed_out(&self) -> audible::Result<()> {
        match std::fs::remove_file(&self.signed_out) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(marker_error(error)),
            _ => Ok(()),
        }
    }

    fn load_saved(
        &self,
        profile: &str,
    ) -> audible::Result<Option<audible::credentials::Credentials>> {
        if let Some(credentials) = self.file.load(profile)? {
            // Without the keyring it stays in the file until a later launch.
            let _ = self.save_to_keyring(profile, &credentials);
            return Ok(Some(credentials));
        }
        if self.signed_out.try_exists().map_err(marker_error)? {
            let _ = self.clear_keyring(profile);
            return Ok(None);
        }
        match self.keyring() {
            Ok(keyring) => keyring.load(profile),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(target_os = "linux")]
fn marker_error(error: std::io::Error) -> audible::Error {
    audible::Error::CredentialStore(format!("Signed-out marker failed: {error}"))
}

#[cfg(target_os = "linux")]
impl CredentialStore for MovedToKeyring {
    fn load(&self, profile: &str) -> audible::Result<Option<audible::credentials::Credentials>> {
        let mut held = self.held()?;
        if held.unsaved.is_some() {
            return Ok(held.unsaved.clone());
        }
        let credentials = self.load_saved(profile)?;
        held.saved = credentials.as_ref().map(|c| c.device_serial.clone());
        Ok(credentials)
    }

    fn save(
        &self,
        profile: &str,
        credentials: &audible::credentials::Credentials,
    ) -> audible::Result<()> {
        let mut held = self.held()?;
        // The listener is being asked about this one, or chose not to save it.
        if let Some(unsaved) = &mut held.unsaved
            && unsaved.device_serial == credentials.device_serial
        {
            *unsaved = credentials.clone();
            return Ok(());
        }
        let Err(error) = self.save_to_keyring(profile, credentials) else {
            held.saved = Some(credentials.device_serial.clone());
            held.unsaved = None;
            return Ok(());
        };
        if held.saved.as_ref() == Some(&credentials.device_serial) {
            // A change to the saved sign-in: only a file that is already there
            // may take it.
            return match self.file.load(profile)? {
                Some(_) => self.file.save(profile, credentials),
                None => Err(error),
            };
        }
        // A new sign-in replaces the saved one, even if it is not saved itself.
        self.mark_signed_out()?;
        self.file.delete(profile)?;
        held.saved = None;
        held.unsaved = Some(credentials.clone());
        Ok(())
    }

    fn delete(&self, profile: &str) -> audible::Result<()> {
        let mut held = self.held()?;
        // Marked first, so stopping halfway can't bring the old sign-in back.
        let marked = self.mark_signed_out();
        self.file.delete(profile)?;
        *held = Held::default();
        self.clear_keyring(profile).or(marked)
    }
}

fn store() -> anyhow::Result<Arc<dyn CredentialStore>> {
    Ok(session().clone())
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Library {
    pub items: Vec<LibraryItem>,
    /// Podcast episodes known here: the ones on the page last opened, and any
    /// played, downloaded or marked before. The library lists only their
    /// podcasts, which `parent_asin` names.
    #[serde(skip)]
    pub episodes: std::collections::HashMap<audible::Asin, LibraryItem>,
    pub marketplace: String,
    pub account_key: String,
    #[serde(skip)]
    pub offline: bool,
    /// When each book was last listened to (Unix seconds), on this Mac or
    /// any device that syncs with Audible. Books in progress are ordered by it.
    #[serde(default)]
    pub listened: std::collections::HashMap<String, i64>,
}

/// Stands in for an account where there is none: the library of someone
/// using only their own files, and everyone's places and bookmarks in their
/// own files, which stay when an Audible account is connected or signed out.
const OWN_FILES_KEY: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The library without an Audible account: the listener's own files and any
/// connected Audiobookshelf server.
pub fn own_files() -> Library {
    let mut library = Library {
        items: crate::local::library_items(),
        episodes: Default::default(),
        marketplace: String::new(),
        account_key: OWN_FILES_KEY.into(),
        offline: false,
        listened: Default::default(),
    };
    crate::abs::merge(&mut library);
    apply_local_positions(&mut library);
    library
}

impl Library {
    /// A book, or an episode known here.
    pub fn find(&self, asin: &audible::Asin) -> Option<&LibraryItem> {
        let book = self.items.iter().find(|item| &item.asin == asin);
        book.or_else(|| self.episodes.get(asin))
    }

    pub fn find_mut(&mut self, asin: &audible::Asin) -> Option<&mut LibraryItem> {
        let book = self.items.iter_mut().find(|item| &item.asin == asin);
        book.or_else(|| self.episodes.get_mut(asin))
    }

    /// Whether this is [`own_files`], with no Audible account behind it.
    pub fn is_own_files(&self) -> bool {
        self.account_key == OWN_FILES_KEY
    }

    /// Books and podcast episodes in progress, most recently listened to first;
    /// items with no known time keep their order after them. At most one
    /// (the most recently listened) episode is shown per podcast show.
    pub fn in_progress(&self) -> Vec<&LibraryItem> {
        let mut seen = std::collections::HashSet::new();
        let mut episodes: Vec<_> = self.episodes.values().collect();
        // Give episodes (stored in a HashMap) a deterministic order before stable listen-time sort.
        episodes.sort_by(|a, b| {
            b.product
                .release_date
                .cmp(&a.product.release_date)
                .then_with(|| a.asin.as_str().cmp(b.asin.as_str()))
        });
        let mut items: Vec<_> = self
            .items
            .iter()
            .chain(episodes)
            .filter(|item| {
                !crate::podcasts::has_episodes(item)
                    && crate::books::book_progress(item).unwrap_or(0.) > 0.
                    && !crate::books::book_finished(item)
                    && seen.insert(item.asin.as_str())
            })
            .collect();
        self.sort_by_listened(&mut items);
        let mut seen_shows = std::collections::HashSet::new();
        items.retain(|item| match item.parent_asin.as_deref() {
            Some(parent) if !parent.is_empty() && self.episodes.contains_key(&item.asin) => {
                seen_shows.insert(parent)
            }
            _ => true,
        });
        items
    }

    /// Most recently listened to first, keeping the order of the rest.
    pub fn sort_by_listened(&self, items: &mut [&LibraryItem]) {
        items.sort_by_key(|item| {
            std::cmp::Reverse(self.listened.get(item.asin.as_str()).copied().unwrap_or(0))
        });
    }

    /// Records listening to `asin` just now.
    pub fn mark_listened(&mut self, asin: &audible::Asin) {
        self.listened
            .insert(asin.to_string(), chrono::Utc::now().timestamp());
    }
}

fn account_directory(key: &str) -> anyhow::Result<std::path::PathBuf> {
    anyhow::ensure!(
        key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid account identifier"
    );
    Ok(crate::paths::support()?.join("Accounts").join(key))
}

/// Whose records of a book these are: the account's, or for the listener's own
/// files, no account's.
pub(crate) fn record_key<'a>(key: &'a str, asin: &audible::Asin) -> &'a str {
    if crate::local::is_local(asin) {
        OWN_FILES_KEY
    } else if crate::abs::is_abs(asin) {
        crate::abs::ABS_ACCOUNT_KEY
    } else {
        key
    }
}

/// Where a book's place or bookmarks are kept.
fn record_path(
    key: &str,
    folder: &str,
    asin: &audible::Asin,
) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(record_key(key, asin))?
        .join(folder)
        .join(format!("{asin}.json")))
}

/// Gathers the places and bookmarks in own files that earlier builds saved
/// with each account: the newest place, and every bookmark.
fn adopt_own_records(accounts: &std::path::Path) {
    let own = accounts.join(OWN_FILES_KEY);
    let entries =
        |path: std::path::PathBuf| std::fs::read_dir(path).into_iter().flatten().flatten();
    let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    for account in entries(accounts.to_owned()).map(|entry| entry.path()) {
        if account == own {
            continue;
        }
        for folder in ["Positions", "Bookmarks"] {
            for record in entries(account.join(folder)) {
                let from = record.path();
                let is_own = from
                    .file_stem()
                    .and_then(|stem| audible::Asin::new(stem.to_str()?).ok())
                    .is_some_and(|asin| crate::local::is_local(&asin));
                if !is_own || std::fs::create_dir_all(own.join(folder)).is_err() {
                    continue;
                }
                let to = own.join(folder).join(record.file_name());
                if folder == "Positions" {
                    // Renaming keeps the time, which is when it was last played.
                    if modified(&from) > modified(&to) {
                        let _ = std::fs::rename(&from, &to);
                    }
                } else if let Ok(saved) = read_bookmark_positions(&from)
                    && saved
                        .into_iter()
                        .all(|position| update_bookmark_file(&to, position, true).is_ok())
                {
                    let _ = std::fs::remove_file(&from);
                }
            }
        }
    }
}

pub(crate) fn write_json(
    path: &std::path::Path,
    value: &impl serde::Serialize,
) -> anyhow::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid cache path"))?;
    std::fs::create_dir_all(parent)?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temporary, serde_json::to_vec(value)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

/// The library as it was last saved here for an account.
fn saved_library(key: &str) -> Option<Library> {
    let bytes = std::fs::read(account_directory(key).ok()?.join("library.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Held while an account's saved library changes.
static LIBRARY_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Puts a mark Audible saved into the saved library (or kept episodes),
/// which opening the app offline shows until the next refresh.
fn keep_finished(key: &str, asin: &str, finished: bool) -> anyhow::Result<()> {
    {
        let _file = LIBRARY_FILE.lock();
        let path = account_directory(key)?.join("library.json");
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(mut library) = serde_json::from_slice::<Library>(&bytes)
            && let Some(item) = library
                .items
                .iter_mut()
                .find(|item| item.asin.as_ref() == asin)
        {
            crate::books::set_book_finished(item, finished);
            write_json(&path, &library)?;
        }
    }
    let _episodes_file = EPISODES_FILE.lock();
    let mut kept = kept_episodes(key);
    if let Some(item) = kept.iter_mut().find(|item| item.asin.as_ref() == asin) {
        crate::books::set_book_finished(item, finished);
        let _ = write_json(&episodes_path(key)?, &kept);
    }
    Ok(())
}

/// Outcome of adding an Included/Free catalog title straight to the library.
pub enum AddToLibrary {
    Added(Box<LibraryItem>),
    /// The PUT succeeded on Audible, but the item wasn't indexed/fetchable yet.
    AddedPending,
    Ineligible,
}

/// Adds a Free Tier or Plus catalog item directly to the Audible library,
/// returning the new `LibraryItem` right away (retrying once on eventual
/// consistency, or synthesizing from the catalog entry).
pub fn add_to_library(asin: &audible::Asin) -> anyhow::Result<AddToLibrary> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = signed_in("Sign in to add titles to your library")?;
    match rt.block_on(client.add_to_library(asin)) {
        Ok(()) => {}
        Err(audible::Error::Unauthorized { status: 403, .. })
        | Err(audible::Error::NotFound { .. })
        | Err(audible::Error::Api {
            status: 400..=407 | 409..=499,
            ..
        }) => return Ok(AddToLibrary::Ineligible),
        Err(error) => return Err(error.into()),
    }
    let item = match rt.block_on(client.library_item(asin)) {
        Ok(item) => Some(item),
        Err(_) => {
            std::thread::sleep(std::time::Duration::from_millis(500));
            match rt.block_on(client.library_item(asin)) {
                Ok(item) => Some(item),
                Err(_) => rt
                    .block_on(client.catalog_product(asin))
                    .ok()
                    .map(|product| LibraryItem {
                        product,
                        purchase_date: Some(chrono::Utc::now().to_rfc3339()),
                        library_status: None,
                        percent_complete: Some(0.0),
                        is_finished: Some(false),
                        listening_status: None,
                        status: Some("Active".into()),
                        origin_type: None,
                        parent_asin: None,
                        pdf_url: None,
                    }),
            }
        }
    };
    Ok(match item {
        Some(item) => AddToLibrary::Added(Box::new(item)),
        None => AddToLibrary::AddedPending,
    })
}

/// Drops titles Audible still lists after the listener has lost the right to
/// play them, such as a returned book.
fn retain_entitled(items: &mut Vec<LibraryItem>) {
    items.retain(LibraryItem::is_entitled);
}

fn fetch_library(rt: &tokio::runtime::Runtime, client: &Audible) -> anyhow::Result<Library> {
    use sha2::{Digest, Sha256};
    let credentials = rt.block_on(client.credentials());
    let account_key = hex::encode(Sha256::digest(credentials.customer_id.as_bytes()));
    let cache = account_directory(&account_key)?.join("library.json");
    let marketplace = client.marketplace().display_name().to_string();
    match rt.block_on(client.library(&Default::default())) {
        Ok(mut items) => {
            retain_entitled(&mut items);
            let mut library = Library {
                items,
                episodes: Default::default(),
                marketplace,
                account_key,
                offline: false,
                listened: Default::default(),
            };
            let synced = crate::sync::is_on(Connection::Audible);
            let mut finished_marks = Default::default();
            if synced {
                library.listened = audible_listened(rt, client, &library.items);
                finished_marks = fetch_finished_marks(rt, client);
                apply_finished_marks(&mut library.items, &finished_marks);
            } else {
                let ours = saved_library(&library.account_key);
                crate::books::keep_own_progress(
                    &mut library.items,
                    ours.as_ref().map_or(&[], |ours| &ours.items),
                );
            }
            // Before they are sent below: a mark Audible takes is no longer
            // pending, and the list read above doesn't have it yet.
            apply_pending_finished(&mut library);
            remember_account(&library.account_key);
            let mut kept = kept_episodes(&library.account_key);
            if synced {
                discover_in_progress_audible_episodes(
                    rt,
                    client,
                    &library.items,
                    &finished_marks,
                    &mut kept,
                    &mut library.listened,
                );
            }
            apply_finished_marks(&mut kept, &finished_marks);
            // Write library.json after podcast discovery so episode `listened`
            // timestamps are persisted for instant cold-start ordering, merging
            // any newer timestamps written concurrently during refresh.
            {
                let _file = LIBRARY_FILE.lock();
                if let Ok(bytes) = std::fs::read(&cache)
                    && let Ok(on_disk) = serde_json::from_slice::<Library>(&bytes)
                {
                    for (asin, ts) in on_disk.listened {
                        let entry = library.listened.entry(asin).or_default();
                        *entry = (*entry).max(ts);
                    }
                }
                let _ = write_json(&cache, &library);
            }
            if !kept.is_empty() {
                let _ep_file = EPISODES_FILE.lock();
                // Merge with any concurrent keep_episodes/keep_finished writes made during refresh.
                let mut on_disk = kept_episodes(&library.account_key);
                for ep in &kept {
                    if let Some(slot) = on_disk.iter_mut().find(|k| k.asin == ep.asin) {
                        let mut merged = ep.clone();
                        if merged.product.runtime_length_min.unwrap_or(0) == 0
                            && slot.product.runtime_length_min.unwrap_or(0) > 0
                        {
                            merged.product.runtime_length_min = slot.product.runtime_length_min;
                        }
                        *slot = merged;
                    } else {
                        on_disk.push(ep.clone());
                    }
                }
                if let Ok(path) = episodes_path(&library.account_key) {
                    let _ = write_json(&path, &on_disk);
                }
                kept = on_disk;
            }
            let started = library.items.iter().cloned().chain(kept.iter().cloned());
            send_pending_positions(
                &library.account_key,
                started,
                |asins| rt.block_on(client.last_positions(asins)),
                |asin, millis| rt.block_on(client.set_last_position(asin, millis)),
            );
            let _ = crate::abs::refresh();
            crate::local::merge(&mut library.items);
            crate::abs::merge(&mut library);
            library
                .episodes
                .extend(kept.into_iter().map(|item| (item.asin.clone(), item)));
            apply_local_positions(&mut library);
            apply_pending_finished(&mut library);
            send_pending_finished_in_background(&library.account_key);
            send_pending_stats_in_background(&library.account_key);
            Ok(library)
        }
        Err(error) => {
            if let Ok(bytes) = std::fs::read(cache)
                && let Ok(mut library) = serde_json::from_slice::<Library>(&bytes)
                && library.account_key == account_key
            {
                retain_entitled(&mut library.items);
                library.offline = true;
                crate::local::merge(&mut library.items);
                crate::abs::merge(&mut library);
                add_kept_episodes(&mut library);
                apply_local_positions(&mut library);
                apply_pending_finished(&mut library);
                return Ok(library);
            }
            Err(error.into())
        }
    }
}

/// Audible's "Mark as finished" list is the record of what the listener
/// marked, on any device; the library's own flags can lag behind it. Titles
/// never marked keep the library's flags. Unreachable: the flags stand.
fn fetch_finished_marks(
    rt: &tokio::runtime::Runtime,
    client: &Audible,
) -> std::collections::HashMap<audible::Asin, bool> {
    rt.block_on(client.finished_statuses())
        .unwrap_or_default()
        .into_iter()
        .map(|status| (status.asin, status.is_marked_as_finished))
        .collect()
}

fn apply_finished_marks(
    items: &mut [LibraryItem],
    marks: &std::collections::HashMap<audible::Asin, bool>,
) {
    if marks.is_empty() {
        return;
    }
    for item in items {
        if let Some(finished) = marks.get(&item.asin) {
            crate::books::set_book_finished(item, *finished);
        }
    }
}

/// Finished marks made on this Mac that Audible hasn't taken yet, by ASIN.
fn pending_finished_path(key: &str) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(key)?.join("finished-pending.json"))
}

fn pending_finished(key: &str) -> std::collections::BTreeMap<String, bool> {
    pending_finished_path(key)
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

static FINISHED_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn update_pending_finished(
    key: &str,
    change: impl FnOnce(&mut std::collections::BTreeMap<String, bool>),
) -> anyhow::Result<()> {
    let _guard = FINISHED_LOCK.lock();
    let mut pending = pending_finished(key);
    change(&mut pending);
    let path = pending_finished_path(key)?;
    if pending.is_empty() {
        let _ = std::fs::remove_file(path);
        Ok(())
    } else {
        write_json(&path, &pending)
    }
}

/// A mark still waiting to reach Audible shows as made.
fn apply_pending_finished(library: &mut Library) {
    let pending = pending_finished(&library.account_key);
    for item in library
        .items
        .iter_mut()
        .chain(library.episodes.values_mut())
    {
        if let Some(finished) = pending.get(item.asin.as_ref()) {
            crate::books::set_book_finished(item, *finished);
        }
    }
}

/// Held while a mark is sent and read back, so an older mark can't be sent
/// again over a newer one.
static FINISHED_SENDS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Marks Audible accepted but didn't save. They wait for the next launch
/// instead of being sent at every refresh.
static UNSAVED_MARKS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Whether Audible turned the mark down for good, so sending it again is
/// no use.
pub(crate) fn mark_refused(error: &audible::Error) -> bool {
    matches!(
        error,
        audible::Error::NotFound { .. }
            | audible::Error::Api {
                status: 400..=499,
                ..
            }
    )
}

/// Sends a pending mark with `send`, unless a newer choice replaced it or it
/// was already sent. It stays pending until Audible saves or refuses it.
fn deliver_finished(
    key: &str,
    asin: &str,
    finished: bool,
    send: impl FnOnce() -> audible::Result<()>,
) -> audible::Result<()> {
    let _one_at_a_time = FINISHED_SENDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if pending_finished(key).get(asin) != Some(&finished) {
        return Ok(());
    }
    let result = send();
    if result.is_ok() {
        // Without a saved library there is nothing to correct.
        let _ = keep_finished(key, asin, finished);
    }
    if result.as_ref().map_or_else(mark_refused, |()| true) {
        let _ = update_pending_finished(key, |pending| {
            if pending.get(asin) == Some(&finished) {
                pending.remove(asin);
            }
        });
    }
    result
}

/// Sends the marks that failed to send earlier (offline, say), away from the
/// library's own loading.
fn send_pending_finished_in_background(key: &str) {
    if !crate::sync::is_on(Connection::Audible) || pending_finished(key).is_empty() {
        return;
    }
    let key = key.to_owned();
    std::thread::spawn(move || {
        let sent = (|| -> anyhow::Result<()> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let _guard = rt.enter();
            if let Some(client) = Audible::from_store(store()?, PROFILE)? {
                send_pending_finished(&key, |asin, finished| {
                    rt.block_on(client.set_finished(asin, finished))
                });
            }
            Ok(())
        })();
        if let Err(error) = sent {
            eprintln!("Could not send finished marks: {error}");
        }
    });
}

fn send_pending_finished(
    key: &str,
    mut send: impl FnMut(&audible::Asin, bool) -> audible::Result<()>,
) {
    for (asin, finished) in pending_finished(key) {
        let Ok(parsed) = audible::Asin::new(asin.clone()) else {
            let _ = update_pending_finished(key, |pending| {
                pending.remove(&asin);
            });
            continue;
        };
        if UNSAVED_MARKS
            .lock()
            .is_ok_and(|unsaved| unsaved.contains(&asin))
        {
            continue;
        }
        // Sync may be turned off partway. The rest waits.
        if !crate::sync::is_on(Connection::Audible) {
            return;
        }
        match deliver_finished(key, &asin, finished, || send(&parsed, finished)) {
            Ok(()) => {}
            Err(error) if mark_refused(&error) => {}
            // Accepted, but it never read back.
            Err(audible::Error::Api { status: 200, .. }) => {
                if let Ok(mut unsaved) = UNSAVED_MARKS.lock() {
                    unsaved.insert(asin);
                }
            }
            // Offline or signed out: the rest would fail the same way.
            Err(_) => return,
        }
    }
}

/// Marks a book finished or unfinished on Audible. The mark is kept on this
/// Mac first, so it holds through a refresh and is sent again later if
/// Audible can't be reached now, or once its sync is turned on.
fn set_finished(key: &str, asin: &audible::Asin, finished: bool) -> anyhow::Result<()> {
    if crate::local::is_local(asin) {
        return crate::local::set_finished(asin, finished);
    }
    if crate::abs::is_abs(asin) {
        return crate::abs::set_finished(asin, finished);
    }
    if !crate::sync::is_on(Connection::Audible) {
        return Ok(());
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to sync finished books"))?;
    deliver_finished(key, asin.as_ref(), finished, || {
        rt.block_on(client.set_finished(asin, finished))
    })?;
    Ok(())
}

/// Keeps the marks of the Audible books here until they're sent.
fn keep_marks<'a>(
    key: &str,
    asins: impl Iterator<Item = &'a audible::Asin>,
    finished: bool,
) -> anyhow::Result<()> {
    let asins: Vec<_> = asins
        .filter(|asin| !crate::local::is_local(asin) && !crate::abs::is_abs(asin))
        .map(ToString::to_string)
        .collect();
    if asins.is_empty() {
        return Ok(());
    }
    if let Ok(mut unsaved) = UNSAVED_MARKS.lock() {
        for asin in &asins {
            unsaved.remove(asin.as_str());
        }
    }
    update_pending_finished(key, |pending| {
        pending.extend(asins.into_iter().map(|asin| (asin, finished)));
    })
}

/// Which request last marked each book, as a mark still waiting its turn gives way to a later one.
static LAST_MARKED: std::sync::Mutex<(u64, std::collections::BTreeMap<String, u64>)> =
    std::sync::Mutex::new((0, std::collections::BTreeMap::new()));

fn claim_marks<'a>(asins: impl Iterator<Item = &'a audible::Asin>) -> u64 {
    let mut last = LAST_MARKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    last.0 += 1;
    let request = last.0;
    last.1.extend(asins.map(|asin| (asin.to_string(), request)));
    request
}

fn still_wanted(asin: &audible::Asin, request: u64) -> bool {
    let last = LAST_MARKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    last.1.get(asin.as_ref()) == Some(&request)
}

static MARKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Marks books one after another, each going back to its place in milliseconds if it
/// has one here. A later request, such as an undo, takes its books over from this one,
/// and they are left out of the results.
pub fn set_all_finished(
    key: &str,
    mut books: Vec<(audible::Asin, Option<u64>)>,
    finished: bool,
) -> Vec<(audible::Asin, anyhow::Result<()>)> {
    // Audible's are slow to confirm and already kept here, so the others don't wait for them.
    books.sort_by_key(|(asin, _)| !crate::local::is_local(asin) && !crate::abs::is_abs(asin));
    let request = claim_marks(books.iter().map(|(asin, _)| asin));
    // Before its turn, so they hold through a refresh and a quit.
    let kept = keep_marks(key, books.iter().map(|(asin, _)| asin), finished)
        .map_err(|error| error.to_string());
    let _turn = MARKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut results = Vec::new();
    for (asin, place) in books {
        if !still_wanted(&asin, request) {
            continue;
        }
        let mut result = match &kept {
            Err(error) if !crate::local::is_local(&asin) && !crate::abs::is_abs(&asin) => {
                Err(anyhow::anyhow!("{error}"))
            }
            _ => set_finished(key, &asin, finished),
        };
        if let Some(millis) = place.filter(|_| crate::abs::is_abs(&asin)) {
            result = result.and(if syncs(&asin) {
                crate::abs::sync_position(&asin, millis)
            } else {
                crate::abs::keep_position(&asin, millis);
                Ok(())
            });
        }
        results.push((asin, result));
    }
    results
}

/// Maximum offline listening segments kept on disk per account.
const MAX_PENDING_STATS: usize = 200;

static STATS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static STATS_SENDS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn pending_stats_path(key: &str) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(key)?.join("listening-stats-pending.json"))
}

fn pending_stats(key: &str) -> Vec<audible::api::stats::ListeningEvent> {
    pending_stats_path(key)
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn update_pending_stats(
    key: &str,
    change: impl FnOnce(&mut Vec<audible::api::stats::ListeningEvent>),
) -> anyhow::Result<()> {
    let _guard = STATS_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut pending = pending_stats(key);
    change(&mut pending);
    if pending.len() > MAX_PENDING_STATS {
        let drop_count = pending.len() - MAX_PENDING_STATS;
        pending.drain(..drop_count);
    }
    let path = pending_stats_path(key)?;
    if pending.is_empty() {
        let _ = std::fs::remove_file(path);
        Ok(())
    } else {
        write_json(&path, &pending)
    }
}

/// Best-effort IANA timezone name for Audible's daily listening stats
/// (e.g. `Asia/Kolkata`, `America/New_York`), falling back to `UTC`.
pub(crate) fn local_iana_timezone() -> String {
    if let Ok(tz) = std::env::var("TZ") {
        let trimmed = tz.trim();
        if !trimmed.is_empty() && !trimmed.starts_with(':') {
            return trimmed.to_owned();
        }
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        let text = target.to_string_lossy();
        if let Some((_, zone)) = text.split_once("zoneinfo/")
            && !zone.is_empty()
        {
            return zone.to_owned();
        }
    }
    if let Ok(text) = std::fs::read_to_string("/etc/timezone") {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    "UTC".to_owned()
}

fn stats_permanently_refused(error: &audible::Error) -> bool {
    matches!(
        error,
        audible::Error::NotFound { .. }
            | audible::Error::Unauthorized { status: 403, .. }
            | audible::Error::Api {
                status: 400..=407 | 409..=499,
                ..
            }
    )
}

/// Queues a completed listening segment on disk and flushes pending segments
/// to Audible in the background so listening counts toward daily minutes and streaks.
/// Nothing is kept while Audible's sync is off, so it can't be counted later.
pub fn record_listening(key: &str, event: audible::api::stats::ListeningEvent) {
    if Connection::of(&event.asin) != Some(Connection::Audible)
        || !crate::sync::is_on(Connection::Audible)
    {
        return;
    }
    if update_pending_stats(key, |pending| pending.push(event)).is_ok() {
        send_pending_stats_in_background(key);
    }
}

fn send_pending_stats_in_background(key: &str) {
    if !crate::sync::is_on(Connection::Audible) || pending_stats(key).is_empty() {
        return;
    }
    let key = key.to_owned();
    std::thread::spawn(move || {
        let _one_at_a_time = STATS_SENDS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let batch = pending_stats(&key);
        if batch.is_empty() || !crate::sync::is_on(Connection::Audible) {
            return;
        }
        let result = (|| -> audible::Result<()> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(audible::Error::Io)?;
            let _guard = rt.enter();
            let Some(store) = store().ok() else {
                return Ok(());
            };
            let Some(client) = Audible::from_store(store, PROFILE)? else {
                return Ok(());
            };
            rt.block_on(client.record_listening(&batch))
        })();
        if result
            .as_ref()
            .map_or_else(stats_permanently_refused, |()| true)
        {
            let count = batch.len();
            let _ = update_pending_stats(&key, |pending| {
                if pending.len() >= count && pending[..count] == batch[..] {
                    pending.drain(..count);
                }
            });
        }
    });
}

/// When Audible last received a place for each book in progress, from
/// whichever device. Empty when Audible can't be reached: the order then
/// falls back to listening on this Mac.
fn audible_listened(
    rt: &tokio::runtime::Runtime,
    client: &Audible,
    items: &[LibraryItem],
) -> std::collections::HashMap<String, i64> {
    let asins: Vec<_> = items
        .iter()
        .filter(|item| {
            crate::books::book_progress(item).unwrap_or(0.) > 0.
                && !crate::books::book_finished(item)
        })
        .map(|item| item.asin.clone())
        .collect();
    if asins.is_empty() {
        return Default::default();
    }
    let Ok(positions) = rt.block_on(client.last_positions(&asins)) else {
        return Default::default();
    };
    positions
        .into_iter()
        .filter_map(|title| {
            let time = parse_audible_time(title.last_position_heard.last_updated.as_deref()?)?;
            Some((title.asin.to_string(), time))
        })
        .collect()
}

/// Throttle cross-device podcast show scans so 60-second library refreshes stay fast.
static LAST_PODCAST_DISCOVERY: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);
const PODCAST_DISCOVERY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const DISCOVERY_EPISODES_PER_SHOW: usize = 20;

/// Checks already-kept episodes and (throttled) the newest episodes of owned
/// Audible podcast shows for episodes started on other devices.
fn discover_in_progress_audible_episodes(
    rt: &tokio::runtime::Runtime,
    client: &Audible,
    items: &[LibraryItem],
    finished_marks: &std::collections::HashMap<audible::Asin, bool>,
    kept: &mut Vec<LibraryItem>,
    listened: &mut std::collections::HashMap<String, i64>,
) {
    // Refresh positions on already-kept unfinished episodes.
    let kept_asins: Vec<_> = kept
        .iter()
        .filter(|e| !crate::books::book_finished(e) && finished_marks.get(&e.asin) != Some(&true))
        .map(|e| e.asin.clone())
        .collect();
    if !kept_asins.is_empty()
        && let Ok(places) = rt.block_on(client.last_positions(&kept_asins))
    {
        for place in places {
            if let Some(ts) = place
                .last_position_heard
                .last_updated
                .as_deref()
                .and_then(parse_audible_time)
            {
                let entry = listened.entry(place.asin.to_string()).or_default();
                *entry = (*entry).max(ts);
            }
            if let Some(millis) = place.last_position_heard.position()
                && let Some(item) = kept.iter_mut().find(|item| item.asin == place.asin)
            {
                crate::books::apply_position(item, millis, None);
            }
        }
    }
    let shows: Vec<_> = items
        .iter()
        .filter(|item| crate::podcasts::has_episodes(item))
        .take(10)
        .collect();
    if shows.is_empty() {
        return;
    }
    {
        let mut last = LAST_PODCAST_DISCOVERY
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|at| at.elapsed() < PODCAST_DISCOVERY_INTERVAL) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    // Fetch show pages with bounded concurrency (4 at a time).
    let pages: Vec<_> = rt.block_on(async {
        let mut out = Vec::with_capacity(shows.len());
        for batch in shows.chunks(4) {
            let mut handles = Vec::with_capacity(batch.len());
            for &show in batch {
                let c = client.clone();
                let asin = show.asin.clone();
                handles.push(tokio::spawn(async move {
                    c.episodes(&asin, EpisodeOrder::NewestFirst, None)
                        .await
                        .ok()
                }));
            }
            for (&show, handle) in batch.iter().zip(handles) {
                if let Ok(Some(page)) = handle.await {
                    out.push((
                        show,
                        page.episodes
                            .into_iter()
                            .take(DISCOVERY_EPISODES_PER_SHOW)
                            .collect::<Vec<_>>(),
                    ));
                }
            }
        }
        out
    });
    let mut candidates: Vec<LibraryItem> = Vec::new();
    for (show, products) in pages {
        let show_title = show.title.as_deref().filter(|t| !t.trim().is_empty());
        let contributor = show_title.map(|name| audible::models::Contributor {
            asin: Some(show.asin.to_string()),
            name: name.to_owned(),
        });
        for product in products {
            if kept.iter().any(|k| k.asin == product.asin)
                || finished_marks.get(&product.asin) == Some(&true)
            {
                continue;
            }
            let authors = match &contributor {
                Some(c) => vec![c.clone()],
                None => product.authors,
            };
            candidates.push(LibraryItem {
                product: audible::models::Product {
                    authors,
                    narrators: Vec::new(),
                    ..product
                },
                purchase_date: None,
                library_status: None,
                percent_complete: None,
                is_finished: None,
                listening_status: None,
                status: None,
                origin_type: None,
                parent_asin: Some(show.asin.to_string()),
                pdf_url: None,
            });
        }
    }
    if candidates.is_empty() {
        return;
    }
    let asins: Vec<_> = candidates.iter().map(|c| c.asin.clone()).collect();
    let Ok(places) = rt.block_on(client.last_positions(&asins)) else {
        return;
    };
    for place in places {
        let Some(millis) = place.last_position_heard.position().filter(|&ms| ms > 0) else {
            continue;
        };
        if let Some(pos) = candidates.iter().position(|c| c.asin == place.asin) {
            let mut ep = candidates.swap_remove(pos);
            crate::books::apply_position(&mut ep, millis, None);
            if !crate::books::book_finished(&ep) {
                if let Some(ts) = place
                    .last_position_heard
                    .last_updated
                    .as_deref()
                    .and_then(parse_audible_time)
                {
                    let entry = listened.entry(ep.asin.to_string()).or_default();
                    *entry = (*entry).max(ts);
                }
                kept.push(ep);
            }
        }
    }
}

/// Audible's `last_updated`: RFC 3339, or `2024-01-01 12:34:56.789` in UTC.
fn parse_audible_time(text: &str) -> Option<i64> {
    if let Ok(time) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(time.timestamp());
    }
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
        .ok()
        .map(|time| time.and_utc().timestamp())
}

/// Shows places saved on this Mac in the library's progress. Audible's
/// figure lags behind (and misses places it hasn't received yet), so a local
/// place wins while it is waiting to sync or is further along; a place
/// further along on Audible (another device) keeps Audible's figure.
fn apply_local_positions(library: &mut Library) {
    static ADOPTED: std::sync::Once = std::sync::Once::new();
    ADOPTED.call_once(|| {
        if let Ok(support) = crate::paths::support() {
            adopt_own_records(&support.join("Accounts"));
        }
    });
    for item in library
        .items
        .iter_mut()
        .chain(library.episodes.values_mut())
    {
        if let Some(saved_at) = apply_local_position(&library.account_key, item) {
            let listened = library.listened.entry(item.asin.to_string()).or_default();
            *listened = (*listened).max(saved_at);
        }
    }
}

/// [`apply_local_positions`] for one book. Returns when it was last listened
/// to on this Mac, in Unix seconds.
fn apply_local_position(key: &str, item: &mut LibraryItem) -> Option<i64> {
    let saved = local_position(key, &item.asin)?;
    let audible = crate::books::book_progress(item).unwrap_or(0.);
    let mut local = item.clone();
    crate::books::apply_position(&mut local, saved.millis, None);
    if saved.pending || crate::books::book_progress(&local).unwrap_or(0.) > audible {
        *item = local;
    }
    // The place's file is rewritten each time listening saves it, so its
    // time is when the book was last listened to on this Mac.
    let modified = std::fs::metadata(position_path(key, &item.asin).ok()?)
        .ok()?
        .modified()
        .ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_secs() as i64)
}

/// Held while an account's saved episodes change.
static EPISODES_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn episodes_path(key: &str) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(key)?.join("episodes.json"))
}

/// The Audible episodes played, downloaded or marked on this Mac. Audible's
/// library doesn't list them, so this is what knows a download's name.
fn kept_episodes(key: &str) -> Vec<LibraryItem> {
    episodes_path(key)
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn add_kept_episodes(library: &mut Library) {
    let kept = kept_episodes(&library.account_key);
    library
        .episodes
        .extend(kept.into_iter().map(|item| (item.asin.clone(), item)));
}

/// Remembers Audible episodes and any known `listened` timestamps for the next
/// cold launch so recently listened podcasts appear immediately before refresh.
/// Audiobookshelf's episodes are saved with the server's books.
pub fn keep_episodes(
    key: &str,
    episodes: Vec<LibraryItem>,
    listened: Vec<(String, i64)>,
) -> anyhow::Result<()> {
    let episodes: Vec<_> = episodes
        .into_iter()
        .filter(|ep| !crate::abs::is_abs(&ep.asin))
        .collect();
    if !episodes.is_empty() {
        let _file = EPISODES_FILE.lock();
        let mut kept = kept_episodes(key);
        for episode in episodes {
            kept.retain(|item| item.asin != episode.asin);
            kept.push(episode);
        }
        write_json(&episodes_path(key)?, &kept)?;
    }
    let listened: Vec<_> = listened
        .into_iter()
        .filter(|(asin, ts)| {
            *ts > 0 && !audible::Asin::new(asin).is_ok_and(|id| crate::abs::is_abs(&id))
        })
        .collect();
    if !listened.is_empty() {
        let _file = LIBRARY_FILE.lock();
        let path = account_directory(key)?.join("library.json");
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(mut library) = serde_json::from_slice::<Library>(&bytes)
        {
            let mut changed = false;
            for (asin, ts) in listened {
                let entry = library.listened.entry(asin).or_default();
                if ts > *entry {
                    *entry = ts;
                    changed = true;
                }
            }
            if changed {
                let _ = write_json(&path, &library);
            }
        }
    }
    Ok(())
}

/// Some of a podcast's episodes, with how far the listener is in each.
pub struct Episodes {
    pub items: Vec<LibraryItem>,
    /// How many the podcast has.
    pub total: usize,
    pub next: Option<EpisodeCursor>,
    /// Unix seconds when each episode was last listened to, when known.
    pub listened: std::collections::HashMap<String, i64>,
}

/// A podcast's episodes: the first in `order`, or the ones `after` says.
pub fn episodes(
    key: &str,
    podcast: &LibraryItem,
    order: EpisodeOrder,
    after: Option<EpisodeCursor>,
) -> anyhow::Result<Episodes> {
    let mut found = if crate::abs::is_abs(&podcast.asin) {
        let (mut items, listened) = crate::abs::episodes(&podcast.asin)?;
        if order == EpisodeOrder::OldestFirst {
            items.reverse();
        }
        Episodes {
            total: items.len(),
            items,
            next: None,
            listened,
        }
    } else {
        let mut found = audible_episodes(podcast, order, after)?;
        if !crate::sync::is_on(Connection::Audible) {
            crate::books::keep_own_progress(&mut found.items, &kept_episodes(key));
            found.listened.clear();
        }
        found
    };
    let pending = pending_finished(key);
    for item in &mut found.items {
        if let Some(saved_at) = apply_local_position(key, item) {
            let entry = found.listened.entry(item.asin.to_string()).or_default();
            *entry = (*entry).max(saved_at);
        }
        if let Some(finished) = pending.get(item.asin.as_ref()) {
            crate::books::set_book_finished(item, *finished);
        }
    }
    Ok(found)
}

fn audible_episodes(
    podcast: &LibraryItem,
    order: EpisodeOrder,
    after: Option<EpisodeCursor>,
) -> anyhow::Result<Episodes> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = signed_in("Sign in to see this podcast’s episodes")?;
    let page = rt.block_on(client.episodes(&podcast.asin, order, after))?;
    let show_title = podcast.title.as_deref().filter(|t| !t.trim().is_empty());
    let show = show_title.map(|name| audible::models::Contributor {
        asin: Some(podcast.asin.to_string()),
        name: name.to_owned(),
    });
    let mut items: Vec<_> = page
        .episodes
        .into_iter()
        .map(|product| {
            let authors = match &show {
                Some(show) => vec![show.clone()],
                None => product.authors,
            };
            LibraryItem {
                product: audible::models::Product {
                    authors,
                    narrators: Vec::new(),
                    ..product
                },
                purchase_date: None,
                library_status: None,
                percent_complete: None,
                is_finished: None,
                listening_status: None,
                status: None,
                origin_type: None,
                parent_asin: Some(podcast.asin.to_string()),
                pdf_url: None,
            }
        })
        .collect();
    let asins: Vec<_> = items.iter().map(|item| item.asin.clone()).collect();
    let (places, statuses) = rt.block_on(async {
        tokio::join!(
            async {
                if asins.is_empty() {
                    Ok(Vec::new())
                } else {
                    client.last_positions(&asins).await
                }
            },
            client.finished_statuses(),
        )
    });
    let mut listened = std::collections::HashMap::new();
    if let Ok(places) = places {
        for place in places {
            if let Some(ts) = place
                .last_position_heard
                .last_updated
                .as_deref()
                .and_then(parse_audible_time)
            {
                listened.insert(place.asin.to_string(), ts);
            }
            if let Some(millis) = place.last_position_heard.position()
                && let Some(item) = items.iter_mut().find(|item| item.asin == place.asin)
            {
                crate::books::apply_position(item, millis, None);
            }
        }
    }
    if let Ok(statuses) = statuses {
        let marks: std::collections::HashMap<_, _> = statuses
            .into_iter()
            .map(|status| (status.asin, status.is_marked_as_finished))
            .collect();
        for item in &mut items {
            if let Some(finished) = marks.get(&item.asin) {
                crate::books::set_book_finished(item, *finished);
            }
        }
    }
    Ok(Episodes {
        items,
        total: page.total as usize,
        next: page.next,
        listened,
    })
}

/// Where the signed-in account's key is kept, so launch can show its saved
/// library before the Keychain and Audible answer.
fn last_account_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::paths::support()?
        .join("Accounts")
        .join("last-account"))
}

fn remember_account(key: &str) {
    if let Ok(path) = last_account_path() {
        let _ = std::fs::write(path, key);
    }
}

/// The library saved on this Mac for the account signed in last time, read
/// from disk only: launch shows it at once while [`restore`] runs.
pub fn cached() -> Option<Library> {
    if std::env::var_os("BETTER_AUDIBLE_SMOKE_TEST").is_some() {
        return None;
    }
    let Some(key) = last_account_path()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
    else {
        return crate::abs::is_connected().then(own_files);
    };
    let key = key.trim();
    let Some(bytes) = account_directory(key)
        .ok()
        .and_then(|d| std::fs::read(d.join("library.json")).ok())
    else {
        return crate::abs::is_connected().then(own_files);
    };
    let mut library = serde_json::from_slice::<Library>(&bytes).ok()?;
    if library.account_key != key {
        return crate::abs::is_connected().then(own_files);
    }
    retain_entitled(&mut library.items);
    crate::local::merge(&mut library.items);
    crate::abs::merge(&mut library);
    add_kept_episodes(&mut library);
    apply_local_positions(&mut library);
    apply_pending_finished(&mut library);
    Some(library)
}

/// Fetches the library again for a signed-in session, without asking the
/// Keychain anew after a denial (unlike [`restore`]).
pub fn refresh() -> anyhow::Result<Option<Library>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let Some(client) = Audible::from_store(store()?, PROFILE)? else {
        if crate::abs::is_connected() {
            let _ = crate::abs::refresh();
            return Ok(Some(own_files()));
        }
        return Ok(None);
    };
    fetch_library(&rt, &client).map(Some)
}

/// Signs out of the current store: removes this Mac from the Amazon
/// account's devices when online, then deletes the saved sign-in. Downloads
/// stay on disk.
pub fn sign_out() -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    if let Ok(path) = last_account_path() {
        let _ = std::fs::remove_file(path);
    }
    sign_out_of(&rt, store()?)
}

fn sign_out_of(
    rt: &tokio::runtime::Runtime,
    store: Arc<dyn CredentialStore>,
) -> anyhow::Result<()> {
    let Ok(Some(client)) = Audible::from_store(store.clone(), PROFILE) else {
        // None to be seen, or it can't be read: a keyring that is missing or
        // locked now must not sign back in later.
        return Ok(store.delete(PROFILE)?);
    };
    if rt.block_on(client.sign_out(true)).is_err() {
        // Offline or the token expired: still forget the sign-in here.
        store.delete(PROFILE)?;
    }
    Ok(())
}

pub fn restore() -> anyhow::Result<Option<Library>> {
    if std::env::var_os("BETTER_AUDIBLE_SMOKE_TEST").is_some() {
        return Ok(None);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    // Launch and "Try loading again" are the moments to ask the Keychain anew.
    session().retry();
    let Some(client) = Audible::from_store(store()?, PROFILE)? else {
        if crate::abs::is_connected() {
            let _ = crate::abs::refresh();
            return Ok(Some(own_files()));
        }
        return Ok(None);
    };
    fetch_library(&rt, &client).map(Some)
}

/// Whether a sign-in is saved here, even if its library didn't load.
pub fn has_sign_in() -> bool {
    store().is_ok_and(|store| store.load(PROFILE).is_ok_and(|saved| saved.is_some()))
}

pub fn sign_in(session: LoginSession, redirect: String) -> anyhow::Result<Library> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let client = rt.block_on(Audible::sign_in(&session, &redirect, store()?, PROFILE))?;
    fetch_library(&rt, &client)
}

/// Where an account's downloaded books live.
pub fn books_directory(key: &str) -> Option<std::path::PathBuf> {
    account_directory(key)
        .ok()
        .map(|directory| directory.join("Books"))
}

pub fn downloaded_path(key: &str, asin: &audible::Asin) -> Option<std::path::PathBuf> {
    if crate::local::is_local(asin) {
        return crate::local::file(asin);
    }
    if crate::abs::is_abs(asin) {
        return crate::abs::downloaded_path(asin);
    }
    let directory = books_directory(key)?;
    playable_path(&directory, asin)
}

fn playable_path(directory: &std::path::Path, asin: &audible::Asin) -> Option<std::path::PathBuf> {
    ["m4b", "m4a"]
        .iter()
        .map(|extension| directory.join(format!("{asin}.{extension}")))
        .find(|path| path.is_file())
}

/// "314 MB", "1.2 GB".
pub fn size_label(bytes: u64) -> String {
    const GB: f64 = 1024. * 1024. * 1024.;
    const MB: f64 = 1024. * 1024.;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else {
        format!("{:.0} MB", bytes / MB)
    }
}

/// A downloaded book and the space it takes.
#[derive(Clone, Debug)]
pub struct DownloadedBook {
    pub asin: audible::Asin,
    pub bytes: u64,
}

/// Every downloaded book for the account, largest first.
pub fn downloaded_books(key: &str) -> Vec<DownloadedBook> {
    let mut books: Vec<_> = books_directory(key)
        .and_then(|directory| std::fs::read_dir(directory).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            if extension != "m4b" && extension != "m4a" {
                return None;
            }
            let asin = audible::Asin::new(path.file_stem()?.to_str()?).ok()?;
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            Some(DownloadedBook { asin, bytes })
        })
        .collect();
    books.extend(crate::abs::downloaded_books());
    books.sort_by_key(|book| std::cmp::Reverse(book.bytes));
    books
}

/// Deletes a book's audio and any leftovers of an interrupted download
/// (`.aaxc`, `.aax`, `.part`). Positions, bookmarks and read-along
/// transcripts stay, so a re-download picks up where it was.
pub fn remove_download(key: &str, asin: &audible::Asin) -> anyhow::Result<u64> {
    if crate::abs::is_abs(asin) {
        return crate::abs::remove_download(asin);
    }
    let directory = books_directory(key).ok_or_else(|| anyhow::anyhow!("No books folder"))?;
    let Ok(entries) = std::fs::read_dir(&directory) else {
        return Ok(0);
    };
    let prefix = asin.to_string();
    let mut freed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        // "<asin>.m4b", "<asin>.aaxc", "<asin>.aaxc.part", …
        if name.split('.').next() != Some(prefix.as_str()) {
            continue;
        }
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        std::fs::remove_file(entry.path())?;
        freed += bytes;
    }
    Ok(freed)
}

/// The signed-in client, for work that needs its own runtime (streaming).
pub(crate) fn client() -> anyhow::Result<Audible> {
    signed_in("Sign in to play books")
}

/// A client that shares the content references saving a place needs, which
/// opening a book has already fetched. `otherwise` is the error when nobody
/// is signed in.
fn signed_in(otherwise: &'static str) -> anyhow::Result<Audible> {
    static ACRS: std::sync::OnceLock<audible::client::AcrCache> = std::sync::OnceLock::new();
    Ok(Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!(otherwise))?
        .with_acr_cache(ACRS.get_or_init(Default::default).clone()))
}

pub fn download(
    key: &str,
    asin: audible::Asin,
    quality: DownloadQuality,
    progress: Arc<std::sync::Mutex<audible::DownloadEvent>>,
) -> anyhow::Result<std::path::PathBuf> {
    if crate::abs::is_abs(&asin) {
        return crate::abs::download(&asin, progress);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to download books"))?;
    let mut request = audible::DownloadRequest::new(asin, account_directory(key)?.join("Books"));
    request.quality = quality.audible();
    request.progress = Some(Arc::new(move |event| {
        if let Ok(mut current) = progress.lock() {
            *current = event;
        }
    }));
    let asin = request.asin.clone();
    let path = rt.block_on(client.download_book(request))?.path;
    crate::streaming::forget(key, &asin);
    Ok(path)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedPosition {
    millis: u64,
    /// Audible hasn't taken this place yet.
    pending: bool,
    /// The last place Audible took from here, while a newer one is pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent: Option<u64>,
}
impl SavedPosition {
    /// The place Audible and this computer last agreed on.
    fn agreed(&self) -> Option<u64> {
        if self.pending {
            self.sent
        } else {
            Some(self.millis)
        }
    }
}
fn position_path(key: &str, asin: &audible::Asin) -> anyhow::Result<std::path::PathBuf> {
    record_path(key, "Positions", asin)
}
fn local_position(key: &str, asin: &audible::Asin) -> Option<SavedPosition> {
    serde_json::from_slice(&std::fs::read(position_path(key, asin).ok()?).ok()?).ok()
}

/// The place kept here and when it was saved (Unix seconds), which is when
/// the book was last listened to on this Mac.
fn kept_position(key: &str, asin: &audible::Asin) -> Option<(SavedPosition, i64)> {
    let saved = local_position(key, asin)?;
    let modified = std::fs::metadata(position_path(key, asin).ok()?)
        .and_then(|file| file.modified())
        .ok()?;
    let at = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((saved, at.as_secs() as i64))
}

/// The place kept here in an Audiobookshelf book.
pub(crate) fn abs_place(asin: &audible::Asin) -> Option<u64> {
    local_position(crate::abs::ABS_ACCOUNT_KEY, asin).map(|place| place.millis)
}

/// Audible's place for a book, giving up after `patience`.
fn audible_position(
    asin: &audible::Asin,
    patience: std::time::Duration,
) -> anyhow::Result<Option<audible::models::LastPositionHeard>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let place = {
        let _guard = rt.enter();
        signed_in("Sign in to sync listening progress").and_then(|client| {
            Ok(rt.block_on(async {
                tokio::time::timeout(patience, place_of(&client, asin)).await
            })??)
        })
    };
    // Dropping the runtime would wait for a name lookup that's still stuck.
    rt.shutdown_background();
    place
}

async fn place_of(
    client: &Audible,
    asin: &audible::Asin,
) -> audible::Result<Option<audible::models::LastPositionHeard>> {
    let titles = client.last_positions(std::slice::from_ref(asin)).await?;
    Ok(titles
        .into_iter()
        .next()
        .map(|title| title.last_position_heard))
}

/// Whether a book's place is shared with the listener's other devices.
pub fn syncs(asin: &audible::Asin) -> bool {
    Connection::of(asin).is_some_and(crate::sync::is_on)
}

/// The place the library shows for a book never opened here: what its server
/// last said before its sync was turned off.
fn listed_position(key: &str, asin: &audible::Asin) -> Option<u64> {
    if crate::abs::is_abs(asin) {
        return crate::abs::listed_position(asin);
    }
    let library = saved_library(key).map(|library| library.items);
    let item = library
        .into_iter()
        .flatten()
        .chain(kept_episodes(key))
        .find(|item| item.asin == *asin)?;
    let length = u64::from(item.product.runtime_length_min?) * 60_000;
    let percent = crate::books::book_progress(&item)?;
    Some((length as f64 * percent / 100.) as u64).filter(|millis| *millis > 0)
}

/// Where to start a book: the latest place, from here or another device.
pub fn position(key: &str, asin: &audible::Asin) -> anyhow::Result<Option<u64>> {
    if crate::local::is_local(asin) {
        return Ok(local_position(key, asin).map(|place| place.millis));
    }
    if !syncs(asin) {
        return Ok(local_position(key, asin)
            .map(|place| place.millis)
            .or_else(|| listed_position(key, asin)));
    }
    if crate::abs::is_abs(asin) {
        let kept = kept_position(key, asin);
        let remote = match crate::abs::remote_position(asin) {
            Err(err) if kept.is_none() => return Err(err),
            res => res.ok().flatten(),
        };
        let Some(there) = remote else {
            return Ok(kept.map(|(saved, _)| saved.millis));
        };
        let start = match &kept {
            Some((saved, _)) if !moved_elsewhere(key, asin, Some(saved), there) => saved.millis,
            _ => {
                place_seen(key, asin, there);
                there
            }
        };
        return Ok(Some(start));
    }
    let kept = local_position(key, asin);
    // With a place to fall back on, a slow connection isn't worth waiting for.
    let patience = std::time::Duration::from_secs(if kept.is_some() { 8 } else { 120 });
    let audible = match audible_position(asin, patience) {
        Err(error) if kept.is_none() => return Err(error),
        audible => audible.ok().flatten(),
    };
    let Some(there) = audible.as_ref().and_then(|place| place.position()) else {
        return Ok(kept.map(|saved| saved.millis));
    };
    Ok(Some(start_from(key, asin, kept.as_ref(), there)))
}

/// Where to start a book Audible has at `there`: on from another device, unless
/// the book moved here too. Then saving the place here asks which to keep.
fn start_from(key: &str, asin: &audible::Asin, kept: Option<&SavedPosition>, there: u64) -> u64 {
    match kept {
        Some(saved) if saved.pending || !moved_elsewhere(key, asin, kept, there) => saved.millis,
        _ => {
            place_seen(key, asin, there);
            there
        }
    }
}

/// Where another device has got to since a book was last heard here.
#[derive(Debug, PartialEq)]
pub struct Elsewhere {
    pub millis: u64,
    /// The book has moved here too since the two last agreed.
    pub both_moved: bool,
}

pub fn position_elsewhere(key: &str, asin: &audible::Asin) -> Option<Elsewhere> {
    if !syncs(asin) {
        return None;
    }
    if crate::abs::is_abs(asin) {
        let saved = local_position(key, asin)?;
        let millis = crate::abs::remote_position(asin).ok()??;
        if saved.pending {
            unseen_place(key, asin, Some(&saved), saved.millis, Some(millis))?;
        }
        return moved_elsewhere(key, asin, Some(&saved), millis).then_some(Elsewhere {
            millis,
            both_moved: saved.pending,
        });
    }
    let saved = local_position(key, asin)?;
    let place = audible_position(asin, std::time::Duration::from_secs(8)).ok()??;
    let millis = place.position()?;
    if saved.pending {
        unseen_place(key, asin, Some(&saved), saved.millis, Some(millis))?;
    }
    moved_elsewhere(key, asin, Some(&saved), millis).then_some(Elsewhere {
        millis,
        both_moved: saved.pending,
    })
}

/// The places in Audible that came from here, or that the listener has been
/// shown, since the app opened. The last is the one both sides agreed on.
static SEEN: std::sync::Mutex<std::collections::BTreeMap<(String, String), Vec<u64>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn seen_key(key: &str, asin: &audible::Asin) -> String {
    if crate::local::is_local(asin) {
        String::new()
    } else if crate::abs::is_abs(asin) {
        crate::abs::ABS_ACCOUNT_KEY.to_owned()
    } else {
        key.to_owned()
    }
}

/// Notes that Audible's place is known here, so a save may replace it.
pub fn place_seen(key: &str, asin: &audible::Asin, millis: u64) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.entry((seen_key(key, asin), asin.to_string()))
            .or_default()
            .push(millis);
    }
}

pub fn place_is_seen(key: &str, asin: &audible::Asin, millis: u64) -> bool {
    SEEN.lock().is_ok_and(|seen| {
        seen.get(&(seen_key(key, asin), asin.to_string()))
            .is_some_and(|places| places.contains(&millis))
    })
}

fn last_seen(key: &str, asin: &audible::Asin) -> Option<u64> {
    let seen = SEEN.lock().ok()?;
    seen.get(&(seen_key(key, asin), asin.to_string()))?
        .last()
        .copied()
}

/// Whether Audible's place, `there`, was set by another device since the two
/// last agreed. No clocks: they differ between devices. Every place seen
/// counts, as Audible may still answer with the one before the last.
fn moved_elsewhere(
    key: &str,
    asin: &audible::Asin,
    saved: Option<&SavedPosition>,
    there: u64,
) -> bool {
    !place_is_seen(key, asin, there) && saved.and_then(SavedPosition::agreed) != Some(there)
}

/// Places are sent to Audible one at a time.
static SAVE_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Held only while a place's file changes, so keeping a place never waits
/// for the network. Taken after [SAVE_SERIAL] when both are needed.
static PLACE_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());
static SAVE_VERSIONS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, u64>>,
> = std::sync::OnceLock::new();
static NEXT_SAVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn register_save(asin: &audible::Asin) -> u64 {
    let version = NEXT_SAVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut versions) = SAVE_VERSIONS.get_or_init(Default::default).lock() {
        versions.insert(asin.to_string(), version);
    }
    version
}

/// What became of a place once it was saved.
#[derive(Debug, PartialEq)]
pub enum PlaceSync {
    /// Audible has it (or, for the listener's own file, it's saved here).
    Synced,
    /// Kept here and sent later: Audible can't be reached or is busy, its sync
    /// is off, or a newer place is already on its way.
    Waiting,
    /// Kept here, but Audible turned it down, and why.
    Refused(String),
    /// Kept here but not sent: another device has moved the book to this
    /// place, and the listener hasn't said which to keep.
    Elsewhere(u64),
}

/// Keeps a place in `path` at once, and then has `send` give it to Audible
/// when earlier places are done. An error means the place is in neither.
/// `agreed` is the last place the two shared.
fn keep_and_send(
    path: &std::path::Path,
    millis: u64,
    agreed: impl FnOnce() -> Option<u64>,
    send: impl FnOnce() -> anyhow::Result<PlaceSync>,
    is_latest: impl Fn() -> bool,
) -> anyhow::Result<PlaceSync> {
    let locked = |_| anyhow::anyhow!("Position sync lock failed");
    let kept = {
        let _files = PLACE_FILES.lock().map_err(locked)?;
        if !is_latest() {
            return Ok(PlaceSync::Waiting);
        }
        write_json(
            path,
            &SavedPosition {
                millis,
                pending: true,
                sent: agreed(),
            },
        )
    };
    let _serial = SAVE_SERIAL.lock().map_err(locked)?;
    if !is_latest() {
        return Ok(PlaceSync::Waiting);
    }
    match send() {
        Ok(PlaceSync::Synced) => {
            // If this fails, the place is only sent once more.
            let _ = note_sent(path, millis, is_latest);
            Ok(PlaceSync::Synced)
        }
        Ok(waiting) => {
            kept?;
            Ok(waiting)
        }
        Err(error) => {
            kept?;
            let later = error
                .downcast_ref::<audible::Error>()
                .is_some_and(audible::Error::is_transient)
                || error
                    .downcast_ref::<audiobookshelf::AbsError>()
                    .is_some_and(|e| {
                        matches!(
                            e,
                            audiobookshelf::AbsError::Offline { .. }
                                | audiobookshelf::AbsError::Http {
                                    status: 408 | 429 | 500..=599,
                                    ..
                                }
                        )
                    });
            Ok(if later {
                PlaceSync::Waiting
            } else {
                PlaceSync::Refused(error.to_string())
            })
        }
    }
}

/// Notes in `path` that Audible took `millis`, which a newer place may have
/// replaced there meanwhile.
fn note_sent(
    path: &std::path::Path,
    millis: u64,
    is_latest: impl FnOnce() -> bool,
) -> anyhow::Result<()> {
    let _files = PLACE_FILES
        .lock()
        .map_err(|_| anyhow::anyhow!("Position sync lock failed"))?;
    let place = if is_latest() {
        SavedPosition {
            millis,
            pending: false,
            sent: None,
        }
    } else {
        SavedPosition {
            sent: Some(millis),
            ..serde_json::from_slice(&std::fs::read(path)?)?
        }
    };
    write_json(path, &place)
}

/// Sends the places Audible couldn't take when they were saved (offline,
/// say), unless the book was listened to on another device since. Those wait
/// until the book is opened, when the listener can say which to keep.
fn send_pending_positions(
    key: &str,
    items: impl Iterator<Item = LibraryItem>,
    look: impl FnOnce(&[audible::Asin]) -> audible::Result<Vec<audible::models::TitlePosition>>,
    mut send: impl FnMut(&audible::Asin, u64) -> audible::Result<()>,
) {
    if !crate::sync::is_on(Connection::Audible) {
        return;
    }
    let asins: Vec<_> = items
        .map(|item| item.asin.clone())
        .filter(|asin| local_position(key, asin).is_some_and(|place| place.pending))
        .collect();
    if asins.is_empty() {
        return;
    }
    let Ok(titles) = look(&asins) else {
        return;
    };
    for asin in &asins {
        let Ok(_serial) = SAVE_SERIAL.lock() else {
            return;
        };
        // Sync may be turned off partway. The rest waits.
        if !crate::sync::is_on(Connection::Audible) {
            return;
        }
        // Playing the book may have sent it by now.
        let Some((saved, saved_at)) = kept_position(key, asin).filter(|(place, _)| place.pending)
        else {
            continue;
        };
        let Ok(path) = position_path(key, asin) else {
            continue;
        };
        if titles
            .iter()
            .find(|title| title.asin == *asin)
            .and_then(|title| title.last_position_heard.position())
            .is_some_and(|there| moved_elsewhere(key, asin, Some(&saved), there))
        {
            continue;
        }
        match send(asin, saved.millis) {
            Ok(()) => place_seen(key, asin, saved.millis),
            Err(error) if error.is_transient() => return,
            Err(_) => continue,
        }
        let Ok(_files) = PLACE_FILES.lock() else {
            return;
        };
        // Playing the book may have kept a newer place by now. Its own save
        // is waiting to send it.
        if local_position(key, asin).is_none_or(|now| now.millis != saved.millis) {
            continue;
        }
        let settled = SavedPosition {
            pending: false,
            sent: None,
            ..saved
        };
        if write_json(&path, &settled).is_ok() {
            // The file's time is when the book was last listened to here.
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(saved_at as u64);
            let _ = std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_modified(at));
        }
    }
}

pub fn save_position(
    key: &str,
    asin: &audible::Asin,
    millis: u64,
    version: u64,
) -> anyhow::Result<PlaceSync> {
    let is_latest = || {
        SAVE_VERSIONS
            .get_or_init(Default::default)
            .lock()
            .is_ok_and(|versions| versions.get(asin.as_str()) == Some(&version))
    };
    let path = position_path(key, asin)?;
    if crate::local::is_local(asin) {
        let _files = PLACE_FILES
            .lock()
            .map_err(|_| anyhow::anyhow!("Position sync lock failed"))?;
        if !is_latest() {
            return Ok(PlaceSync::Waiting);
        }
        write_json(
            &path,
            &SavedPosition {
                millis,
                pending: false,
                sent: None,
            },
        )?;
        return Ok(PlaceSync::Synced);
    }
    if crate::abs::is_abs(asin) {
        let agreed = || last_seen(key, asin).or_else(|| local_position(key, asin)?.agreed());
        let send = || {
            if !syncs(asin) {
                crate::abs::keep_position(asin, millis);
                return Ok(PlaceSync::Waiting);
            }
            let saved = local_position(key, asin);
            let there = crate::abs::remote_position(asin).ok().flatten();
            if let Some(there) = unseen_place(key, asin, saved.as_ref(), millis, there) {
                return Ok(PlaceSync::Elsewhere(there));
            }
            crate::abs::sync_position(asin, millis)?;
            place_seen(key, asin, millis);
            Ok(PlaceSync::Synced)
        };
        return keep_and_send(&path, millis, agreed, send, is_latest);
    }
    let agreed = || last_seen(key, asin).or_else(|| local_position(key, asin)?.agreed());
    let send = || {
        if !syncs(asin) {
            return Ok(PlaceSync::Waiting);
        }
        let saved = local_position(key, asin);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let _guard = rt.enter();
        let client = signed_in("Sign in to sync listening progress")?;
        rt.block_on(async {
            let there = place_of(&client, asin).await?.and_then(|p| p.position());
            if let Some(there) = unseen_place(key, asin, saved.as_ref(), millis, there) {
                return Ok(PlaceSync::Elsewhere(there));
            }
            client.set_last_position(asin, millis).await?;
            place_seen(key, asin, millis);
            Ok(PlaceSync::Synced)
        })
    };
    keep_and_send(&path, millis, agreed, send, is_latest)
}

/// Audible's place, `there`, if saving `millis` over it would lose listening
/// on another device that the listener hasn't been shown.
fn unseen_place(
    key: &str,
    asin: &audible::Asin,
    saved: Option<&SavedPosition>,
    millis: u64,
    there: Option<u64>,
) -> Option<u64> {
    /// Two places this close (milliseconds) aren't worth asking about.
    const SAME_PLACE: u64 = 30_000;
    there.filter(|there| {
        there.abs_diff(millis) > SAME_PLACE && moved_elsewhere(key, asin, saved, *there)
    })
}

/// Fetch a cover to the disposable caches directory. Covers are public images;
/// credentials are never sent with this request.
pub fn cover(asin: &audible::Asin, url: &str) -> anyhow::Result<std::path::PathBuf> {
    if crate::local::is_local(asin) {
        return crate::local::cover(asin).ok_or_else(|| anyhow::anyhow!("No cover"));
    }
    if crate::abs::is_abs(asin) {
        return crate::abs::cover(asin);
    }
    let directory = crate::paths::cache()?.join("Covers");
    let path = directory.join(format!("{asin}.image"));
    if path.is_file() {
        return Ok(path);
    }
    let url = reqwest::Url::parse(url)?;
    anyhow::ensure!(url.scheme() == "https", "Cover URL must use HTTPS");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let bytes = rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        let mut response = client.get(url).send().await?.error_for_status()?;
        const LIMIT: usize = 5 * 1024 * 1024;
        anyhow::ensure!(
            response.content_length().is_none_or(|n| n <= LIMIT as u64),
            "Cover is too large"
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            anyhow::ensure!(bytes.len() + chunk.len() <= LIMIT, "Cover is too large");
            bytes.extend_from_slice(&chunk);
        }
        Ok::<_, anyhow::Error>(bytes)
    })?;
    std::fs::create_dir_all(&directory)?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, &path)?;
    Ok(path)
}

pub fn search_catalog(query: String) -> anyhow::Result<Vec<audible::models::Product>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to search Audible"))?;
    Ok(rt
        .block_on(client.search_catalog(&audible::api::catalog::CatalogQuery::search(query)))?
        .products)
}

fn chapters_path(key: &str, asin: &audible::Asin) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(key)?
        .join("Chapters")
        .join(format!("{asin}.json")))
}

/// The chapters saved the last time this book's were fetched, read from
/// disk without touching the network, so the player can show them at once.
pub fn cached_chapters(key: &str, asin: &audible::Asin) -> Option<audible::models::ChapterInfo> {
    if crate::local::is_local(asin) {
        return crate::local::chapter_info(asin);
    }
    if crate::abs::is_abs(asin) {
        return crate::abs::chapter_info(asin);
    }
    let bytes = std::fs::read(chapters_path(key, asin).ok()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn chapters(key: &str, asin: &audible::Asin) -> anyhow::Result<audible::models::ChapterInfo> {
    if crate::local::is_local(asin) {
        return crate::local::chapter_info(asin).ok_or_else(|| anyhow::anyhow!("Book not found"));
    }
    if crate::abs::is_abs(asin) {
        return crate::abs::fetch_chapters(asin);
    }
    let path = chapters_path(key, asin)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = signed_in("Sign in to load chapters")?;
    match rt.block_on(client.chapters(asin)) {
        Ok(chapters) => {
            let _ = write_json(&path, &chapters);
            Ok(chapters)
        }
        Err(error) => cached_chapters(key, asin).ok_or_else(|| error.into()),
    }
}

/// A book's companion PDF, fetched once to `Accounts/<key>/PDFs/<asin>.pdf`.
pub fn book_pdf(key: &str, asin: &audible::Asin) -> anyhow::Result<std::path::PathBuf> {
    let directory = account_directory(key)?.join("PDFs");
    let path = directory.join(format!("{asin}.pdf"));
    if path.exists() {
        return Ok(path);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to open this PDF"))?;
    let fetched = directory.join(format!("{asin}.pdf.download"));
    rt.block_on(client.download_pdf(asin, &fetched))?;
    let mut start = [0u8; 8];
    let read = std::io::Read::read(&mut std::fs::File::open(&fetched)?, &mut start)?;
    if !crate::pdf::looks_like_pdf(&start[..read]) {
        let _ = std::fs::remove_file(&fetched);
        anyhow::bail!("Audible didn’t send the PDF. Try again in a moment.");
    }
    std::fs::rename(&fetched, &path)?;
    Ok(path)
}

/// The text on each page of a book's PDF, read once and kept next to it.
pub fn book_pdf_text(
    key: &str,
    asin: &audible::Asin,
    pdf: &std::path::Path,
) -> anyhow::Result<Vec<crate::pdf::PageText>> {
    let directory = account_directory(key)?.join("PDFs").join(asin.as_str());
    std::fs::create_dir_all(&directory)?;
    crate::pdf::text(pdf, &directory.join("text.json"))
}

/// Where you were in a book's PDF: the page, from 0, and the zoom.
pub fn pdf_place(key: &str, asin: &audible::Asin) -> Option<(usize, f32)> {
    let path = account_directory(key)
        .ok()?
        .join("PDFs")
        .join(asin.as_str())
        .join("place.json");
    let place: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some((
        place.get("page")?.as_u64()? as usize,
        place.get("zoom")?.as_f64()? as f32,
    ))
}

pub fn save_pdf_place(
    key: &str,
    asin: &audible::Asin,
    page: usize,
    zoom: f32,
) -> anyhow::Result<()> {
    let directory = account_directory(key)?.join("PDFs").join(asin.as_str());
    std::fs::create_dir_all(&directory)?;
    // Written aside and moved into place, so a save cut short (or two at
    // once, mid-pinch) never leaves half a file.
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let temporary = directory.join(format!("place.{unique}.tmp"));
    std::fs::write(
        &temporary,
        serde_json::to_vec(&serde_json::json!({ "page": page, "zoom": zoom }))?,
    )?;
    std::fs::rename(temporary, directory.join("place.json"))?;
    Ok(())
}

/// The drawn pages of a book's PDF, `width` pixels wide, kept next to it.
pub fn book_pdf_pages(
    key: &str,
    asin: &audible::Asin,
    pdf: &std::path::Path,
    width: u32,
) -> anyhow::Result<Vec<crate::pdf::Page>> {
    let directory = account_directory(key)?
        .join("PDFs")
        .join(asin.as_str())
        .join(width.to_string());
    crate::pdf::pages(pdf, &directory, width)
}

static BOOKMARK_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn bookmark_path(key: &str, asin: &audible::Asin) -> anyhow::Result<std::path::PathBuf> {
    record_path(key, "Bookmarks", asin)
}

fn read_bookmark_positions(path: &std::path::Path) -> anyhow::Result<Vec<u64>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

pub fn bookmarks(key: &str, asins: &[audible::Asin]) -> anyhow::Result<Vec<(audible::Asin, u64)>> {
    let _guard = BOOKMARK_SERIAL
        .lock()
        .map_err(|_| anyhow::anyhow!("Could not access bookmarks"))?;
    let mut result = Vec::new();
    for asin in asins {
        result.extend(
            read_bookmark_positions(&bookmark_path(key, asin)?)?
                .into_iter()
                .map(|position| (asin.clone(), position)),
        );
    }
    Ok(result)
}

/// Clears `pending` and records `millis` as agreed after an offline ABS session flushes
/// or on app quit, so local `Positions/<asin>.json` stays in sync with the server.
pub fn mark_abs_synced(asin: &audible::Asin, millis: u64) {
    let Ok(path) = position_path(crate::abs::ABS_ACCOUNT_KEY, asin) else {
        return;
    };
    if let Ok(_files) = PLACE_FILES.lock() {
        let _ = write_json(
            &path,
            &SavedPosition {
                millis,
                pending: false,
                sent: None,
            },
        );
    }
    place_seen(crate::abs::ABS_ACCOUNT_KEY, asin, millis);
}

pub fn update_bookmark(
    key: &str,
    asin: &audible::Asin,
    position: u64,
    add: bool,
) -> anyhow::Result<()> {
    let _guard = BOOKMARK_SERIAL
        .lock()
        .map_err(|_| anyhow::anyhow!("Could not access bookmarks"))?;
    let path = bookmark_path(key, asin)?;
    // Audiobookshelf keys bookmarks by integer seconds; normalize so local and server match.
    let pos = if crate::abs::is_abs(asin) {
        (position / 1000) * 1000
    } else {
        position
    };
    update_bookmark_file(&path, pos, add)?;
    if crate::abs::is_abs(asin) {
        crate::abs::sync_bookmark(asin, pos, add);
    }
    Ok(())
}

/// Merges a server-side bookmark into local storage without re-uploading it,
/// deduplicating within 1 second so millisecond local bookmarks don't duplicate.
pub fn merge_remote_bookmark(key: &str, asin: &audible::Asin, position: u64) -> anyhow::Result<()> {
    let _guard = BOOKMARK_SERIAL
        .lock()
        .map_err(|_| anyhow::anyhow!("Could not access bookmarks"))?;
    let path = bookmark_path(key, asin)?;
    let mut positions = read_bookmark_positions(&path)?;
    if !positions.iter().any(|&p| p.abs_diff(position) < 1_000) {
        positions.push(position);
        positions.sort_unstable();
        write_json(&path, &positions)?;
    }
    Ok(())
}

fn update_bookmark_file(path: &std::path::Path, position: u64, add: bool) -> anyhow::Result<()> {
    let mut positions = read_bookmark_positions(path)?;
    if add {
        if !positions.contains(&position) {
            positions.push(position);
            positions.sort_unstable();
        }
    } else {
        positions.retain(|saved| *saved != position);
    }
    write_json(path, &positions)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AppearanceRecord {
    mode: String,
    accent: String,
    tint_with_cover: bool,
    /// Missing in files saved before the app icon setting existed.
    #[serde(default)]
    app_icon: Option<String>,
    /// Missing in files saved before read along had a text size.
    #[serde(default)]
    read_along_step: Option<u8>,
    /// Missing in files saved before read along could move the spoken line.
    #[serde(default)]
    read_along_anchor: Option<String>,
    /// Saved before read along had a choice of styles: whether lines ahead
    /// were hidden. Still written, so older builds keep hiding them.
    #[serde(default)]
    read_along_hide_ahead: bool,
    /// Missing in files saved before read along had a choice of styles.
    #[serde(default)]
    read_along_ahead: Option<String>,
    /// Missing in files saved before read along could follow word by word.
    #[serde(default, alias = "read_along_lyrics")]
    read_along_word_by_word: bool,
    /// Missing in files saved before read along had font choices.
    #[serde(default)]
    read_along_font: Option<String>,
}

impl From<ui::ThemeSettings> for AppearanceRecord {
    fn from(settings: ui::ThemeSettings) -> Self {
        Self {
            mode: settings.mode.label().into(),
            accent: settings.accent.name().into(),
            tint_with_cover: settings.tint_with_cover,
            app_icon: Some(settings.app_icon.label().into()),
            read_along_step: Some(settings.read_along_step),
            read_along_anchor: Some(settings.read_along_anchor.label().into()),
            read_along_hide_ahead: settings.read_along_ahead != ui::theme::ReadAlongAhead::Show,
            read_along_ahead: Some(settings.read_along_ahead.label().into()),
            read_along_word_by_word: settings.read_along_word_by_word,
            read_along_font: Some(settings.read_along_font_family().to_string()),
        }
    }
}

impl AppearanceRecord {
    fn settings(&self) -> ui::ThemeSettings {
        let mode = ui::theme::Mode::ALL
            .into_iter()
            .find(|mode| mode.label() == self.mode)
            .unwrap_or(ui::theme::Mode::Light);
        let accent = ui::theme::AccentTheme::ALL
            .into_iter()
            .find(|accent| accent.name() == self.accent)
            .unwrap_or_default();
        let app_icon = ui::theme::Mode::ALL
            .into_iter()
            .find(|mode| Some(mode.label()) == self.app_icon.as_deref())
            .unwrap_or_default();
        let read_along_font = self
            .read_along_font
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| gpui_kit::SharedString::from(name.to_owned()))
            .unwrap_or_else(|| gpui_kit::SharedString::new_static(ui::typography::family::BOOK));
        ui::ThemeSettings {
            mode,
            accent,
            tint_with_cover: self.tint_with_cover,
            app_icon,
            read_along_step: ui::theme::READ_ALONG_DEFAULT_STEP,
            read_along_anchor: ui::theme::ReadAlongAnchor::ALL
                .into_iter()
                .find(|anchor| Some(anchor.label()) == self.read_along_anchor.as_deref())
                .unwrap_or_default(),
            read_along_ahead: ui::theme::ReadAlongAhead::ALL
                .into_iter()
                .find(|ahead| Some(ahead.label()) == self.read_along_ahead.as_deref())
                .unwrap_or(if self.read_along_hide_ahead {
                    ui::theme::ReadAlongAhead::Dots
                } else {
                    ui::theme::ReadAlongAhead::Show
                }),
            read_along_word_by_word: self.read_along_word_by_word,
            read_along_font,
        }
        .with_read_along_step(self.read_along_step.map_or(0, |step| {
            step as i8 - ui::theme::READ_ALONG_DEFAULT_STEP as i8
        }))
    }
}

fn appearance_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::paths::support()?.join("appearance.json"))
}

/// Speed, volume and download quality, carried over between launches.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlaybackPrefs {
    pub speed: Option<f32>,
    pub volume: Option<f32>,
    #[serde(default)]
    pub download_quality: DownloadQuality,
    /// Which speech model read along downloads where it uses Whisper.
    #[serde(default)]
    pub speech_model: crate::whisper::Model,
    /// Which engine read along transcribes with: Automatic, Apple or Whisper.
    #[serde(default)]
    pub read_along_engine: crate::transcript::Preference,
    /// How read along learns character and place names for a book.
    #[serde(default)]
    pub read_along_enrichment: crate::enrichment::Mode,
    /// macOS: the Dock icon shows the cover and progress of the book loaded.
    #[serde(default)]
    pub dock_cover: bool,
    /// The version whose What's new was last offered.
    #[serde(default)]
    pub whats_new_seen: Option<String>,
    /// Chose to use only their own files, without an Audible account.
    #[serde(default)]
    pub own_files: bool,
    /// Which connections share listening with the listener's other devices.
    #[serde(default)]
    pub sync: crate::sync::Prefs,
    /// Discord Rich Presence sharing and display preferences.
    #[serde(default)]
    pub discord: crate::discord::Prefs,
    /// How lists of books in the library look.
    #[serde(default)]
    pub library_view: crate::library_view::LibraryView,
    /// Which book source Home and Library show.
    #[serde(default)]
    pub source_filter: crate::library_view::SourceFilter,
    /// What next and previous on headphones and keyboards do.
    #[serde(default)]
    pub track_buttons: TrackButtons,
    /// Books taken off the listening list.
    #[serde(default)]
    pub set_aside: crate::set_aside::SetAside,
}

/// What the next and previous buttons outside the app do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TrackButtons {
    #[default]
    Skip,
    Chapter,
}

impl TrackButtons {
    pub const ALL: [Self; 2] = [Self::Skip, Self::Chapter];

    pub fn label(self) -> &'static str {
        match self {
            Self::Skip => "Skip 30 seconds",
            Self::Chapter => "Change chapter",
        }
    }
}

/// How good, and how big, new downloads are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DownloadQuality {
    /// Audible's highest bitrate, usually about 128 kbps: around 55 MB an hour.
    #[default]
    High,
    /// Audible's lower bitrate, about 64 kbps: half the size, fine for speech.
    Standard,
}

impl DownloadQuality {
    pub const ALL: [Self; 2] = [Self::High, Self::Standard];

    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Standard => "Standard",
        }
    }

    pub(crate) fn audible(self) -> audible::models::Quality {
        match self {
            Self::High => audible::models::Quality::High,
            Self::Standard => audible::models::Quality::Normal,
        }
    }
}

fn playback_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(appearance_path()?.with_file_name("playback.json"))
}

fn zoom_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(appearance_path()?.with_file_name("zoom"))
}

/// The saved interface zoom factor, if any.
pub fn load_zoom() -> Option<f32> {
    std::fs::read_to_string(zoom_path().ok()?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Saves the interface zoom factor for the next launch.
pub fn save_zoom(zoom: f32) {
    if let Ok(path) = zoom_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, format!("{zoom:.2}"));
    }
}

/// Whether this Mac has run the app before: an account signed in, or
/// settings saved here.
pub fn returning_user() -> bool {
    [last_account_path(), playback_path(), appearance_path()]
        .into_iter()
        .flatten()
        .any(|path| path.exists())
}

pub fn load_playback() -> PlaybackPrefs {
    playback_path()
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

static PLAYBACK_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn save_playback(prefs: &PlaybackPrefs) -> anyhow::Result<()> {
    let _guard = PLAYBACK_SERIAL
        .lock()
        .map_err(|_| anyhow::anyhow!("Could not save playback settings"))?;
    write_json(&playback_path()?, prefs)
}

pub fn load_appearance() -> ui::ThemeSettings {
    let fallback = ui::ThemeSettings {
        mode: ui::theme::Mode::Light,
        ..Default::default()
    };
    appearance_path()
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<AppearanceRecord>(&bytes).ok())
        .map(|record| record.settings())
        .unwrap_or(fallback)
}

static APPEARANCE_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static APPEARANCE_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn register_appearance_write() -> u64 {
    APPEARANCE_VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

pub fn save_appearance(settings: ui::ThemeSettings, version: u64) -> anyhow::Result<()> {
    let _guard = APPEARANCE_SERIAL
        .lock()
        .map_err(|_| anyhow::anyhow!("Could not save appearance"))?;
    if APPEARANCE_VERSION.load(std::sync::atomic::Ordering::SeqCst) != version {
        return Ok(());
    }
    write_json(&appearance_path()?, &AppearanceRecord::from(settings))
}

/// A row of books in Explore.
pub struct Shelf {
    pub title: &'static str,
    pub books: Vec<audible::models::Product>,
}

pub struct ExploreFeed {
    pub genres: Vec<audible::models::Category>,
    /// The banner's books: Audible's picks for the listener, or the latest
    /// release in stores without any.
    pub picks: Vec<audible::api::home::Pick>,
    /// New releases first, then the rest. None is empty.
    pub shelves: Vec<Shelf>,
    /// The store's main language, as Audible names it on products.
    pub language: &'static str,
    pub warning: Option<String>,
    /// Whether everything the store has was fetched.
    pub complete: bool,
}

impl ExploreFeed {
    pub fn new(
        mut home: audible::api::home::HomeFeed,
        genres: Vec<audible::models::Category>,
        language: &'static str,
        warning: Option<String>,
    ) -> Self {
        // New releases from the store's list can repeat books in Audible's rows.
        let mut seen: std::collections::HashSet<_> = (home.picks.iter())
            .map(|pick| pick.product.asin.clone())
            .collect();
        for books in [
            &mut home.new_releases,
            &mut home.popular,
            &mut home.best_sellers,
        ] {
            books.retain(|book| seen.insert(book.asin.clone()));
        }
        if home.picks.is_empty() && !home.new_releases.is_empty() {
            home.picks.push(audible::api::home::Pick {
                reason: "New release".into(),
                product: home.new_releases.remove(0),
            });
        }
        let shelves = [
            (NEW_RELEASES, home.new_releases),
            ("Most popular", home.popular),
            ("Bestsellers", home.best_sellers),
        ];
        Self {
            genres,
            picks: home.picks,
            shelves: shelves
                .into_iter()
                .filter(|(_, books)| !books.is_empty())
                .map(|(title, books)| Shelf { title, books })
                .collect(),
            language,
            complete: warning.is_none(),
            warning,
        }
    }

    pub fn books(&self) -> impl Iterator<Item = &audible::models::Product> {
        let shelved = self.shelves.iter().flat_map(|shelf| &shelf.books);
        self.picks.iter().map(|pick| &pick.product).chain(shelved)
    }
}

/// Explore as it's kept between launches.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedExplore {
    home: audible::api::home::HomeFeed,
    genres: Vec<audible::models::Category>,
}

fn explore_path(key: &str) -> anyhow::Result<std::path::PathBuf> {
    Ok(account_directory(key)?.join("explore.json"))
}

/// Explore as this account last saw it, read from disk only.
pub fn cached_explore(key: &str) -> Option<ExploreFeed> {
    let saved = std::fs::read(explore_path(key).ok()?).ok()?;
    let saved: SavedExplore = serde_json::from_slice(&saved).ok()?;
    let credentials = store().ok()?.load(PROFILE).ok()??;
    let language = credentials.marketplace.language();
    Some(ExploreFeed::new(saved.home, saved.genres, language, None))
}

/// Whether a request that failed this way may work in a moment, so its failure
/// says nothing about what the store has.
fn may_pass(error: &audible::Error) -> bool {
    match error {
        audible::Error::Network(_) | audible::Error::RateLimited { .. } => true,
        audible::Error::Api { status, .. } => *status >= 500,
        _ => false,
    }
}

/// Fetches Explore, and keeps it for [`cached_explore`] when it's complete.
pub fn explore(key: &str) -> anyhow::Result<ExploreFeed> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to explore Audible"))?;
    // Fetched while the rest is.
    let genres = rt.spawn({
        let client = client.clone();
        async move { client.categories().await }
    });
    // Not every store has Audible's home page, and it can change without
    // notice, so Explore does without it when it must.
    let home = rt.block_on(client.home_feed());
    let missed_home = home.as_ref().is_err_and(may_pass);
    let mut home = home.unwrap_or_default();
    let language = client.marketplace().language();
    let mut no_releases = false;
    if home.new_releases.is_empty() {
        match rt.block_on(client.newest_releases(None, today(), 20)) {
            Ok(releases) => home.new_releases = in_language(releases, language),
            Err(_) => no_releases = true,
        }
    }
    let genres = rt.block_on(genres)?;
    let warning = match (&genres, no_releases) {
        (Err(_), true) => {
            Some("Explore is unavailable right now. Search is still available.".into())
        }
        (Err(_), false) => Some("Genres are unavailable right now.".into()),
        (Ok(_), true) => Some("New releases are unavailable right now.".into()),
        (Ok(_), false) => None,
    };
    let saved = SavedExplore {
        home,
        genres: genres.unwrap_or_default(),
    };
    let complete = warning.is_none() && !missed_home;
    if complete && let Ok(path) = explore_path(key) {
        let _ = write_json(&path, &saved);
    }
    let mut feed = ExploreFeed::new(saved.home, saved.genres, language, warning);
    feed.complete = complete;
    Ok(feed)
}

/// The shelf with a page of its own.
pub const NEW_RELEASES: &str = "New releases";

/// The books in `language`, or all of them when none are.
fn in_language(
    mut books: Vec<audible::models::Product>,
    language: &str,
) -> Vec<audible::models::Product> {
    let matches = |book: &audible::models::Product| book.language.as_deref() == Some(language);
    if books.iter().any(matches) {
        books.retain(matches);
    }
    books
}

/// Today where the listener is.
pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// How many books the New releases page asks for by date.
const NEWEST_RELEASES: u32 = 150;

/// The New releases page's books: all genres, or one.
pub fn releases(
    order: crate::releases::Order,
    genre: Option<audible::models::CategoryId>,
) -> anyhow::Result<Vec<audible::models::Product>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to explore Audible"))?;
    Ok(match order {
        crate::releases::Order::Popular => {
            rt.block_on(client.popular_releases(genre.as_ref(), today()))
        }
        crate::releases::Order::Newest => {
            rt.block_on(client.newest_releases(genre.as_ref(), today(), NEWEST_RELEASES))
        }
    }?)
}

pub fn browse_genre(
    id: audible::models::CategoryId,
) -> anyhow::Result<Vec<audible::models::Product>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let client = Audible::from_store(store()?, PROFILE)?
        .ok_or_else(|| anyhow::anyhow!("Sign in to explore Audible"))?;
    Ok(rt
        .block_on(client.search_catalog(&audible::api::catalog::CatalogQuery::category(id)))?
        .products)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(asin: &str, percent: f64) -> LibraryItem {
        serde_json::from_value(serde_json::json!({
            "asin": asin,
            "percent_complete": percent,
        }))
        .unwrap()
    }

    #[test]
    fn books_in_progress_follow_the_last_listen() {
        let mut library = Library {
            // Newest purchase first, as Audible returns them.
            items: vec![
                book("B000000001", 40.),
                book("B000000002", 10.),
                book("B000000003", 0.),
                book("B000000004", 20.),
                book("B000000005", 30.),
            ],
            marketplace: String::new(),
            account_key: String::new(),
            offline: false,
            listened: [("B000000004".into(), 100), ("B000000002".into(), 50)].into(),
            episodes: Default::default(),
        };
        let order = |library: &Library| {
            library
                .in_progress()
                .iter()
                .map(|item| item.asin.to_string())
                .collect::<Vec<_>>()
        };
        // Listened-to books first, the rest keep their order, unstarted left out.
        assert_eq!(
            order(&library),
            ["B000000004", "B000000002", "B000000001", "B000000005"]
        );
        library.mark_listened(&audible::Asin::new("B000000005").unwrap());
        assert_eq!(order(&library)[0], "B000000005");
    }

    #[test]
    fn titles_audible_no_longer_grants_are_not_offered_in_the_library() {
        let item = |asin: &str, rights: Option<serde_json::Value>| -> LibraryItem {
            let mut value = serde_json::json!({
                "asin": asin,
                "status": "Active",
                "origin_type": "Purchase",
                "percent_complete": 26.,
            });
            if let Some(rights) = rights {
                value["customer_rights"] = rights;
            }
            serde_json::from_value(value).unwrap()
        };
        let mut items = vec![
            item(
                "B071VQ7JP4",
                Some(serde_json::json!({
                    "is_consumable": false,
                    "is_consumable_offline": false,
                    "is_consumable_indefinitely": false
                })),
            ),
            item(
                "B000000002",
                Some(serde_json::json!({ "is_consumable": true })),
            ),
            item("B000000003", None),
        ];
        retain_entitled(&mut items);
        let asins: Vec<_> = items.iter().map(|item| item.asin.as_str()).collect();
        assert_eq!(asins, ["B000000002", "B000000003"]);
    }

    #[test]
    fn kept_episodes_and_listened_timestamps_survive_cold_start() {
        let key = "e4".repeat(32);
        let dir = account_directory(&key).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let mut initial = Library {
            items: vec![book("B000000001", 40.)],
            episodes: Default::default(),
            marketplace: "US".into(),
            account_key: key.clone(),
            offline: false,
            listened: [("B000000001".into(), 100)].into(),
        };
        write_json(&dir.join("library.json"), &initial).unwrap();

        let mut episode = book("B000000099", 25.);
        episode.parent_asin = Some("B000000010".into());
        keep_episodes(&key, vec![episode], vec![("B000000099".into(), 500)]).unwrap();

        let bytes = std::fs::read(dir.join("library.json")).unwrap();
        initial = serde_json::from_slice(&bytes).unwrap();
        add_kept_episodes(&mut initial);
        let order: Vec<_> = initial
            .in_progress()
            .into_iter()
            .map(|item| item.asin.to_string())
            .collect();
        assert_eq!(order, ["B000000099", "B000000001"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_position_backfills_missing_runtime_for_short_episodes() {
        let mut episode = book("B000000098", 0.);
        episode.product.runtime_length_min = None;
        episode.percent_complete = None;
        episode.listening_status = None;
        crate::books::apply_position(&mut episode, 45_000, Some(90_000));
        assert!(crate::books::book_progress(&episode).unwrap_or(0.) > 49.);
        assert_eq!(episode.product.runtime_length_min, Some(1));
    }

    #[test]
    fn in_progress_keeps_only_latest_episode_per_podcast() {
        let mut ep1 = book("B000000011", 30.);
        ep1.parent_asin = Some("B000000010".into());
        let mut ep2 = book("B000000012", 15.);
        ep2.parent_asin = Some("B000000010".into());
        let mut other_show_ep = book("B000000021", 50.);
        other_show_ep.parent_asin = Some("B000000020".into());
        let library = Library {
            items: vec![book("B000000001", 40.)],
            episodes: [
                (ep1.asin.clone(), ep1),
                (ep2.asin.clone(), ep2),
                (other_show_ep.asin.clone(), other_show_ep),
            ]
            .into(),
            marketplace: String::new(),
            account_key: String::new(),
            offline: false,
            listened: [
                ("B000000012".into(), 300),
                ("B000000001".into(), 200),
                ("B000000011".into(), 100),
                ("B000000021".into(), 50),
            ]
            .into(),
        };
        let order: Vec<_> = library
            .in_progress()
            .into_iter()
            .map(|item| item.asin.to_string())
            .collect();
        assert_eq!(order, ["B000000012", "B000000001", "B000000021"]);
    }

    fn refusal(status: u16) -> audible::Error {
        audible::Error::Api {
            status,
            message: String::new(),
        }
    }

    #[test]
    fn a_quick_undo_is_the_mark_audible_keeps() {
        let key = "f1".repeat(32);
        let choose = |finished: bool| {
            update_pending_finished(&key, |pending| {
                pending.insert("B000000001".into(), finished);
            })
            .unwrap();
        };
        let sent = std::sync::Mutex::new(Vec::new());
        choose(true);
        std::thread::scope(|scope| {
            let (sending, started) = std::sync::mpsc::channel();
            let (key, sent) = (&key, &sent);
            scope.spawn(move || {
                deliver_finished(key, "B000000001", true, || {
                    sending.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    // Still resending when the undo is clicked.
                    sent.lock().unwrap().push(true);
                    Ok(())
                })
            });
            started.recv().unwrap();
            choose(false);
            deliver_finished(key, "B000000001", false, || {
                sent.lock().unwrap().push(false);
                Ok(())
            })
            .unwrap();
        });
        assert_eq!(*sent.lock().unwrap(), [true, false]);
        assert!(pending_finished(&key).is_empty());

        // A mark replaced while it waited its turn isn't sent at all.
        choose(false);
        deliver_finished(&key, "B000000001", true, || panic!("sent an old mark")).unwrap();
        assert_eq!(pending_finished(&key).get("B000000001"), Some(&false));
        let _ = std::fs::remove_dir_all(account_directory(&key).unwrap());
    }

    #[test]
    fn an_undo_is_kept_at_once_and_takes_over_from_marks_still_waiting() {
        let key = "f4".repeat(32);
        let asin = audible::Asin::new("B0UNDOALL1").unwrap();
        let books = || vec![(asin.clone(), None)];
        std::thread::scope(|scope| {
            let busy = MARKING.lock().unwrap();
            let wait_until = |finished| {
                while pending_finished(&key).get(asin.as_ref()) != Some(&finished) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            let marks = scope.spawn(|| set_all_finished(&key, books(), true));
            wait_until(true);
            let undo = scope.spawn(|| set_all_finished(&key, books(), false));
            // Here already, though the marks before it aren't done.
            wait_until(false);
            // And neither is sent once the book is marked again.
            claim_marks([&asin].into_iter());
            drop(busy);
            assert!(marks.join().unwrap().is_empty());
            assert!(undo.join().unwrap().is_empty());
        });
        assert_eq!(pending_finished(&key).get(asin.as_ref()), Some(&false));
        let _ = std::fs::remove_dir_all(account_directory(&key).unwrap());
    }

    #[test]
    fn a_saved_mark_is_there_when_the_app_opens_offline() {
        let key = "f3".repeat(32);
        let path = account_directory(&key).unwrap().join("library.json");
        let library = Library {
            items: vec![book("B000000001", 40.), book("B000000002", 10.)],
            marketplace: String::new(),
            account_key: key.clone(),
            offline: false,
            listened: Default::default(),
            episodes: Default::default(),
        };
        write_json(&path, &library).unwrap();
        let saved = || {
            let library: Library = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            library
                .items
                .iter()
                .map(crate::books::book_finished)
                .collect::<Vec<_>>()
        };
        for finished in [true, false] {
            update_pending_finished(&key, |pending| {
                pending.insert("B000000001".into(), finished);
            })
            .unwrap();
            deliver_finished(&key, "B000000001", finished, || Ok(())).unwrap();
            assert_eq!(saved(), [finished, false]);
        }
        let _ = std::fs::remove_dir_all(account_directory(&key).unwrap());
    }

    #[test]
    fn waiting_marks_are_not_sent_forever() {
        crate::sync::with_choice(Default::default(), check_waiting_marks);
    }

    fn check_waiting_marks() {
        let key = "f2".repeat(32);
        update_pending_finished(&key, |pending| {
            pending.insert("B00000REFU".into(), true);
            pending.insert("B00000UNSV".into(), true);
        })
        .unwrap();
        let mut sent = Vec::new();
        for _ in 0..3 {
            send_pending_finished(&key, |asin, _| {
                sent.push(asin.to_string());
                Err(refusal(if asin.as_ref() == "B00000REFU" {
                    400
                } else {
                    200
                }))
            });
        }
        assert_eq!(sent, ["B00000REFU", "B00000UNSV"]);
        // The refused one is dropped; the other is kept for the next launch.
        let waiting: Vec<_> = pending_finished(&key).into_keys().collect();
        assert_eq!(waiting, ["B00000UNSV"]);

        // Offline: everything waits, and the rest isn't tried.
        update_pending_finished(&key, |pending| {
            pending.clear();
            pending.insert("B0000OFFL1".into(), true);
            pending.insert("B0000OFFL2".into(), true);
        })
        .unwrap();
        let mut tries = 0;
        send_pending_finished(&key, |_, _| {
            tries += 1;
            Err(refusal(503))
        });
        assert_eq!((tries, pending_finished(&key).len()), (1, 2));
        let _ = std::fs::remove_dir_all(account_directory(&key).unwrap());
    }

    #[test]
    fn audible_times_parse_in_both_forms() {
        assert_eq!(
            parse_audible_time("2026-11-01T20:14:51.357Z"),
            Some(1_793_564_091)
        );
        assert_eq!(
            parse_audible_time("2026-11-01 20:14:51.357"),
            Some(1_793_564_091)
        );
        assert_eq!(parse_audible_time("soon"), None);
    }

    #[test]
    fn playable_path_excludes_encrypted_and_partial_downloads() {
        let directory = std::env::temp_dir().join(format!(
            "better-audible-playable-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let asin = audible::Asin::new("B002V5D7RU").unwrap();
        assert!(playable_path(&directory, &asin).is_none());
        for extension in ["aax", "aaxc", "aaxc.part", "partial.m4b"] {
            std::fs::write(directory.join(format!("{asin}.{extension}")), []).unwrap();
        }
        assert!(playable_path(&directory, &asin).is_none());
        let audio = directory.join(format!("{asin}.m4b"));
        std::fs::write(&audio, []).unwrap();
        assert_eq!(playable_path(&directory, &asin), Some(audio.clone()));
        std::fs::remove_file(audio).unwrap();
        let audio = directory.join(format!("{asin}.m4a"));
        std::fs::write(&audio, []).unwrap();
        assert_eq!(playable_path(&directory, &asin), Some(audio));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn session_store_reuses_reads_and_tracks_writes_and_deletes() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        #[derive(Default)]
        struct CountingStore {
            inner: audible::credentials::MemoryStore,
            reads: AtomicUsize,
            writes: AtomicUsize,
            deny: std::sync::atomic::AtomicBool,
        }
        impl CredentialStore for CountingStore {
            fn load(
                &self,
                profile: &str,
            ) -> audible::Result<Option<audible::credentials::Credentials>> {
                self.reads.fetch_add(1, Ordering::SeqCst);
                if self.deny.load(Ordering::SeqCst) {
                    return Err(audible::Error::CredentialStore("User canceled".into()));
                }
                self.inner.load(profile)
            }
            fn save(
                &self,
                profile: &str,
                credentials: &audible::credentials::Credentials,
            ) -> audible::Result<()> {
                self.writes.fetch_add(1, Ordering::SeqCst);
                self.inner.save(profile, credentials)
            }
            fn delete(&self, profile: &str) -> audible::Result<()> {
                self.inner.delete(profile)
            }
        }
        let persistent = Arc::new(CountingStore::default());
        let store = SessionStore::new(persistent.clone());
        assert!(store.load("default").unwrap().is_none());
        assert!(store.load("default").unwrap().is_none());
        assert_eq!(persistent.reads.load(Ordering::SeqCst), 1);
        let credentials: audible::credentials::Credentials =
            serde_json::from_value(serde_json::json!({
                "marketplace": "united_states",
                "device_serial": "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7cDe0f",
                "device_type": "test", "customer_id": "test", "adp_token": "test",
                "device_private_key": "test", "access_token": "test",
                "access_token_expires": "2030-01-01T00:00:00Z", "refresh_token": "test"
            }))
            .unwrap();
        store.save("default", &credentials).unwrap();
        assert_eq!(persistent.writes.load(Ordering::SeqCst), 1);
        assert_eq!(store.load("default").unwrap(), Some(credentials.clone()));

        // A refreshed access token stays in memory: no Keychain write.
        let mut refreshed = credentials.clone();
        refreshed.access_token = "fresh".into();
        store.save("default", &refreshed).unwrap();
        assert_eq!(persistent.writes.load(Ordering::SeqCst), 1);
        assert_eq!(store.load("default").unwrap(), Some(refreshed.clone()));
        // A real change (new refresh token) is written.
        refreshed.refresh_token = "rotated".into();
        store.save("default", &refreshed).unwrap();
        assert_eq!(persistent.writes.load(Ordering::SeqCst), 2);

        store.delete("default").unwrap();
        assert!(store.load("default").unwrap().is_none());
        assert_eq!(persistent.reads.load(Ordering::SeqCst), 1);

        // A cancelled prompt is not repeated until an explicit retry.
        let denying = Arc::new(CountingStore::default());
        denying.deny.store(true, Ordering::SeqCst);
        let store = SessionStore::new(denying.clone());
        assert!(store.load("default").is_err());
        assert!(store.load("default").is_err());
        assert_eq!(denying.reads.load(Ordering::SeqCst), 1);
        store.retry();
        assert!(store.load("default").is_err());
        assert_eq!(denying.reads.load(Ordering::SeqCst), 2);
    }
    #[test]
    fn only_a_passing_failure_leaves_a_stores_home_page_in_doubt() {
        let api = |status| audible::Error::Api {
            status,
            message: String::new(),
        };
        assert!(may_pass(&api(503)));
        assert!(may_pass(&audible::Error::RateLimited { retry_after: None }));
        assert!(!may_pass(&api(400)));
        assert!(!may_pass(&audible::Error::NotFound {
            message: String::new()
        }));
    }
    #[test]
    fn position_cache_round_trips_and_account_paths_reject_traversal() {
        assert!(account_directory("../other-account").is_err());
        let dir =
            std::env::temp_dir().join(format!("better-audible-cache-test-{}", std::process::id()));
        let path = dir.join("position.json");
        write_json(
            &path,
            &SavedPosition {
                millis: 1234,
                pending: true,
                sent: None,
            },
        )
        .unwrap();
        let saved: SavedPosition = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.millis, 1234);
        assert!(saved.pending);
        write_json(
            &path,
            &SavedPosition {
                millis: 4567,
                pending: false,
                sent: None,
            },
        )
        .unwrap();
        let saved: SavedPosition = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.millis, 4567);
        assert!(!saved.pending);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn own_records_are_gathered_from_every_account() {
        let accounts =
            std::env::temp_dir().join(format!("better-audible-adopt-test-{}", std::process::id()));
        let path = |key: &str, folder: &str, asin: &str| {
            accounts.join(key).join(folder).join(format!("{asin}.json"))
        };
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let (local, bought) = ("LOCAL0000000000", "B000000001");
        let place = |key: &str, asin: &str, millis: u64, seconds: u64| {
            let path = path(key, "Positions", asin);
            let saved = SavedPosition {
                millis,
                pending: false,
                sent: None,
            };
            write_json(&path, &saved).unwrap();
            let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(time).unwrap();
        };
        let saved_place = || {
            let bytes = std::fs::read(path(OWN_FILES_KEY, "Positions", local)).unwrap();
            serde_json::from_slice::<SavedPosition>(&bytes)
                .unwrap()
                .millis
        };
        place(&a, local, 1_000, 100);
        place(&b, local, 2_000, 200);
        place(&a, bought, 3_000, 300);
        for (key, position) in [(&a, 5_000), (&b, 9_000)] {
            update_bookmark_file(&path(key, "Bookmarks", local), position, true).unwrap();
        }
        adopt_own_records(&accounts);
        assert_eq!(saved_place(), 2_000);
        let own_bookmarks = path(OWN_FILES_KEY, "Bookmarks", local);
        assert_eq!(
            read_bookmark_positions(&own_bookmarks).unwrap(),
            [5_000, 9_000]
        );
        // Audible books stay with their account.
        assert!(path(&a, "Positions", bought).exists());
        // An older place never replaces a newer one; a newer one does.
        place(&a, local, 4_000, 150);
        adopt_own_records(&accounts);
        assert_eq!(saved_place(), 2_000);
        place(&a, local, 5_000, 400);
        adopt_own_records(&accounts);
        assert_eq!(saved_place(), 5_000);
        // A bookmark removed since stays removed.
        update_bookmark_file(&own_bookmarks, 5_000, false).unwrap();
        adopt_own_records(&accounts);
        assert_eq!(read_bookmark_positions(&own_bookmarks).unwrap(), [9_000]);
        std::fs::remove_dir_all(accounts).unwrap();
    }

    fn scratch_place(name: &str) -> std::path::PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "better-audible-place-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        directory.join("book.json")
    }

    fn read_place(path: &std::path::Path) -> SavedPosition {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn a_place_audible_cannot_take_now_is_kept_and_waits() {
        let path = scratch_place("waits");
        let save = |millis, result: anyhow::Result<PlaceSync>| {
            keep_and_send(&path, millis, || Some(1_000), || result, || true).unwrap()
        };
        let busy = || audible::Error::Api {
            status: 503,
            message: "busy".into(),
        };
        assert_eq!(save(1_000, Ok(PlaceSync::Synced)), PlaceSync::Synced);
        assert!(!read_place(&path).pending);
        for millis in [2_000, 3_000] {
            assert_eq!(save(millis, Err(busy().into())), PlaceSync::Waiting);
            let place = read_place(&path);
            assert!(place.pending);
            assert_eq!((place.millis, place.sent), (millis, Some(1_000)));
        }
        let gone = audible::Error::NotFound {
            message: "gone".into(),
        };
        assert_eq!(
            save(4_000, Err(gone.into())),
            PlaceSync::Refused("not found: gone".into())
        );
        assert_eq!(read_place(&path).millis, 4_000);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_place_is_kept_while_an_earlier_one_is_still_being_sent() {
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::sync::mpsc::channel;
        let path = &scratch_place("stuck");
        let latest = &AtomicU64::new(1);
        let is_latest = |version| move || latest.load(Ordering::SeqCst) == version;
        let (sending, stuck) = channel();
        let (answer, answered) = channel();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let send = move || {
                    sending.send(()).unwrap();
                    Ok(answered.recv().unwrap())
                };
                keep_and_send(path, 1_000, || None, send, is_latest(1)).unwrap()
            });
            stuck.recv().unwrap();
            latest.store(2, Ordering::SeqCst);
            let newer = scope.spawn(move || {
                let send = || {
                    // Audible took the first meanwhile, which the file says.
                    assert_eq!(read_place(path).sent, Some(1_000));
                    Ok(PlaceSync::Synced)
                };
                keep_and_send(path, 2_000, || None, send, is_latest(2)).unwrap()
            });
            // Answered in the end whatever happens, so a failure can't hang.
            let start = std::time::Instant::now();
            while read_place(path).millis != 2_000 && start.elapsed().as_secs() < 5 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let kept = read_place(path);
            answer.send(PlaceSync::Synced).unwrap();
            assert_eq!((kept.millis, kept.pending), (2_000, true));
            assert_eq!(newer.join().unwrap(), PlaceSync::Synced);
        });
        let place = read_place(path);
        assert_eq!((place.millis, place.pending), (2_000, false));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_place_that_cannot_be_kept_here_still_reaches_audible() {
        // A file where the folder should be, so nothing can be written.
        let blocked = scratch_place("blocked");
        std::fs::write(blocked.parent().unwrap(), "").unwrap();
        let sent = keep_and_send(&blocked, 1_000, || None, || Ok(PlaceSync::Synced), || true);
        assert_eq!(sent.unwrap(), PlaceSync::Synced);
        let offline = || Err(audible::Error::RateLimited { retry_after: None }.into());
        assert!(keep_and_send(&blocked, 1_000, || None, offline, || true).is_err());
        std::fs::remove_file(blocked.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_save_never_replaces_a_place_set_on_another_device_unseen() {
        let key = "a".repeat(64);
        let saved = |millis, sent: Option<u64>| SavedPosition {
            millis,
            pending: sent.is_some(),
            sent,
        };
        let asin = audible::Asin::new("TESTELSEWHERE").unwrap();
        let unseen = |saved: Option<&SavedPosition>, millis, there| {
            unseen_place(&key, &asin, saved, millis, there)
        };
        // Audible still has what this computer gave it, before or after a
        // stretch offline.
        assert_eq!(
            unseen(Some(&saved(100_000, None)), 200_000, Some(100_000)),
            None
        );
        let offline = saved(300_000, Some(100_000));
        assert_eq!(unseen(Some(&offline), 400_000, Some(100_000)), None);
        // The phone moved it, ahead or back, whatever the clocks say.
        for there in [900_000, 10_000] {
            assert_eq!(unseen(Some(&offline), 400_000, Some(there)), Some(there));
        }
        // Never opened here before, so nothing says the place is known.
        assert_eq!(unseen(None, 400_000, Some(900_000)), Some(900_000));
        assert_eq!(unseen(None, 400_000, None), None);
        // As good as the same place.
        assert_eq!(unseen(Some(&offline), 895_000, Some(900_000)), None);

        // Once the listener has seen it, their choice is saved.
        place_seen(&key, &asin, 900_000);
        assert_eq!(unseen(Some(&offline), 400_000, Some(900_000)), None);
        assert_eq!(last_seen(&key, &asin), Some(900_000));
        // Audible answering with the place before the last isn't a phone.
        place_seen(&key, &asin, 930_000);
        assert_eq!(
            unseen(Some(&saved(930_000, None)), 990_000, Some(900_000)),
            None
        );
    }

    #[test]
    fn own_files_share_records_across_accounts() {
        let own = audible::Asin::new("LOCAL0000000000").unwrap();
        let bought = audible::Asin::new("B000000001").unwrap();
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        assert_eq!(
            position_path(&a, &own).unwrap(),
            position_path(&b, &own).unwrap()
        );
        assert_ne!(
            position_path(&a, &bought).unwrap(),
            position_path(&b, &bought).unwrap()
        );
    }

    #[test]
    fn bookmark_file_adds_deduplicates_and_removes_positions() {
        let directory = std::env::temp_dir().join(format!(
            "better-audible-bookmarks-test-{}",
            std::process::id()
        ));
        let path = directory.join("book.json");
        update_bookmark_file(&path, 10_000, true).unwrap();
        update_bookmark_file(&path, 5_000, true).unwrap();
        update_bookmark_file(&path, 10_000, true).unwrap();
        assert_eq!(read_bookmark_positions(&path).unwrap(), vec![5_000, 10_000]);
        update_bookmark_file(&path, 5_000, false).unwrap();
        assert_eq!(read_bookmark_positions(&path).unwrap(), vec![10_000]);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn appearance_preferences_round_trip_and_unknown_values_are_safe() {
        for mode in ui::theme::Mode::ALL {
            for accent in ui::theme::AccentTheme::ALL {
                let settings = ui::ThemeSettings {
                    mode,
                    accent,
                    tint_with_cover: false,
                    app_icon: mode,
                    read_along_step: 3,
                    read_along_anchor: ui::theme::ReadAlongAnchor::Bottom,
                    read_along_ahead: ui::theme::ReadAlongAhead::Blurred,
                    read_along_word_by_word: true,
                    read_along_font: gpui_kit::SharedString::new_static("Newsreader"),
                };
                let bytes = serde_json::to_vec(&AppearanceRecord::from(settings.clone())).unwrap();
                let restored: AppearanceRecord = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(restored.settings(), settings);
            }
        }
        let unknown = AppearanceRecord {
            mode: "unknown".into(),
            accent: "unknown".into(),
            tint_with_cover: true,
            app_icon: None,
            read_along_step: None,
            read_along_anchor: Some("unknown".into()),
            read_along_hide_ahead: false,
            read_along_ahead: None,
            read_along_word_by_word: false,
            read_along_font: Some("   ".into()),
        };
        assert_eq!(unknown.settings().mode, ui::theme::Mode::Light);
        assert_eq!(unknown.settings().app_icon, ui::theme::Mode::Automatic);
        assert_eq!(
            unknown.settings().read_along_step,
            ui::theme::READ_ALONG_DEFAULT_STEP
        );
        assert_eq!(unknown.settings().accent, ui::theme::AccentTheme::Ember);
        assert_eq!(
            unknown.settings().read_along_anchor,
            ui::theme::ReadAlongAnchor::Middle
        );
        assert_eq!(
            unknown.settings().read_along_font.as_ref(),
            ui::typography::family::BOOK
        );
        // Files from before these settings: Middle, every line shown.
        let old: AppearanceRecord = serde_json::from_slice(
            br#"{"mode":"Dark","accent":"Ember","tint_with_cover":true,"read_along_step":2}"#,
        )
        .unwrap();
        assert_eq!(
            old.settings().read_along_anchor,
            ui::theme::ReadAlongAnchor::Middle
        );
        assert_eq!(
            old.settings().read_along_ahead,
            ui::theme::ReadAlongAhead::Show
        );
        assert!(!old.settings().read_along_word_by_word);
        // Saved while it was called lyrics.
        let named_lyrics: AppearanceRecord = serde_json::from_slice(
            br#"{"mode":"Dark","accent":"Ember","tint_with_cover":true,"read_along_lyrics":true}"#,
        )
        .unwrap();
        assert!(named_lyrics.settings().read_along_word_by_word);
        // Files from when lines ahead could only be hidden: dots.
        let hidden: AppearanceRecord = serde_json::from_slice(
            br#"{"mode":"Dark","accent":"Ember","tint_with_cover":true,"read_along_hide_ahead":true}"#,
        )
        .unwrap();
        assert_eq!(
            hidden.settings().read_along_ahead,
            ui::theme::ReadAlongAhead::Dots
        );
    }

    #[test]
    fn the_zoom_factor_survives_a_relaunch() {
        save_zoom(1.3);
        assert_eq!(load_zoom(), Some(1.3));
    }

    #[test]
    fn superseded_appearance_writes_are_skipped() {
        let old = register_appearance_write();
        let _new = register_appearance_write();
        assert!(save_appearance(ui::ThemeSettings::default(), old).is_ok());
    }

    #[test]
    fn without_sync_places_and_marks_stay_here_and_wait() {
        let key = "c".repeat(64);
        let asin = audible::Asin::new("B0UNSYNCED").unwrap();
        let off = crate::sync::Prefs {
            audible: false,
            audiobookshelf: true,
        };
        crate::sync::with_choice(off, || {
            // Nobody is signed in, so anything that asked Audible would fail.
            let save = |millis| save_position(&key, &asin, millis, register_save(&asin)).unwrap();
            assert_eq!(save(61_000), PlaceSync::Waiting);
            assert_eq!(save(95_000), PlaceSync::Waiting);
            assert_eq!(position(&key, &asin).unwrap(), Some(95_000));
            assert_eq!(position_elsewhere(&key, &asin), None);
            assert!(local_position(&key, &asin).unwrap().pending);

            let marked = set_all_finished(&key, vec![(asin.clone(), None)], true);
            assert!(marked[0].1.is_ok());
            assert_eq!(pending_finished(&key).get(asin.as_ref()), Some(&true));

            record_listening(
                &key,
                audible::api::stats::ListeningEvent {
                    asin: asin.clone(),
                    start_timestamp: "2026-12-30T10:00:00.000Z".into(),
                    end_timestamp: "2026-12-30T10:10:00.000Z".into(),
                    start_position_ms: 0,
                    end_position_ms: 600_000,
                    length_ms: 3_600_000,
                    local_timezone: "UTC".into(),
                    streaming: false,
                    online: true,
                    narration_speed: 1.,
                },
            );
            assert!(pending_stats(&key).is_empty());
        });
        std::fs::remove_dir_all(account_directory(&key).unwrap()).unwrap();
    }

    const AUDIBLE_OFF: crate::sync::Prefs = crate::sync::Prefs {
        audible: false,
        audiobookshelf: true,
    };

    /// Keeps a place that Audible hasn't taken, last agreed at `sent`.
    fn keep_pending(key: &str, asin: &audible::Asin, millis: u64, sent: u64) {
        let saved = SavedPosition {
            millis,
            pending: true,
            sent: Some(sent),
        };
        write_json(&position_path(key, asin).unwrap(), &saved).unwrap();
    }

    #[test]
    fn a_book_moved_on_both_sides_waits_for_an_answer() {
        let key = "1a".repeat(32);
        let asin = audible::Asin::new("B0BOTHMOVE").unwrap();
        keep_pending(&key, &asin, 300_000, 100_000);
        // Another device moved it since, however much later that was.
        let titles: Vec<audible::models::TitlePosition> = vec![
            serde_json::from_value(serde_json::json!({
                "asin": asin.as_ref(),
                "last_position_heard": {
                    "position_ms": 900_000,
                    "last_updated": "2099-01-01T00:00:00.000Z",
                    "status": "Exists",
                },
            }))
            .unwrap(),
        ];
        crate::sync::with_choice(Default::default(), || {
            let items = [book(asin.as_ref(), 10.)].into_iter();
            send_pending_positions(
                &key,
                items,
                |_| Ok(titles),
                |_, _| panic!("sent over the other device's place"),
            );
        });
        let saved = local_position(&key, &asin).unwrap();
        assert!(saved.pending);
        // It opens where it was here, and the next save asks.
        assert_eq!(start_from(&key, &asin, Some(&saved), 900_000), 300_000);
        assert_eq!(
            unseen_place(&key, &asin, Some(&saved), 300_000, Some(900_000)),
            Some(900_000)
        );
        // A book that only moved elsewhere goes on from there.
        let sent = SavedPosition {
            millis: 300_000,
            pending: false,
            sent: None,
        };
        assert_eq!(start_from(&key, &asin, Some(&sent), 900_000), 900_000);
        std::fs::remove_dir_all(account_directory(&key).unwrap()).unwrap();
    }

    #[test]
    fn a_batch_stops_when_sync_is_turned_off_partway() {
        let key = "1b".repeat(32);
        let asins = ["B0000PART1", "B0000PART2"];
        crate::sync::with_choice(Default::default(), || {
            for asin in asins {
                keep_pending(&key, &audible::Asin::new(asin).unwrap(), 300_000, 100_000);
            }
            let mut sent = Vec::new();
            send_pending_positions(
                &key,
                asins.into_iter().map(|asin| book(asin, 10.)),
                |_| Ok(Vec::new()),
                |asin, _| {
                    sent.push(asin.to_string());
                    crate::sync::choose(AUDIBLE_OFF);
                    Ok(())
                },
            );
            assert_eq!(sent, asins[..1]);

            crate::sync::choose(Default::default());
            update_pending_finished(&key, |pending| {
                pending.extend(asins.map(|asin| (asin.to_owned(), true)));
            })
            .unwrap();
            let mut sent = Vec::new();
            send_pending_finished(&key, |asin, _| {
                sent.push(asin.to_string());
                crate::sync::choose(AUDIBLE_OFF);
                Ok(())
            });
            assert_eq!(sent, asins[..1]);
            let waiting: Vec<_> = pending_finished(&key).into_keys().collect();
            assert_eq!(waiting, asins[1..]);
        });
        std::fs::remove_dir_all(account_directory(&key).unwrap()).unwrap();
    }

    #[test]
    fn without_sync_an_unopened_book_starts_where_the_library_shows_it() {
        let key = "d".repeat(64);
        let asin = audible::Asin::new("B0NEVEROPEN").unwrap();
        let mut library = own_files();
        library.account_key = key.clone();
        library.items = vec![
            serde_json::from_value(serde_json::json!({
                "asin": asin.as_ref(),
                "runtime_length_min": 100,
                "percent_complete": 25.0,
            }))
            .unwrap(),
        ];
        write_json(
            &account_directory(&key).unwrap().join("library.json"),
            &library,
        )
        .unwrap();
        let off = crate::sync::Prefs {
            audible: false,
            audiobookshelf: true,
        };
        crate::sync::with_choice(off, || {
            assert_eq!(position(&key, &asin).unwrap(), Some(25 * 60_000));
        });
        std::fs::remove_dir_all(account_directory(&key).unwrap()).unwrap();
    }

    #[test]
    fn obsolete_position_writes_are_discarded_before_accessing_credentials() {
        let asin = audible::Asin::new("TESTPOSITION").unwrap();
        let old = register_save(&asin);
        let _new = register_save(&asin);
        assert!(save_position(&"a".repeat(64), &asin, 1200, old).is_ok());
    }

    #[cfg(target_os = "linux")]
    fn saved_sign_in(token: &str) -> audible::credentials::Credentials {
        // Each sign-in registers a device of its own.
        let serial = format!("{token:a<40}");
        serde_json::from_value(serde_json::json!({
            "marketplace": "united_states",
            "device_serial": serial,
            "device_type": "test", "customer_id": "test", "adp_token": token,
            "device_private_key": "test", "access_token": token,
            "access_token_expires": "2030-01-01T00:00:00Z", "refresh_token": "test"
        }))
        .unwrap()
    }

    /// A keyring whose unlock prompt can be closed.
    #[cfg(target_os = "linux")]
    #[derive(Default)]
    struct LockableKeyring {
        items: audible::credentials::MemoryStore,
        locked: std::sync::atomic::AtomicBool,
    }

    #[cfg(target_os = "linux")]
    impl LockableKeyring {
        fn lock(&self, locked: bool) {
            self.locked
                .store(locked, std::sync::atomic::Ordering::SeqCst);
        }

        fn items(&self) -> audible::Result<&audible::credentials::MemoryStore> {
            if self.locked.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(audible::Error::CredentialStore(
                    "Prompt was dismissed".into(),
                ));
            }
            Ok(&self.items)
        }
    }

    #[cfg(target_os = "linux")]
    impl CredentialStore for LockableKeyring {
        fn load(
            &self,
            profile: &str,
        ) -> audible::Result<Option<audible::credentials::Credentials>> {
            self.items()?.load(profile)
        }

        fn save(
            &self,
            profile: &str,
            credentials: &audible::credentials::Credentials,
        ) -> audible::Result<()> {
            self.items()?.save(profile, credentials)
        }

        fn delete(&self, profile: &str) -> audible::Result<()> {
            self.items()?.delete(profile)
        }
    }

    /// One computer's sign-in storage, launched with and without its keyring.
    #[cfg(target_os = "linux")]
    struct KeyringSetup {
        file: Arc<audible::credentials::MemoryStore>,
        keyring: Arc<LockableKeyring>,
        folder: std::path::PathBuf,
    }

    #[cfg(target_os = "linux")]
    impl KeyringSetup {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!(
                "unabridged-keyring-test-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&folder);
            Self {
                file: Default::default(),
                keyring: Default::default(),
                folder,
            }
        }

        fn launch(&self, with_keyring: bool) -> MovedToKeyring {
            MovedToKeyring {
                file: self.file.clone(),
                keyring: self.keyring.clone(),
                running: Box::new(move || with_keyring),
                signed_out: self.folder.join("signed-out"),
                held: Default::default(),
            }
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for KeyringSetup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_plaintext_sign_in_moves_to_the_keyring_and_the_file_is_removed() {
        let setup = KeyringSetup::new("moves");
        let store = setup.launch(true);
        let old = saved_sign_in("old");
        setup.file.save(PROFILE, &old).unwrap();
        assert_eq!(store.load(PROFILE).unwrap(), Some(old.clone()));
        assert!(setup.file.load(PROFILE).unwrap().is_none());
        assert_eq!(setup.keyring.load(PROFILE).unwrap(), Some(old));

        let new = saved_sign_in("new");
        store.save(PROFILE, &new).unwrap();
        assert!(setup.file.load(PROFILE).unwrap().is_none());
        assert_eq!(setup.keyring.load(PROFILE).unwrap(), Some(new.clone()));
        assert_eq!(store.load(PROFILE).unwrap(), Some(new));

        store.delete(PROFILE).unwrap();
        assert!(setup.keyring.load(PROFILE).unwrap().is_none());
        assert!(setup.file.load(PROFILE).unwrap().is_none());
        assert!(!setup.folder.join("signed-out").exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sign_in_the_keyring_refuses_goes_into_a_file_only_when_chosen() {
        for with_keyring in [true, false] {
            let setup = KeyringSetup::new("refused");
            setup.keyring.lock(true);
            let store = setup.launch(with_keyring);
            let new = saved_sign_in("new");
            store.save(PROFILE, &new).unwrap();
            // Signed in, but nothing is on disk until the listener chooses.
            assert_eq!(store.load(PROFILE).unwrap(), Some(new.clone()));
            assert!(store.has_unsaved());
            assert!(setup.file.load(PROFILE).unwrap().is_none());
            // Nor does a later change to it put it there.
            let mut changed = new.clone();
            changed.refresh_token = "rotated".into();
            store.save(PROFILE, &changed).unwrap();
            assert!(setup.file.load(PROFILE).unwrap().is_none());
            assert!(store.save_unsaved(PROFILE, SignInPlace::Keyring).is_err());
            assert!(store.has_unsaved());

            store.save_unsaved(PROFILE, SignInPlace::File).unwrap();
            assert!(!store.has_unsaved());
            assert_eq!(setup.file.load(PROFILE).unwrap(), Some(changed.clone()));
            // Refused again at the next launch: still signed in.
            assert_eq!(
                setup.launch(with_keyring).load(PROFILE).unwrap(),
                Some(changed.clone())
            );
            // Unlocked at the one after: it moves over.
            setup.keyring.lock(false);
            assert_eq!(
                setup.launch(true).load(PROFILE).unwrap(),
                Some(changed.clone())
            );
            assert_eq!(setup.keyring.load(PROFILE).unwrap(), Some(changed));
            assert!(setup.file.load(PROFILE).unwrap().is_none());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn trying_the_keyring_again_saves_the_sign_in_there() {
        let setup = KeyringSetup::new("again");
        setup.keyring.lock(true);
        let store = setup.launch(true);
        let new = saved_sign_in("new");
        store.save(PROFILE, &new).unwrap();
        setup.keyring.lock(false);
        store.save_unsaved(PROFILE, SignInPlace::Keyring).unwrap();
        assert!(!store.has_unsaved());
        assert!(setup.file.load(PROFILE).unwrap().is_none());
        assert_eq!(setup.launch(true).load(PROFILE).unwrap(), Some(new));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sign_in_that_is_not_saved_ends_with_the_app_and_so_does_the_old_one() {
        let setup = KeyringSetup::new("unsaved");
        let old = saved_sign_in("old");
        let new = saved_sign_in("new");
        // The old one in the keyring, and in a file from an older version.
        for in_file in [false, true] {
            setup.launch(true).save(PROFILE, &old).unwrap();
            if in_file {
                setup.file.save(PROFILE, &old).unwrap();
            }
            let store = setup.launch(false);
            store.load(PROFILE).unwrap();
            store.save(PROFILE, &new).unwrap();
            assert_eq!(store.load(PROFILE).unwrap(), Some(new.clone()));
            assert!(setup.launch(true).load(PROFILE).unwrap().is_none());
            assert!(setup.keyring.load(PROFILE).unwrap().is_none());
            assert!(setup.file.load(PROFILE).unwrap().is_none());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_keyring_locked_later_keeps_the_sign_in_it_has() {
        let setup = KeyringSetup::new("locked-later");
        let saved = saved_sign_in("saved");
        setup.launch(true).save(PROFILE, &saved).unwrap();
        let store = setup.launch(true);
        store.load(PROFILE).unwrap();
        setup.keyring.lock(true);
        let mut changed = saved.clone();
        changed.refresh_token = "rotated".into();
        assert!(store.save(PROFILE, &changed).is_err());
        assert!(!store.has_unsaved());
        assert!(setup.file.load(PROFILE).unwrap().is_none());
        setup.keyring.lock(false);
        assert_eq!(setup.launch(true).load(PROFILE).unwrap(), Some(saved));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sign_in_put_in_a_file_replaces_the_one_in_the_keyring() {
        let setup = KeyringSetup::new("replaces");
        setup
            .launch(true)
            .save(PROFILE, &saved_sign_in("old"))
            .unwrap();
        let new = saved_sign_in("new");
        let store = setup.launch(false);
        store.save(PROFILE, &new).unwrap();
        store.save_unsaved(PROFILE, SignInPlace::File).unwrap();
        for _ in 0..2 {
            assert_eq!(setup.launch(true).load(PROFILE).unwrap(), Some(new.clone()));
        }
        assert_eq!(setup.keyring.load(PROFILE).unwrap(), Some(new));
        assert!(setup.file.load(PROFILE).unwrap().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn signing_out_without_the_keyring_is_remembered_until_it_is_back() {
        let setup = KeyringSetup::new("signed-out");
        let old = saved_sign_in("old");
        setup.launch(true).save(PROFILE, &old).unwrap();
        setup.launch(false).delete(PROFILE).unwrap();
        // Still locked: signed out, with the old entry waiting.
        setup.keyring.lock(true);
        assert!(setup.launch(true).load(PROFILE).unwrap().is_none());
        setup.keyring.lock(false);
        assert_eq!(setup.keyring.load(PROFILE).unwrap(), Some(old));
        // Unlocked: the old entry goes.
        assert!(setup.launch(true).load(PROFILE).unwrap().is_none());
        assert!(setup.keyring.load(PROFILE).unwrap().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn signing_out_works_when_the_keyring_cannot_be_read() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let setup = KeyringSetup::new("unreadable");
        for with_keyring in [true, false] {
            setup.keyring.lock(false);
            setup
                .launch(true)
                .save(PROFILE, &saved_sign_in("old"))
                .unwrap();
            setup.keyring.lock(true);
            sign_out_of(&runtime, Arc::new(setup.launch(with_keyring))).unwrap();
            setup.keyring.lock(false);
            assert!(setup.launch(true).load(PROFILE).unwrap().is_none());
        }
    }

    #[test]
    fn tests_never_see_the_listeners_own_sign_in() {
        assert!(!has_sign_in());
    }
}
