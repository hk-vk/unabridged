package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.AudibleEpisodeCursor
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsException
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.TextButton
import io.github.hkvk.unabridged.ui.kit.glassBar
import io.github.hkvk.unabridged.ui.kit.pill
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.Skeleton
import io.github.hkvk.unabridged.ui.loading.TextBlock
import io.github.hkvk.unabridged.ui.loading.WorkingArc
import io.github.hkvk.unabridged.ui.pages.Ambience
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.fadeUnderStatusBar
import io.github.hkvk.unabridged.ui.pages.listingDownloadNote
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale
import kotlinx.coroutines.launch

/** A podcast's own page: show header, primary play button, description, and episode list. */
@Composable
fun PodcastPageContent(
    app: UnabridgedApp,
    book: PageBook,
    podcast: Listing,
    now: NowPlaying?,
    speed: Float,
    missing: Missing?,
    edges: PageEdges,
    actions: BookActions,
    back: () -> Unit,
    tryAgainSummary: () -> Unit,
) {
    val colors = LocalPageColors.current
    val page = colors.page
    val colorsBehind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    Box(Modifier.fillMaxWidth().height(300.dp).layerBackdrop(colorsBehind)) {
        Ambience(remember(book.id) { listOf(book.id) }) { 0f }
    }

    val allEpisodes by app.episodes.collectAsStateWithLifecycle()
    var episodeIds by remember(podcast.id) { mutableStateOf<List<String>>(emptyList()) }
    var total by remember(podcast.id) { mutableStateOf<Int?>(null) }
    var oldestFirst by remember(podcast.id) { mutableStateOf(false) }
    var nextCursor by remember(podcast.id) { mutableStateOf<AudibleEpisodeCursor?>(null) }
    var loading by remember(podcast.id) { mutableStateOf(false) }
    var error by remember(podcast.id) { mutableStateOf<String?>(null) }
    var loadGen by remember(podcast.id) { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()

    fun fallbackKnown(oldest: Boolean): List<String> {
        val known = app.episodes.value.values.filter { it.parentId == podcast.id }
        val sorted = known.sortedWith(
            compareBy<Listing>({ it.publishedAtMs }, { it.releaseDate.orEmpty() }, { it.id }),
        )
        return (if (oldest) sorted else sorted.reversed()).map { it.id }
    }

    fun fetch(after: AudibleEpisodeCursor?, oldest: Boolean, gen: Int) {
        loading = true
        error = null
        scope.launch {
            try {
                val absShow = podcast.absBook
                val audibleShow = podcast.audible
                when {
                    absShow != null -> {
                        val fetched = app.abs.episodes(absShow)
                        if (gen != loadGen) return@launch
                        val ordered = if (oldest) fetched.reversed() else fetched
                        episodeIds = ordered.map { it.id }
                        total = fetched.size
                        nextCursor = null
                    }
                    audibleShow != null -> {
                        val fetched = app.audible.library.episodes(audibleShow, oldest, after)
                        if (gen != loadGen) return@launch
                        val incoming = fetched.episodes.map { it.id }
                        episodeIds = if (after == null) incoming else (episodeIds + incoming).distinct()
                        total = fetched.total
                        nextCursor = fetched.next
                    }
                }
            } catch (e: AudibleException) {
                if (gen != loadGen) return@launch
                error = e.problem.inWords()
                if (episodeIds.isEmpty()) episodeIds = fallbackKnown(oldest)
            } catch (e: AbsException) {
                if (gen != loadGen) return@launch
                error = when (e) {
                    is AbsException.Offline -> "Couldn’t reach Audiobookshelf. Check your connection."
                    is AbsException.Unauthorized -> "Your Audiobookshelf session expired. Sign in again in Settings."
                    else -> e.message ?: "Couldn’t load episodes."
                }
                if (episodeIds.isEmpty()) episodeIds = fallbackKnown(oldest)
            } finally {
                if (gen == loadGen) loading = false
            }
        }
    }

    LaunchedEffect(podcast.id) {
        val gen = ++loadGen
        fetch(after = null, oldest = oldestFirst, gen = gen)
    }

    fun toggleOrder() {
        val next = !oldestFirst
        oldestFirst = next
        if (podcast.absBook != null && episodeIds.isNotEmpty() && error == null) {
            episodeIds = episodeIds.reversed()
        } else {
            val gen = ++loadGen
            episodeIds = emptyList()
            nextCursor = null
            fetch(after = null, oldest = next, gen = gen)
        }
    }

    val listed = remember(episodeIds, allEpisodes) { episodeIds.mapNotNull(allEpisodes::get) }
    val summary = remember(book) { summaryParagraphsOf(book) }
    val list = key(podcast.id) { rememberLazyListState() }

    val nearEnd by remember {
        derivedStateOf {
            val totalItems = list.layoutInfo.totalItemsCount
            val lastVisible = list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
            totalItems > 0 && lastVisible >= totalItems - 8
        }
    }
    LaunchedEffect(nearEnd, nextCursor, loading, error) {
        val cursor = nextCursor
        if (nearEnd && cursor != null && !loading && error == null) {
            fetch(after = cursor, oldest = oldestFirst, gen = loadGen)
        }
    }

    val about = remember(book.author, total) {
        buildList {
            if (book.author.isNotEmpty()) add(book.author)
            total?.let { add(if (it == 1) "1 episode" else "$it episodes") }
        }.joinToString(" · ")
    }

    val primary = remember(listed, allEpisodes, now, podcast.id) {
        primaryEpisodeAction(podcast.id, listed, allEpisodes.values, now)
    }

    LazyColumn(
        Modifier.fillMaxSize().fadeUnderStatusBar(edges.top),
        state = list,
        contentPadding = PaddingValues(top = (edges.top + 8).dp, bottom = edges.bottom.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        item(key = "top") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.Start) {
                IconButton(R.drawable.ic_arrow_left, "Back", colors.ink, back, Modifier.glassBar(colorsBehind, colors), size = 44.dp, iconSize = 21.dp)
            }
        }
        item(key = "head") {
            PodcastHead(book, about)
        }
        if (primary != null) {
            item(key = "primary") {
                PodcastPrimaryButton(primary, actions, Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp))
            }
        }
        if (summary.isNotEmpty() || missing != null) {
            item(key = "summary") {
                PodcastLine(Modifier.padding(top = 26.dp)) { Summary(summary, missing, tryAgainSummary) }
            }
        }
        item(key = "episodes-header") {
            PodcastLine(Modifier.padding(top = 30.dp, bottom = 6.dp)) {
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    Text("Episodes", Type.section, Modifier.semantics { heading() })
                    Row(
                        Modifier
                            .pressable(if (oldestFirst) "Sort newest first" else "Sort oldest first", onClick = ::toggleOrder)
                            .background(colors.fill, CircleShape)
                            .heightIn(min = 38.dp)
                            .padding(horizontal = 14.dp, vertical = 8.dp),
                        Arrangement.spacedBy(6.dp),
                        Alignment.CenterVertically,
                    ) {
                        Icon(R.drawable.ic_sort, colors.ink, 15.dp)
                        Text(if (oldestFirst) "Oldest first" else "Newest first", Type.caption, color = colors.ink)
                    }
                }
            }
        }
        if (listed.isEmpty() && loading) {
            item(key = "loading-initial") {
                PodcastLine(Modifier.padding(top = 8.dp)) {
                    Skeleton(Modifier.fillMaxWidth()) {
                        Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
                            repeat(5) {
                                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    TextBlock(Type.rowTitle, if (it % 2 == 0) 0.82f else 0.68f)
                                    TextBlock(Type.caption, 0.42f)
                                }
                            }
                        }
                    }
                }
            }
        }
        itemsIndexed(listed, key = { _, ep -> ep.id }) { index, ep ->
            PodcastLine {
                EpisodeRow(
                    episode = ep,
                    now = now,
                    speed = speed,
                    opening = actions.opening == ep.id,
                    last = index == listed.lastIndex && nextCursor == null && !loading,
                    onPlayOrPause = {
                        val active = now?.takeIf { it.book.id == ep.id }
                        if (active != null) {
                            if (active.playing) app.playback.pause() else app.playback.play()
                        } else {
                            actions.play(ep) { plays -> if (plays) actions.showPlayer() }
                        }
                    },
                    onLongPress = { actions.showMore(ep) },
                    onDownload = { actions.download(ep) },
                    onPauseDownload = { actions.pauseDownload(ep) },
                )
            }
        }
        if (loading && listed.isNotEmpty()) {
            item(key = "loading-more") {
                PodcastLine(Modifier.padding(vertical = 18.dp)) {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                        WorkingArc(colors.soft, size = 18.dp)
                        Text("Loading more episodes…", Type.small, color = colors.soft)
                    }
                }
            }
        }
        error?.let { message ->
            item(key = "episodes-error") {
                PodcastLine(Modifier.padding(top = 12.dp)) {
                    Text(message, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, colors.soft)
                    TextButton("Try again") {
                        val gen = ++loadGen
                        fetch(after = nextCursor, oldest = oldestFirst, gen = gen)
                    }
                }
            }
        }
        if (!loading && error == null && listed.isEmpty()) {
            item(key = "episodes-empty") {
                PodcastLine(Modifier.padding(top = 12.dp)) {
                    Text("No episodes yet.", Type.body, color = colors.soft)
                }
            }
        }
    }
}

