package io.github.hkvk.unabridged.ui.kit

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.view.accessibility.AccessibilityManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect

/** True for people who turned on high-contrast text or battery saver: glass is then a solid surface. */
val LocalPlainSurfaces = staticCompositionLocalOf { false }

@Composable
fun rememberPlainSurfaces(): Boolean {
    val context = LocalContext.current
    var plain by remember { mutableStateOf(context.wantsPlainSurfaces()) }
    // Battery saver can change under the app, from the quick settings. High contrast can't.
    DisposableEffect(context) {
        val changed = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                plain = context.wantsPlainSurfaces()
            }
        }
        val saver = IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)
        ContextCompat.registerReceiver(context, changed, saver, ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose { context.unregisterReceiver(changed) }
    }
    LifecycleResumeEffect(context) {
        plain = context.wantsPlainSurfaces()
        onPauseOrDispose {}
    }
    return plain
}

private fun Context.wantsPlainSurfaces() = getSystemService(PowerManager::class.java).isPowerSaveMode || hasHighContrastText()

private fun Context.hasHighContrastText(): Boolean {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
        return getSystemService(AccessibilityManager::class.java).isHighContrastTextEnabled
    }
    return try {
        Settings.Secure.getInt(contentResolver, "high_text_contrast_enabled", 0) == 1
    } catch (_: SecurityException) {
        false
    }
}
