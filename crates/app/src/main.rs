#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Better Audible's native application shell.
mod abs;
mod backend;
mod books;
mod browser_tab;
#[cfg(any(target_os = "windows", target_os = "linux"))]
mod chrome;
mod conversations;
mod discord;
mod enrichment;
mod feedback;
mod file_browser;
mod fonts;
mod library;
mod library_view;
mod local;
mod malayalam;
mod media;
mod packs;
mod paths;
mod pdf;
mod phrases;
mod playback;
mod player;
mod podcasts;
mod region;
mod releases;
#[cfg(any(not(target_os = "macos"), test))]
mod self_update;
mod set_aside;
mod shell;
mod streaming;
mod sync;
#[cfg(debug_assertions)]
mod tour;
mod trackers;
mod transcript;
mod views;
mod whats_new;
mod whisper;
mod windows;

use books::*;
use views::{copy, heading, loading_placeholders, menus, mini_player, page_base};

use audible::{Marketplace, auth::LoginSession};
use gpui_kit::{
    AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions,
    component::{
        Root,
        input::{InputEvent, InputState},
        select::{SearchableVec, Select, SelectState},
        shimmer::ShimmerText,
        skeleton::Skeleton,
    },
    div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _,
    relative, size,
};
use ui::{
    ActiveTheme, Elevation, ElevationExt, Icon, TypographyExt,
    components::{
        BackLink, Button, ButtonShape, ButtonVariant, Chip, ChipStyle, Cover, CoverSize,
        IconButton, Scrubber, ScrubberColors, SearchField, SectionHeader, SegmentedProgress,
        SidebarHeader, SidebarItem, TextField, Toolbar,
    },
    px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Library,
    Progress,
    Explore,
    NewReleases,
    /// Downloads, books added from files, and the row that adds more.
    OnThisMac,
    Bookmarks,
    Search,
    Finished,
    Authors,
    Series,
    AuthorBooks,
    SeriesBooks,
    Book,
    CatalogBook,
    /// A book's companion PDF, drawn page by page.
    BookPdf,
    NowPlaying,
    Settings,
}

const LOCAL_BOOKS_LABEL: &str = if cfg!(target_os = "macos") {
    "On this Mac"
} else {
    "On this PC"
};

fn device_copy(text: &str) -> String {
    if cfg!(target_os = "macos") {
        text.to_owned()
    } else {
        text.replace("Mac", "PC")
    }
}

/// The name a back link shows for `page`.
fn page_name(page: Page) -> &'static str {
    match page {
        Page::Progress => "In progress",
        Page::Explore | Page::Search => "Explore",
        Page::NewReleases => "New releases",
        Page::OnThisMac => LOCAL_BOOKS_LABEL,
        Page::Bookmarks => "Bookmarks",
        Page::Finished => "Finished",
        Page::Authors | Page::AuthorBooks => "Authors",
        Page::Series | Page::SeriesBooks => "Series",
        Page::Book | Page::CatalogBook | Page::BookPdf => "Book",
        Page::Settings => "Settings",
        Page::Library | Page::NowPlaying => "Library",
    }
}

enum Account {
    Loading,
    SignedOut,
    SigningIn(Box<LoginSession>),
    Ready(backend::Library),
    Error(String),
}
struct ActiveDownload {
    asin: audible::Asin,
    title: String,
    event: std::sync::Arc<std::sync::Mutex<audible::DownloadEvent>>,
}

#[derive(Clone)]
enum SleepTimer {
    Off,
    Deadline(std::time::Instant),
    /// Stops at the end of `chapters` chapters, the one playing included.
    EndOfChapter {
        asin: audible::Asin,
        end_seconds: f64,
        chapters: usize,
    },
}

impl SleepTimer {
    fn due(&self, now: std::time::Instant, current: Option<(&audible::Asin, f64)>) -> bool {
        match self {
            Self::Off => false,
            Self::Deadline(deadline) => now >= *deadline,
            Self::EndOfChapter {
                asin, end_seconds, ..
            } => current.is_some_and(|(current_asin, position)| {
                current_asin == asin && position >= *end_seconds
            }),
        }
    }
    fn label(&self, now: std::time::Instant) -> String {
        match self {
            Self::Off => "Sleep timer off".into(),
            Self::Deadline(deadline) => format!(
                "Stop in {} min",
                deadline
                    .saturating_duration_since(now)
                    .as_secs()
                    .div_ceil(60)
            ),
            Self::EndOfChapter { chapters: 1, .. } => "Stop after this chapter".into(),
            Self::EndOfChapter { chapters, .. } => format!("Stop after {chapters} chapters"),
        }
    }

    /// Short text for the sleep chip, so it fits beside speed and read
    /// along: "Sleep", "25 min" or "Chapter end". The menu has the full text.
    fn chip_label(&self, now: std::time::Instant) -> String {
        match self {
            Self::Off => "Sleep".into(),
            Self::Deadline(deadline) => format!(
                "{} min",
                deadline
                    .saturating_duration_since(now)
                    .as_secs()
                    .div_ceil(60)
            ),
            Self::EndOfChapter { chapters: 1, .. } => "Chapter end".into(),
            Self::EndOfChapter { chapters, .. } => format!("{chapters} chapters"),
        }
    }
}