private sealed interface PrimaryAction {
    data class Active(val episode: Listing, val playing: Boolean) : PrimaryAction
    data class Start(val verb: String, val episode: Listing) : PrimaryAction
}

private fun primaryEpisodeAction(
    podcastId: String,
    listed: List<Listing>,
    known: Collection<Listing>,
    now: NowPlaying?,
): PrimaryAction? {
    val active = now?.let { playing -> known.find { it.id == playing.book.id && it.parentId == podcastId } }
    if (active != null) return PrimaryAction.Active(active, now.playing)
    val inProgress = known
        .filter { it.parentId == podcastId && it.inProgress && !it.finished }
        .maxByOrNull { it.place?.updatedAt ?: 0L }
    if (inProgress != null) return PrimaryAction.Start("Continue", inProgress)
    val first = listed.firstOrNull { !it.finished } ?: listed.firstOrNull() ?: return null
    return PrimaryAction.Start("Play", first)
}

@Composable
private fun PodcastPrimaryButton(primary: PrimaryAction, actions: BookActions, modifier: Modifier) {
    val colors = LocalPageColors.current
    val episode = when (primary) {
        is PrimaryAction.Active -> primary.episode
        is PrimaryAction.Start -> primary.episode
    }
    if (actions.opening == episode.id) {
        Row(
            modifier.semantics { liveRegion = LiveRegionMode.Polite }.pill(colors.solid),
            Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
            Alignment.CenterVertically,
        ) {
            WorkingArc(colors.onSolid, size = 20.dp)
            Text("Getting ready", Type.button, color = colors.onSolid)
        }
        return
    }
    val (label, icon) = when (primary) {
        is PrimaryAction.Active -> (if (primary.playing) "Pause" else "Play") to (if (primary.playing) R.drawable.ic_pause else R.drawable.ic_play)
        is PrimaryAction.Start -> "${primary.verb}: ${primary.episode.title}" to R.drawable.ic_play
    }
    Row(
        modifier
            .pressable(label) {
                when (primary) {
                    is PrimaryAction.Active -> actions.playOrPause(primary.episode)
                    is PrimaryAction.Start -> actions.play(primary.episode) { plays -> if (plays) actions.showPlayer() }
                }
            }
            .pill(colors.solid)
            .padding(horizontal = 20.dp, vertical = 8.dp),
        Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        Icon(icon, colors.onSolid, 20.dp)
        Text(label, Type.button, color = colors.onSolid, maxLines = 1)
    }
}

