package io.github.hkvk.unabridged.states

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import io.github.hkvk.unabridged.theme.DarkPage
import io.github.hkvk.unabridged.theme.LightPage
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text

/**
 * Shows one moment between first launch and a loaded library, with made-up
 * data. Opened with adb, which alone holds the DUMP permission:
 *
 *     adb shell am start -n io.github.hkvk.unabridged/.states.StatesActivity --es state welcome
 *
 * Add --ez dark true, --ef text 2.0 for large text, or --ez small true for a
 * phone of 320 by 568. [states] lists the names.
 */
class StatesActivity : ComponentActivity() {
    private var asked by mutableStateOf<Intent?>(null)
    private var opened by mutableStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        asked = intent
        setContent { asked?.let { key(opened) { Framed(it) } } }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        asked = intent
        opened++
    }

    @Composable
    private fun Framed(asked: Intent) {
        val dark = asked.getBooleanExtra("dark", false)
        val density = LocalDensity.current
        SideEffect {
            WindowCompat.getInsetsController(window, window.decorView).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
        CompositionLocalProvider(
            LocalPageColors provides if (dark) DarkPage else LightPage,
            LocalDensity provides Density(density.density, asked.getFloatExtra("text", density.fontScale)),
        ) {
            Box(Modifier.fillMaxSize().background(LocalPageColors.current.page), Alignment.TopCenter) {
                Box(if (asked.getBooleanExtra("small", false)) Modifier.size(320.dp, 568.dp) else Modifier.fillMaxSize()) {
                    val name = asked.getStringExtra("state")
                    val known = states + dockStates + bookStates + bookPageStates + exploreStates + settingsStates + readAlongStates
                    known[name]?.invoke() ?: Text(known.keys.joinToString("\n"), Type.row, Modifier.padding(60.dp))
                }
            }
        }
    }
}
