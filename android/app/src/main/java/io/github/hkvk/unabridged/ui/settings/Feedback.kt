package io.github.hkvk.unabridged.ui.settings

import java.net.URLEncoder

private const val NEW_ISSUE = "https://github.com/hk-vk/unabridged/issues/new"
private const val LONGEST_TITLE = 70

/** GitHub refuses addresses much longer than this. */
private const val LONGEST_ADDRESS = 7_500

/** Where a browser opens [message] ready to be read over and sent. Nothing is sent until the listener does it there. */
fun feedbackAddress(message: String, details: List<String>): String {
    val text = message.trim()
    val firstLine = text.lineSequence().first()
    val title = if (firstLine.length <= LONGEST_TITLE) firstLine else firstLine.take(LONGEST_TITLE).substringBeforeLast(" ") + "…"
    val body = if (details.isEmpty()) text else text + "\n\n" + details.joinToString(" · ")
    return "$NEW_ISSUE?title=${encoded(title)}&body=${encoded(body)}"
}

/** What keeps [message] from being opened, in words for the listener. */
fun feedbackProblem(message: String, details: List<String>): String? = when {
    message.isBlank() -> "Write a message first."
    feedbackAddress(message, details).length > LONGEST_ADDRESS -> "That’s too long for the browser to open. Make it a little shorter."
    else -> null
}

private fun encoded(text: String) = URLEncoder.encode(text, "UTF-8").replace("+", "%20")
