package io.github.hkvk.unabridged.audible

import kotlinx.serialization.Serializable

internal const val SCHEME = "audible"

/**
 * What a player needs for a book. [uri] stays the same whether or not the book
 * is on the phone, and plays through [Audible.dataSources].
 */
data class Playable(val uri: String, val lengthMs: Long, val chapters: List<AudibleChapter>)

/** Chapters cover the whole book without gaps. */
@Serializable
data class AudibleChapter(val title: String, val startMs: Long, val lengthMs: Long)

internal fun uriOf(asin: String) = "$SCHEME:$asin"
