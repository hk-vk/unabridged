//! Which connected libraries share listening with other devices.
//!
//! Every connection syncs unless the listener turns it off in Settings. While
//! one is off, its places, finished marks and bookmarks stay on this computer
//! and the ones on its server are left alone, both ways: someone else on the
//! same account neither sees them nor changes them here. Books still stream
//! and download, and the library still lists new ones.
//!
//! Turned on again, places and finished marks catch up. Listening time isn't
//! recorded while it is off, so it never turns up in anyone's statistics.

use std::sync::RwLock;

/// A library the app is connected to that also keeps the listener's progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Audible,
    Audiobookshelf,
}

impl Connection {
    /// Where a book's progress syncs, or `None` for the listener's own files,
    /// which never leave this computer.
    pub fn of(asin: &audible::Asin) -> Option<Self> {
        if crate::local::is_local(asin) {
            None
        } else if crate::abs::is_abs(asin) {
            Some(Self::Audiobookshelf)
        } else {
            Some(Self::Audible)
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Audible => "Audible",
            Self::Audiobookshelf => "Audiobookshelf",
        }
    }
}

/// The listener's choice for each connection, saved with the playback settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub audible: bool,
    pub audiobookshelf: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self::ON
    }
}

impl Prefs {
    const ON: Self = Self {
        audible: true,
        audiobookshelf: true,
    };

    pub const fn is_on(self, connection: Connection) -> bool {
        match connection {
            Connection::Audible => self.audible,
            Connection::Audiobookshelf => self.audiobookshelf,
        }
    }

    pub fn set(&mut self, connection: Connection, on: bool) {
        match connection {
            Connection::Audible => self.audible = on,
            Connection::Audiobookshelf => self.audiobookshelf = on,
        }
    }
}

/// The choice in force. Saving and refreshing run on background threads, away
/// from the window that holds the settings.
static CHOSEN: RwLock<Prefs> = RwLock::new(Prefs::ON);

/// Puts a choice in force, at launch and whenever it changes.
pub fn choose(prefs: Prefs) {
    *CHOSEN
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = prefs;
}

pub fn is_on(connection: Connection) -> bool {
    CHOSEN
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_on(connection)
}

/// Runs `test` with `prefs` in force, one test at a time.
#[cfg(test)]
pub fn with_choice<T>(prefs: Prefs, test: impl FnOnce() -> T) -> T {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            choose(Prefs::ON);
        }
    }
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _restore = Restore;
    choose(prefs);
    test()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_syncs_until_turned_off() {
        assert!(Prefs::default().audible && Prefs::default().audiobookshelf);
        // Settings saved before there was a choice, and half-written ones.
        let old: crate::backend::PlaybackPrefs =
            serde_json::from_str(r#"{"speed":1.5,"volume":null}"#).unwrap();
        assert_eq!(old.sync, Prefs::ON);
        let partial: Prefs = serde_json::from_str(r#"{"audible":false}"#).unwrap();
        assert!(!partial.audible && partial.audiobookshelf);
    }

    #[test]
    fn each_connection_is_its_own_choice() {
        for (off, other) in [
            (Connection::Audible, Connection::Audiobookshelf),
            (Connection::Audiobookshelf, Connection::Audible),
        ] {
            let mut prefs = Prefs::default();
            prefs.set(off, false);
            assert!(!prefs.is_on(off) && prefs.is_on(other));
            let saved = serde_json::to_string(&prefs).unwrap();
            assert_eq!(serde_json::from_str::<Prefs>(&saved).unwrap(), prefs);
        }
    }

    #[test]
    fn a_book_syncs_with_the_library_it_came_from() {
        let of = |asin: &str| Connection::of(&audible::Asin::new(asin).unwrap());
        assert_eq!(of("B000000001"), Some(Connection::Audible));
        assert_eq!(of("ABS00123456789ABCDEF"), Some(Connection::Audiobookshelf));
        assert_eq!(of("LOCAL0000000000"), None);
    }
}
