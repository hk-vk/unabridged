package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.audible.Series

const val STANDALONE_SECTION = "Standalone"

enum class Sort(val label: String) {
    Added("Recently added"),
    Listened("Recently listened"),
    Title("Title"),
    Author("Author"),
    Series("Series"),
    Length("Longest first");

    /** Puts [books], given newest first, in this order. */
    fun arrange(books: List<Listing>): List<Listing> = when (this) {
        Added -> books
        Listened -> books.sortedByDescending { it.place?.updatedAt ?: Long.MIN_VALUE }
        Title -> books.sortedBy { titleKey(it.title) }
        Author -> books.sortedWith(compareBy({ surname(it.author).isEmpty() }, { surname(it.author) }, { it.author.lowercase() }, { titleKey(it.title) }))
        Series -> books.sortedWith(seriesComparator)
        Length -> books.sortedByDescending { it.lengthMs }
    }
}

enum class Filter(val label: String) {
    All("All books"),
    InProgress("In progress"),
    Finished("Finished"),
    NotStarted("Not started"),
    Downloaded("Downloaded"),
    OnThisPhone("On this phone"),
    YourFiles("Your files"),
    Podcasts("Podcasts");

    fun keeps(book: Listing): Boolean = when (this) {
        All -> true
        InProgress -> book.inProgress
        Finished -> book.finished
        NotStarted -> !book.inProgress && !book.finished
        Downloaded -> book.isDownloaded
        OnThisPhone -> book.onPhone
        YourFiles -> book.source == BookSource.Local
        Podcasts -> book.audible?.podcast == true || book.absBook?.podcast == true
    }
}

/** A visual group of books in the library, with an optional heading (used for Series view). */
data class LibrarySection(val title: String?, val books: List<Listing>)

/** How the library shows its books. */
data class LibraryView(val sort: Sort = Sort.Added, val filter: Filter = Filter.All, val asList: Boolean = false) {
    fun of(books: List<Listing>): List<Listing> = sort.arrange(books.filter(filter::keeps))

    /** Groups books by series when [sort] is [Sort.Series], or returns a single unheaded section otherwise. */
    fun sections(books: List<Listing>): List<LibrarySection> {
        val kept = books.filter(filter::keeps)
        if (kept.isEmpty()) return emptyList()
        if (sort != Sort.Series) return listOf(LibrarySection(null, sort.arrange(kept)))

        val (inSeries, standalone) = kept.partition { primarySeries(it) != null }
        if (inSeries.isEmpty()) {
            return listOf(LibrarySection(null, standalone.sortedBy { titleKey(it.title) }))
        }
        val grouped = LinkedHashMap<String, MutableList<Listing>>()
        val displayTitle = HashMap<String, String>()
        for (book in inSeries) {
            val title = primarySeries(book)!!.title.trim()
            val key = title.lowercase()
            displayTitle.putIfAbsent(key, title)
            grouped.getOrPut(key) { ArrayList() }.add(book)
        }
        val result = grouped.entries
            .sortedBy { titleKey(displayTitle.getValue(it.key)) }
            .map { (key, list) ->
                LibrarySection(
                    title = displayTitle.getValue(key),
                    books = list.sortedWith(withinSeriesComparator),
                )
            }
            .toMutableList()
        if (standalone.isNotEmpty()) {
            result.add(LibrarySection(STANDALONE_SECTION, standalone.sortedBy { titleKey(it.title) }))
        }
        return result
    }
}

/** The book's first series with a non-blank title, if any. */
fun primarySeries(book: Listing): Series? = book.series.firstOrNull { it.title.isNotBlank() }

private val SERIES_NUMBER = Regex("""\d+(?:\.\d+)?""")

/** Parses a series sequence like `"1"`, `"2.5"`, or `"Book 3"` for numeric ordering. */
internal fun seriesNumber(number: String?): Double? =
    number?.let { SERIES_NUMBER.find(it)?.value?.toDoubleOrNull() }

private val withinSeriesComparator = compareBy<Listing>(
    { seriesNumber(primarySeries(it)?.number) == null },
    { seriesNumber(primarySeries(it)?.number) ?: Double.MAX_VALUE },
    { primarySeries(it)?.number?.trim()?.lowercase().orEmpty() },
    { titleKey(it.title) },
)

private val seriesComparator = compareBy<Listing>(
    { primarySeries(it) == null },
    { primarySeries(it)?.title?.trim()?.let(::titleKey).orEmpty() },
).then(withinSeriesComparator)

/** A title as a bookshop files it: "The Martian" under M. */
private fun titleKey(title: String): String {
    val name = title.lowercase()
    val article = listOf("the ", "a ", "an ").find(name::startsWith) ?: return name
    return name.removePrefix(article)
}

/** Of the first author, when there are several. */
private fun surname(author: String): String = author.substringBefore(",").trim().substringAfterLast(" ").lowercase()
