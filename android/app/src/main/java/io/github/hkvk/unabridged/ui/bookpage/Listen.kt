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
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BUTTON_HEIGHT
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pill
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.WorkingArc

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
        if ((audible != null && (book.book != null || audible.downloadable)) || book.absBook != null) {
            DownloadCircle(book, does)
        }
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
    if (!moment.gettingReady) {
        val label = if (moment.playing) "Pause" else playLabel(book)
        return SolidButton(label, modifier, icon = if (moment.playing) R.drawable.ic_pause else R.drawable.ic_play) {
            if (moment.playing) does.pause() else does.play(null)
        }
    }
    val colors = LocalPageColors.current
    Row(
        modifier.semantics { liveRegion = LiveRegionMode.Polite }.pill(colors.solid),
        Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        WorkingArc(colors.onSolid, size = 20.dp)
        Text("Getting ready", Type.button, color = colors.onSolid)
    }
}

/** Starts and pauses the download. A ring fills as the book arrives, and a tick says it is here. */
@Composable
private fun DownloadCircle(book: Listing, does: BookPageActions) {
    val colors = LocalPageColors.current
    val download = book.download.takeIf { book.book == null }
    val absDownload = book.absDownload.takeIf { book.book == null }
    val coming = download is Download.Waiting || download is Download.Running ||
        absDownload is AbsDownload.Waiting || absDownload is AbsDownload.Running
    val here = book.book != null || download is Download.Preparing || download is Download.Done || absDownload is AbsDownload.Done
    val paused = download is Download.Paused || absDownload is AbsDownload.Paused
    val press = when {
        here -> Modifier.semantics { contentDescription = "Downloaded" }
        coming -> Modifier.pressable("Pause download", onClick = does.pauseDownload)
        paused -> Modifier.pressable("Carry on downloading", onClick = does.download)
        else -> Modifier.pressable("Download", onClick = does.download)
    }
    Box(press.size(BUTTON_HEIGHT).background(colors.fill, CircleShape), Alignment.Center) {
        val fraction = when {
            download is Download.Waiting -> download.fraction
            download is Download.Running -> download.fraction
            download is Download.Paused -> download.fraction
            absDownload is AbsDownload.Waiting -> 0f
            absDownload is AbsDownload.Running ->
                if (absDownload.totalBytes > 0L) (absDownload.downloadedBytes.toFloat() / absDownload.totalBytes.toFloat()).coerceIn(0f, 1f) else 0f
            absDownload is AbsDownload.Paused -> absDownload.fraction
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

/** The way to a book of the store. Included/free titles add straight to the library; others open on Audible. */
@Composable
fun NotYours(buying: Buying, included: Boolean, free: Boolean = false, does: BookPageActions) = Column(
    Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp),
    Arrangement.spacedBy(10.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
) {
    val colors = LocalPageColors.current
    if (included && buying == Buying.Adding) {
        Row(
            Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.pill(colors.solid),
            Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
            Alignment.CenterVertically,
        ) {
            WorkingArc(colors.onSolid, size = 20.dp)
            Text("Adding to library", Type.button, color = colors.onSolid)
        }
    } else if (included) {
        SolidButton("Add to library", Modifier.fillMaxWidth(), onClick = does.addToLibrary)
    } else {
        SolidButton("Buy on Audible", Modifier.fillMaxWidth(), onClick = does.buy)
    }
    if (included) {
        Text(
            if (free) "Free on Audible" else "Included with membership",
            Type.tool.copy(textAlign = TextAlign.Center),
            Modifier.fillMaxWidth(),
            colors.soft,
        )
    }
    when (buying) {
        Buying.No, Buying.Adding -> Unit
        Buying.Went -> QuietButton(if (included) "I added it" else "I bought it", Modifier.fillMaxWidth(), onClick = does.checkBought)
        Buying.Checking -> QuietButton("Checking…", Modifier.fillMaxWidth()) {}
    }
}