struct ActivePlayer {
    asin: audible::Asin,
    account_key: String,
    title: String,
    player: playback::PlayerSlot,
    was_playing: bool,
    chapters: Vec<audible::models::Chapter>,
    /// Where each of `chapters` sits in the book's tree, at the same index.
    outline: Vec<books::OutlineEntry>,
    chapters_loading: bool,
    /// Set when the book plays from Audible instead of a download.
    stream: Option<std::sync::Arc<streaming::Stream>>,
    /// Set when the book streams from an Audiobookshelf server.
    abs_stream: Option<std::sync::Arc<abs::AbsStream>>,
    /// Set when a multi-file Audiobookshelf book is streaming track-by-track.
    abs_multi: Option<std::sync::Arc<abs::AbsMultiStream>>,
    /// Currently loaded track index inside `abs_multi`.
    abs_track_index: usize,
    /// True while a background track swap is in flight for `abs_multi`.
    abs_switching_track: bool,
    /// Plays from Audible or Audiobookshelf rather than a download.
    streaming: bool,
    /// When the stream stalled on a failed read, and how many times it has
    /// been reopened since.
    stall: Option<(std::time::Instant, u32)>,
}

/// The read-along transcript for the chapter on screen.
struct TranscribeCountsCache {
    asin: audible::Asin,
    locale: &'static str,
    version: u64,
    chapter_len: usize,
    done: usize,
    total: usize,
}

struct ReadAlong {
    asin: audible::Asin,
    start_ms: u64,
    /// Book position (seconds) where this job started transcribing, so a
    /// large seek within a long chapter can re-prioritize immediately.
    started_at: f64,
    /// `Shell::seek_generation` when this job started, so only explicit
    /// scrubs/skips (never slow continuous playback) re-prioritize it.
    seek_generation: u64,
    locale: &'static str,
    job: transcript::SharedJob,
    /// A model download is running; transcribe once it finishes.
    downloading: bool,
}

/// Speech the listener picked in read along, on its way.
struct SpeechDownload {
    source: transcript::Source,
    /// Read along goes on with it once it's here. Not when the listener has
    /// picked another engine since.
    wanted: bool,
    locale: &'static str,
    job: transcript::SharedJob,
}

/// One on-screen copy of the transcript (Now Playing or the mini player):
/// its scroll and the spoken line it follows.
struct Follow {
    scroll: gpui_kit::ScrollHandle,
    /// The line the view last scrolled to, so it only moves on a new line.
    followed: Option<usize>,
    /// The line that was spoken before `followed`, and when that changed,
    /// for the highlight crossfade.
    previous: Option<usize>,
    /// How many prepended lines have already been accounted for in `followed`.
    prepended_seen: usize,
    changed_at: std::time::Instant,
    /// The scroll glide in progress, if any. A `Cell` so render can finish it.
    glide: std::cell::Cell<Option<Glide>>,
    /// When the listener last scrolled by hand: the list stays put for a
    /// while after, instead of pulling back to the spoken line.
    scrolled_at: Option<std::time::Instant>,
    /// What row heights depended on in the last full layout. While it holds,
    /// rows out of view are drawn as blanks of their known height.
    measured: std::cell::Cell<Option<RowLayout>>,
}

/// Everything that changes how tall read along's rows are.
#[derive(Clone, Copy, PartialEq)]
struct RowLayout {
    width: gpui_kit::Pixels,
    text_scale: f32,
    rows: usize,
    ahead: ui::theme::ReadAlongAhead,
    font_hash: u64,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            scroll: Default::default(),
            followed: None,
            previous: None,
            prepended_seen: 0,
            changed_at: std::time::Instant::now(),
            glide: Default::default(),
            scrolled_at: None,
            measured: Default::default(),
        }
    }
}

/// A book's companion PDF on its page.
/// A book whose last chapter just ended.
struct Completed {
    asin: audible::Asin,
    /// Whether Audible took the finished mark: `None` while it is sent.
    synced: Option<bool>,
    /// Counts completions, so each one plays its entrance afresh.
    generation: u64,
}

struct BookPdf {
    asin: audible::Asin,
    title: String,
    /// The downloaded file, once it's here.
    file: Option<std::path::PathBuf>,
    pages: Vec<pdf::Page>,
    /// The scrolling column of pages.
    list: gpui_kit::ListState,
    /// The first page in view, from 0, for "Page 3 of 12".
    page: std::rc::Rc<std::cell::Cell<usize>>,
    error: Option<String>,
    /// 1 fits the page to the window (up to a comfortable width).
    zoom: f32,
    /// The pages drawn again at twice the size, for zooming in.
    sharp: Option<Vec<pdf::Page>>,
    sharp_requested: bool,
    /// How wide the pages' area is, measured as it's drawn.
    area_width: std::rc::Rc<std::cell::Cell<f32>>,
    /// Each page's text and where it sits, once read (macOS only).
    text: std::rc::Rc<Vec<pdf::PageText>>,
    /// Selected text: where the press started, and where it is now.
    selection: Option<(pdf::TextPoint, pdf::TextPoint)>,
    /// A press on a page is selecting, and whether it has moved yet.
    selecting: Option<bool>,
}

/// An eased scroll from one offset to another.
#[derive(Clone, Copy)]
struct Glide {
    from: gpui_kit::Pixels,
    to: gpui_kit::Pixels,
    started: std::time::Instant,
}

