package io.github.hkvk.unabridged.ui.settings

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.ReadingChoices
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpeechModels
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.readalong.alsoReads
import io.github.hkvk.unabridged.ui.readalong.problemInWords
import io.github.hkvk.unabridged.ui.sheet.Question
import io.github.hkvk.unabridged.ui.sheet.deleteSpeech

/** Read along's languages. */
@Composable
fun speechRows(models: SpeechModels, choices: ReadingChoices, ask: (Question) -> Unit): List<@Composable () -> Unit> {
    val states = SpeechModel.all.associateWith { models.state(it).collectAsStateWithLifecycle().value }
    val added by choices.addedLanguages.collectAsStateWithLifecycle()
    val ofBooks by choices.languages.collectAsStateWithLifecycle()
    val known = added + ofBooks.values
    return languageRows(
        states, known, models::recommended,
        updateFor = { model -> models.upgradeFor(model) ?: model.takeIf(models::hasUpdate) },
        onAdd = { language, model ->
            choices.addLanguage(language)
            models.download(model)
        },
        onGoOn = models::download,
        onUpdate = { model -> models.update(model, known) },
        onDelete = { name, model -> ask(deleteSpeech("$name speech", model.megabytes) {
            choices.forgetLanguages(model)
            models.remove(model)
        }) },
    )
}

/** One closed row that opens to what is on the phone, and that to every language there is to add. */
@Composable
fun languageRows(
    states: Map<SpeechModel, ModelState>,
    known: Collection<SpokenLanguage>,
    recommended: (SpokenLanguage) -> SpeechModel,
    updateFor: (SpeechModel) -> SpeechModel? = { null },
    onAdd: (SpokenLanguage, SpeechModel) -> Unit,
    onGoOn: (SpeechModel) -> Unit,
    onUpdate: (SpeechModel) -> Unit = {},
    onDelete: (String, SpeechModel) -> Unit,
): List<@Composable () -> Unit> {
    var open by rememberSaveable { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    val started = states.filterValues { it !is ModelState.Missing || it.fraction > 0f || it.problem != null }
    return buildList {
        add { OpeningRow(R.drawable.ic_read_along, "Languages", summed(started, known), open) { open = !open } }
        if (!open) return@buildList
        started.forEach { (model, state) ->
            val name = model.nameFor(known)
            val updateTarget = if (state == ModelState.Ready) {
                updateFor(model)?.takeUnless { states[it] is ModelState.Downloading }
            } else {
                null
            }
            add {
                SpeechRow(
                    model,
                    state,
                    name,
                    updateTarget,
                    onGoOn = { onGoOn(model) },
                    onUpdate = { onUpdate(model) },
                    onDelete = { onDelete(name, model) },
                )
            }
        }
        add { OpeningRow(R.drawable.ic_plus, "Add a language", null, adding) { adding = !adding } }
        if (!adding) return@buildList
        SpokenLanguage.entries.sortedBy { it.name }.forEach { language ->
            val model = recommended(language)
            if (states[model] !is ModelState.Missing) return@forEach
            add {
                SettingsRow(R.drawable.ic_download, language.name, "${model.megabytes} MB", alsoReads(model, language)) {
                    adding = false
                    onAdd(language, model)
                }
            }
        }
    }
}

/** A row that opens the ones below it. */
@Composable
private fun OpeningRow(@DrawableRes icon: Int, label: String, value: String?, open: Boolean, onClick: () -> Unit) {
    val turn by animateFloatAsState(if (open) 180f else 0f, tween(200, easing = SoftOut), label = "turn")
    val touch = Modifier.pressable(pressedScale = 0.98f, onClick = onClick).semantics { stateDescription = if (open) "Open" else "Closed" }
    RowFrame(icon, label, null, value, touch) {
        Icon(R.drawable.ic_chevron_down, LocalPageColors.current.soft, 16.dp, Modifier.rotate(turn))
    }
}

/** A tap asks to delete what is here, updates if a better pack is ready, or goes on with a download that stopped. */
@Composable
private fun SpeechRow(
    model: SpeechModel,
    state: ModelState,
    name: String,
    updateTarget: SpeechModel?,
    onGoOn: () -> Unit,
    onUpdate: () -> Unit,
    onDelete: () -> Unit,
) {
    val stopped = state as? ModelState.Missing
    val note = when {
        stopped != null -> "${problemInWords(stopped.problem) ?: "The download didn’t finish"}. Tap to go on"
        updateTarget != null -> "Better ${if (updateTarget.id == "en") "English " else ""}pack available (${updateTarget.megabytes} MB). Tap to update"
        model.isPack -> model.languages.find { it.name == name }?.let { alsoReads(model, it) }
        model == SpeechModel.English -> "Parakeet"
        else -> "Reads ${SpokenLanguage.readByWhisper} languages"
    }
    val value = if (state is ModelState.Downloading) "${(state.fraction * 100).toInt()}%" else "${model.megabytes} MB"
    val primaryAction = when {
        stopped != null -> onGoOn
        updateTarget != null -> onUpdate
        else -> onDelete
    }
    val actionLabel = when {
        stopped != null -> "Go on with the download"
        updateTarget != null -> "Update"
        else -> "Delete"
    }
    val touch = Modifier.pressable(pressedScale = 0.98f, onClick = primaryAction)
        .semantics { onClick(actionLabel, null) }
    RowFrame(R.drawable.ic_hard_drive, name, note, value, touch) {
        val soft = LocalPageColors.current.soft
        if (stopped != null || updateTarget != null) IconButton(R.drawable.ic_delete, "Delete $name speech", soft, onDelete, iconSize = 18.dp)
        else Icon(R.drawable.ic_delete, soft, 18.dp)
    }
}

/** "Malayalam", "2 added" or "Adding Malayalam, 40%". */
internal fun summed(started: Map<SpeechModel, ModelState>, known: Collection<SpokenLanguage>): String {
    started.entries.firstNotNullOfOrNull { (model, state) ->
        (state as? ModelState.Downloading)?.let { return "Adding ${model.nameFor(known)}, ${(it.fraction * 100).toInt()}%" }
    }
    val here = started.filterValues { it == ModelState.Ready }.keys
    return when (here.size) {
        0 -> "None added"
        1 -> here.single().nameFor(known)
        else -> "${here.size} added"
    }
}

/** What to call a model: the first of its languages that the listener is [known] to want, or else all of them. */
internal fun SpeechModel.nameFor(known: Collection<SpokenLanguage>): String = when {
    isPack -> known.firstOrNull { it in languages }?.name ?: languages.joinToString { it.name }
    this == SpeechModel.English -> "English"
    else -> "Whisper"
}
