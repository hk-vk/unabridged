package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.Fetched
import io.github.hkvk.unabridged.account.asinOf
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.openStorePage
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.kit.pageOver
import io.github.hkvk.unabridged.ui.kit.rememberOnline
import io.github.hkvk.unabridged.ui.pages.PageEdges

/** A book's own page, whichever page it was opened from. */
@Composable
fun BookPage(app: UnabridgedApp, stage: Stage, now: NowPlaying?, edges: PageEdges, actions: BookActions) {
    val motion = stage.bookPage
    val rawId = motion.bookId ?: return
    if (motion.shown == 0f && !motion.isOpen) return
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    val rawListing = shelf?.books?.find { it.id == rawId } ?: episodes[rawId]
    val parentListing = rawListing?.parentId?.let { parentId ->
        shelf?.books?.find { it.id == parentId && it.hasEpisodes }
    }
    val listing = parentListing ?: rawListing
    val id = listing?.id ?: rawId
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val online = rememberOnline()
    val context = LocalContext.current
    val wanted by app.accountWork.buying.collectAsStateWithLifecycle()
    val adding by app.accountWork.adding.collectAsStateWithLifecycle()
    val refreshing by app.audible.library.refreshing.collectAsStateWithLifecycle()
    val asin = asinOf(id)
    val buying = when {
        adding != null && adding == asin -> Buying.Adding
        wanted == null || wanted != asin -> Buying.No
        refreshing -> Buying.Checking
        else -> Buying.Went
    }
    val details = remember(id) { Fetched<BookDetails>() }
    var tries by remember(id) { mutableIntStateOf(0) }
    LaunchedEffect(id, online, tries) { asinOf(id)?.let { details.fetch(app.audible.catalogue.details(it)) } }

    val open = now?.takeIf { it.book.id == id }
    val storeDetails = details.value ?: motion.fromStore?.takeIf { it.asin == asin }
    val known = pageBook(id, listing, storeDetails, (listing?.book ?: open?.book)?.chapters ?: listing?.chapters.orEmpty())
    var last by remember(rawId) { mutableStateOf(known) }
    // A book that was taken off the shelf stays in sight while its page leaves.
    LaunchedEffect(known) { if (known != null) last = known else motion.close() }
    val book = known ?: last ?: return

    val does = remember(id, listing, storeDetails, actions) {
        val openOnAudible = {
            val store = (app.audible.account.value as? Account.SignedIn)?.store
            val bookAsin = asinOf(id)
            if (store != null && bookAsin != null && openStorePage(context, store, bookAsin)) app.accountWork.buy(bookAsin)
        }
        BookPageActions(
            back = motion::close,
            more = { stage.sheet.showAbout(id) },
            play = { atMs -> listing?.let { book -> actions.play(book, atMs) { plays -> if (plays) stage.showPlayer() } } },
            pause = app.playback::pause,
            download = { listing?.let(actions::download) },
            pauseDownload = { listing?.let(actions::pauseDownload) },
            tryAgain = { tries++ },
            buy = openOnAudible,
            addToLibrary = {
                val bookAsin = asinOf(id)
                if (bookAsin != null) app.accountWork.addToLibrary(bookAsin, fallback = storeDetails, onFallback = openOnAudible)
                else openOnAudible()
            },
            checkBought = { app.accountWork.refresh() },
            search = actions::search,
        )
    }
    val missing = when {
        !book.details?.summary.isNullOrEmpty() || asinOf(id) == null -> null
        details.busy -> Missing.OnItsWay
        details.problem != null || !online -> Missing.NotFetched(details.problem)
        else -> null
    }
    Box(
        Modifier.fillMaxSize()
            .pageOver { motion.shown }
            // Taps must not fall through to the page below.
            .pointerInput(Unit) { detectTapGestures {} }
            .background(LocalPageColors.current.page),
    ) {
        if (listing != null && listing.hasEpisodes) {
            PodcastPageContent(
                app = app,
                book = book,
                podcast = listing,
                now = now,
                speed = speed,
                missing = missing,
                edges = edges,
                actions = actions,
                back = motion::close,
                tryAgainSummary = { tries++ },
            )
        } else {
            BookPageContent(book, BookMoment(open?.playing == true, actions.opening == id, online, speed, buying), missing, edges, does)
        }
    }
}
