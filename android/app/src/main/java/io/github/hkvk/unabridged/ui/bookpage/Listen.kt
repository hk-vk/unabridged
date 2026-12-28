package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.WorkingArc
import io.github.hkvk.unabridged.ui.pages.QuietButton
import io.github.hkvk.unabridged.ui.pages.SolidButton

/** The main button, the download beside it, and where the listener is. */
@Composable
fun Listen(book: Listing, moment: BookMoment, does: BookPageActions) = Column(
    Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp),
    Arrangement.spacedBy(16.dp),
) {
    val colors = LocalPageColors.current
    val audible = book.audible
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        MainButton(book, moment, does, Modifier.weight(1f))
        if (audible != null && (book.book != null || audible.downloadable)) DownloadCircle(book, does)
    }
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        if (book.inProgress) {
            Box(Modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(colors.fill)) {
                val done = (book.positionMs.toFloat() / book.lengthMs.coerceAtLeast(1)).coerceIn(0f, 1f)
                Box(Modifier.fillMaxWidth(done).height(4.dp).background(colors.accent, CircleShape))
            }
        }
        whereWords(book, moment.speed, moment.online)?.let {
            Text(it, Type.tool.copy(textAlign = TextAlign.Center), Modifier.fillMaxWidth(), colors.soft)
        }
    }
}

@Composable
private fun MainButton(book: Listing, moment: BookMoment, does: BookPageActions, modifier: Modifier) {
    val colors = LocalPageColors.current
    val shape = Modifier.background(colors.solid, CircleShape).heightIn(min = 56.dp).padding(horizontal = 20.dp, vertical = 8.dp)
    val inside = Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally)
    if (moment.gettingReady) {
        Row(modifier.semantics { liveRegion = LiveRegionMode.Polite }.then(shape), inside, Alignment.CenterVertically) {
            WorkingArc(colors.onSolid, size = 20.dp)
            Text("Getting ready", Type.button, color = colors.onSolid)
        }
        return
    }
    Row(modifier.pressable { if (moment.playing) does.pause() else does.play(null) }.then(shape), inside, Alignment.CenterVertically) {
        Icon(if (moment.playing) R.drawable.ic_pause else R.drawable.ic_play, colors.onSolid, 20.dp)
        Text(if (moment.playing) "Pause" else playLabel(book), Type.button, color = colors.onSolid)
    }
}

/** Starts and pauses the download. A ring fills as the book arrives, and a tick says it is here. */
@Composable
private fun DownloadCircle(book: Listing, does: BookPageActions) {
    val colors = LocalPageColors.current
    val download = book.download.takeIf { book.book == null }
    val coming = download is Download.Waiting || download is Download.Running
    val here = book.book != null || download is Download.Preparing || download is Download.Done
    val press = when {
        here -> Modifier.semantics { contentDescription = "Downloaded" }
        coming -> Modifier.pressable("Pause download", onClick = does.pauseDownload)
        download is Download.Paused -> Modifier.pressable("Carry on downloading", onClick = does.download)
        else -> Modifier.pressable("Download", onClick = does.download)
    }
    Box(press.size(56.dp).background(colors.fill, CircleShape), Alignment.Center) {
        val fraction = when (download) {
            is Download.Waiting -> download.fraction
            is Download.Running -> download.fraction
            is Download.Paused -> download.fraction
            else -> null
        }
        if (fraction != null) {
            Canvas(Modifier.fillMaxSize().padding(5.5.dp)) {
                val line = Stroke(3.dp.toPx(), cap = StrokeCap.Round)
                drawArc(colors.hairline, 0f, 360f, false, style = line)
                drawArc(colors.accent, -90f, 360 * fraction, false, style = line)
            }
        }
        Icon(if (here) R.drawable.ic_tick else if (coming) R.drawable.ic_pause else R.drawable.ic_download, colors.ink, 22.dp)
    }
}

/** The way to a book of the store. It turns into the listener's own book once they have bought it and come back. */
@Composable
fun NotYours(buying: Buying, does: BookPageActions) = Column(
    Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp),
    Arrangement.spacedBy(10.dp),
) {
    SolidButton("Buy on Audible", does.buy)
    when (buying) {
        Buying.No -> Unit
        Buying.Went -> QuietButton("I bought it", does.checkBought)
        Buying.Checking -> QuietButton("Checking…") {}
    }
}
