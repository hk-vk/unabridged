package io.github.hkvk.unabridged.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpeechModels
import kotlinx.coroutines.launch

/** A row for each speech model that read along has downloaded. */
@Composable
fun speechRows(models: SpeechModels): List<@Composable () -> Unit> {
    val scope = rememberCoroutineScope()
    return SpeechModel.all.mapNotNull { model ->
        val state by models.state(model).collectAsStateWithLifecycle()
        if ((state as? ModelState.Missing)?.fraction == 0f) null else speechRow(model) { scope.launch { models.delete(model) } }
    }
}

fun speechRow(model: SpeechModel, onDelete: () -> Unit): @Composable () -> Unit = {
    val name = if (model == SpeechModel.English) "English speech" else "speech for other languages"
    SettingsRow(R.drawable.ic_hard_drive, "Delete $name", "${model.megabytes} MB", "The text it wrote stays", onDelete)
}
