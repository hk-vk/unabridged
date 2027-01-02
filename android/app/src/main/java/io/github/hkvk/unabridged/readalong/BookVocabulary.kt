package io.github.hkvk.unabridged.readalong

import android.content.Context
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.engine.TimedWord
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.IdentityHashMap
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * Per-book proper-noun vocabulary for Read along:
 * - [NameEnrichment.Off]: disabled (empty list).
 * - [NameEnrichment.Device]: extracts rare names/places from title, author, narrator, and chapters.
 * - [NameEnrichment.Online]: also performs one small (~2 KB), cached background lookup via
 *   Wikipedia (locale-aware) / Open Library when local metadata is sparse, silently falling back
 *   to device metadata whenever offline.
 */
object BookVocabulary {
    private const val MAX_TERMS = 64
    private const val MAX_HTTP_BYTES = 128 * 1024
    private const val CONNECT_TIMEOUT_MS = 2_000
    private const val OVERALL_TIMEOUT_MS = 4_000L
    private const val FAILURE_COOLDOWN_MS = 10 * 60_000L

    private val WHITESPACE = Regex("\\s+")
    private val TITLE_SPLIT = Regex("[\\s\\p{P}—–…·“”‘’«»।॥]+")
    private val CHAPTER_NUM = Regex("^(chapter|part|book|section|track|disc)\\s+[\\divxlcdm]+$")
    private val json = Json { ignoreUnknownKeys = true }
    private val failedLookups = ConcurrentHashMap<String, Long>()

    @Serializable
    private data class CachedVocab(val terms: List<String> = emptyList())

    /** Clears cached online terms and failure cooldown for a book so explicit re-transcription refreshes them. */
    fun clearCache(context: Context, bookId: String, language: SpokenLanguage) {
        failedLookups.remove("$bookId:${language.code}")
        runCatching { cacheFile(context, bookId, language.code).delete() }
    }

    /**
     * Immediate, zero-network vocabulary from local book metadata plus any already-cached
     * online lookup. Never blocks Read along startup or cached playback.
     */
    suspend fun cachedTerms(
        context: Context,
        book: Book,
        language: SpokenLanguage,
        mode: NameEnrichment,
    ): List<String> {
        if (mode == NameEnrichment.Off) return emptyList()
        return withContext(Dispatchers.IO) {
            val chapters = book.chapters.map { it.title }
            val extra = if (mode == NameEnrichment.Online) {
                readCache(cacheFile(context, book.id, language.code)).orEmpty()
            } else {
                emptyList()
            }
            val base = extractLocalTerms(book.title, book.author, book.narrator, chapters, extra)
            withAudibleHint(base, book, language)
        }
    }

    /**
     * Runs a single bounded (<= 4 s overall) online lookup when [mode] is [NameEnrichment.Online],
     * not cached yet, and the book carries published metadata (never sending untagged private
     * local filenames to external APIs). Returns updated terms if new ones were fetched, or null.
     */
    suspend fun enrichOnlineIfNeeded(
        context: Context,
        book: Book,
        language: SpokenLanguage,
        mode: NameEnrichment,
    ): List<String>? {
        if (mode != NameEnrichment.Online) return null
        if (!allowOnlineLookup(book)) return null
        if (language.code.lowercase().substringBefore('-').substringBefore('_') in UNSPACED_LANGS) return null
        val cooldownKey = "${book.id}:${language.code}"
        val failedAt = failedLookups[cooldownKey]
        if (failedAt != null && System.currentTimeMillis() - failedAt < FAILURE_COOLDOWN_MS) return null
        return withContext(Dispatchers.IO) {
            val cache = cacheFile(context, book.id, language.code)
            if (readCache(cache) != null) return@withContext null
            val chapters = book.chapters.map { it.title }
            val local = extractLocalTerms(book.title, book.author, book.narrator, chapters)
            if (local.size >= 24 || book.title.isBlank()) return@withContext null
            val deadlineMs = System.currentTimeMillis() + OVERALL_TIMEOUT_MS
            val fetched = fetchOnlineTerms(book.title, book.author, language.code, deadlineMs)
            if (fetched != null) {
                writeCache(cache, fetched)
                withAudibleHint(extractLocalTerms(book.title, book.author, book.narrator, chapters, fetched), book, language)
            } else {
                failedLookups[cooldownKey] = System.currentTimeMillis()
                null
            }
        }
    }

