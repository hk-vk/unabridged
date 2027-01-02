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
    NotStarted("Not started"),
    InProgress("In progress"),
    Unfinished("Unfinished"),
    Finished("Finished"),
    Downloaded("Downloaded"),
    OnThisPhone("On this phone"),
    NotDownloaded("Not downloaded"),
    YourFiles("Your files"),
    Podcasts("Podcasts"),
    Hidden("Hidden");

    fun keeps(book: Listing): Boolean = when (this) {
        All -> true
        InProgress -> book.inProgress
        Finished -> book.finished
        NotStarted -> !book.inProgress && !book.finished
        Unfinished -> !book.finished
        Downloaded -> book.isDownloaded
        NotDownloaded -> book.source != BookSource.Local && !book.onPhone
        OnThisPhone -> book.onPhone
        YourFiles -> book.source == BookSource.Local
        Podcasts -> book.audible?.podcast == true || book.absBook?.podcast == true
        // Picks which books there are to keep, in [LibraryView.from].
        Hidden -> true
    }

    /** Whether [other] belongs to the same mutually exclusive filter group as this filter. */
    internal fun conflictsWith(other: Filter): Boolean = when (this) {
        All -> other != All
        NotStarted, InProgress, Unfinished, Finished ->
            other == NotStarted || other == InProgress || other == Unfinished || other == Finished
        Downloaded, OnThisPhone, NotDownloaded, YourFiles ->
            other == Downloaded || other == OnThisPhone || other == NotDownloaded || other == YourFiles
        Podcasts, Hidden -> false
    }
}

/** The filters that were on, from their [names] as saved, or the [single] one a version before those saved. */
fun savedFilters(names: String?, single: String?): Set<Filter> =
    (names?.split(",") ?: listOfNotNull(single))
        .mapNotNull { name -> Filter.entries.find { it.name == name } }
        .filter { it != Filter.All }
        .toSet()

/** A visual group of books in the library, with an optional heading (used for Series view). [isSeries] tells a series called "Standalone" from the books in none. */
data class LibrarySection(val title: String?, val books: List<Listing>, val isSeries: Boolean = false)

/** How the library shows its books. Multiple orthogonal [filters] can be combined (AND). */
data class LibraryView(
    val sort: Sort = Sort.Added,
    val filters: Set<Filter> = emptySet(),
    val asList: Boolean = false,
) {
    constructor(sort: Sort = Sort.Added, filter: Filter, asList: Boolean = false) :
        this(sort, if (filter == Filter.All) emptySet() else setOf(filter), asList)

    /** Active filters (excluding [Filter.All]), in display order. */
    val activeFilters: List<Filter>
        get() = Filter.entries.filter { it != Filter.All && it in filters }

    val isFiltered: Boolean get() = activeFilters.isNotEmpty()

    /** Toggles [filter]: clears it if active, or enables it while swapping out any conflicting filter. */
    fun toggle(filter: Filter): LibraryView {
        if (filter == Filter.All) return copy(filters = emptySet())
        if (filter in filters) return copy(filters = filters - filter)
        val kept = filters.filterNot { it == Filter.All || filter.conflictsWith(it) }.toSet()
        return copy(filters = kept + filter)
    }

    fun without(filter: Filter): LibraryView = copy(filters = filters - filter)

    fun clearFilters(): LibraryView = copy(filters = emptySet())

    /** The books to choose from: the hidden ones while those are asked for, or the rest. */
    fun from(shelf: Shelf): List<Listing> = if (Filter.Hidden in filters) shelf.hidden else shelf.shown

    fun keeps(book: Listing): Boolean = activeFilters.all { it.keeps(book) }

    fun of(books: List<Listing>): List<Listing> = sort.arrange(books.filter(::keeps))

    /** Groups books by series when [sort] is [Sort.Series], or returns a single unheaded section otherwise. */
    fun sections(books: List<Listing>): List<LibrarySection> {
        val kept = books.filter(::keeps)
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
                    isSeries = true,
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
