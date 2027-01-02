//! The reading log: a row in Settings that opens a sheet with the trackers, the
//! books they hear of, and the questions both can have.
use super::settings::{setting_row, settings_section, stack_rows};
use super::*;
use crate::trackers::Ending;
use gpui_kit::{Role, base::FocusTrapElement as _};
use reading_log::{BookOn, Candidate, LogError, LoggedBook, SignIn, Standing, State, Tracker};
use ui::components::{GroupedList, ListRow, Switch};

const LIST_NAME: &str = "unabridged-books.csv";
/// The server most people on NeoDB use.
const NEODB: &str = "neodb.social";

/// What the reading log's part of the window shows.
pub(crate) struct LogView {
    /// The [`crate::trackers::Log::changes`] last drawn.
    pub(crate) shown: u64,
    /// The address of a server, or the email at Literal.
    pub(crate) name: Entity<InputState>,
    /// A password or key. Emptied as soon as it isn't needed.
    pub(crate) secret: Entity<InputState>,
    pub(crate) words: Entity<InputState>,
    pub(crate) sheet: Option<Sheet>,
    focus: gpui_kit::FocusHandle,
    return_focus: Option<gpui_kit::FocusHandle>,
    /// Goes up with everything asked, so a late answer to something else is dropped.
    turn: u64,
    pub(crate) open_book: Option<String>,
    /// Where the list of books was scrolled to, for after a look at one of them.
    books_scroll: gpui_kit::ScrollHandle,
    /// How saving the list for Goodreads went.
    saved: Option<String>,
    confirm_disconnect: Option<Tracker>,
}

pub(crate) enum Sheet {
    Trackers,
    Books,
    Connect {
        tracker: Tracker,
        stage: Stage,
        problem: Option<String>,
    },
    WhichBook {
        tracker: Tracker,
        id: String,
        title: String,
        note: String,
        /// What the tracker calls the book it takes this one for.
        now: Option<String>,
        /// None while it looks.
        found: Option<Result<Vec<Candidate>, String>>,
    },
}

impl Sheet {
    /// The sheet this one was opened from.
    fn before(&self) -> Option<Self> {
        match self {
            Self::Trackers => None,
            Self::Books | Self::Connect { .. } => Some(Self::Trackers),
            Self::WhichBook { .. } => Some(Self::Books),
        }
    }
}

pub(crate) enum Stage {
    Asking,
    Working,
    /// Waits for the listener to sign in on this page.
    InBrowser(String),
}

impl LogView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Shell>) -> Self {
        Self {
            shown: 0,
            name: cx.new(|cx| InputState::new(window, cx)),
            secret: cx.new(|cx| InputState::new(window, cx).masked(true)),
            words: cx.new(|cx| InputState::new(window, cx)),
            sheet: None,
            focus: cx.focus_handle(),
            return_focus: None,
            turn: 0,
            open_book: None,
            books_scroll: gpui_kit::ScrollHandle::new(),
            saved: None,
            confirm_disconnect: None,
        }
    }

    pub(crate) fn subscriptions(
        &self,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> Vec<gpui_kit::Subscription> {
        let connect = |input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Shell>| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.connect_tracker(window, cx);
                }
            })
        };
        vec![
            connect(&self.name, window, cx),
            connect(&self.secret, window, cx),
            cx.subscribe(&self.words, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.search_tracker(cx);
                }
            }),
        ]
    }
}

/// Whether the listener signs in on a page of the tracker's own.
fn in_browser(tracker: Tracker) -> bool {
    matches!(tracker, Tracker::Hardcover | Tracker::NeoDb)
}

/// What a tracker is, for someone who doesn't know it.
fn about(tracker: Tracker) -> &'static str {
    match tracker {
        Tracker::Hardcover => "Book tracker at hardcover.app",
        Tracker::Literal => "Book club and tracker at literal.club",
        Tracker::NeoDb => "Free tracker that runs on many servers",
        Tracker::BookOrbit => "Your own library server",
    }
}

fn how_to_connect(tracker: Tracker) -> &'static str {
    match tracker {
        Tracker::Hardcover => {
            "You sign in on Hardcover’s own page. It lets Unabridged see and change your library there, but not your password."
        }
        Tracker::Literal => {
            "Literal has no sign-in page for apps, so you sign in here with your email and password. New there, or usually sign in another way? Create an account or set a password on literal.club, then come back here."
        }
        Tracker::NeoDb => {
            "You sign in on your server’s own page. New books are shown to whoever you chose in your NeoDB settings."
        }
        Tracker::BookOrbit => {
            "In BookOrbit, open Settings, then API keys, and make a key with read and write access. Books in your BookOrbit library then follow what you hear in Unabridged."
        }
    }
}