    private fun withAudibleHint(terms: List<String>, book: Book, language: SpokenLanguage): List<String> {
        if (!book.id.startsWith("audible:") || language == SpokenLanguage.English) return terms
        if (terms.size >= MAX_TERMS || terms.any { it.equals("Audible", ignoreCase = true) }) return terms
        return terms + "Audible"
    }

    private fun allowOnlineLookup(book: Book): Boolean {
        if (book.title.isBlank()) return false
        val isCatalog = book.id.startsWith("audible:") || book.id.startsWith("abs:")
        return isCatalog || book.author.isNotBlank()
    }

    /** Extracts ranked proper nouns and standalone surnames from local + optional enriched metadata. */
    fun extractLocalTerms(
        title: String,
        author: String,
        narrator: String,
        chapters: List<String>,
        enrichedTerms: List<String> = emptyList(),
    ): List<String> {
        val out = ArrayList<String>(MAX_TERMS)
        val seen = HashSet<String>()

        fun push(raw: String) {
            val cleaned = cleanTerm(raw) ?: return
            val key = cleaned.lowercase()
            if (seen.add(key) && out.size < MAX_TERMS) {
                out += cleaned
            }
        }

        fun pushPerson(raw: String) {
            raw.split(',', ';', '&').forEach { part ->
                val trimmed = part.trim()
                if (trimmed.isNotEmpty()) {
                    push(trimmed)
                    val words = trimmed.split(WHITESPACE).filter { it.isNotEmpty() }
                    if (words.size >= 2) {
                        val last = words.last()
                        if (last.length >= 4 && !isCommonWord(last)) push(last)
                    }
                }
            }
        }

        pushPerson(author)
        pushPerson(narrator)
        cleanTitle(title)?.let { t ->
            if (!isBoilerplate(t)) push(t)
            extractCapitalizedSpans(t).forEach { span ->
                push(span)
                span.split(' ').forEach { w -> if (w.length >= 5 && !isCommonWord(w)) push(w) }
            }
        }
        for (term in enrichedTerms) {
            push(term)
            val words = term.split(' ').filter { it.isNotEmpty() }
            if (words.size == 2) {
                val last = words[1]
                if (last.length >= 5 && !isCommonWord(last)) push(last)
            }
        }
        for (chapter in chapters) {
            val stripped = stripChapterPrefix(chapter)
            if (stripped.length < 3 || isBoilerplate(stripped)) continue
            if (stripped.split(WHITESPACE).size <= 5) push(stripped)
            extractCapitalizedSpans(stripped).forEach(::push)
        }
        return out
    }

    /**
     * Stateful incremental phonetic aligner bound to a single `(terms, language)` pair.
     * Caches aligned [TimedLine]s by object identity so appending 30-second pieces in
     * whole-book mode stays O(new lines) instead of O(N²) over the whole book.
     */
    class Aligner internal constructor(
        private val oneWord: List<Candidate>,
        private val twoWord: List<Candidate>,
    ) {
        private val cache = IdentityHashMap<TimedLine, TimedLine>()
        val isNoOp: Boolean get() = oneWord.isEmpty() && twoWord.isEmpty()

        fun align(text: TimedText): TimedText {
            if (isNoOp || text.lines.isEmpty()) return text
            return text.mapLines { line -> cache.getOrPut(line) { alignLine(line, oneWord, twoWord) } }
        }
    }

    /** Creates an incremental [Aligner] for [terms] and [language]. */
    fun aligner(terms: List<String>, language: SpokenLanguage): Aligner {
        if (terms.isEmpty() || !language.code.equals("en", ignoreCase = true)) {
            return Aligner(emptyList(), emptyList())
        }
        val oneWord = ArrayList<Candidate>()
        val twoWord = ArrayList<Candidate>()
        for (term in terms) {
            val trimmed = term.trim()
            val words = trimmed.split(WHITESPACE).filter { it.isNotEmpty() }
            if (words.isEmpty() || !trimmed.any { it in 'A'..'Z' || it in 'a'..'z' }) continue
            val low = alphaOnly(trimmed)
            val pk = phoneticKey(trimmed)
            if (low.length < 5 || pk.length < 3) continue
            when (words.size) {
                1 -> if (!isCommonWord(trimmed)) oneWord += Candidate(trimmed, pk, low)
                2 -> if (words[0].lowercase() !in LEADING_GLUE && !words.all(::isCommonWord)) {
                    twoWord += Candidate(trimmed, pk, low)
                }
            }
        }
        return Aligner(oneWord, twoWord)
    }