@Composable
private fun PodcastHead(book: PageBook, about: String) = Column(
    Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 28.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
) {
    val colors = LocalPageColors.current
    val middle = Type.body.copy(textAlign = TextAlign.Center)
    val shape = RoundedCornerShape(22.dp)
    Box(Modifier.padding(top = 6.dp, bottom = 22.dp).shadow(18.dp, shape, ambientColor = Color(0x99140C20), spotColor = Color(0x99140C20))) {
        BookCover(book.id, 22.dp, Modifier.size(212.dp).semantics { contentDescription = "Cover of ${book.title}" }, px = LARGE_COVER)
    }
    Text(book.title, Type.page.copy(textAlign = TextAlign.Center), Modifier.semantics { heading() })
    if (about.isNotEmpty()) {
        Text(about, middle, Modifier.padding(top = 8.dp), colors.soft)
    }
}

@Composable
private fun EpisodeRow(
    episode: Listing,
    now: NowPlaying?,
    speed: Float,
    opening: Boolean,
    last: Boolean,
    onPlayOrPause: () -> Unit,
    onLongPress: () -> Unit,
    onDownload: () -> Unit,
    onPauseDownload: () -> Unit,
) {
    val colors = LocalPageColors.current
    val isLoaded = now?.book?.id == episode.id
    val isPlaying = isLoaded && now.playing
    val started = episode.inProgress && !episode.finished
    val metadata = remember(episode, speed) { episodeMeta(episode, speed) }
    val hairline = colors.hairline

    Row(
        Modifier
            .fillMaxWidth()
            .then(
                if (last) Modifier else Modifier.drawBehind {
                    drawLine(hairline, Offset(52.dp.toPx(), size.height), Offset(size.width, size.height), 1.dp.toPx())
                },
            )
            .padding(vertical = 12.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .weight(1f)
                .pressable(
                    label = "${if (isPlaying) "Pause" else "Play"} ${episode.title}",
                    pressedScale = 0.985f,
                    onLongClick = onLongPress,
                    onClick = onPlayOrPause,
                ),
            Arrangement.spacedBy(12.dp),
            Alignment.CenterVertically,
        ) {
            Box(
                Modifier
                    .size(40.dp)
                    .background(if (isLoaded) colors.accent else colors.fill, CircleShape),
                Alignment.Center,
            ) {
                if (opening) {
                    WorkingArc(if (isLoaded) colors.onSolid else colors.ink, size = 18.dp)
                } else {
                    Icon(
                        if (isPlaying) R.drawable.ic_pause else R.drawable.ic_play,
                        if (isLoaded) colors.onSolid else colors.ink,
                        16.dp,
                    )
                }
            }
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Text(
                    episode.title,
                    Type.rowTitle,
                    color = if (episode.finished) colors.soft else colors.ink,
                    maxLines = 2,
                )
                if (metadata.isNotEmpty()) {
                    Text(
                        metadata,
                        Type.caption.copy(fontFeatureSettings = "tnum"),
                        color = colors.soft,
                        maxLines = 1,
                    )
                }
                if (started) {
                    val done = (episode.positionMs.toFloat() / episode.lengthMs.coerceAtLeast(1L)).coerceIn(0f, 1f)
                    Box(Modifier.padding(top = 4.dp).fillMaxWidth(0.75f).height(3.dp).clip(CircleShape).background(colors.hairline)) {
                        Box(Modifier.fillMaxWidth(done).height(3.dp).background(colors.accent, CircleShape))
                    }
                }
            }
        }
        val canDownload = (episode.audible != null && (episode.book != null || episode.audible.downloadable)) || episode.absBook != null
        if (canDownload) {
            EpisodeDownloadButton(episode, onDownload, onPauseDownload, onLongPress)
        }
    }
}

