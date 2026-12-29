package io.github.hkvk.unabridged

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
import android.content.pm.PackageManager.DONT_KILL_APP

/**
 * Has the launcher show the icon for [choice]. Each has an entry of its own in the manifest, and only one is on. Android
 * closes what was opened from an entry that goes away, so this waits until the listener has left the app.
 */
fun showAppIcon(context: Context, choice: Appearance) {
    val packages = context.packageManager
    // The new one first, so the app is never without an icon.
    for (icon in Appearance.entries.sortedByDescending { it == choice }) {
        // The manifest's namespace, which a debug build's package may differ from.
        val entry = ComponentName(context.packageName, "${UnabridgedApp::class.java.packageName}.Icon${icon.name}")
        val wanted = if (icon == choice) COMPONENT_ENABLED_STATE_ENABLED else COMPONENT_ENABLED_STATE_DISABLED
        val now = packages.getComponentEnabledSetting(entry)
        val isOn = now == COMPONENT_ENABLED_STATE_ENABLED || (now != COMPONENT_ENABLED_STATE_DISABLED && icon == Appearance.Auto)
        if (isOn != (icon == choice)) packages.setComponentEnabledSetting(entry, wanted, DONT_KILL_APP)
    }
}