struct Shell {
    page: Page,
    main_window: Option<gpui_kit::AnyWindowHandle>,
    mini_window: Option<gpui_kit::AnyWindowHandle>,
    /// The mini player shows time left in the book instead of the chapter.
    mini_book_time: bool,
    mini_opening: bool,
    main_opening: bool,
    /// Close the mini player once the main window has opened.
    mini_closing: bool,
    previous_page: Page,
    selected_book: Option<audible::Asin>,
    selected_catalog_book: Option<audible::models::Product>,
    /// The book PDF being shown, or loading.
    book_pdf: Option<BookPdf>,
    seek_generation: u64,
    navigation_generation: u64,
    bookmarks: Vec<(audible::Asin, u64)>,
    bookmarks_loading: bool,
    sleep: SleepTimer,
    account: Account,
    marketplace: Entity<SelectState<SearchableVec<&'static str>>>,
    suggested_marketplace: Option<Marketplace>,
    /// A note under "Finish signing in": a hint, or why an address was refused.
    sign_in_note: Option<(gpui_kit::SharedString, bool)>,
    /// Bumped on each sign-in attempt so an old watcher stops.
    sign_in_watch: u64,
    /// Clipboard text when the last check ran, so only new copies count.
    sign_in_clipboard: Option<String>,
    /// Where the listener pastes Amazon's redirect address by hand.
    sign_in_address: Entity<InputState>,
    /// The paste-the-address option is showing.
    sign_in_manual: bool,
    /// The library is loading right after a sign-in, not a relaunch.
    connecting_after_sign_in: bool,
    /// The keyring didn't take the sign-in: ask where to keep it.
    ask_where_to_save_sign_in: bool,
    /// Audiobookshelf connection form is open (from Welcome, Switcher, or Settings).
    abs_connecting: bool,
    abs_address: Entity<InputState>,
    abs_username: Entity<InputState>,
    abs_password: Entity<InputState>,
    abs_probed: Option<audiobookshelf::AbsServerStatus>,
    abs_working: bool,
    abs_error: Option<String>,
    abs_connection: Option<abs::AbsConnection>,
    /// The sidebar source-switcher popover is open.
    source_menu_open: bool,
    search: Entity<InputState>,
    library_search: Entity<InputState>,
    settings_search: Entity<InputState>,
    settings_tab: views::settings::SettingsTab,
    settings_tab_pinned: bool,
    settings_scroll: gpui_kit::ScrollHandle,
    transcript_search: Entity<InputState>,
    transcript_search_scroll: gpui_kit::ScrollHandle,
    transcript_match_cursor: Option<usize>,
    browse_name: Option<String>,
    /// The podcast page's episodes.
    podcast: Option<podcasts::PodcastPage>,
    episode_search: Entity<InputState>,
    _subscriptions: Vec<gpui_kit::Subscription>,
    search_results: Vec<audible::models::Product>,
    showing_search: bool,
    explore_feed: Option<backend::ExploreFeed>,
    explore_loading: bool,
    /// Newer books for Explore, for when it's next opened.
    explore_waiting: Option<backend::ExploreFeed>,
    explore_fetched: Option<std::time::Instant>,
    /// Which of the banner's books it shows.
    explore_picked: usize,
    explore_shelves: [views::explore::ShelfScroll; 3],
    releases: releases::Releases,
    /// Which books Library lists, until the app quits.
    library_filters: library_view::Filters,
    /// The books picked in Library, while it's selecting.
    selection: Option<views::selecting::Selection>,
    /// Where each page is scrolled to, by [`Page`], so going back returns to
    /// the same place.
    scrolls: [gpui_kit::ScrollHandle; Page::Settings as usize + 1],
    searching: bool,
    search_message: Option<String>,
    import: library::LocalImport,
    download_notice: Option<String>,
    /// The last problem saving a place, so it's only said once.
    place_problem: Option<String>,
    /// Active Audible listening segment for daily listening stats and streaks.
    listening_span: Option<playback::ListeningSpan>,
    /// Where another device has the open book, while the listener is asked
    /// which place to keep.
    place_elsewhere: Option<(audible::Asin, u64)>,
    /// The right-click menu of a book, and where it opened in the window.
    book_menu: Option<(audible::Asin, gpui_kit::Point<gpui_kit::Pixels>)>,
    /// Focus to restore when the book menu closes.
    book_menu_return_focus: Option<gpui_kit::FocusHandle>,
    /// Whether the book menu should focus its first row on the next render.
    book_menu_needs_focus: bool,
    /// Focus to restore when the What's new sheet closes.
    whats_new_return_focus: Option<gpui_kit::FocusHandle>,
    /// Whether the What's new sheet should take focus on the next render.
    whats_new_needs_focus: bool,
    /// Focus to restore when the feedback sheet closes.
    feedback_return_focus: Option<gpui_kit::FocusHandle>,
    /// A book playback just finished: Now Playing shows the book-complete
    /// screen, and other pages a popup leading to it.
    completed: Option<Completed>,
    /// The last change to a list that can still be undone.
    undo: Option<views::undo::Undo>,
    download: Option<ActiveDownload>,
    downloads_waiting: library::DownloadsWaiting,
    player: Option<ActivePlayer>,
    /// When the library was last fetched from Audible, to throttle refreshes.
    library_fetched: Option<std::time::Instant>,
    refreshing: bool,
    /// A catalog book sent to Audible to buy; refreshes look for it.
    pending_purchase: Option<audible::Asin>,
    /// An Included/Free catalog title currently being added directly to the library.
    adding_to_library: Option<audible::Asin>,
    /// Recently added items held across eventual-consistency library refreshes (120 s TTL).
    recently_added: Vec<(audible::models::LibraryItem, std::time::Instant)>,
    /// The Account card is asking to confirm a store change.
    confirm_sign_out: bool,
    /// The Account card is asking to confirm signing out of Audiobookshelf.
    confirm_abs_sign_out: bool,
    /// Focus handle for the Audiobookshelf connect modal so Escape works immediately.
    abs_dialog_focus: gpui_kit::FocusHandle,
    /// The Storage card is asking to confirm removing every download.
    confirm_clear_downloads: bool,
    /// A Whisper model picked in Settings that isn't downloaded yet, waiting
    /// for the listener to confirm the download.
    confirm_speech_model: Option<crate::whisper::Model>,
    /// Which group of read along's Aa menu is open: 0 for where the spoken
    /// line sits, 1 for lines ahead, 2 for the style, 3 for the font.
    read_along_menu_open: Option<u8>,
    /// Right-click context menu on Read along lines, anchored at the click point.
    read_along_context_menu: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// Focus to restore when the Read along context menu closes.
    read_along_context_menu_return_focus: Option<gpui_kit::FocusHandle>,
    /// Whether the Read along context menu should take focus on the next render.
    read_along_context_menu_needs_focus: bool,
    /// User-imported Read Along fonts saved under `<support>/fonts/`.
    custom_fonts: Vec<fonts::CustomFont>,
    /// Recently used Read Along font family names (most recent first).
    recent_fonts: Vec<String>,
    /// Installed device font names (cached and refreshed on custom font changes).
    system_fonts: Vec<String>,
    /// Filter input for installed device fonts in Settings → Read along.
    font_system_search: Entity<InputState>,
    /// Input for a Google Font name/URL or direct `.ttf`/`.otf` URL.
    font_import_input: Entity<InputState>,
    /// True while downloading or importing a custom font off the UI thread.
    font_import_busy: bool,
    /// Inline status or error notice under "Add any font" (`(is_error, message)`).
    font_import_notice: Option<(bool, String)>,
    /// Command-palette Font Picker modal is open (`⌘⇧F` / right-click on Read along).
    font_picker_open: bool,
    /// Focus the Font Picker search box on the next render.
    font_picker_needs_focus: bool,
    /// Focus to restore when the Font Picker modal closes.
    font_picker_return_focus: Option<gpui_kit::FocusHandle>,
    /// Unified search/add input inside the Font Picker modal.
    font_picker_input: Entity<InputState>,
    /// Highlighted row index inside the Font Picker modal.
    font_picker_cursor: usize,
    /// Scroll state for the Font Picker's left font list.
    font_picker_scroll: gpui_kit::ScrollHandle,
    read_along_open: bool,
    /// The sleep timer choice behind `sleep`, for the menu's checkmark.
    sleep_choice: &'static str,
    /// Speed and volume, saved between launches.
    prefs: backend::PlaybackPrefs,
    /// The first launch after an update: the sidebar offers What's new.
    whats_new_row: bool,
    /// The version run before this update, so What's new covers every
    /// release since.
    whats_new_since: Option<String>,
    /// The What's new sheet is open.
    whats_new_open: bool,
    read_along: Option<ReadAlong>,
    /// Book currently expanding read-along lookahead across the whole book.
    transcribe_whole_book_asin: Option<audible::Asin>,
    /// The Transcribe submenu is asking to confirm wiping and re-transcribing the whole book.
    confirm_retranscribe_book: bool,
    /// Cached chapter transcription counts to avoid disk stats per render frame.
    transcribe_counts_cache: std::cell::RefCell<Option<TranscribeCountsCache>>,
    speech_download: Option<SpeechDownload>,
    speech_model_busy: bool,
    /// The Settings model download's progress, as `f32` bits from 0 to 1.
    speech_model_progress: Option<std::sync::Arc<std::sync::atomic::AtomicU32>>,
    /// The language pack being removed in Settings.
    pack_removing: Option<&'static speech::Pack>,
    /// The language pack Settings is downloading, with its progress as above.
    pack_download: Option<(
        &'static speech::Pack,
        std::sync::Arc<std::sync::atomic::AtomicU32>,
    )>,
    /// Settings shows the downloaded language packs, under Languages.
    packs_open: bool,
    /// It also lists every other one, to add.
    all_packs_shown: bool,
    /// The transcript on Now Playing.
    read_along_follow: Follow,
    /// The transcript in the expanded mini player.
    mini_follow: Follow,
    /// The mini player is expanded to show read along.
    mini_lyrics: bool,
    /// The mini player's expansion when it last toggled, and when, so the
    /// layout can ease between the two shapes.
    mini_lyrics_from: f32,
    mini_lyrics_at: Option<std::time::Instant>,
    chapter_picker_scroll: gpui_kit::ScrollHandle,
    /// Chapters opened or closed by hand in the chapter list; the one
    /// playing is open unless it is in here.
    chapters_toggled: std::collections::HashSet<usize>,
    covers: std::collections::HashMap<audible::Asin, std::path::PathBuf>,
    cover_urls: std::collections::HashMap<audible::Asin, String>,
    covers_pending: std::collections::HashSet<audible::Asin>,
    palettes: std::collections::HashMap<audible::Asin, ui::theme::BookPalette>,
    /// What the system was last told is playing.
    media: media::Published,
    /// What Discord Rich Presence was last sent.
    discord: discord::Published,
    /// Tells the listener's book trackers what they listen to, unless it can't be opened.
    reading_log: Option<std::sync::Arc<trackers::Log>>,
    log_hearing: Option<trackers::Hearing>,
    /// A book that was marked as finished and may still play.
    log_done: Option<audible::Asin>,
    log_view: views::trackers::LogView,
    /// The Discord Customize sheet is open.
    discord_sheet_open: bool,
    /// Focus to restore when the Discord Customize sheet closes.
    discord_return_focus: Option<gpui_kit::FocusHandle>,
    /// Whether the Discord Customize sheet should take focus on the next render.
    discord_sheet_needs_focus: bool,
    /// The feedback sheet, when open.
    feedback: Option<views::feedback::FeedbackForm>,
    /// Counts openings of the feedback sheet.
    feedback_generation: u64,
    /// The email last sent with feedback, offered again until the app quits.
    /// Never written to disk.
    feedback_email: String,
    /// Feedback sent from this computer and the developer's answers.
    conversations: conversations::Conversations,
    /// The Your feedback sheet, when open.
    conversations_sheet: Option<views::conversations::ConversationsSheet>,
    /// Focus to restore when the Your feedback sheet closes.
    conversations_return_focus: Option<gpui_kit::FocusHandle>,
}

