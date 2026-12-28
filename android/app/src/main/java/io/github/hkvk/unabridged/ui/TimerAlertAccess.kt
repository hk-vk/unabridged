package io.github.hkvk.unabridged.ui

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.runtime.Composable
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetState

/**
 * What to do when a sleep timer starts: ask to show notifications if Android
 * needs that, and say so once if live updates are switched off.
 */
@Composable
fun rememberTimerAlertAccess(app: UnabridgedApp, sheet: SheetState): () -> Unit {
    val explain = {
        val access = app.liveUpdates
        if (access.notificationsOn && !access.isOn && !app.settings.liveUpdatesExplained) {
            app.settings.liveUpdatesExplained = true
            sheet.show(Sheet.LiveUpdatesOff)
        }
    }
    val permission = rememberLauncherForActivityResult(RequestPermission()) { allowed -> if (allowed) explain() }
    return {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !app.liveUpdates.notificationsOn) {
            permission.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            explain()
        }
    }
}