fn connect_problem(tracker: Tracker, error: &LogError) -> String {
    let name = tracker.name();
    let own_site = matches!(tracker, Tracker::Hardcover | Tracker::Literal);
    match error {
        LogError::Offline(_) if own_site => {
            format!("{name} can’t be reached. Check your connection.")
        }
        LogError::Offline(_) => {
            "That server can’t be reached. Check the address and your connection.".into()
        }
        LogError::Busy(_) => format!("{name} is busy. Try again in a few minutes."),
        LogError::SignedOut(_) => match tracker {
            Tracker::Literal => "That email or password isn’t right.".into(),
            Tracker::BookOrbit => {
                "BookOrbit doesn’t accept that key. It may have expired, or keys may be off on that server.".into()
            }
            _ => format!("{name} didn’t accept the sign-in. Try again."),
        },
        LogError::ReadOnly => "That key can only read. Make one with read and write access.".into(),
        LogError::Rejected(_) | LogError::Other(_) if own_site => {
            "That didn’t work. Try again.".into()
        }
        LogError::Rejected(_) | LogError::Other(_) => {
            format!("That address didn’t answer like a {name} server.")
        }
    }
}

/// What the settings say about the log at a glance. The first thing that needs
/// the listener wins.
fn log_note(state: &State) -> String {
    let connected = state.trackers.iter().filter(|one| one.user.is_some());
    let connected: Vec<_> = connected.collect();
    if connected.is_empty() {
        return "Keep your book tracker up to date as you listen.".into();
    }
    if let Some(out) = connected.iter().find(|one| one.needs_sign_in) {
        return format!("{} needs you to sign in again.", out.tracker.name());
    }
    match unsure_books(state) {
        0 => {
            let names = connected.iter().map(|one| one.tracker.name());
            format!("Connected to {}.", names.collect::<Vec<_>>().join(", "))
        }
        1 => "1 book needs a look.".into(),
        count => format!("{count} books need a look."),
    }
}

/// How many books wait for the listener to say which ones they are on a tracker.
fn unsure_books(state: &State) -> usize {
    let unsure = |book: &&LoggedBook| book.logged && is_unsure(book);
    state.books.iter().filter(unsure).count()
}

fn is_unsure(book: &LoggedBook) -> bool {
    book.on.iter().any(|on| on.standing == Standing::Unsure)
}

fn books_note(state: &State) -> String {
    let logged = state.books.iter().filter(|book| book.logged).count();
    let off = state.books.len() - logged;
    let note = match off {
        0 => format!("{logged} logged"),
        _ => format!("{logged} logged, {off} switched off"),
    };
    match unsure_books(state) {
        0 => note + ".",
        1 => note + ". 1 needs a look.",
        count => format!("{note}. {count} need a look."),
    }
}

/// Where a book was found. Says what a tracker calls it when that may be another book.
fn book_log_note(book: &LoggedBook) -> String {
    let names = |standing| {
        let on = book.on.iter().filter(|on| on.standing == standing);
        on.map(|on| on.tracker.name())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let [unsure, found, absent] = [Standing::Unsure, Standing::Found, Standing::Absent].map(names);
    if !book.logged {
        return "Not logged".into();
    }
    if !unsure.is_empty() {
        return format!("Not found for certain on {unsure}");
    }
    let ours = book.heard.as_ref().map(|heard| heard.title.to_lowercase());
    if let [on] = book.on.as_slice()
        && let Some(theirs) = &on.their_title
        && Some(theirs.to_lowercase()) != ours
    {
        return format!("Found on {found} as “{theirs}”");
    }
    if !found.is_empty() {
        return format!("Found on {found}");
    }
    if !absent.is_empty() {
        return format!("Not on {absent}");
    }
    "Logged from when you next listen".into()
}

/// What tells a book on a tracker from the others.
fn book_note(author: &str, length_seconds: Option<u64>, pages: Option<u64>) -> String {
    let length = match (length_seconds, pages) {
        (Some(seconds), _) if seconds >= 60 => {
            Some(length_label(u32::try_from(seconds / 60).unwrap_or(0)))
        }
        (_, Some(pages)) => Some(format!("{pages} pages")),
        _ => None,
    };
    let author = Some(author.to_owned()).filter(|author| !author.trim().is_empty());
    author
        .into_iter()
        .chain(length)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What a tracker takes a book for, so a wrong one stands out.
fn match_note(on: &BookOn) -> String {
    match (on.standing, &on.their_title) {
        (Standing::Found, Some(title)) => format!("Matched to “{title}”"),
        (Standing::Found, None) => "Matched".into(),
        (Standing::Unsure, _) => "Not found for certain".into(),
        (Standing::Absent, _) => "You said it isn’t there".into(),
    }
}

fn picture(format: gpui_kit::ImageFormat, bytes: &[u8]) -> std::sync::Arc<gpui_kit::Image> {
    std::sync::Arc::new(gpui_kit::Image::from_bytes(format, bytes.to_vec()))
}

static HARDCOVER: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        picture(
            gpui_kit::ImageFormat::Svg,
            include_bytes!("../../../../assets/trackers/hardcover.svg"),
        )
    });
static NEODB_LOGO: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        picture(
            gpui_kit::ImageFormat::Png,
            include_bytes!("../../../../assets/trackers/neodb.png"),
        )
    });