#[cfg(debug_assertions)]
fn smoke_open_mini(handle: gpui_kit::WindowHandle<Root>, cx: &mut gpui_kit::App) {
    let Some(path) = std::env::var_os("BETTER_AUDIBLE_SMOKE_AUDIO") else {
        return;
    };
    let result = handle.update(cx, |root, _, cx| {
        let shell = root
            .view()
            .clone()
            .downcast::<Shell>()
            .map_err(|_| anyhow::anyhow!("Smoke test could not find the app view"))?;
        shell.update(cx, |shell, cx| {
            let player = player::Player::open(std::path::Path::new(&path))?;
            shell.player = Some(ActivePlayer {
                asin: audible::Asin::new("SMOKETEST")?,
                account_key: "0".repeat(64),
                title: "Test audio".into(),
                player: player.into(),
                was_playing: false,
                chapters: Vec::new(),
                outline: Vec::new(),
                chapters_loading: false,
                streaming: false,
                stream: None,
                abs_stream: None,
                abs_multi: None,
                abs_track_index: 0,
                abs_switching_track: false,
                stall: None,
            });
            shell.open_player(cx);
            shell.open_mini_player(cx);
            Ok::<(), anyhow::Error>(())
        })
    });
    match result {
        Ok(Ok(())) => eprintln!("Smoke test: mini player requested"),
        Ok(Err(error)) => {
            eprintln!("Smoke test failed: {error:#}");
            cx.quit();
        }
        Err(error) => {
            eprintln!("Smoke test failed: {error:#}");
            cx.quit();
        }
    }
}

