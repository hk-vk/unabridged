package io.github.hkvk.unabridged.importing

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChapterFilesTest {
    private fun files(vararg seconds: Int, marks: List<ChapterMark> = emptyList()) = seconds.mapIndexed { i, length ->
        AudioFile("uri$i", "0${i + 1} Book.mp3", 10, "Books", "", "Book", "", "", 0, i + 1, length * 1000L, marks, null)
    }

    private val libbyPage = """<script>x = {"nav":{"toc":[
        {"title":"One [1]","path":"{G}Fmt425-Part01.mp3"},
        {"title":"Two","path":"{G}Fmt425-Part01.mp3#60","contents":[{"title":"Two and a half","path":"{G}Fmt425-Part01.mp3#80"}]},
        {"title":"Three","path":"{G}Fmt425-Part02.mp3#30.5"}]},
        "spine":[{"audio-duration":100,"-odread-original-path":"{G}Fmt425-Part01.mp3"},
                 {"audio-duration":200,"-odread-original-path":"{G}Fmt425-Part02.mp3"}]};</script>"""

    private fun starts(name: String, text: String, files: List<AudioFile>) = marksIn(ChapterFile(name, text), files)?.map { it.title to it.startMs }

    @Test
    fun `Libby's page fits its files, joined or not`() {
        val expected = listOf("One [1]" to 0L, "Two" to 60_000L, "Two and a half" to 80_000L, "Three" to 130_500L)
        assertEquals(expected, starts("libby.txt", libbyPage, files(100, 200)))
        assertEquals(expected, starts("libby.txt", libbyPage, files(300)))
    }

    @Test
    fun `a list of another book is left alone`() {
        assertNull(starts("libby.txt", libbyPage, files(50, 50, 50)))
        assertNull(starts("notes.txt", "Buy milk", files(100)))
    }

    @Test
    fun `Libby's page without lengths goes by the numbers in the names`() {
        val page = """{"toc":[{"title":"One","path":"a-Part01.mp3"},{"title":"Two","path":"a-Part02.mp3#5"}]}"""
        assertEquals(listOf("One" to 0L, "Two" to 105_000L), starts("openbook.json", page, files(100, 100)))
    }

    @Test
    fun `LibbyRip's metadata`() {
        val json = """{"chapters":[{"title":"One","spine":0,"offset":0},{"title":"Two","spine":1,"offset":2.5}],"spine":[{"duration":100},{"duration":200}]}"""
        assertEquals(listOf("One" to 0L, "Two" to 102_500L), starts("metadata.json", json, files(100, 200)))
    }

    @Test
    fun `a cue sheet`() {
        val cue = "TITLE \"Book\"\nFILE \"C:\\\\Rips\\\\Other.mp3\" MP3\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 00 01:29:00\n    INDEX 01 01:30:15"
        assertEquals(listOf("One" to 0L, "Two" to 90_200L), starts("book.cue", cue, files(600)))
        assertNull(starts("book.cue", cue, files(300, 300)))
    }

    @Test
    fun `OverDrive's markers`() = assertEquals(
        listOf(ChapterMark("One & only", 0), ChapterMark("Two", 3_723_500)),
        overDriveMarks("<Markers><Marker><Name>One &amp; only</Name><Time>0:00.000</Time></Marker><Marker><Name>Two</Name><Time>1:02:03.500</Time></Marker></Markers>"),
    )

    @Test
    fun `a list names the chapters only of audio without its own`() {
        val list = { _: String -> sequenceOf(ChapterFile("libby.txt", libbyPage)) }
        assertEquals(listOf("One [1]", "Two", "Two and a half", "Three"), draftBooks(files(100, 200), list).single().chapters.map { it.title })
        val own = files(100, 200, marks = listOf(ChapterMark("Mine", 0), ChapterMark("Also mine", 50_000)))
        assertEquals("Mine", draftBooks(own, list).single().chapters.first().title)
    }
}
