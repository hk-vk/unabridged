package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Test

class BookTimeTest {
    @Test
    fun `a chapter starts exactly at its start`() {
        assertEquals(0, testBook.chapterIndexAt(0))
        assertEquals(0, testBook.chapterIndexAt(10 * MINUTE - 1))
        assertEquals(1, testBook.chapterIndexAt(10 * MINUTE))
        assertEquals(2, testBook.chapterIndexAt(99 * MINUTE))
    }

    @Test
    fun `a place in the book falls in the right file, and back`() {
        assertEquals(PartPlace(0, 30 * MINUTE - 1), testBook.partPlaceAt(30 * MINUTE - 1))
        assertEquals(PartPlace(1, 0), testBook.partPlaceAt(30 * MINUTE))
        assertEquals(35 * MINUTE, testBook.positionOf(1, 5 * MINUTE))
    }

    @Test
    fun `places outside the book stay in it`() {
        assertEquals(PartPlace(0, 0), testBook.partPlaceAt(-5))
        assertEquals(PartPlace(1, 20 * MINUTE), testBook.partPlaceAt(99 * MINUTE))
    }

    @Test
    fun `a chapter fills only while it is read`() {
        val middle = testBook.chapters[1]
        assertEquals(0f, middle.fractionAt(0), 0f)
        assertEquals(0.4f, middle.fractionAt(20 * MINUTE), 0.001f)
        assertEquals(1f, middle.fractionAt(40 * MINUTE), 0f)
    }

    @Test
    fun `times read as people say them`() {
        assertEquals("1 min", spokenTime(0))
        assertEquals("6 hr 12 min", spokenTime(372 * MINUTE))
        assertEquals("2 hr", spokenTime(120 * MINUTE))
        assertEquals("20:19", clockTime(1_219_000))
        assertEquals("1:02:03", clockTime(3_723_999))
    }

    @Test
    fun `time left is shorter at a faster speed`() {
        assertEquals("20 min left", timeLeft(10 * MINUTE, 50 * MINUTE, 2f))
        assertEquals("20%", percent(10 * MINUTE, 50 * MINUTE))
    }
}