gpui_kit::actions!(
    better_audible,
    [
        /// Focuses the toolbar search field (⌘F).
        FocusSearch,
        /// Opens the command-palette Read along font picker (⌘⇧F).
        OpenFontPicker,
        /// Larger read along text on Now Playing, or larger interface zoom elsewhere (⌘+).
        ReadAlongLarger,
        /// Smaller read along text on Now Playing, or smaller interface zoom elsewhere (⌘−).
        ReadAlongSmaller,
        /// Resets the PDF zoom on a PDF page, or the interface zoom elsewhere (⌘0).
        ResetZoom,
        /// Copies the text selected in the PDF view (⌘C).
        CopyPdfText,
        /// Selects all of the PDF's text (⌘A).
        SelectAllPdf,
        /// Chooses audiobook files to add (⌘O).
        AddAudiobooks,
        /// Quits, from the app menu (⌘Q).
        Quit,
        /// Play or pause, from the Dock menu.
        DockTogglePlayback,
        /// Back 30 seconds, from the Dock menu.
        DockSkipBack,
        /// Forward 30 seconds, from the Dock menu.
        DockSkipForward
    ]
);

/// The shell behind the main window, so a Dock click can bring it back.
struct MainShell(gpui_kit::WeakEntity<Shell>);

impl gpui_kit::Global for MainShell {}

/// Set while a main window with a fresh shell is opening, so a Dock click in
/// the meantime doesn't open a second one.
struct MainWindowOpening;

impl gpui_kit::Global for MainWindowOpening {}

/// Runs a playback command on the shell shared by the main and mini windows.
fn run_main_playback_command(command: media::Command, cx: &mut gpui_kit::App) {
    if let Some(shell) = cx
        .try_global::<MainShell>()
        .and_then(|main| main.0.upgrade())
    {
        shell.update(cx, |shell, cx| shell.run_media_command(command, cx));
    }
}

