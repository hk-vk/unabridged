package io.github.hkvk.unabridged

import android.app.UiModeManager
import android.content.Context
import android.os.Build
import androidx.core.content.edit
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Sort
import io.github.hkvk.unabridged.theme.Accent
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

enum class Appearance { Auto, Light, Dark }

/** What next and previous on headphones and in cars do. */
enum class TrackButtons(val label: String) { Skip("Skip 30 seconds"), Chapter("Change chapter") }

/** Choices that outlive the app. */
class Settings(private val context: Context) {
    private val saved = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    private val _appearance = MutableStateFlow(
        Appearance.entries.find { it.name == saved.getString("appearance", null) } ?: Appearance.Auto,
    )
    val appearance: StateFlow<Appearance> = _appearance.asStateFlow()

    private val _appIcon = MutableStateFlow(
        Appearance.entries.find { it.name == saved.getString("appIcon", null) } ?: Appearance.Auto,
    )
    val appIcon: StateFlow<Appearance> = _appIcon.asStateFlow()

    private val _accent = MutableStateFlow(
        Accent.entries.find { it.name == saved.getString("accent", null) } ?: Accent.Ember,
    )
    val accent: StateFlow<Accent> = _accent.asStateFlow()

    private val _hasNews = MutableStateFlow(saved.getString("newsSeen", null).let { it != null && it != BuildConfig.VERSION_NAME })

    /** The app was updated, and the listener hasn't looked at what is new. */
    val hasNews: StateFlow<Boolean> = _hasNews.asStateFlow()

    init {
        // Everything is new to someone who just got the app, so there is nothing to point out.
        if (saved.getString("newsSeen", null) == null) newsSeen()
    }

    private val _audibleSync = MutableStateFlow(saved.getBoolean("audibleSync", true))
    /** Whether Audible books share the listener's place, finished marks and listening time with other devices. */
    val audibleSync: StateFlow<Boolean> = _audibleSync.asStateFlow()

    private val _absSync = MutableStateFlow(saved.getBoolean("absSync", true))
    /** The same for Audiobookshelf books, and their bookmarks. */
    val absSync: StateFlow<Boolean> = _absSync.asStateFlow()

    fun setAudibleSync(on: Boolean) {
        _audibleSync.value = on
        saved.edit { putBoolean("audibleSync", on) }
    }

    fun setAbsSync(on: Boolean) {
        _absSync.value = on
        saved.edit { putBoolean("absSync", on) }
    }

    private val _speed = MutableStateFlow(saved.getFloat("speed", 1f))
    val speed: StateFlow<Float> = _speed.asStateFlow()

    private val _trackButtons = MutableStateFlow(
        TrackButtons.entries.find { it.name == saved.getString("trackButtons", null) } ?: TrackButtons.Skip,
    )
    val trackButtons: StateFlow<TrackButtons> = _trackButtons.asStateFlow()

    private val _libraryView = MutableStateFlow(
        LibraryView(
            sort = Sort.entries.find { it.name == saved.getString("librarySort", null) } ?: Sort.Added,
            filters = readSavedFilters(),
            asList = saved.getBoolean("libraryAsList", false),
        ),
    )
    val libraryView: StateFlow<LibraryView> = _libraryView.asStateFlow()

    private fun readSavedFilters(): Set<Filter> {
        if (saved.contains("libraryFilters")) {
            val raw = saved.getString("libraryFilters", "").orEmpty()
            if (raw.isBlank()) return emptySet()
            return raw.split(",")
                .mapNotNull { name -> Filter.entries.find { it.name == name } }
                .filter { it != Filter.All }
                .toSet()
        }
        val legacy = Filter.entries.find { it.name == saved.getString("libraryFilter", null) }
        return if (legacy != null && legacy != Filter.All) setOf(legacy) else emptySet()
    }

    private val _sourceFilter = MutableStateFlow(
        saved.getString("sourceFilter", null)?.let { name -> BookSource.entries.find { it.name == name } },
    )
    /** Null means All books; otherwise shows only books from the selected source on Home and Library. */
    val sourceFilter: StateFlow<BookSource?> = _sourceFilter.asStateFlow()

    fun setSourceFilter(source: BookSource?) {
        _sourceFilter.value = source
        saved.edit {
            if (source == null) remove("sourceFilter") else putString("sourceFilter", source.name)
        }
    }

    var lastBookId: String?
        get() = saved.getString("lastBook", null)
        set(id) = saved.edit { putString("lastBook", id) }

    /** Whether the listener has been told that live updates are switched off. */
    var liveUpdatesExplained: Boolean
        get() = saved.getBoolean("liveUpdatesExplained", false)
        set(done) = saved.edit { putBoolean("liveUpdatesExplained", done) }

    fun setAppearance(appearance: Appearance) {
        _appearance.value = appearance
        saved.edit { putString("appearance", appearance.name) }
        // Tells the system too, so the splash screen matches on the next start.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            context.getSystemService(UiModeManager::class.java).setApplicationNightMode(
                when (appearance) {
                    Appearance.Auto -> UiModeManager.MODE_NIGHT_AUTO
                    Appearance.Light -> UiModeManager.MODE_NIGHT_NO
                    Appearance.Dark -> UiModeManager.MODE_NIGHT_YES
                },
            )
        }
    }

    fun setAccent(accent: Accent) {
        _accent.value = accent
        saved.edit { putString("accent", accent.name) }
    }

    /** The listener has looked at what is new. */
    fun newsSeen() {
        _hasNews.value = false
        saved.edit { putString("newsSeen", BuildConfig.VERSION_NAME) }
    }

    fun setAppIcon(icon: Appearance) {
        _appIcon.value = icon
        saved.edit { putString("appIcon", icon.name) }
    }

    fun setLibraryView(view: LibraryView) {
        _libraryView.value = view
        saved.edit {
            putString("librarySort", view.sort.name)
            putString("libraryFilters", view.activeFilters.joinToString(",") { it.name })
            remove("libraryFilter")
            putBoolean("libraryAsList", view.asList)
        }
    }

    fun setTrackButtons(choice: TrackButtons) {
        _trackButtons.value = choice
        saved.edit { putString("trackButtons", choice.name) }
    }

    fun setSpeed(speed: Float) {
        _speed.value = speed
        saved.edit { putFloat("speed", speed) }
    }}
