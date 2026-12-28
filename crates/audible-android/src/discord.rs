//! Showing the book being listened to on Discord, as the desktop app does.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};

use discord_presence::{ConnectionState, Published};

use crate::error::BridgeError;

type BadgeStyle = discord_presence::BadgeStyle;
type ProgressMode = discord_presence::ProgressMode;
type ThirdLine = discord_presence::ThirdLine;
type ButtonStyle = discord_presence::ButtonStyle;
type DiscordChoices = discord_presence::Prefs;
type Listening = discord_presence::Snapshot;

/// The badge on the cover's corner.
#[uniffi::remote(Enum)]
pub enum BadgeStyle {
    Light,
    Dark,
    Book,
    None,
}

/// What the progress bar follows.
#[uniffi::remote(Enum)]
pub enum ProgressMode {
    Chapter,
    Book,
    Off,
}

/// What the third line says.
#[uniffi::remote(Enum)]
pub enum ThirdLine {
    Chapter,
    OnUnabridged,
    TimeLeft,
}

/// The buttons under the card.
#[uniffi::remote(Enum)]
pub enum ButtonStyle {
    AppOnly,
    Both,
    None,
}

/// What the listener chose to share.
#[uniffi::remote(Record)]
pub struct DiscordChoices {
    pub enabled: bool,
    pub badge: BadgeStyle,
    pub progress: ProgressMode,
    pub third_line: ThirdLine,
    pub buttons: ButtonStyle,
    pub hide_when_paused: bool,
    pub hidden_books: Vec<String>,
}

/// The book being listened to. Times are in seconds of its audio.
#[uniffi::remote(Record)]
pub struct Listening {
    pub id: String,
    pub title: String,
    pub author: String,
    pub chapter: Option<String>,
    pub cover_url: Option<String>,
    pub audible_url: Option<String>,
    pub chapter_elapsed: f64,
    pub chapter_duration: f64,
    pub book_elapsed: f64,
    pub book_duration: f64,
    pub playing: bool,
    pub rate: f32,
}

/// How the connection to Discord is doing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DiscordStatus {
    /// The signed-in person's name on Discord, when there is one.
    pub user: Option<String>,
    /// The browser is on Discord's sign-in page.
    pub signing_in: bool,
    /// The person approved, and the sign-in is being finished.
    pub connecting: bool,
    /// Discord no longer accepts the login.
    pub needs_sign_in: bool,
    /// What went wrong last.
    pub problem: Option<String>,
}

/// The words on the card, as Discord shows them.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DiscordCard {
    /// The line under the title.
    pub second: String,
    /// The line under that.
    pub third: String,
    /// The time heard and the whole, as clocks, when there is a progress bar.
    pub clocks: Option<Vec<String>>,
    /// How full the bar is, from 0 to 1.
    pub progress: f32,
}

/// The card for `listening`.
#[uniffi::export]
pub fn discord_card(listening: Listening, choices: DiscordChoices) -> DiscordCard {
    let times = listening.progress_times(choices.progress);
    DiscordCard {
        second: listening.line2(),
        third: listening.line3(&choices),
        progress: times.map_or(0., |(elapsed, total)| (elapsed / total) as f32),
        clocks: times
            .map(|(elapsed, total)| [elapsed, total].map(discord_presence::format_clock).into()),
    }
}

/// The connection to Discord, and what is shared over it.
#[derive(uniffi::Object)]
pub struct Discord {
    choices_file: PathBuf,
    shared: Mutex<Shared>,
}

struct Shared {
    choices: DiscordChoices,
    published: Published,
    approved: Option<mpsc::Receiver<()>>,
    login: Option<mpsc::Receiver<Result<discord_presence::AuthTokens, String>>>,
}

#[uniffi::export]
impl Discord {
    /// Opens the one connection there is, which keeps its login and choices in `folder`.
    #[uniffi::constructor]
    pub fn new(folder: String) -> Self {
        let folder = PathBuf::from(folder);
        let choices_file = folder.join("discord.json");
        discord_presence::keep_in(folder);
        let choices = std::fs::read(&choices_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            choices_file,
            shared: Mutex::new(Shared {
                choices,
                published: Published::default(),
                approved: None,
                login: None,
            }),
        }
    }

    /// What the listener chose.
    pub fn choices(&self) -> DiscordChoices {
        self.shared().choices.clone()
    }