/// Scrolls the companion PDF with the keyboard when it's showing in the main
/// window and no text field has the keys.
fn pdf_scroll_key(
    event: &gpui_kit::KeystrokeEvent,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> bool {
    if event.action.is_some()
        || event.keystroke.modifiers.number_of_modifiers() != 0
        || event.context_stack.iter().any(|context| {
            context.contains("Input")
                || context.contains(ui::components::CONTROL_CONTEXT)
                || context.contains(ui::components::SLIDER_CONTEXT)
                || context.contains(ui::components::HORIZONTAL_LIST_CONTEXT)
                || context.contains("Popover")
                || context.contains("Select")
                || context.contains("BookMenu")
                || context.contains("ModalSheet")
        })
    {
        return false;
    }
    let Some(shell) = cx
        .try_global::<MainShell>()
        .and_then(|main| main.0.upgrade())
    else {
        return false;
    };
    let state = shell.read(cx);
    if state.page != Page::BookPdf || state.main_window != Some(window.window_handle()) {
        return false;
    }
    let key = event.keystroke.key.clone();
    shell.update(cx, |shell, cx| shell.scroll_pdf(&key, cx))
}

macro_rules! shortcut {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// The menu bar, for adding audiobooks from any page.
fn set_menus(cx: &mut gpui_kit::App) {
    use gpui_kit::{KeyBinding, Menu, MenuItem};
    cx.bind_keys([
        KeyBinding::new(shortcut!("o"), AddAudiobooks, None),
        KeyBinding::new(shortcut!("q"), Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &AddAudiobooks, cx| {
        if let Some(shell) = cx
            .try_global::<MainShell>()
            .and_then(|main| main.0.upgrade())
        {
            shell.update(cx, |shell, cx| shell.add_local_books(cx));
        }
    });
    cx.set_menus([
        Menu::new("Unabridged").items([MenuItem::action("Quit Unabridged", Quit)]),
        Menu::new("File").items([MenuItem::action("Add Audiobooks…", AddAudiobooks)]),
    ]);
}

/// Whether the active window is showing the PDF reader.
fn pdf_in_front(cx: &gpui_kit::App) -> bool {
    let active = cx.active_window();
    cx.try_global::<MainShell>()
        .and_then(|main| main.0.upgrade())
        .is_some_and(|shell| {
            let shell = shell.read(cx);
            shell.page == Page::BookPdf && active.is_some() && shell.main_window == active
        })
}

/// Zooms the whole interface one step in (`steps > 0`), out (`steps < 0`), or
/// back to the design size (`steps == 0`), and remembers the factor.
fn zoom_app(steps: i8, cx: &mut gpui_kit::App) {
    let before = ui::scale::scale();
    let zoom = if steps > 0 {
        ui::scale::zoom_in()
    } else if steps < 0 {
        ui::scale::zoom_out()
    } else {
        ui::scale::reset()
    };
    backend::save_zoom(zoom);
    // The mini player can't be resized by hand, so its window follows. Found
    // later, because the main window is being updated when it asks for this.
    if zoom != before {
        cx.defer(move |cx| {
            let Some(mini) = cx
                .try_global::<MainShell>()
                .and_then(|main| main.0.upgrade())
                .and_then(|shell| shell.read(cx).mini_window)
            else {
                return;
            };
            let _ = mini.update(cx, |_, window, _| {
                let now = window.bounds().size;
                window.resize(size(
                    now.width * (zoom / before),
                    now.height * (zoom / before),
                ));
            });
        });
    }
    cx.refresh_windows();
}

/// Runs `action` when the main window shows the companion PDF; otherwise
/// passes the shortcut on.
fn on_pdf(cx: &mut gpui_kit::App, action: impl FnOnce(&mut Shell, &mut Context<Shell>)) {
    let active = cx.active_window();
    match cx
        .try_global::<MainShell>()
        .and_then(|main| main.0.upgrade())
        .filter(|shell| {
            let shell = shell.read(cx);
            shell.page == Page::BookPdf && active.is_some() && shell.main_window == active
        }) {
        Some(shell) => shell.update(cx, action),
        None => cx.propagate(),
    }
}

fn toggle_player_search(_: &FocusSearch, cx: &mut gpui_kit::App) {
    let Some(shell) = cx
        .try_global::<MainShell>()
        .and_then(|main| main.0.upgrade())
    else {
        cx.propagate();
        return;
    };
    let state = shell.read(cx);
    let Some(window) = cx.active_window().filter(|&window| {
        state.main_window == Some(window)
            && state.page == Page::NowPlaying
            && state.player.is_some()
    }) else {
        cx.propagate();
        return;
    };
    // Closing the search blurs its input; reopening also has to work without
    // a focused descendant of the player view.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.toggle_transcript_search(window, cx));
        });
    });
}

/// Opens the main window with a fresh shell.
fn open_main_window(cx: &mut gpui_kit::App) {
    if cx.has_global::<MainWindowOpening>() {
        return;
    }
    cx.set_global(MainWindowOpening);
    let opening = cx.open_window(windows::main_window_options(), |window, cx| {
        window.set_window_title("Unabridged");
        #[cfg(target_os = "linux")]
        chrome::set_window_icon(window);
        #[cfg(target_os = "windows")]
        media::attach_window(window);
        let view = cx.new(|cx| Shell::new(window, cx));
        cx.set_global(MainShell(view.downgrade()));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            cx.remove_global::<MainWindowOpening>();
            match result {
                Ok(_handle) => {
                    #[cfg(debug_assertions)]
                    smoke_open_mini(_handle, cx);
                    #[cfg(debug_assertions)]
                    tour::start(_handle, cx);
                    if std::env::var_os("BETTER_AUDIBLE_SMOKE_AUDIO").is_none()
                        && std::env::var_os("BETTER_AUDIBLE_IMPORT_DEMO").is_none()
                    {
                        cx.activate(true);
                    }
                }
                Err(error) => {
                    eprintln!("Could not open the app window: {error:#}");
                    cx.quit();
                }
            }
        });
    })
    .detach();
}

/// A Dock click or relaunch while running: show the main window again. The
/// shell survives while the mini player is open; otherwise start a new one.
fn reopen(cx: &mut gpui_kit::App) {
    let shell = cx
        .try_global::<MainShell>()
        .and_then(|main| main.0.upgrade());
    match shell {
        Some(shell) => shell.update(cx, |shell, cx| shell.show_main_window(cx)),
        None => open_main_window(cx),
    }
    cx.activate(true);
}

/// The project's home on GitHub.
pub(crate) const REPOSITORY_URL: &str = "https://github.com/hk-vk/unabridged";
/// Support links, the same as the website's.
pub(crate) const COFFEE_URL: &str = "https://buymeacoffee.com/hkvk";
pub(crate) const SPONSOR_URL: &str = "https://github.com/sponsors/hk-vk";

/// Whether this build can update itself: a release build with Sparkle on
/// macOS, or one the Windows installer or `install.sh` put in place.
pub(crate) static UPDATES_AVAILABLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Starts Sparkle's daily update checks when the bundle carries it.
fn start_updater() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn ba_updater_start() -> bool;
        }
        // SAFETY: no arguments; called once on the main thread at launch.
        let available = unsafe { ba_updater_start() };
        UPDATES_AVAILABLE.store(available, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(not(target_os = "macos"))]
    {
        UPDATES_AVAILABLE.store(
            self_update::supported(),
            std::sync::atomic::Ordering::Relaxed,
        );
        self_update::start();
    }
}

