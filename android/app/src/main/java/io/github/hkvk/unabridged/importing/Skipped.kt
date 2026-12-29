package io.github.hkvk.unabridged.importing

/** Why a file wasn't added. [one] and [several] say so and what to do about it, with the name or number of files in place of %s. */
enum class Skip(private val one: String, private val several: String, vararg val types: String) {
    Damaged("Couldn’t read %s. It may be damaged or locked to another app.", "Couldn’t read %s. They may be damaged or locked to another app."),
    Protected("%s is copy-protected and only plays in the app it came from.", "%s are copy-protected and only play in the app they came from.", "m4p"),
    Unsupported(
        "Unabridged can’t play %s. Convert it to MP3 or M4B, then add it.", "Unabridged can’t play %s. Convert them to MP3 or M4B, then add them.",
        "wma", "ape",
    ),
    Archive(
        "%s is compressed. Extract it first, then add the folder it makes.", "%s are compressed. Extract them first, then add the folders they make.",
        "zip", "rar", "7z", "tar", "gz",
    ),
    Audible(
        "%s is a copy-protected Audible file. Your Audible books are already in your library when you sign in.",
        "%s are copy-protected Audible files. Your Audible books are already in your library when you sign in.",
        "aax", "aaxc", "aa",
    ),
    OverDrive(
        "%s only tells OverDrive what to download. Download the book in Libby, then add its folder.",
        "%s only tell OverDrive what to download. Download the books in Libby, then add their folders.",
        "odm",
    ),
    Ebook("%s is an ebook, not audio.", "%s are ebooks, not audio.", "epub", "pdf", "mobi", "azw", "azw3");

    /** Worth saying even when other files were added, as these may be the rest of the book. A stray ebook beside the audio isn't. */
    val alwaysSaid: Boolean get() = this != Audible && this != OverDrive && this != Ebook

    fun inWords(names: List<String>): String = if (names.size == 1) one.format(names.single()) else several.format("${names.size} files")

    companion object {
        /** Goes by the name alone. Null for a file that may well play. */
        fun of(name: String): Skip? = name.substringAfterLast('.', "").lowercase().let { type -> entries.find { type in it.types } }
    }
}

/** What to tell of files that weren't added, a line for each reason, or null when there is nothing to tell. */
fun skippedInWords(skipped: List<Pair<String, Skip>>, anyAdded: Boolean): String? =
    skipped.filter { (_, why) -> !anyAdded || why.alwaysSaid }.groupBy({ it.second }, { it.first }).toSortedMap()
        .map { (why, names) -> why.inWords(names) }.joinToString("\n").ifEmpty { null }