    /**
     * Lightweight OOV-guarded phonetic spelling aligner for English.
     * Preserves every word timestamp and is a no-op for non-English languages
     * (Malayalam, Indic, CJK, Arabic, and accented European scripts).
     */
    fun align(text: TimedText, terms: List<String>, language: SpokenLanguage): TimedText =
        aligner(terms, language).align(text)

    internal data class Candidate(val term: String, val pk: String, val low: String)

    private fun alignLine(line: TimedLine, oneWord: List<Candidate>, twoWord: List<Candidate>): TimedLine {
        val src = line.words
        if (src.isEmpty()) return line
        var changed = false
        val out = ArrayList<TimedWord>(src.size)
        var i = 0
        while (i < src.size) {
            // 3-word -> 2-word merge (e.g. "Arun Dati Roy" -> "Arundhati Roy").
            // Never merge across internal punctuation.
            if (i + 2 < src.size && twoWord.isNotEmpty()) {
                val (lead, w0, w0Trail) = splitPunct(src[i].text)
                val (w1Lead, w1, w1Trail) = splitPunct(src[i + 1].text)
                val (w2Lead, w2Core, trail) = splitPunct(src[i + 2].text)
                val (w2, poss) = stripPossessive(w2Core)
                if (w0Trail.isEmpty() && w1Lead.isEmpty() && w1Trail.isEmpty() && w2Lead.isEmpty() &&
                    w0.isNotEmpty() && w1.isNotEmpty() && w2.isNotEmpty()
                ) {
                    val matched = bestTwoWord("$w0$w1 $w2", twoWord, 0.86f)
                    if (matched != null) {
                        val parts = matched.split(WHITESPACE)
                        out += TimedWord("$lead${parts[0]}", src[i].startMs, src[i + 1].endMs)
                        out += TimedWord("${parts[1]}$poss$trail", src[i + 2].startMs, src[i + 2].endMs)
                        changed = true
                        i += 3
                        continue
                    }
                }
            }
            // 2-word span (e.g. "Abraham Virgiz" -> "Abraham Verghese").
            if (i + 1 < src.size && twoWord.isNotEmpty()) {
                val (lead, w0, midTrail) = splitPunct(src[i].text)
                val (w1Lead, w1Core, trail) = splitPunct(src[i + 1].text)
                val (w1, poss) = stripPossessive(w1Core)
                if (midTrail.isEmpty() && w1Lead.isEmpty() && w0.isNotEmpty() && w1.isNotEmpty()) {
                    val matched = bestTwoWord("$w0 $w1", twoWord, 0.82f)
                    if (matched != null) {
                        val parts = matched.split(WHITESPACE)
                        out += src[i].copy(text = "$lead${parts[0]}")
                        out += src[i + 1].copy(text = "${parts[1]}$poss$trail")
                        changed = true
                        i += 2
                        continue
                    }
                }
            }
            // 1-word span (strictly OOV-guarded).
            val (lead, core, trail) = splitPunct(src[i].text)
            val (stem, possessive) = stripPossessive(core)
            if (stem.length >= 5 && !isCommonWord(stem) && oneWord.isNotEmpty()) {
                val matched = bestOneWord(stem, oneWord)
                if (matched != null) {
                    out += src[i].copy(text = "$lead$matched$possessive$trail")
                    changed = true
                    i += 1
                    continue
                }
            }
            out += src[i]
            i += 1
        }
        return if (changed) line.copy(words = out) else line
    }

