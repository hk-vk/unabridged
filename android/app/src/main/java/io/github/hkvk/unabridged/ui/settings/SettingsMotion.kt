package io.github.hkvk.unabridged.ui.settings

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlinx.coroutines.CoroutineScope

enum class SettingsScreen { Main, SignIn, Downloads, WhatsNew, Feedback, Licences }

/** Slides the settings in over the pages, and the screens they lead to in their place. */
@Stable
class SettingsMotion(scope: CoroutineScope, openAt: SettingsScreen? = null) {
    private val slide = Slide(if (openAt == null) 0f else 1f, scope, response = 0.4f)

    var screen by mutableStateOf(openAt ?: SettingsScreen.Main)
        private set

    /** 0 when away, 1 when it fills the screen. */
    val shown: Float get() = slide.value.coerceIn(0f, 1f)
    val isOpen: Boolean get() = slide.target == 1f

    fun open(screen: SettingsScreen = SettingsScreen.Main) {
        this.screen = screen
        slide.go(1f)
    }

    fun close() = slide.go(0f)

    fun back() = if (screen == SettingsScreen.Main) close() else open()

    fun leanBack(progress: Float) = slide.follow(1 - 0.15f * progress)

    fun stay() = slide.go(1f)

    companion object {
        /** Keeps the open screen when Android closes the app in the background, as it may while the listener is in the browser. */
        fun saver(scope: CoroutineScope) = Saver<SettingsMotion, String>(
            save = { if (it.isOpen) it.screen.name else null },
            restore = { SettingsMotion(scope, SettingsScreen.valueOf(it)) },
        )
    }
}
