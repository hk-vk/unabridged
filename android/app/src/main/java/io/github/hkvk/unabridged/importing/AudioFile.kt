package io.github.hkvk.unabridged.importing

/** An audio file and what its tags say. */
class AudioFile(
    val uri: String,
    val name: String,
    val size: Long,
    /** The folder it came from, or an empty string when it was picked by itself. */
    val folder: String,
    val title: String,
    val album: String,
    val author: String,
    val narrator: String,
    val disc: Int,
    val track: Int,
    val lengthMs: Long,
    val marks: List<ChapterMark>,
    val artwork: ByteArray?,
) {
    val stem: String get() = name.substringBeforeLast('.')
}
