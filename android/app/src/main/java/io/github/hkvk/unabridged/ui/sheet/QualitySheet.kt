package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.SoundQuality
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text

/** It stays up, as the words below change with the choice. */
@Composable
fun QualitySheet(state: SheetState, chosen: SoundQuality, colors: SheetColors, onChoose: (SoundQuality) -> Unit) = SheetHost(state, "Sound quality", colors) {
    Tiles(SoundQuality.entries.map { it.name }, chosen.ordinal, colors) { onChoose(SoundQuality.entries[it]) }
    val about = when (chosen) {
        SoundQuality.High -> "Best sound, about 55 MB per hour of listening. Applies to new downloads."
        SoundQuality.Standard -> "Half the size, about 28 MB per hour. Voices still sound clear. Applies to new downloads."
    }
    Text(about, Type.body, Modifier.padding(horizontal = 12.dp, vertical = 14.dp).semantics { liveRegion = LiveRegionMode.Polite }, colors.text)
}