/// "Check for Updates…": Sparkle shows the result in its own window.
pub(crate) fn check_for_updates() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn ba_updater_check();
        }
        // SAFETY: no arguments; called from a click on the main thread.
        unsafe { ba_updater_check() };
    }
    #[cfg(not(target_os = "macos"))]
    self_update::check();
}

/// Shows the light or dark app icon in the Dock, per Settings > Appearance.
pub(crate) fn sync_app_icon(system: gpui_kit::WindowAppearance, cx: &gpui_kit::App) {
    let light = cx.theme().settings.app_icon.resolve(system) == ui::theme::Appearance::Light;
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn ba_set_app_icon(light: bool);
        }
        // SAFETY: plain value argument; AppKit is called on the main thread.
        unsafe { ba_set_app_icon(light) };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = light;
}

fn main() {
    whisper::prepare_environment();
    if let Some(zoom) = backend::load_zoom() {
        ui::scale::set_scale(zoom);
    }
    if let Ok(folder) = paths::support() {
        discord::keep_in(folder);
    }
    let app = gpui_kit::application().with_assets(ui::Assets);
    app.on_reopen(reopen);
    app.run(|cx| {
        gpui_kit::init(cx);
        cx.set_global(playback::HeldSpace::default());
        Root::register_plugin(cx, playback::PlaybackShortcutSurface::new);
        cx.bind_keys([
            gpui_kit::KeyBinding::new(shortcut!("f"), FocusSearch, None),
            gpui_kit::KeyBinding::new(shortcut!("shift-f"), OpenFontPicker, None),
            gpui_kit::KeyBinding::new(shortcut!("="), ReadAlongLarger, None),
            gpui_kit::KeyBinding::new(shortcut!("+"), ReadAlongLarger, None),
            gpui_kit::KeyBinding::new(shortcut!("-"), ReadAlongSmaller, None),
            gpui_kit::KeyBinding::new(shortcut!("0"), ResetZoom, None),
            gpui_kit::KeyBinding::new(shortcut!("c"), CopyPdfText, None),
            gpui_kit::KeyBinding::new(shortcut!("a"), SelectAllPdf, None),
        ]);
        cx.observe_keystrokes(|event, window, cx| {
            if pdf_scroll_key(event, window, cx) {
                return;
            }
            if let Some(command) =
                playback::shortcut_command(event, cx.global::<playback::HeldSpace>().0)
            {
                run_main_playback_command(command, cx);
            }
        })
        .detach();
        fonts::register_saved_fonts(cx);
        let mut appearance = backend::load_appearance();
        transcript::set_word_by_word(appearance.read_along_word_by_word);
        if let Err(error) = ui::init(appearance.clone(), cx) {
            eprintln!("Could not initialize the interface: {error:#}");
            cx.quit();
            return;
        }
        let resolved_font = fonts::resolve_available_font(&appearance.read_along_font, cx);
        if resolved_font != appearance.read_along_font {
            appearance.read_along_font = resolved_font;
            ui::Theme::apply_settings(appearance, cx);
        }
        sync_app_icon(cx.window_appearance(), cx);
        cx.on_action(toggle_player_search);
        cx.on_action(|_: &OpenFontPicker, cx| {
            if let Some(shell) = cx
                .try_global::<MainShell>()
                .and_then(|main| main.0.upgrade())
            {
                // From the mini player, the picker would open out of sight.
                let main = shell.read(cx).main_window;
                let elsewhere = cx.active_window() != main;
                shell.update(cx, |shell, cx| {
                    if elsewhere {
                        shell.show_main_window(cx);
                    }
                    shell.open_font_picker(cx);
                });
            }
        });
        // The PDF's shortcuts, wherever focus is; other pages zoom the app.
        cx.on_action(|_: &CopyPdfText, cx| on_pdf(cx, |shell, cx| shell.copy_pdf_text(cx)));
        cx.on_action(|_: &SelectAllPdf, cx| on_pdf(cx, |shell, cx| shell.select_all_pdf(cx)));
        cx.on_action(|_: &ResetZoom, cx| {
            if pdf_in_front(cx) {
                on_pdf(cx, |shell, cx| shell.zoom_pdf(1., cx));
            } else {
                zoom_app(0, cx);
            }
        });
        cx.on_action(|_: &ReadAlongLarger, cx| {
            if pdf_in_front(cx) {
                on_pdf(cx, |shell, cx| shell.step_pdf_zoom(true, cx));
            } else {
                zoom_app(1, cx);
            }
        });
        cx.on_action(|_: &ReadAlongSmaller, cx| {
            if pdf_in_front(cx) {
                on_pdf(cx, |shell, cx| shell.step_pdf_zoom(false, cx));
            } else {
                zoom_app(-1, cx);
            }
        });
        cx.on_action(|_: &DockTogglePlayback, cx| {
            run_main_playback_command(media::Command::Toggle, cx)
        });
        cx.on_action(|_: &DockSkipBack, cx| {
            run_main_playback_command(media::Command::Skip(-30.), cx)
        });
        cx.on_action(|_: &DockSkipForward, cx| {
            run_main_playback_command(media::Command::Skip(30.), cx)
        });
        cx.on_app_quit(|cx| {
            if let Some(shell) = cx
                .try_global::<MainShell>()
                .and_then(|main| main.0.upgrade())
            {
                shell.update(cx, |shell, _| shell.keep_own_place());
            }
            async {
                whisper::shutdown();
                packs::shutdown();
                #[cfg(not(target_os = "macos"))]
                self_update::install_on_quit();
            }
        })
        .detach();
        set_menus(cx);
        let prefs = backend::load_playback();
        sync::choose(prefs.sync);
        whisper::select(prefs.speech_model);
        transcript::set_preference(prefs.read_along_engine);
        enrichment::set_mode(prefs.read_along_enrichment);
        start_updater();
        open_main_window(cx);
    });
}

