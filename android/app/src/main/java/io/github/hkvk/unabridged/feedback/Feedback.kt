package io.github.hkvk.unabridged.feedback

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.time.Instant
import java.time.OffsetDateTime
import java.time.format.DateTimeParseException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject

/** The website files what arrives here in a private place, as it does for the desktop app. No account is needed. */
private const val FEEDBACK = "https://unabridged.cc/api/feedback"
private const val LONGEST_MESSAGE = 5_000
private const val LONGEST_EMAIL = 254
private const val TIMEOUT_MS = 20_000

/** The website's rule: printable letters only, one @, a dot after it, and nothing that could format or link. */
private val email = Regex("""[!-~&&[^@<>()\[\]`*_~|\\]]+@[!-~&&[^@<>()\[\]`*_~|\\]]+\.[!-~&&[^@<>()\[\]`*_~|\\.]]+""")

/** What the form holds. [details] are the facts shown beside it, by the names the website knows. */
class Feedback(message: String, replyTo: String, private val details: Map<String, String>) {
    val message = message.trim()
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

/** What came of asking the website for something. */
sealed interface Outcome<out T> {
    data class Done<T>(val value: T) : Outcome<T>

    /** What went wrong, in words for the listener. */
    data class Failed(val problem: String) : Outcome<Nothing>
}

/** What the developer wrote. [at] is a date in the website's words. */
@Serializable
data class Answer(val id: Long, val at: String, val text: String) {
    val atMs: Long get() = momentOf(at) ?: 0
}

/** Where the website says a conversation stands. */
@Serializable
data class Found(val code: String, val status: String, val answers: List<Answer> = emptyList())

/** The website's side of feedback. Each conversation has a random code, the only way back to it. */
interface FeedbackSite {
    /** Gives the code of the conversation it starts, or null from a website too old to have them. */
    suspend fun send(feedback: Feedback): Outcome<String?>

    /** Gives when it was sent, by the website's clock. */
    suspend fun writeBack(code: String, message: String): Outcome<Long>

    suspend fun check(codes: List<String>): Outcome<List<Found>>
}

object Website : FeedbackSite {
    private val json = Json { ignoreUnknownKeys = true }

    @Serializable
    private data class Taken(val code: String? = null, val at: String? = null)

    @Serializable
    private data class Checked(val threads: List<Found>)

    // Once it was taken, an answer that can't be read is no reason to send it again.
    override suspend fun send(feedback: Feedback) = post("", feedback.json()) { taken(it)?.code?.takeIf { c -> c.isNotBlank() } }

    override suspend fun writeBack(code: String, message: String) = post(
        "/reply",
        buildJsonObject {
            put("code", code)
            put("message", message.trim())
        }.toString(),
    ) { taken(it)?.at?.let(::momentOf) ?: System.currentTimeMillis() }

    override suspend fun check(codes: List<String>): Outcome<List<Found>> = try {
        val asked = buildJsonObject { putJsonArray("codes") { codes.forEach { add(it) } } }
        post("/check", asked.toString(), HttpURLConnection.HTTP_OK) { json.decodeFromString(Checked.serializer(), it).threads }
    } catch (_: SerializationException) {
        Outcome.Failed(TRY_LATER)
    }

    private fun taken(answer: String): Taken? = try {
        json.decodeFromString(Taken.serializer(), answer)
    } catch (_: SerializationException) {
        null
    }

    private suspend fun <T> post(path: String, body: String, expected: Int = HttpURLConnection.HTTP_CREATED, read: (String) -> T): Outcome<T> =
        withContext(Dispatchers.IO) {
            try {
                val connection = URL(FEEDBACK + path).openConnection() as HttpURLConnection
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
                    connection.outputStream.use { it.write(body.toByteArray()) }
                    val status = connection.responseCode
                    if (status != expected) return@withContext Outcome.Failed(refusal(status))
                    val answer = try {
                        connection.inputStream.bufferedReader().use { it.readText() }
                    } catch (_: IOException) {
                        ""
                    }
                    Outcome.Done(read(answer))
                } finally {
                    connection.disconnect()
                }
            } catch (_: IOException) {
                Outcome.Failed("Couldn’t reach the Unabridged website. Check your connection and try again.")
            }
        }
}

private fun momentOf(date: String): Long? = try {
    OffsetDateTime.parse(date).toInstant().toEpochMilli()
} catch (_: DateTimeParseException) {
    try {
        Instant.parse(date).toEpochMilli()
    } catch (_: DateTimeParseException) {
        null
    }
}

private const val TRY_LATER = "Feedback couldn’t be sent just now. Please try again later."

/** Why the website turned something away. The words are the app's own, never the website's. */
internal fun refusal(status: Int): String = when (status) {
    404 -> "This conversation is no longer available."
    413 -> TOO_LONG
    400, 415 -> "The website didn’t accept this message. Check the email, or try again later."
    429 -> "A lot of feedback has come in. Please try again later."
    503 -> "Feedback is turned off or busy right now. Please try again later."
    else -> TRY_LATER
}
