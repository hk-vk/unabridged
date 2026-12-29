package io.github.hkvk.unabridged.ui.kit

import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics

/** Keeps a screen reader out of what is hidden behind something else. */
fun Modifier.silentWhen(covered: Boolean): Modifier = if (covered) clearAndSetSemantics {} else this