    private fun bestTwoWord(span: String, candidates: List<Candidate>, threshold: Float): String? {
        val low = alphaOnly(span)
        val pk = phoneticKey(span)
        if (pk.length < 4) return null
        val spanHasCap = span.split(WHITESPACE).any { it.firstOrNull()?.isUpperCase() == true }
        var bestScore = 0f
        var best: String? = null
        for (c in candidates) {
            val termHasCap = c.term.split(WHITESPACE).any { it.firstOrNull()?.isUpperCase() == true }
            if (low == c.low) {
                return if (span != c.term && (spanHasCap || !termHasCap)) c.term else null
            }
            if (termHasCap && !spanHasCap) continue
            if (c.low.startsWith(low) && c.low.length >= low.length + 2) continue
            val minLen = minOf(low.length, c.low.length).toFloat()
            val maxLen = maxOf(low.length, c.low.length).toFloat()
            if (minLen / maxLen < 0.72f) continue
            val sc = 0.65f * editRatio(pk, c.pk) + 0.35f * editRatio(low, c.low)
            if (sc > bestScore) {
                bestScore = sc
                best = c.term
            }
        }
        return best.takeIf { bestScore >= threshold }
    }

    private fun bestOneWord(word: String, candidates: List<Candidate>): String? {
        val low = alphaOnly(word)
        val pk = phoneticKey(word)
        if (pk.length < 3) return null
        val capitalized = word.firstOrNull()?.isUpperCase() == true
        var bestScore = 0f
        var best: String? = null
        for (c in candidates) {
            if (low == c.low) {
                // Never force-capitalize everyday lowercase words (e.g. "grant", "shadow").
                return if (capitalized && word != c.term) c.term else null
            }
            if (c.low.startsWith(low) && c.low.length >= low.length + 2) continue
            val minLen = minOf(low.length, c.low.length).toFloat()
            val maxLen = maxOf(low.length, c.low.length).toFloat()
            if (minLen / maxLen < 0.72f) continue
            val skel = editRatio(pk, c.pk)
            val raw = editRatio(low, c.low)
            val sc = 0.65f * skel + 0.35f * raw
            val ok = if (skel >= 0.99f) {
                raw >= 0.60f || (capitalized && pk.length >= 4 && raw >= 0.24f)
            } else {
                capitalized && skel >= 0.80f && sc >= 0.84f
            }
            if (ok && sc > bestScore) {
                bestScore = sc
                best = c.term
            }
        }
        return best
    }

    private fun isLatinLanguage(code: String): Boolean = code.lowercase() in LATIN_LANGS

    private fun wikiSubdomain(langCode: String): String? {
        val lang = langCode.lowercase().substringBefore('-').substringBefore('_')
        if (lang == "yue") return "zh-yue"
        if (lang == "nb" || lang == "no") return "no"
        return lang.takeIf { it.length in 2..3 && it.all { ch -> ch in 'a'..'z' } }
    }

    private fun cacheFile(context: Context, bookId: String, langCode: String): File {
        val dir = File(context.filesDir, "readalong/vocab")
        val uuid = UUID.nameUUIDFromBytes(bookId.encodeToByteArray()).toString()
        val safeLang = wikiSubdomain(langCode) ?: "en"
        return File(dir, "$uuid-$safeLang.json")
    }

    private fun readCache(file: File): List<String>? = runCatching {
        if (!file.isFile) return null
        json.decodeFromString<CachedVocab>(file.readText()).terms
    }.getOrNull()

    private fun writeCache(file: File, terms: List<String>) {
        runCatching {
            file.parentFile?.mkdirs()
            file.writeText(json.encodeToString(CachedVocab.serializer(), CachedVocab(terms)))
        }
    }

    private suspend fun fetchOnlineTerms(title: String, author: String, langCode: String, deadlineMs: Long): List<String>? {
        val subdomain = wikiSubdomain(langCode) ?: return null
        val lang = langCode.lowercase().substringBefore('-').substringBefore('_')
        val direct = wikipediaExtract(subdomain, title, author, deadlineMs)?.let { termsFromArticle(it, lang) }
        if (!direct.isNullOrEmpty()) return direct
        if (lang != "en") {
            val viaEn = wikipediaViaEnglishLanglink(subdomain, title, author, deadlineMs)?.let { termsFromArticle(it, lang) }
            if (!viaEn.isNullOrEmpty()) return viaEn
        }
        return openLibraryTerms(title, author, deadlineMs)
    }