@Composable
private fun EpisodeDownloadButton(
    episode: Listing,
    onDownload: () -> Unit,
    onPauseDownload: () -> Unit,
    onLongPress: () -> Unit,
) {
    val colors = LocalPageColors.current
    val download = episode.download.takeIf { episode.book == null }
    val absDownload = episode.absDownload.takeIf { episode.book == null }
    val coming = download is Download.Waiting || download is Download.Running ||
        absDownload is AbsDownload.Waiting || absDownload is AbsDownload.Running
    val here = episode.book != null || download is Download.Preparing || download is Download.Done || absDownload is AbsDownload.Done
    val paused = download is Download.Paused || absDownload is AbsDownload.Paused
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
    val modifier = when {
        here -> Modifier.pressable("Downloaded, options for ${episode.title}", onClick = onLongPress)
        coming -> Modifier.pressable("Pause download of ${episode.title}", onClick = onPauseDownload)
        paused -> Modifier.pressable("Resume download of ${episode.title}", onClick = onDownload)
        else -> Modifier.pressable("Download ${episode.title}", onClick = onDownload)
    }
    Box(modifier.size(40.dp), Alignment.Center) {
        if (fraction != null) {
            Canvas(Modifier.fillMaxSize().padding(5.dp)) {
                val stroke = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round)
                drawArc(colors.hairline, 0f, 360f, false, style = stroke)
                drawArc(colors.accent, -90f, 360f * fraction, false, style = stroke)
            }
        }
        Icon(
            when {
                here -> R.drawable.ic_tick
                coming -> R.drawable.ic_pause
                else -> R.drawable.ic_download
            },
            if (here) colors.accent else colors.soft,
            if (fraction != null) 15.dp else 19.dp,
        )
    }
}

@Composable
private fun PodcastLine(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    Column(modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 20.dp)) { content() }

private fun episodeMeta(episode: Listing, speed: Float): String {
    val date = formatEpisodeDate(episode)
    val downloadNote = listingDownloadNote(episode)
    val status = when {
        downloadNote != null -> downloadNote
        episode.finished -> "Finished"
        episode.inProgress -> timeLeft(episode.positionMs, episode.lengthMs, speed)
        episode.lengthMs > 0L -> spokenTime(episode.lengthMs)
        else -> null
    }
    return listOfNotNull(date, status).joinToString(" · ")
}

private val episodeDateFormatter = DateTimeFormatter.ofPattern("d MMM yyyy", Locale.ENGLISH)

private fun formatEpisodeDate(episode: Listing): String? {
    episode.releaseDate?.takeIf(String::isNotBlank)?.let { raw ->
        return try {
            LocalDate.parse(raw).format(episodeDateFormatter)
        } catch (_: DateTimeParseException) {
            raw
        }
    }
    val ms = episode.publishedAtMs
    if (ms > 0L) {
        return Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).toLocalDate().format(episodeDateFormatter)
    }
    return null
}
