package io.github.hkvk.unabridged

import android.app.UiModeManager
import android.content.Context
import android.os.Build
import androidx.core.content.edit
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

    fun setSpeed(speed: Float) {
        _speed.value = speed
        saved.edit { putFloat("speed", speed) }
    }}
