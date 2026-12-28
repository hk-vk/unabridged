package io.github.hkvk.unabridged.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpeechModels
import kotlinx.coroutines.launch

/** Only there once read along has downloaded something. */
@Composable
fun SpeechRows(models: SpeechModels) = Column {
    val scope = rememberCoroutineScope()
    for (model in SpeechModel.all) {
        val state by models.state(model).collectAsStateWithLifecycle()
        if ((state as? ModelState.Missing)?.fraction == 0f) continue
        val name = if (model == SpeechModel.English) "English speech" else "speech for other languages"
        SettingsRow("Delete $name", "${model.megabytes} MB for read along. The text it wrote stays.") { scope.launch { models.delete(model) } }
    }
}
