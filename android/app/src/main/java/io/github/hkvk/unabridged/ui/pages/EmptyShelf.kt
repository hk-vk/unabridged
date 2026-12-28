package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** What a listener with no books sees, with the way to get some. */
@Composable
fun EmptyShelf(onFiles: () -> Unit, onFolder: () -> Unit) {
    val colors = LocalPageColors.current
    Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp), Arrangement.spacedBy(10.dp)) {
        Text("Add your first audiobook", Type.section)
        Text(
            "Unabridged plays the M4B, M4A and MP3 books on this phone. They stay where they are.",
            Type.body,
            Modifier.padding(bottom = 14.dp),
            colors.soft,
        )
        WideButton("Choose files", colors.solid, colors.onSolid, onFiles)
        WideButton("Choose a folder", colors.fill, colors.ink, onFolder)
    }
}

@Composable
fun WideButton(label: String, color: Color, onColor: Color, onClick: () -> Unit) = Box(
    Modifier.fillMaxWidth().pressable(onClick = onClick).background(color, CircleShape).heightIn(min = 52.dp),
    Alignment.Center,
) { Text(label, Type.button, color = onColor) }
