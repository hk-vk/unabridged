package io.github.hkvk.unabridged.ui.welcome

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.WorkingArc

enum class StepState(val spoken: String) { Done("Done"), Now("Current step"), Later("Not yet") }

/** One step in a column of them, with a mark that becomes a tick. [more] is there while it is the current one. */
@Composable
fun Step(
    number: Int,
    state: StepState,
    title: String,
    note: String?,
    working: Boolean = false,
    more: @Composable () -> Unit = {},
) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp)) {
    val colors = LocalPageColors.current
    StepMark(number, state, working)
    Column(Modifier.weight(1f).padding(top = 2.dp)) {
        val ink by animateColorAsState(if (state == StepState.Now) colors.ink else colors.soft, tween(220), label = "step")
        Text(title, Type.section, Modifier.semantics { stateDescription = state.spoken }, ink)
        Unfolding(note != null && state != StepState.Done) {
            Text(note.orEmpty(), Type.body, Modifier.padding(top = 6.dp).semantics { if (working) liveRegion = LiveRegionMode.Polite }, colors.soft)
        }
        Unfolding(state == StepState.Now) { more() }
    }
}

@Composable
private fun StepMark(number: Int, state: StepState, working: Boolean) {
    val colors = LocalPageColors.current
    val fill by animateColorAsState(if (state == StepState.Now && !working) colors.solid else colors.fill, tween(220), label = "mark")
    Box(Modifier.size(28.dp).background(fill, CircleShape).clearAndSetSemantics {}, Alignment.Center) {
        when {
            working -> WorkingArc(colors.ink)
            state == StepState.Done -> Icon(R.drawable.ic_tick, colors.accent, 18.dp)
            // The size is in dp, so large text can't push the number out of its circle.
            else -> Text(
                "$number",
                Type.time.copy(fontSize = with(LocalDensity.current) { 14.dp.toSp() }),
                color = if (state == StepState.Now) colors.onSolid else colors.soft,
            )
        }
    }
}

@Composable
fun Unfolding(shown: Boolean, content: @Composable () -> Unit) = AnimatedVisibility(
    shown,
    enter = fadeIn(tween(220)) + expandVertically(tween(280, easing = SoftOut)),
    exit = fadeOut(tween(120)) + shrinkVertically(tween(220, easing = SoftOut)),
) { content() }