#[cfg(test)]
mod download_tests {
    use super::*;
    use audible::{DownloadEvent, download::Progress};

    #[test]
    fn platform_copy_and_shortcuts_preserve_macos_wording() {
        assert_eq!(device_copy(""), "");
        assert_eq!(device_copy("Downloads"), "Downloads");
        if cfg!(target_os = "macos") {
            assert_eq!(device_copy("Saved on this Mac"), "Saved on this Mac");
            assert_eq!(shortcut!("f"), "cmd-f");
            assert_eq!(shortcut!("="), "cmd-=");
            assert_eq!(shortcut!("+"), "cmd-+");
            assert_eq!(shortcut!("-"), "cmd--");
        } else {
            assert_eq!(device_copy("Saved on this Mac"), "Saved on this PC");
            assert_eq!(shortcut!("f"), "ctrl-f");
            assert_eq!(shortcut!("="), "ctrl-=");
            assert_eq!(shortcut!("+"), "ctrl-+");
            assert_eq!(shortcut!("-"), "ctrl--");
        }
    }

    #[test]
    fn sleep_timer_only_stops_at_its_deadline_or_matching_chapter_end() {
        let now = std::time::Instant::now();
        let timed = SleepTimer::Deadline(now + std::time::Duration::from_secs(30));
        assert!(!timed.due(now, None));
        assert!(timed.due(now + std::time::Duration::from_secs(30), None));
        let book = audible::Asin::new("BOOK1").unwrap();
        let other = audible::Asin::new("BOOK2").unwrap();
        let chapter = SleepTimer::EndOfChapter {
            asin: book.clone(),
            end_seconds: 120.,
            chapters: 1,
        };
        assert!(!chapter.due(now, Some((&book, 119.9))));
        assert!(chapter.due(now, Some((&book, 120.))));
        assert!(!chapter.due(now, Some((&other, 120.))));
        assert!(!SleepTimer::Off.due(now, None));
        assert_eq!(
            strip_html("<p>A <b>tale</b> of&nbsp;two &amp; more.</p>"),
            "A tale of two & more."
        );
    }

    #[test]
    fn chapter_lookup_respects_boundaries_and_missing_metadata() {
        let chapters = vec![
            audible::models::Chapter {
                title: "One".into(),
                start_offset_ms: 0,
                length_ms: 1_000,
                chapters: vec![],
            },
            audible::models::Chapter {
                title: "Two".into(),
                start_offset_ms: 1_000,
                length_ms: 2_000,
                chapters: vec![],
            },
        ];
        assert_eq!(
            current_chapter(&chapters, 999).map(|(index, _)| index),
            Some(0)
        );
        assert_eq!(
            current_chapter(&chapters, 1_000).map(|(index, _)| index),
            Some(1)
        );
        assert!(current_chapter(&chapters, 3_000).is_none());
        assert!(current_chapter(&[], 0).is_none());
    }

    #[test]
    fn timeline_follows_the_current_chapter_and_maps_seeks_back_to_the_book() {
        let chapters = vec![
            audible::models::Chapter {
                title: String::new(),
                start_offset_ms: 0,
                length_ms: 100_000,
                chapters: vec![],
            },
            audible::models::Chapter {
                title: "Two".into(),
                start_offset_ms: 100_000,
                length_ms: 300_000,
                chapters: vec![],
            },
        ];
        let timeline = Timeline::chapter(&chapters, 175., 400.);
        assert_eq!(timeline.chapter_name(), Some("Two"));
        assert_eq!(timeline.elapsed().as_secs(), 75);
        assert_eq!(timeline.remaining().as_secs(), 225);
        assert_eq!(timeline.book_remaining().as_secs(), 225);
        assert!((timeline.fraction() - 0.25).abs() < 1e-6);
        // Half way through chapter two is 250 s into a 400 s book.
        assert!((timeline.book_fraction(0.5) - 0.625).abs() < 1e-6);
        assert_eq!(
            Timeline::chapter(&chapters, 10., 400.).chapter_name(),
            Some("Chapter 1")
        );
        // Without chapters the span is the whole book.
        assert_eq!(timeline.place(), "in Two at 1:15");
        assert_eq!(Timeline::chapter(&[], 100., 400.).place(), "at 1:40");
        let book = Timeline::chapter(&[], 100., 400.);
        assert!(book.chapter.is_none());
        assert!((book.fraction() - 0.25).abs() < 1e-6);
        assert!((book.book_fraction(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn progress_is_stage_specific_and_unknown_totals_stay_indeterminate() {
        assert_eq!(download_display(DownloadEvent::Licensing).2, None);
        let (_, detail, fraction) = download_display(DownloadEvent::Downloading(Progress {
            downloaded: 1_000_000,
            total: Some(4_000_000),
        }));
        assert_eq!(fraction, Some(0.25));
        assert_eq!(detail, "25% · 1.0 of 4.0 MB");
        let (_, detail, fraction) = download_display(DownloadEvent::Downloading(Progress {
            downloaded: 2_000_000,
            total: None,
        }));
        assert_eq!(fraction, None);
        assert_eq!(detail, "2.0 MB downloaded");
        let (stage, _, fraction) = download_display(DownloadEvent::Decrypting(Progress {
            downloaded: 50,
            total: Some(100),
        }));
        assert_eq!(stage, "Preparing audio");
        assert_eq!(fraction, Some(0.5));
    }
}