    /// Changes what the listener chose.
    pub fn choose(&self, choices: DiscordChoices) -> Result<(), BridgeError> {
        self.save(&choices)?;
        self.shared().choices = choices;
        Ok(())
    }

    /// Shows `listening`, or nothing, when something about it changed.
    pub fn show(&self, listening: Option<Listening>) {
        let shared = &mut *self.shared();
        shared.published.sync(listening.as_ref(), &shared.choices);
    }

    /// How the connection is doing.
    pub fn status(&self) -> DiscordStatus {
        let state = discord_presence::connection_state();
        let waiting = discord_presence::pending_login().is_some();
        DiscordStatus {
            user: discord_presence::connected_username(),
            signing_in: state == ConnectionState::SigningIn && waiting,
            connecting: state == ConnectionState::SigningIn && !waiting,
            needs_sign_in: state == ConnectionState::AuthError,
            problem: discord_presence::last_error(),
        }
    }

    /// Starts signing in, and returns Discord's page to open in a browser. The
    /// same page again while one is still open, and none once it was approved.
    pub fn sign_in(&self) -> Result<Option<String>, BridgeError> {
        if let Some(page) = discord_presence::pending_login() {
            return Ok(Some(page));
        }
        if discord_presence::connection_state() == ConnectionState::SigningIn {
            return Ok(None);
        }
        let login = discord_presence::start_pkce_login().map_err(|error| {
            discord_presence::set_last_error(Some(error.to_string()));
            BridgeError::Other(error.to_string())
        })?;
        let shared = &mut *self.shared();
        shared.approved = Some(login.approved);
        shared.login = Some(login.done);
        Ok(Some(login.page))
    }

    /// Waits for the person to approve in the browser, and says whether they did.
    /// Blocks its thread for up to five minutes.
    pub fn await_approval(&self) -> bool {
        let approved = self.shared().approved.take();
        approved.is_some_and(|approved| approved.recv().is_ok())
    }

    /// Waits for the sign-in to end, and starts sharing when it worked. Blocks
    /// its thread for up to five minutes.
    pub fn await_sign_in(&self) -> bool {
        let Some(login) = self.shared().login.take() else {
            return false;
        };
        if !matches!(login.recv(), Ok(Ok(_))) {
            return false;
        }
        let shared = &mut *self.shared();
        shared.choices.enabled = true;
        shared.published.invalidate();
        // Sharing works for now even when this can't be kept.
        let _ = self.save(&shared.choices);
        true
    }

    /// Signs out of Discord and stops sharing.
    pub fn disconnect(&self) {
        let shared = &mut *self.shared();
        shared.choices.enabled = false;
        let _ = self.save(&shared.choices);
        discord_presence::disconnect_oauth();
        shared.published.invalidate();
        shared.published.sync(None, &shared.choices);
    }
}

impl Discord {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, choices: &DiscordChoices) -> Result<(), BridgeError> {
        let unsaved = |error: &dyn std::fmt::Display| BridgeError::Other(error.to_string());
        let bytes = serde_json::to_vec(choices).map_err(|error| unsaved(&error))?;
        if let Some(folder) = self.choices_file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| unsaved(&error))?;
        }
        std::fs::write(&self.choices_file, bytes).map_err(|error| unsaved(&error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listening() -> Listening {
        Listening {
            id: "B0LONGWINT".into(),
            title: "Long Winter Light".into(),
            author: "Mara Ellison".into(),
            chapter: Some("Snowline".into()),
            cover_url: None,
            audible_url: None,
            chapter_elapsed: 600.,
            chapter_duration: 1800.,
            book_elapsed: 3600.,
            book_duration: 10800.,
            playing: true,
            rate: 1.5,
        }
    }

    #[test]
    fn the_card_says_what_discord_will() {
        let card = discord_card(listening(), DiscordChoices::default());
        assert_eq!(card.second, "Mara Ellison");
        assert_eq!(card.third, "Snowline");
        assert_eq!(card.clocks.unwrap(), ["06:40", "20:00"]);
        assert!((card.progress - 1. / 3.).abs() < 0.001);
        let bare = DiscordChoices {
            progress: ProgressMode::Off,
            ..Default::default()
        };
        assert_eq!(discord_card(listening(), bare).clocks, None);
    }
}
