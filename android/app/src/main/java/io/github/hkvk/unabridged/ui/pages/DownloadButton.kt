package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.pressable

/** Where a book from the account is, in a few words. */
fun downloadNote(download: Download?): String = when (download) {
    null -> "Not on this phone"
    is Download.Waiting -> "Waiting to download"
    is Download.Running -> "Downloading ${(download.fraction * 100).toInt()}%"
    is Download.Preparing, is Download.Done -> "Getting ready"
    is Download.Paused -> if (download.problem == null) "Download paused" else "Download stopped"
}

/** The small button beside play. A ring around it fills as the book arrives. */
@Composable
fun DownloadButton(book: Listing, actions: BookActions, modifier: Modifier = Modifier) {
    val download = book.download
    val coming = download is Download.Waiting || download is Download.Running
    val label = (if (coming) "Pause download of " else "Download ") + book.title
    val circle = Modifier.size(48.dp).padding(3.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape)
    val ready = download is Download.Preparing || download is Download.Done
    Box(
        if (ready) modifier.then(circle)
        else modifier.pressable(label) { if (coming) actions.pauseDownload(book) else actions.download(book) }.then(circle),
        Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize().padding(3.dp)) {
            val fraction = when (download) {
                is Download.Waiting -> download.fraction
                is Download.Running -> download.fraction
                is Download.Paused -> download.fraction
                is Download.Preparing, is Download.Done -> 1f
                null -> return@Canvas
            }
            val line = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round)
            drawArc(Color.White.copy(alpha = 0.3f), 0f, 360f, false, style = line)
            drawArc(Color.White, -90f, 360 * fraction, false, style = line)
        }
        Icon(if (coming) R.drawable.ic_pause else R.drawable.ic_download, Color.White, if (download == null) 21.dp else 16.dp)
    }
}
