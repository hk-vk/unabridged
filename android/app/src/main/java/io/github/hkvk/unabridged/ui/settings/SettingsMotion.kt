package io.github.hkvk.unabridged.ui.settings

import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.saveable.Saver
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlinx.coroutines.CoroutineScope

enum class SettingsScreen { Main, SignIn, AbsSignIn, Downloads, WhatsNew, Feedback, YourFeedback, Conversation, Licences }

/** One screen of the settings, over the one it was opened from. */
@Stable
class SettingsLayer(val screen: SettingsScreen, internal val slide: Slide) {
    /** 0 when away, 1 when it fills the screen. */
    val shown: Float get() = slide.value.coerceIn(0f, 1f)
    val isOpen: Boolean get() = slide.target == 1f
}

/** The settings screens that are open, each sliding in over the one before. */
@Stable
class SettingsMotion(private val scope: CoroutineScope, openAt: List<SettingsScreen> = emptyList()) {
    private val _layers = mutableStateListOf<SettingsLayer>().apply { openAt.forEach { add(layer(it, 1f)) } }

    /** The code of the conversation [SettingsScreen.Conversation] opens on. */
    var conversation: String? = null

    /** From the lowest up. The last ones may be on their way out. */
    val layers: List<SettingsLayer> get() = _layers

    private val top: SettingsLayer? get() = _layers.lastOrNull { it.isOpen }

    /** How much of the page below the settings is covered. */
    val shown: Float get() = _layers.maxOfOrNull { it.shown } ?: 0f
    val isOpen: Boolean get() = top != null

    fun open(screen: SettingsScreen = SettingsScreen.Main) {
        _layers.removeAll { !it.isOpen && it.shown == 0f }
        // One that is still leaving turns around.
        val last = _layers.lastOrNull()
        val layer = if (last?.screen == screen) last else layer(screen, 0f).also(_layers::add)
        layer.slide.go(1f)
    }

    /** Takes all of them away as one. */
    fun close() {
        val top = top ?: return
        _layers.removeAll { it.isOpen && it !== top }
        top.slide.go(0f)
    }

    fun back() {
        top?.slide?.go(0f)
    }

    fun leanBack(progress: Float) {
        top?.slide?.follow(1 - 0.15f * progress)
    }

    fun stay() {
        top?.slide?.go(1f)
    }

    private fun layer(screen: SettingsScreen, at: Float) = SettingsLayer(screen, Slide(at, scope, response = 0.4f))

    companion object {
        /** Keeps the open screens when Android closes the app in the background, as it may while the listener is in the browser. */
        fun saver(scope: CoroutineScope) = Saver<SettingsMotion, String>(
            save = { motion -> motion.layers.filter { it.isOpen }.joinToString(",") { it.screen.name }.ifEmpty { null } },
            restore = { saved -> SettingsMotion(scope, saved.split(',').map(SettingsScreen::valueOf)) },
        )
    }
}
