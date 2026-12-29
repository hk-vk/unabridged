package io.github.hkvk.unabridged.book

enum class Sort(val label: String) {
    Added("Recently added"),
    Listened("Recently listened"),
    Title("Title"),
    Author("Author"),
    Length("Longest first");

    /** Puts [books], given newest first, in this order. */
    fun arrange(books: List<Listing>): List<Listing> = when (this) {
        Added -> books
        Listened -> books.sortedByDescending { it.place?.updatedAt ?: Long.MIN_VALUE }
        Title -> books.sortedBy { titleKey(it.title) }
        Author -> books.sortedWith(compareBy({ surname(it.author).isEmpty() }, { surname(it.author) }, { it.author.lowercase() }, { titleKey(it.title) }))
        Length -> books.sortedByDescending { it.lengthMs }
    }
}

enum class Filter(val label: String) {
    All("All books"),
    InProgress("In progress"),
    Finished("Finished"),
    NotStarted("Not started"),
    OnThisPhone("On this phone"),
    YourFiles("Your files"),
    Podcasts("Podcasts");

    fun keeps(book: Listing): Boolean = when (this) {
        All -> true
        InProgress -> book.inProgress
        Finished -> book.finished
        NotStarted -> !book.inProgress && !book.finished
        OnThisPhone -> book.book != null
        YourFiles -> book.source == BookSource.Local
        Podcasts -> book.audible?.podcast == true || book.absBook?.podcast == true
    }
}

/** How the library shows its books. */
data class LibraryView(val sort: Sort = Sort.Added, val filter: Filter = Filter.All, val asList: Boolean = false) {
    fun of(books: List<Listing>): List<Listing> = sort.arrange(books.filter(filter::keeps))
}

/** A title as a bookshop files it: "The Martian" under M. */
private fun titleKey(title: String): String {
    val name = title.lowercase()
    val article = listOf("the ", "a ", "an ").find(name::startsWith) ?: return name
    return name.removePrefix(article)
}

/** Of the first author, when there are several. */
private fun surname(author: String): String = author.substringBefore(",").trim().substringAfterLast(" ").lowercase()
