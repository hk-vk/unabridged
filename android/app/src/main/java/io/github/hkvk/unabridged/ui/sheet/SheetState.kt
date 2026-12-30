package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlinx.coroutines.CoroutineScope

enum class Sheet { Reading, Language, Chapters, Speed, Sleep, More, AddBooks, LiveUpdatesOff, Book, Place, View, Bookmarks, BookmarksOf, AllBookmarks, Finished, Question, Quality, Support, Discord, Update, Source }

/** Whether a release leaves the sheet closed: it was past the middle, or heading there. */
fun sheetCloses(open: Float, downPxPerSecond: Float, heightPx: Float): Boolean =
    open - downPxPerSecond * 0.3f / heightPx < 0.55f

/** Slides one sheet at a time up over the screen. */
@Stable
class SheetState(scope: CoroutineScope) {
    private val slide = Slide(0f, scope, response = 0.36f)

    var sheet by mutableStateOf<Sheet?>(null)
        private set

    /** The ID of the book [Sheet.Book], [Sheet.BookmarksOf] or [Sheet.Finished] is about. */
    var about by mutableStateOf<String?>(null)
        private set
    /** What [Sheet.Question] asks. */
    var question by mutableStateOf<Question?>(null)
        private set
    var heightPx by mutableFloatStateOf(1f)

    /** 0 when away, 1 when up. Pulled further it gives a little. */
    val open: Float get() = if (slide.value > 1) 1 + (slide.value - 1) * 0.25f else slide.value.coerceAtLeast(0f)

    /** False once it is on its way out, so nothing on it can be pressed twice. */
    val isUp: Boolean get() = slide.target == 1f

    /** True while any part of it can be seen. */
    val visible: Boolean get() = sheet != null && (slide.value > 0.002f || isUp)

    fun show(sheet: Sheet) {
        this.sheet = sheet
        slide.go(1f, 0f)
    }

    fun showAbout(bookId: String, sheet: Sheet = Sheet.Book) {
        about = bookId
        show(sheet)
    }

    fun ask(question: Question) {
        this.question = question
        show(Sheet.Question)
    }

    fun hide(speed: Float = 0f) = slide.go(0f, speed)

    fun drag(downPx: Float) = slide.follow(slide.value - downPx / heightPx)

    fun release(downPxPerSecond: Float) {
        val speed = -downPxPerSecond / heightPx
        if (sheetCloses(slide.value, downPxPerSecond, heightPx)) hide(speed) else slide.go(1f, speed)
    }

    fun leanBack(progress: Float) = slide.follow(1 - 0.2f * progress)

    fun stay() = slide.go(1f)
}
