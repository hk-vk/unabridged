package io.github.hkvk.unabridged.feedback

import io.github.hkvk.unabridged.book.JsonFile
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/** The most the website answers about at once. The newest matter most. */
private const val CHECK_AT_MOST = 20

/** Something the listener sent. */
@Serializable
data class Sent(val atMs: Long, val text: String)

/** One message as the conversation shows it. */
data class Line(val fromDeveloper: Boolean, val atMs: Long, val text: String)

enum class Standing { Sent, Replied, Done }

@Serializable
data class Conversation(
    val code: String,
    val sent: List<Sent>,
    val answers: List<Answer> = emptyList(),
    /** The developer closed it. */
    val done: Boolean = false,
    /** The website no longer knows it, so nothing more can be sent. */
    val gone: Boolean = false,
    /** The newest answer the listener has opened. */
    val seen: Long = 0,
) {
    private val newestAnswer: Long get() = answers.maxOfOrNull { it.id } ?: 0
    val unread: Boolean get() = newestAnswer > seen

    /** Oldest first. What started it always comes first, even when this phone's clock is ahead. */
    val lines: List<Line>
        get() {
            val mine = sent.map { Line(false, it.atMs, it.text) }
            val theirs = answers.map { Line(true, it.atMs, it.text) }
            return mine.take(1) + (mine.drop(1) + theirs).sortedBy { it.atMs }
        }

    val standing: Standing
        get() = when {
            done -> Standing.Done
            lines.lastOrNull()?.fromDeveloper == true -> Standing.Replied
            else -> Standing.Sent
        }

    fun opened() = copy(seen = newestAnswer)
}

/** Feedback sent from this phone and what the developer answered, newest first. Kept on this phone only. */
class Conversations(
    private val file: JsonFile<List<Conversation>>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
    private val site: FeedbackSite = Website,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val _all = MutableStateFlow(file.read().orEmpty())
    val all: StateFlow<List<Conversation>> = _all.asStateFlow()

    /** Counts what the listener sent, so a check that began before is dropped. */
    private var sends = 0
    private var checkedAt: Long? = null

    /** Carries on when the page it was sent from closes, so the conversation is never lost. Gives whether answers can reach this phone. */
    suspend fun send(feedback: Feedback): Outcome<Boolean> = scope.async {
        feedback.problem?.let { return@async Outcome.Failed(it) }
        when (val outcome = site.send(feedback)) {
            is Outcome.Failed -> outcome
            is Outcome.Done -> {
                val code = outcome.value?.takeIf { it.isNotBlank() }
                if (code != null) {
                    sends++
                    change { listOf(Conversation(code, listOf(Sent(now(), feedback.message)))) + it }
                }
                Outcome.Done(code != null)
            }
        }
    }.await()

    /** Adds to a conversation, which also reopens it. Null once sent, or what went wrong, in words for the listener. */
    suspend fun writeBack(code: String, message: String): String? = scope.async {
        Feedback(message, "", emptyMap()).problem?.let { return@async it }
        when (val outcome = site.writeBack(code, message)) {
            is Outcome.Failed -> outcome.problem
            is Outcome.Done -> {
                sends++
                changeOne(code) { it.copy(sent = it.sent + Sent(outcome.value, message.trim()), done = false) }
                null
            }
        }
    }.await()

    fun open(code: String) {
        if (_all.value.any { it.code == code && it.unread }) changeOne(code, Conversation::opened)
    }

    /** Looks for answers, unless that was done less than [every] ago. Without a connection, what is known stays. */
    fun check(every: Duration = 5.minutes) {
        val last = checkedAt
        if (_all.value.isEmpty() || last != null && now() - last in 0..<every.inWholeMilliseconds) return
        val codes = _all.value.filterNot { it.gone }.take(CHECK_AT_MOST).map { it.code }
        if (codes.isEmpty()) return
        checkedAt = now()
        val began = sends
        scope.launch {
            val outcome = site.check(codes)
            val found = (outcome as? Outcome.Done)?.value
            if (found == null) {
                if (began == sends) checkedAt = null
                return@launch
            }
            // Something was sent meanwhile, so this may already be old.
            if (began != sends) checkedAt = null else take(found)
        }
    }

    private fun take(found: List<Found>) {
        val byCode = found.associateBy { it.code }
        val next = _all.value.map { one ->
            val news = byCode[one.code]
            when (news?.status) {
                "unknown" -> one.copy(gone = true)
                "sent", "replied", "done" -> one.copy(answers = news.answers, done = news.status == "done", gone = false)
                // Can't be told right now.
                else -> one
            }
        }
        if (next != _all.value) change { next }
    }

    private fun changeOne(code: String, edit: (Conversation) -> Conversation) = change { all -> all.map { if (it.code == code) edit(it) else it } }

    private fun change(edit: (List<Conversation>) -> List<Conversation>) {
        _all.update(edit)
        scope.launch(disk) { file.write(_all.value) }
    }

    companion object {
        val serializer = ListSerializer(Conversation.serializer())
    }
}