static BOOKORBIT: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        picture(
            gpui_kit::ImageFormat::Svg,
            include_bytes!("../../../../assets/trackers/bookorbit.svg"),
        )
    });

/// A tracker's own logo. Literal's has one color, which has to show on a dark
/// window too.
fn logo(tracker: Tracker, size: f32, theme: &ui::Theme) -> gpui_kit::AnyElement {
    let image = match tracker {
        Tracker::Hardcover => HARDCOVER.clone(),
        Tracker::NeoDb => NEODB_LOGO.clone(),
        Tracker::BookOrbit => BOOKORBIT.clone(),
        Tracker::Literal => {
            return ui::icon(Icon::Literal)
                .size(px(size))
                .flex_none()
                .text_color(theme.colors.ink)
                .into_any_element();
        }
    };
    gpui_kit::img(image)
        .size(px(size))
        .flex_none()
        .into_any_element()
}

fn with_logo(tracker: Tracker, row: gpui_kit::Div, theme: &ui::Theme) -> gpui_kit::AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(logo(tracker, 24., theme))
        .child(row.flex_1().min_w_0())
        .into_any_element()
}

impl Shell {
    /// The reading log's row in Settings.
    pub(crate) fn reading_log_settings(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let state = self.reading_log.as_ref()?.state();
        let theme = cx.theme().clone();
        let connected = state.trackers.iter().filter(|one| one.user.is_some());
        let logos = connected.map(|one| logo(one.tracker, 18., &theme));
        let actions = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .children(logos)
            .child(
                Button::new("log-open")
                    .label("Open…")
                    .aria_label("Open the reading log")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_log_sheet(Sheet::Trackers, window, cx);
                    })),
            );
        let row = setting_row("Book trackers".into(), log_note(&state), actions, &theme);
        Some(settings_section(Icon::Bookmark, "Reading log", row, cx))
    }

    fn trackers_body(
        &self,
        state: &State,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let mut rows = vec![
            div()
                .type_style(ui::text::CAPTION)
                .text_color(theme.colors.ink_secondary)
                .child("As you listen, your tracker hears which book you’re on, how far you are and when you finish. It starts from when you connect.")
                .into_any_element(),
        ];
        for one in &state.trackers {
            rows.push(self.tracker_row(one, theme, cx));
        }
        if state.trackers.iter().any(|one| one.user.is_some()) {
            rows.extend(self.what_to_send(state, theme, cx));
        }
        if !state.books.is_empty() {
            let row = setting_row(
                "Your books".into(),
                books_note(state),
                Button::new("log-books")
                    .label("Choose…")
                    .aria_label("Choose the books to log")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_log_sheet(Sheet::Books, window, cx);
                    })),
                theme,
            );
            rows.push(row.into_any_element());
        }
        rows.push(
            setting_row(
                "Goodreads and StoryGraph".into(),
                self.log_view.saved.clone().unwrap_or_else(|| {
                    "They don’t let apps update them, but both can import your books from a file."
                        .into()
                }),
                Button::new("log-save-list")
                    .label("Save a list…")
                    .on_click(cx.listener(|this, _, _, cx| this.save_book_list(cx))),
                theme,
            )
            .into_any_element(),
        );
        stack_rows(rows, theme.colors.hairline)
    }

    fn tracker_row(
        &self,
        one: &reading_log::TrackerState,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tracker = one.tracker;
        let name = tracker.name();
        let button = |what: &str, label: &str| {
            Button::new(format!("log-{what}-{name}"))
                .label(label.to_owned())
                .aria_label(format!("{label} {name}"))
        };
        let connect = |label: &str, cx: &mut Context<Self>| {
            button("connect", label).on_click(cx.listener(move |this, _, window, cx| {
                this.open_tracker(tracker, window, cx);
            }))
        };
        let actions = div().flex().items_center().gap(px(8.));
        let (caption, actions) = match &one.user {
            None => (
                about(tracker).to_owned(),
                actions.child(connect("Connect…", cx)),
            ),
            Some(_) if self.log_view.confirm_disconnect == Some(tracker) => (
                format!("Disconnect {name}? What was logged there stays."),
                actions
                    .child(button("stay", "Stay connected").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.log_view.confirm_disconnect = None;
                            cx.notify();
                        },
                    )))
                    .child(
                        button("disconnect-now", "Disconnect")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.log_view.confirm_disconnect = None;
                                if let Some(log) = &this.reading_log {
                                    log.disconnect(tracker);
                                }
                                cx.notify();
                            })),
                    ),
            ),
            Some(user) => (
                if one.needs_sign_in {
                    format!("{name} needs you to sign in again")
                } else {
                    format!("Connected as {user}")
                },
                actions
                    .when(one.needs_sign_in, |row| {
                        row.child(connect("Sign in again…", cx))
                    })
                    .child(button("disconnect", "Disconnect").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.log_view.confirm_disconnect = Some(tracker);
                            cx.notify();
                        },
                    ))),
            ),
        };
        with_logo(
            tracker,
            setting_row(name.into(), caption, actions, theme),
            theme,
        )
    }

    fn what_to_send(
        &self,
        state: &State,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> [gpui_kit::AnyElement; 2] {
        let choices = state.choices.clone();
        let switch = |id: &'static str,
                      label: &'static str,
                      on: bool,
                      progress: bool,
                      cx: &mut Context<Self>| {
            let weak = cx.entity().downgrade();
            let choices = choices.clone();
            Switch::new(id, on)
                .aria_label(label)
                .on_toggle(move |on, _, cx| {
                    let mut choices = choices.clone();
                    *if progress {
                        &mut choices.progress
                    } else {
                        &mut choices.status
                    } = on;
                    let _ = weak.update(cx, |this, cx| {
                        if let Some(log) = &this.reading_log {
                            log.choose(choices);
                        }
                        cx.notify();
                    });
                })
        };
        let status = switch(
            "log-status",
            "Books you start and finish",
            choices.status,
            false,
            cx,
        );
        let progress = switch(
            "log-progress",
            "How far you are",
            choices.progress,
            true,
            cx,
        );
        [
            setting_row(
                "Books you start and finish".into(),
                "Sends which book you’re on, and the day you finish it.".into(),
                status,
                theme,
            )
            .into_any_element(),
            setting_row(
                "How far you are".into(),
                "Sends your progress while you listen.".into(),
                progress,
                theme,
            )
            .into_any_element(),
        ]
    }

    /// Every book in the log, with one switch for all trackers.
    fn books_body(
        &self,
        state: &State,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let mut rows = vec![
            div()
                .type_style(ui::text::CAPTION)
                .text_color(theme.colors.ink_secondary)
                .child("No tracker hears of a book that is switched off.")
                .into_any_element(),
        ];
        for book in &state.books {
            let id = book.id.clone();
            let heard = book.heard.as_ref().map(|heard| heard.title.clone());
            let title = heard.or_else(|| self.title_of(&id));
            let title = title.unwrap_or_else(|| "A book that isn’t in your library now".into());
            let shown = book.logged && self.log_view.open_book.as_deref() == Some(&id);
            let fix = (book.logged && !book.on.is_empty()).then(|| {
                // With one tracker there is nothing to choose first.
                let ask = match book.on.as_slice() {
                    [on] => Some(on.tracker),
                    _ => None,
                };
                let label = if is_unsure(book) {
                    "Which book is it?"
                } else {
                    "Wrong match?"
                };
                let id = id.clone();
                Button::new(format!("log-fix-{id}"))
                    .label(label)
                    .aria_label(format!("{label} {title}"))
                    .toggled(shown)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(tracker) = ask {
                            return this.ask_which_book(tracker, id.clone(), window, cx);
                        }
                        let open = &mut this.log_view.open_book;
                        *open = (open.as_deref() != Some(&id)).then(|| id.clone());
                        cx.notify();
                    }))
            });
            let weak = cx.entity().downgrade();
            let switch = Switch::new(format!("log-book-{id}"), book.logged)
                .aria_label(format!("Log {title}"))
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.log_book(&id, on, cx));
                });
            let actions = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .children(fix)
                .child(switch);
            let row = setting_row(title, book_log_note(book), actions, theme);
            let mut column = div().flex().flex_col().gap(px(12.)).child(row);
            for on in book.on.iter().filter(|_| shown) {
                let (tracker, id) = (on.tracker, book.id.clone());
                let row = setting_row(
                    tracker.name().into(),
                    match_note(on),
                    Button::new(format!("log-wrong-{}-{id}", tracker.name()))
                        .label("Change…")
                        .aria_label(format!("Change the book on {}", tracker.name()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask_which_book(tracker, id.clone(), window, cx);
                        })),
                    theme,
                );
                column = column.child(div().pl(px(20.)).child(with_logo(tracker, row, theme)));
            }
            rows.push(column.into_any_element());
        }
        stack_rows(rows, theme.colors.hairline)
    }

    /// Whether the trackers hear of a book, or none while there is no tracker to tell.
    pub(crate) fn is_logged(&self, asin: &audible::Asin) -> Option<bool> {
        let state = self.reading_log.as_ref()?.state();
        let connected = state.trackers.iter().any(|one| one.user.is_some());
        let private = |book: &reading_log::LoggedBook| book.id == asin.as_str() && !book.logged;
        connected.then(|| !state.books.iter().any(private))
    }

    /// Logs a book on every tracker, or keeps it from all of them.
    pub(crate) fn log_book(&mut self, id: &str, logged: bool, cx: &mut Context<Self>) {
        if let Some(log) = &self.reading_log {
            log.keep_private(id, !logged);
        }
        cx.notify();
    }

    fn title_of(&self, id: &str) -> Option<String> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        library.find(&audible::Asin::new(id).ok()?)?.title.clone()
    }

    fn show_log_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        let view = &mut self.log_view;
        if view.sheet.is_none() {
            view.return_focus = window.focused(cx);
        }
        view.turn += 1;
        view.saved = None;
        view.sheet = Some(sheet);
        view.focus.focus(window, cx);
        cx.notify();
    }

    /// Goes back to the sheet this one was opened from, or closes the last one.
    pub(crate) fn leave_log_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.log_view.sheet.as_ref().and_then(Sheet::before);
        let Some(before) = before else {
            return self.close_log_sheet(window, cx);
        };
        self.drop_log_sheet();
        self.clear_log_secret(window, cx);
        self.log_view.sheet = Some(before);
        self.log_view.focus.focus(window, cx);
        cx.notify();
    }

    fn clear_log_secret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let secret = self.log_view.secret.clone();
        secret.update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(crate) fn close_log_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_log_sheet();
        self.clear_log_secret(window, cx);
        if let Some(previous) = self.log_view.return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    /// Takes the sheet away, and with it whatever it was waiting for.
    fn drop_log_sheet(&mut self) {
        self.log_view.turn += 1;
        self.log_view.sheet = None;
        if let Some(log) = &self.reading_log {
            log.cancel();
        }
    }

    pub(crate) fn open_tracker(
        &mut self,
        tracker: Tracker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (name, hint, secret) = match tracker {
            Tracker::NeoDb => (NEODB, NEODB, ""),
            Tracker::BookOrbit => ("", "books.example.com", "bok_…"),
            Tracker::Hardcover | Tracker::Literal => ("", "you@example.com", "Password"),
        };
        self.show_log_sheet(
            Sheet::Connect {
                tracker,
                stage: Stage::Asking,
                problem: None,
            },
            window,
            cx,
        );
        self.log_view.name.update(cx, |input, cx| {
            input.set_placeholder(hint, window, cx);
            input.set_value(name, window, cx);
            if tracker != Tracker::Hardcover {
                input.focus(window, cx);
            }
        });
        self.log_view.secret.update(cx, |input, cx| {
            input.set_placeholder(secret, window, cx);
            input.set_value("", window, cx);
        });
    }

    /// Connects with what was typed, or opens the tracker's page in the browser.
    pub(crate) fn connect_tracker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = self.reading_log.clone() else {
            return;
        };
        let name = self.log_view.name.read(cx).value().trim().to_string();
        let secret = self.log_view.secret.read(cx).value().to_string();
        let Some(Sheet::Connect {
            tracker,
            stage,
            problem,
        }) = &mut self.log_view.sheet
        else {
            return;
        };
        if !matches!(stage, Stage::Asking) {
            return;
        }
        let tracker = *tracker;
        let missing = match tracker {
            Tracker::Hardcover => None,
            _ if name.is_empty() && tracker == Tracker::Literal => Some("Enter your email."),
            _ if name.is_empty() => Some("Enter your server address."),
            Tracker::Literal if secret.is_empty() => Some("Enter your password."),
            Tracker::BookOrbit if secret.trim().is_empty() => Some("Enter your API key."),
            _ => None,
        };
        *problem = missing.map(Into::into);
        cx.notify();
        if missing.is_some() {
            return;
        }
        *stage = Stage::Working;
        self.log_view.turn += 1;
        let turn = self.log_view.turn;
        cx.spawn_in(window, async move |this, cx| {
            let asked = log.clone();
            let result = cx
                .background_spawn(async move {
                    match tracker {
                        Tracker::Hardcover | Tracker::NeoDb => {
                            asked.start(tracker, &name).map(Some)
                        }
                        Tracker::Literal => asked
                            .sign_in(SignIn::Literal {
                                email: name,
                                password: secret,
                            })
                            .map(|()| None),
                        Tracker::BookOrbit => asked
                            .sign_in(SignIn::BookOrbit {
                                server: name,
                                key: secret.trim().to_owned(),
                            })
                            .map(|()| None),
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.log_view.turn != turn {
                    // They left meanwhile, so nobody waits for the browser, unless they
                    // are connecting another one by now.
                    let asking = match &this.log_view.sheet {
                        Some(Sheet::Connect { stage, .. }) => !matches!(stage, Stage::Asking),
                        _ => false,
                    };
                    if matches!(result, Ok(Some(_))) && !asking {
                        log.cancel();
                    }
                    return;
                }
                let Some(Sheet::Connect { stage, problem, .. }) = &mut this.log_view.sheet else {
                    return;
                };
                match result {
                    Ok(Some(page)) => {
                        cx.open_url(&page);
                        *stage = Stage::InBrowser(page);
                    }
                    Ok(None) => {
                        this.leave_log_sheet(window, cx);
                        this.say_connected(tracker, cx);
                    }
                    Err(error) => {
                        *stage = Stage::Asking;
                        *problem = Some(connect_problem(tracker, &error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn say_connected(&mut self, tracker: Tracker, cx: &mut Context<Self>) {
        self.download_notice = Some(format!("Connected to {}.", tracker.name()));
        cx.notify();
    }

    /// The browser came back from a tracker's page, or never did.
    pub(crate) fn tracker_answered(
        &mut self,
        end: crate::trackers::SignInEnd,
        cx: &mut Context<Self>,
    ) {
        let tracker = end.tracker;
        let name = tracker.name();
        let why = match end.ending {
            Ending::Connected => {
                self.drop_log_sheet();
                self.log_view.sheet = Some(Sheet::Trackers);
                cx.activate(true);
                return self.say_connected(tracker, cx);
            }
            Ending::SaidNo => "You didn’t allow it there, so nothing is connected.".to_owned(),
            Ending::Late => format!("{name} didn’t send you back in time. Try again."),
            Ending::Failed(error) => connect_problem(tracker, &error),
        };
        match &mut self.log_view.sheet {
            Some(Sheet::Connect {
                tracker: asked,
                stage,
                problem,
            }) if *asked == tracker => {
                *stage = Stage::Asking;
                *problem = Some(why);
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn ask_which_book(
        &mut self,
        tracker: Tracker,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.reading_log.as_ref().map(|log| log.state()) else {
            return;
        };
        let Some(book) = state.books.into_iter().find(|book| book.id == id) else {
            return;
        };
        let Some(heard) = book.heard else {
            return;
        };
        let now = book.on.into_iter().find(|on| on.tracker == tracker);
        self.show_log_sheet(
            Sheet::WhichBook {
                tracker,
                id,
                title: heard.title,
                note: book_note(&heard.author, Some(heard.length_ms / 1000), None),
                now: now.and_then(|on| on.their_title),
                found: None,
            },
            window,
            cx,
        );
        self.log_view.words.update(cx, |input, cx| {
            input.set_placeholder(format!("Search {}", tracker.name()), window, cx);
            input.set_value("", window, cx);
        });
        self.search_tracker(cx);
    }

    /// Looks on the tracker for what was typed, or else for the book's title.
    pub(crate) fn search_tracker(&mut self, cx: &mut Context<Self>) {
        let Some(log) = self.reading_log.clone() else {
            return;
        };
        let words = self.log_view.words.read(cx).value().to_string();
        let Some(Sheet::WhichBook {
            tracker, id, found, ..
        }) = &mut self.log_view.sheet
        else {
            return;
        };
        // BookOrbit only has the listener's own books, and finds them by itself.
        if *tracker == Tracker::BookOrbit {
            return;
        }
        *found = None;
        let (tracker, id) = (*tracker, id.clone());
        self.log_view.turn += 1;
        let turn = self.log_view.turn;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { log.candidates(tracker, &id, &words) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.log_view.turn != turn {
                    return;
                }
                if let Some(Sheet::WhichBook { found, .. }) = &mut this.log_view.sheet {
                    let name = tracker.name();
                    *found = Some(result.map_err(|error| match error {
                        LogError::Offline(_) => {
                            format!("{name} can’t be reached. Check your connection.")
                        }
                        LogError::SignedOut(_) | LogError::ReadOnly => {
                            format!("{name} needs you to sign in again.")
                        }
                        _ => format!("{name} didn’t answer. Try again later."),
                    }));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_book_list(&mut self, cx: &mut Context<Self>) {
        let books = self.shelf_books();
        if books.is_empty() {
            self.log_view.saved = Some("There are no books you started or finished yet.".into());
            cx.notify();
            return;
        }
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let folder = home.map(std::path::PathBuf::from).unwrap_or_default();
        let picked = cx.prompt_for_new_path(&folder, Some(LIST_NAME));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let list =
                reading_log::goodreads_csv(&books, &chrono::Local::now().date_naive().to_string());
            let saved = cx
                .background_spawn(async move { std::fs::write(path, list) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.log_view.saved = Some(match saved {
                    Ok(()) => "Saved. Import it on the website of Goodreads or StoryGraph.".into(),
                    Err(error) => format!("Could not save the list: {error}"),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn log_sheet(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let sheet = self.log_view.sheet.as_ref()?;
        let has_before = sheet.before().is_some();
        let is_books = matches!(sheet, Sheet::Books);
        let body_id = if is_books {
            "log-books-body"
        } else {
            "log-sheet-body"
        };
        // A click that only brings the window back mustn't end the sign-in.
        let in_browser = matches!(
            sheet,
            Sheet::Connect {
                stage: Stage::InBrowser(_),
                ..
            }
        );
        let (tracker, title, body) = match sheet {
            Sheet::Trackers => {
                let state = self.reading_log.as_ref()?.state();
                let body = self.trackers_body(&state, &theme, cx);
                (None, "Reading log".to_owned(), body)
            }
            Sheet::Books => {
                let state = self.reading_log.as_ref()?.state();
                (
                    None,
                    "Your books".to_owned(),
                    self.books_body(&state, &theme, cx),
                )
            }
            Sheet::Connect {
                tracker,
                stage,
                problem,
            } => (
                Some(*tracker),
                format!("Connect {}", tracker.name()),
                self.connect_body(*tracker, stage, problem.as_deref(), &theme, cx),
            ),
            Sheet::WhichBook {
                tracker,
                id,
                title,
                note,
                now,
                found,
            } => (
                Some(*tracker),
                if *tracker == Tracker::BookOrbit {
                    format!("Logged on {}", tracker.name())
                } else {
                    "Which book is it?".to_owned()
                },
                self.which_book_body(
                    *tracker,
                    id,
                    (title, note, now.as_deref()),
                    found.as_ref(),
                    &theme,
                    cx,
                ),
            ),
        };
        let sheet = div()
            .id("log-sheet")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .key_context("ModalSheet")
            .track_focus(&self.log_view.focus)
            .focus_trap("log-sheet-trap", &self.log_view.focus)
            .occlude()
            .w(px(if tracker.is_some() { 440. } else { 560. }))
            .max_h(gpui_kit::relative(0.86))
            .p(px(22.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(14.))
            .bg(colors.surface_raised)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.leave_log_sheet(window, cx);
                    }
                }),
            )
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .children(has_before.then(|| {
                        IconButton::new("log-sheet-back", Icon::ArrowLeft, 14.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Back")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.leave_log_sheet(window, cx);
                            }))
                    }))
                    .children(tracker.map(|tracker| logo(tracker, 22., &theme)))
                    .child(
                        div()
                            .id("log-sheet-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(title.clone())
                            .flex_1()
                            .type_style(ui::text::SECTION_TITLE)
                            .child(title),
                    )
                    .child(
                        IconButton::new("log-sheet-close", Icon::Cancel, 12.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_log_sheet(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id(body_id)
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(is_books, |body| {
                        body.track_scroll(&self.log_view.books_scroll)
                    })
                    .child(body),
            );
        let dark = theme.appearance == ui::theme::Appearance::Dark;
        Some(
            gpui_kit::deferred(
                div()
                    .id("log-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !in_browser {
                                this.close_log_sheet(window, cx);
                            }
                        }),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colors.shadow.opacity(if dark { 0.58 } else { 0.22 }))
                    .child(sheet),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn connect_body(
        &self,
        tracker: Tracker,
        stage: &Stage,
        problem: Option<&str>,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let muted = theme.colors.ink_secondary;
        let text = |text: &str| {
            div()
                .type_style(ui::text::BODY)
                .text_color(muted)
                .child(text.to_owned())
        };
        let small = |text: &str| {
            div()
                .type_style(ui::text::CAPTION)
                .text_color(muted)
                .child(text.to_owned())
        };
        let buttons = div().mt(px(4.)).flex().justify_end().gap(px(8.)).child(
            Button::new("log-cancel")
                .label("Cancel")
                .on_click(cx.listener(|this, _, window, cx| this.leave_log_sheet(window, cx))),
        );
        let column = div().flex().flex_col().gap(px(10.));
        if let Stage::InBrowser(page) = stage {
            let page = page.clone();
            return column
                .child(text("Finish signing in in your browser. This closes by itself once you’re connected."))
                .child(
                    buttons.child(
                        Button::new("log-open-again")
                            .label("Open the page again")
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    ),
                );
        }
        let label = |text: &'static str| div().type_style(ui::text::CALLOUT).child(text);
        let (first, second) = match tracker {
            Tracker::Hardcover => (None, None),
            Tracker::NeoDb => (Some("Server address"), None),
            Tracker::Literal => (Some("Email"), Some("Password")),
            Tracker::BookOrbit => (Some("Server address"), Some("API key")),
        };
        let typed = self.log_view.name.read(cx).value();
        let open = typed.trim().starts_with("http://");
        let note = match tracker {
            Tracker::Literal => {
                Some("Your password goes only to Literal. Unabridged doesn’t keep it.")
            }
            Tracker::BookOrbit if open => Some(
                "This address isn’t encrypted, so only connect on a network you trust, such as your home Wi-Fi.",
            ),
            Tracker::BookOrbit => {
                Some("The key is kept on this computer, and goes only to your server.")
            }
            _ => None,
        };
        let working = matches!(stage, Stage::Working);
        column
            .child(text(how_to_connect(tracker)))
            .when(tracker == Tracker::Literal, |column| {
                column.child(
                    div().flex().child(
                        Button::new("log-open-literal")
                            .label("Open literal.club")
                            .on_click(|_, _, cx| cx.open_url("https://literal.club")),
                    ),
                )
            })
            .when_some(first, |column, first| {
                column
                    .child(label(first))
                    .child(TextField::new(&self.log_view.name).aria_label(first))
            })
            .when_some(second, |column, second| {
                column
                    .child(label(second))
                    .child(TextField::new(&self.log_view.secret).aria_label(second))
            })
            .children(note.map(small))
            .children(problem.map(|problem| {
                div()
                    .id("log-problem")
                    .role(Role::Alert)
                    .aria_label(problem.to_owned())
                    .type_style(ui::text::CAPTION)
                    .text_color(theme.accent.text)
                    .child(problem.to_owned())
            }))
            .child(
                buttons.child(
                    Button::new("log-connect")
                        .label(match (working, in_browser(tracker)) {
                            (true, _) => "Connecting…",
                            (false, true) => "Continue in your browser",
                            (false, false) => "Connect",
                        })
                        .variant(ButtonVariant::Primary)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.connect_tracker(window, cx)),
                        ),
                ),
            )
    }

    fn which_book_body(
        &self,
        tracker: Tracker,
        id: &str,
        (title, note, now): (&str, &str, Option<&str>),
        found: Option<&Result<Vec<Candidate>, String>>,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let muted = theme.colors.ink_secondary;
        let name = tracker.name();
        let searches = tracker != Tracker::BookOrbit;
        let says = match found {
            None => Some(format!("Looking on {name}…")),
            Some(Err(problem)) => Some(problem.clone()),
            Some(Ok(books)) if books.is_empty() => {
                Some("Nothing found. Try other words.".to_owned())
            }
            Some(Ok(_)) => None,
        };
        let mut list = GroupedList::new();
        for (index, book) in found.into_iter().flatten().flatten().enumerate() {
            let note = book_note(&book.author, book.audio_seconds, book.pages);
            let mut row = ListRow::new(("log-candidate", index), book.title.clone());
            if !note.is_empty() {
                row = row.subtitle(note);
            }
            let (id, book) = (id.to_owned(), book.clone());
            list = list.row(row.on_click(cx.listener(move |this, _, window, cx| {
                if let Some(log) = &this.reading_log {
                    log.choose_match(tracker, &id, &book);
                }
                this.leave_log_sheet(window, cx);
            })));
        }
        let id = id.to_owned();
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .type_style(ui::text::LABEL_STRONG)
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(muted)
                            .child(note.to_owned()),
                    )
                    .children(now.map(|now| {
                        div()
                            .mt(px(4.))
                            .type_style(ui::text::CAPTION)
                            .child(format!("{name} has it as “{now}”."))
                    })),
            )
            .when(searches, |column| {
                column
                    .child(
                        TextField::new(&self.log_view.words).aria_label(format!("Search {name}")),
                    )
                    .children(says.clone().map(|says| {
                        div()
                            .type_style(ui::text::BODY)
                            .text_color(muted)
                            .child(says)
                    }))
            })
            .when(says.is_none(), |column| {
                column.child(
                    div()
                        .id("log-candidates")
                        .max_h(px(300.))
                        .overflow_y_scroll()
                        .child(list),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(ui::text::CAPTION)
                            .text_color(muted)
                            .child(format!(
                                "{} then hears nothing of this book. Your other trackers still do.",
                                name
                            )),
                    )
                    .child(
                        Button::new("log-leave-out")
                            .label(format!("It isn’t on {name}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(log) = &this.reading_log {
                                    log.leave_out(tracker, &id);
                                }
                                this.leave_log_sheet(window, cx);
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_is_told_apart_by_its_author_and_length() {
        assert_eq!(
            book_note("Frank Herbert", Some(3_600 * 21), Some(412)),
            format!("Frank Herbert · {}", length_label(21 * 60))
        );
        assert_eq!(
            book_note("Frank Herbert", None, Some(412)),
            "Frank Herbert · 412 pages"
        );
        assert_eq!(book_note(" ", Some(0), None), "");
    }

    #[test]
    fn a_book_says_where_it_was_found() {
        let on = |tracker, standing, title: Option<&str>| BookOn {
            tracker,
            standing,
            their_title: title.map(Into::into),
        };
        let book = |on: &[BookOn]| LoggedBook {
            id: "1".into(),
            heard: Some(reading_log::HeardBook {
                id: "1".into(),
                title: "Dune".into(),
                author: "Frank Herbert".into(),
                isbn: None,
                asin: None,
                length_ms: 1,
            }),
            logged: true,
            on: on.to_vec(),
        };
        let right = on(Tracker::Hardcover, Standing::Found, Some("Dune"));
        let wrong = on(Tracker::Hardcover, Standing::Found, Some("Dune Messiah"));
        let unsure = on(Tracker::NeoDb, Standing::Unsure, None);
        let absent = on(Tracker::NeoDb, Standing::Absent, None);
        assert_eq!(match_note(&wrong), "Matched to “Dune Messiah”");
        for (on, note) in [
            (vec![right.clone()], "Found on Hardcover"),
            (vec![wrong], "Found on Hardcover as “Dune Messiah”"),
            (
                vec![right.clone(), unsure],
                "Not found for certain on NeoDB",
            ),
            (vec![right.clone(), absent.clone()], "Found on Hardcover"),
            (vec![absent], "Not on NeoDB"),
            (vec![], "Logged from when you next listen"),
        ] {
            assert_eq!(book_log_note(&book(&on)), note);
        }
        let off = LoggedBook {
            logged: false,
            ..book(&[right])
        };
        assert_eq!(book_log_note(&off), "Not logged");
    }
}
