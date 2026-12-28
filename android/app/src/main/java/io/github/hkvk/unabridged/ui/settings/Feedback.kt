package io.github.hkvk.unabridged.ui.settings

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

/** The website files what arrives here in a private place, as it does for the desktop app. No account is needed. */
private const val FEEDBACK = "https://unabridged.hari.works/api/feedback"
private const val LONGEST_MESSAGE = 5_000
private const val LONGEST_EMAIL = 254
private const val TIMEOUT_MS = 20_000

/** The website's rule: printable letters only, one @, a dot after it, and nothing that could format or link. */
private val email = Regex("""[!-~&&[^@<>()\[\]`*_~|\\]]+@[!-~&&[^@<>()\[\]`*_~|\\]]+\.[!-~&&[^@<>()\[\]`*_~|\\.]]+""")

/** What the form holds. [details] are the facts shown beside it, by the names the website knows. */
class Feedback(message: String, replyTo: String, private val details: Map<String, String>) {
    private val message = message.trim()
    private val replyTo = replyTo.trim()

    /** What keeps it from being sent, in words for the listener. */
    val problem: String?
        get() = when {
            message.isEmpty() -> "Write a message first."
            message.codePointCount(0, message.length) > LONGEST_MESSAGE -> TOO_LONG
            replyTo.isNotEmpty() && (replyTo.length > LONGEST_EMAIL || !email.matches(replyTo)) ->
                "That email doesn’t look right. Check it, or leave it empty."
            else -> null
        }

    /** Only what the form shows. */
    fun json(): String = buildJsonObject {
        put("message", message)
        put("email", if (replyTo.isEmpty()) JsonNull else JsonPrimitive(replyTo))
        putJsonObject("details") { details.forEach { (name, value) -> put(name, value) } }
    }.toString()
}

private const val TOO_LONG = "That’s longer than the 5,000 characters a message can be."

/** Null once it was sent, or what went wrong, in words for the listener. */
suspend fun send(feedback: Feedback): String? = feedback.problem ?: withContext(Dispatchers.IO) {
    try {
        val connection = URL(FEEDBACK).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            // The message goes to the website's address and nowhere it points to.
            connection.instanceFollowRedirects = false
            // Android would name the phone here, even with the details left out.
            connection.setRequestProperty("User-Agent", "Unabridged")
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setRequestProperty("X-Unabridged-Client", "app")
            connection.doOutput = true
            connection.outputStream.use { it.write(feedback.json().toByteArray()) }
            refusal(connection.responseCode)
        } finally {
            connection.disconnect()
        }
    } catch (_: IOException) {
        "Couldn’t reach the Unabridged website. Check your connection and try again."
    }
}

/** Null when the website took it. The words are the app's own, never the website's. */
internal fun refusal(status: Int): String? = when (status) {
    HttpURLConnection.HTTP_CREATED -> null
    413 -> TOO_LONG
    400, 415 -> "The website didn’t accept this message. Check the email, or try again later."
    429 -> "A lot of feedback has come in. Please try again later."
    503 -> "Feedback is turned off or busy right now. Please try again later."
    else -> "Feedback couldn’t be sent just now. Please try again later."
}
