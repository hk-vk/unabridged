package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload

/** The [books] picked in the library, and which of them each thing can be done with. */
class Picked(val books: List<Listing>) {
    /** A podcast is a list of episodes, which are downloaded and finished one by one. */
    private val whole = books.filterNot { it.hasEpisodes }

    val downloaded: List<Listing> = whole.filter { it.isDownloaded }

    val toDownload: List<Listing> = whole.filter { book ->
        !book.isDownloaded && !book.isArriving && (book.audible?.downloadable == true || book.absBook != null)
    }

    val finished: List<Listing> = whole.filter { it.finished }

    val unfinished: List<Listing> = whole.filterNot { it.finished }

    /** With nothing left to download, downloads are there to remove. */
    val removes: Boolean get() = toDownload.isEmpty() && downloaded.isNotEmpty()

    /** With every one finished, the mark is there to take back. */
    val unfinishes: Boolean get() = unfinished.isEmpty() && finished.isNotEmpty()
}

private val Listing.isArriving: Boolean
    get() = download is Download.Waiting || download is Download.Running || download is Download.Preparing ||
        absDownload is AbsDownload.Waiting || absDownload is AbsDownload.Running