    private suspend fun httpGet(url: String, deadlineMs: Long): String? {
        currentCoroutineContext().ensureActive()
        val remaining = (deadlineMs - System.currentTimeMillis()).toInt()
        if (remaining <= 150) return null
        return try {
            val conn = (URL(url).openConnection() as HttpURLConnection).apply {
                connectTimeout = minOf(CONNECT_TIMEOUT_MS, remaining)
                readTimeout = remaining
                instanceFollowRedirects = false
                setRequestProperty("User-Agent", "Unabridged/1.0 (https://unabridged.cc)")
            }
            try {
                if (conn.responseCode !in 200..299) return null
                if (conn.contentLength > MAX_HTTP_BYTES) return null
                conn.inputStream.use { input ->
                    val out = ByteArrayOutputStream()
                    val buf = ByteArray(8192)
                    var total = 0
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_HTTP_BYTES) return null
                        out.write(buf, 0, n)
                    }
                    out.toString("UTF-8")
                }
            } finally {
                conn.disconnect()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Throwable) {
            null
        }
    }

    private suspend fun wikipediaExtract(subdomain: String, title: String, author: String, deadlineMs: Long): String? {
        val query = when {
            author.isNotBlank() -> "$title $author"
            subdomain == "en" -> "$title novel OR book"
            else -> title
        }
        val searchUrl = "https://$subdomain.wikipedia.org/w/api.php?action=query&list=search&srlimit=3&format=json&srsearch=${encode(query)}"
        val searchBody = httpGet(searchUrl, deadlineMs) ?: return null
        val pageTitle = firstMatchingWikiTitle(searchBody, title) ?: return null
        val extractUrl = "https://$subdomain.wikipedia.org/w/api.php?action=query&prop=extracts&redirects=1&explaintext=1&exchars=4500&format=json&titles=${encode(pageTitle)}"
        val extractBody = httpGet(extractUrl, deadlineMs) ?: return null
        return firstWikiExtract(extractBody)
    }

    private suspend fun wikipediaViaEnglishLanglink(targetSubdomain: String, title: String, author: String, deadlineMs: Long): String? {
        val query = if (author.isBlank()) title else "$title $author"
        val searchUrl = "https://en.wikipedia.org/w/api.php?action=query&list=search&srlimit=3&format=json&srsearch=${encode(query)}"
        val searchBody = httpGet(searchUrl, deadlineMs) ?: return null
        val enTitle = firstMatchingWikiTitle(searchBody, title) ?: return null
        val llUrl = "https://en.wikipedia.org/w/api.php?action=query&prop=langlinks&redirects=1&lllang=$targetSubdomain&format=json&titles=${encode(enTitle)}"
        val llBody = httpGet(llUrl, deadlineMs) ?: return null
        val targetTitle = runCatching {
            val pages = json.parseToJsonElement(llBody).jsonObject["query"]?.jsonObject?.get("pages")?.jsonObject ?: return null
            pages.values.firstOrNull()?.jsonObject?.get("langlinks")?.jsonArray?.firstOrNull()?.jsonObject?.get("*")?.jsonPrimitive?.content
        }.getOrNull() ?: return null
        val extractUrl = "https://$targetSubdomain.wikipedia.org/w/api.php?action=query&prop=extracts&redirects=1&explaintext=1&exchars=4500&format=json&titles=${encode(targetTitle)}"
        val extractBody = httpGet(extractUrl, deadlineMs) ?: return null
        return firstWikiExtract(extractBody)
    }

    internal fun titleMatchesHit(expectedTitle: String, candidate: String): Boolean {
        val expectedWords = expectedTitle.lowercase()
            .split(TITLE_SPLIT)
            .filter { it.length >= 3 && it !in TITLE_STOPWORDS }
        if (expectedWords.isEmpty()) return false
        val required = if (expectedWords.size >= 3) 2 else 1
        val low = candidate.lowercase()
        return expectedWords.count { low.contains(it) } >= required
    }

    private fun firstMatchingWikiTitle(body: String, expectedTitle: String): String? = runCatching {
        val hits = json.parseToJsonElement(body).jsonObject["query"]?.jsonObject?.get("search")?.jsonArray ?: return null
        for (hit in hits) {
            val candidate = hit.jsonObject["title"]?.jsonPrimitive?.content ?: continue
            if (titleMatchesHit(expectedTitle, candidate)) return candidate
        }
        null
    }.getOrNull()

    private fun firstWikiExtract(body: String): String? = runCatching {
        val pages = json.parseToJsonElement(body).jsonObject["query"]?.jsonObject?.get("pages")?.jsonObject ?: return null
        pages.values.firstOrNull()?.jsonObject?.get("extract")?.jsonPrimitive?.content?.takeIf { it.isNotBlank() }
    }.getOrNull()

    private suspend fun openLibraryTerms(title: String, author: String, deadlineMs: Long): List<String>? {
        val url = buildString {
            append("https://openlibrary.org/search.json?limit=1&fields=title,person,place&title=")
            append(encode(title))
            if (author.isNotBlank()) {
                append("&author=")
                append(encode(author))
            }
        }
        val body = httpGet(url, deadlineMs) ?: return null
        return runCatching {
            val doc = json.parseToJsonElement(body).jsonObject["docs"]?.jsonArray?.firstOrNull()?.jsonObject
                ?: return emptyList()
            val docTitle = doc["title"]?.jsonPrimitive?.content ?: return emptyList()
            if (!titleMatchesHit(title, docTitle)) return emptyList()
            val out = ArrayList<String>()
            val seen = HashSet<String>()
            for (field in listOf("person", "place")) {
                val arr = doc[field]?.jsonArray ?: continue
                for (el in arr) {
                    val raw = el.jsonPrimitive.content.substringBefore('(').trim()
                    if (raw.length in 3..40 && raw.split(WHITESPACE).size <= 4 && seen.add(raw.lowercase())) {
                        out += raw
                        if (out.size >= 36) return out
                    }
                }
            }
            out
        }.getOrNull()
    }

    internal fun termsFromArticle(extract: String, lang: String): List<String> {
        if (lang in UNSPACED_LANGS) return emptyList()
        if (!isLatinLanguage(lang)) {
            val seen = LinkedHashSet<String>()
            for (token in extract.split(WHITESPACE)) {
                val cleaned = token.trim { it in "\"'.,:;!?()-[]{}<>«»“”‘’—–…।" }
                if (cleaned.length >= 5 && cleaned.any { it.code > 127 }) {
                    seen += cleaned
                    if (seen.size >= 36) break
                }
            }
            return seen.toList()
        }
        val counts = LinkedHashMap<String, Int>()
        for (span in extractCapitalizedSpans(extract)) {
            val cleaned = cleanTerm(span) ?: continue
            if (cleaned.length < 4 || isCommonWord(cleaned) || isBoilerplate(cleaned)) continue
            counts[cleaned] = (counts[cleaned] ?: 0) + 1
        }
        return counts.entries
            .sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenByDescending { it.key.length })
            .take(36)
            .map { it.key }
    }

    private fun encode(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun cleanTitle(title: String): String? {
        val stripped = title.trim().substringBefore(" (").substringBefore(" [").trim()
        return stripped.takeIf { it.length >= 2 }
    }

    private fun cleanTerm(raw: String): String? {
        val trimmed = raw.trim().trim('"', '\'', '“', '”', '‘', '’', '.', ',', ':', ';', '!', '?', '-', '–', '—', '(', ')')
        if (trimmed.length < 2 || trimmed.length > 64) return null
        val collapsed = trimmed.replace(WHITESPACE, " ")
        if (collapsed.split(' ').size > 5) return null
        return collapsed.takeIf { it.any(Char::isLetter) }
    }

    private fun stripChapterPrefix(raw: String): String {
        val trimmed = raw.trim()
        val colon = trimmed.indexOf(':')
        if (colon in 1..20) {
            val left = trimmed.substring(0, colon).trim().lowercase()
            if (left.startsWith("chapter") || left.startsWith("part") || left.startsWith("book") || left.startsWith("section") || left.all { it.isDigit() || it in "ivxlcdm." }) {
                return trimmed.substring(colon + 1).trim()
            }
        }
        return trimmed
    }

    private fun isBoilerplate(s: String): Boolean {
        val low = s.trim().lowercase()
        if (low.isEmpty()) return true
        return low in BOILERPLATE || CHAPTER_NUM.matches(low)
    }

    private fun extractCapitalizedSpans(text: String): List<String> {
        val spans = ArrayList<String>()
        val cur = ArrayList<String>()
        var sentenceStart = true
        for (raw in text.split(WHITESPACE)) {
            val (lead, core, trail) = splitPunct(raw)
            val endsSentence = trail.any { it == '.' || it == '!' || it == '?' }
            val startsCap = core.firstOrNull()?.isUpperCase() == true
            val isAcronym = core.length >= 2 && core.all { it.isUpperCase() || it.isDigit() }
            val validCap = startsCap && !isAcronym && (!sentenceStart || cur.isNotEmpty() || !isCommonWord(core))
            if (validCap && lead.isEmpty()) {
                cur += core
            } else {
                if (cur.isNotEmpty()) {
                    spans += cur.joinToString(" ")
                    cur.clear()
                }
            }
            if (endsSentence || trail.any { it == ',' || it == ';' || it == ':' }) {
                if (cur.isNotEmpty()) {
                    spans += cur.joinToString(" ")
                    cur.clear()
                }
            }
            sentenceStart = endsSentence
        }
        if (cur.isNotEmpty()) spans += cur.joinToString(" ")
        return spans
    }

    private fun splitPunct(word: String): Triple<String, String, String> {
        val start = word.indexOfFirst { it.isLetterOrDigit() }
        if (start < 0) return Triple(word, "", "")
        val end = word.indexOfLast { it.isLetterOrDigit() }
        return Triple(word.substring(0, start), word.substring(start, end + 1), word.substring(end + 1))
    }

    private fun stripPossessive(word: String): Pair<String, String> = when {
        word.endsWith("'s") -> word.dropLast(2) to "'s"
        word.endsWith("’s") -> word.dropLast(2) to "’s"
        else -> word to ""
    }

    private fun alphaOnly(s: String): String = buildString(s.length) {
        for (ch in s) if (ch in 'A'..'Z' || ch in 'a'..'z') append(ch.lowercaseChar())
    }

    private fun phoneticKey(s: String): String {
        var norm = alphaOnly(s)
        for ((from, to) in DIGRAPHS) {
            if (norm.contains(from)) norm = norm.replace(from, to)
        }
        val dedup = StringBuilder(norm.length)
        var prev = '\u0000'
        for (ch in norm) {
            if (ch != prev) {
                dedup.append(ch)
                prev = ch
            }
        }
        val out = StringBuilder(dedup.length)
        for (idx in dedup.indices) {
            val ch = dedup[idx]
            if (idx == 0) {
                out.append(if (ch in VOWELS) 'a' else ch)
            } else if (ch !in VOWELS && ch != 'h') {
                out.append(ch)
            }
        }
        return out.toString()
    }

    private fun editRatio(a: String, b: String): Float {
        val maxLen = maxOf(a.length, b.length)
        if (maxLen == 0) return 1f
        var prev = IntArray(b.length + 1) { it }
        var curr = IntArray(b.length + 1)
        for (i in a.indices) {
            curr[0] = i + 1
            for (j in b.indices) {
                val cost = if (a[i] == b[j]) 0 else 1
                curr[j + 1] = minOf(prev[j + 1] + 1, curr[j] + 1, prev[j] + cost)
            }
            val tmp = prev
            prev = curr
            curr = tmp
        }
        return 1f - prev[b.length].toFloat() / maxLen.toFloat()
    }

    private fun isCommonWord(word: String): Boolean {
        val letters = word.filter(Char::isLetter)
        if (letters.isEmpty()) return true
        val allAscii = letters.all { it in 'A'..'Z' || it in 'a'..'z' }
        return if (allAscii) {
            val low = letters.lowercase()
            low.length < 4 || low in COMMON_WORDS
        } else {
            letters.length < 2
        }
    }

    private val VOWELS = setOf('a', 'e', 'i', 'o', 'u')
    private val LEADING_GLUE = setOf("the", "a", "an", "of", "in", "on", "to", "for", "from", "at", "by", "with")
    private val TITLE_STOPWORDS = setOf("the", "and", "for", "with", "from", "book", "novel", "volume")
    private val UNSPACED_LANGS = setOf("zh", "yue", "ja", "th", "km", "lo", "my")

    private val DIGRAPHS = listOf(
        "ph" to "f", "gh" to "g", "kh" to "k", "th" to "t", "dh" to "d", "bh" to "b",
        "ch" to "c", "sh" to "s", "zh" to "s", "ck" to "k", "qu" to "k", "x" to "ks",
        "v" to "w", "z" to "s", "c" to "k", "y" to "i", "ee" to "i", "oo" to "u", "aa" to "a",
    )

    private val LATIN_LANGS = setOf(
        "en", "es", "fr", "de", "it", "pt", "nl", "pl", "tr", "sv", "da", "no", "nb", "fi",
        "is", "af", "ca", "cs", "sk", "hu", "ro", "hr", "bs", "sl", "sq", "et", "lv",
        "lt", "id", "ms", "vi", "az",
    )

    private val BOILERPLATE = setOf(
        "opening credits", "closing credits", "end credits", "copyright", "dedication",
        "acknowledgments", "acknowledgements", "introduction", "prologue", "epilogue",
        "foreword", "preface", "afterword", "untitled", "unabridged", "audiobook",
        "title page", "table of contents", "about the author", "author's note",
        "new york times", "washington post", "wall street journal", "the guardian",
    )

    private val COMMON_WORDS = setOf(
        "the", "and", "for", "that", "with", "this", "from", "have", "they", "were", "been",
        "their", "there", "where", "when", "what", "which", "about", "into", "over", "after",
        "before", "under", "while", "other", "these", "those", "would", "could", "should",
        "being", "through", "between", "against", "during", "without", "within", "along",
        "across", "behind", "beyond", "around", "among", "until", "since", "never", "always",
        "every", "first", "second", "third", "great", "small", "large", "young", "little",
        "world", "water", "earth", "house", "place", "story", "novel", "books", "book",
        "author", "mother", "father", "sister", "brother", "daughter", "family", "woman",
        "women", "people", "person", "friend", "friends", "child", "children", "night",
        "morning", "evening", "winter", "summer", "spring", "autumn", "years", "months",
        "weeks", "hours", "today", "tomorrow", "yesterday", "again", "still", "might", "shall",
        "almost", "already", "enough", "really", "actually", "perhaps", "maybe", "though",
        "although", "because", "however", "therefore", "instead", "rather", "either", "neither",
        "nothing", "something", "anything", "everything", "someone", "anyone", "everyone",
        "nobody", "myself", "himself", "herself", "itself", "themselves", "ourselves", "yourself",
        "things", "thing", "times", "river", "ocean", "mountain", "valley", "forest", "garden",
        "street", "school", "church", "state", "country", "nation", "history", "future",
        "present", "machine", "system", "systems", "design", "management", "output", "reliable",
        "scalable", "applications", "foundations", "data", "power", "human", "truth", "light",
        "heart", "voice", "sound", "music", "dream", "dreams", "death", "blood", "stone",
        "glass", "paper", "money", "black", "white", "green", "brown", "golden", "silver",
        "south", "north", "east", "west", "india", "america", "london", "english", "american",
        "british", "french", "german", "spanish", "covenant", "infinity", "chapter", "part",
        "series", "edition", "original", "presents", "narrated", "audible", "cotton",
        "january", "february", "march", "april", "june", "july", "august", "september",
        "october", "november", "december", "monday", "tuesday", "wednesday", "thursday",
        "friday", "saturday", "sunday", "britain", "quarter", "pottery", "patter", "portray",
        "preamble", "killer", "collar", "drain", "grant", "chase", "hunter", "frost", "shadow",
        "crown", "grace", "price", "miles", "storm", "steel", "woods", "field", "raven",
        "angel", "cross", "royal", "noble", "carter", "porter", "potter", "baker", "miller",
        "taylor", "walker", "turner", "cooper", "parker", "foster", "palmer", "spencer",
        "barton", "keller", "dorian",
    )
}
