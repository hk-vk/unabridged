package io.github.hkvk.unabridged

import android.app.UiModeManager
import android.content.Context
import android.os.Build
import androidx.core.content.edit
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Sort
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

enum class Appearance { Auto, Light, Dark }

/** Choices that outlive the app. */
class Settings(private val context: Context) {
    private val saved = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    private val _appearance = MutableStateFlow(
        Appearance.entries.find { it.name == saved.getString("appearance", null) } ?: Appearance.Auto,
    )
    val appearance: StateFlow<Appearance> = _appearance.asStateFlow()

    private val _speed = MutableStateFlow(saved.getFloat("speed", 1f))
    val speed: StateFlow<Float> = _speed.asStateFlow()

    private val _libraryView = MutableStateFlow(
        LibraryView(
            Sort.entries.find { it.name == saved.getString("librarySort", null) } ?: Sort.Added,
            Filter.entries.find { it.name == saved.getString("libraryFilter", null) } ?: Filter.All,
            saved.getBoolean("libraryAsList", false),
        ),
    )
    val libraryView: StateFlow<LibraryView> = _libraryView.asStateFlow()

    private val _playingAlert = MutableStateFlow(saved.getBoolean("playingAlert", true))

    /** Whether the playing book shows in the status bar. */
    val playingAlert: StateFlow<Boolean> = _playingAlert.asStateFlow()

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

    fun setLibraryView(view: LibraryView) {
        _libraryView.value = view
        saved.edit {
            putString("librarySort", view.sort.name)
            putString("libraryFilter", view.filter.name)
            putBoolean("libraryAsList", view.asList)
        }
    }

    fun setPlayingAlert(on: Boolean) {
        _playingAlert.value = on
        saved.edit { putBoolean("playingAlert", on) }
    }

    fun setSpeed(speed: Float) {
        _speed.value = speed
        saved.edit { putFloat("speed", speed) }
    }}
