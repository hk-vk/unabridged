package io.github.hkvk.unabridged.account

import android.content.Context
import androidx.core.content.edit
import io.github.hkvk.unabridged.audible.Audible
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** How the listener wants books downloaded. */
class DownloadChoices(context: Context, private val audible: Audible) {
    private val saved = context.getSharedPreferences("downloads", Context.MODE_PRIVATE)

    private val _wifiOnly = MutableStateFlow(saved.getBoolean("wifiOnly", false))
    val wifiOnly: StateFlow<Boolean> = _wifiOnly.asStateFlow()

    init {
        audible.downloads.wifiOnly = _wifiOnly.value
    }

    /** Holds for books that are already on their way, too. */
    fun setWifiOnly(on: Boolean) {
        _wifiOnly.value = on
        saved.edit { putBoolean("wifiOnly", on) }
        audible.downloads.wifiOnly = on
        audible.downloads.reschedule(audible.library.books.value.orEmpty())
    }
}
