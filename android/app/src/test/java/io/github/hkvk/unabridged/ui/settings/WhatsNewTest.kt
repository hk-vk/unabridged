package io.github.hkvk.unabridged.ui.settings

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WhatsNewTest {
    @Test
    fun `the newest version with changes is shown`() {
        val release = newestRelease("# Changelog\n\nAbout.\n\n## Unreleased\n\n## 2.0\n\n- **Bold.** The rest.\n- Just words.\n\n## 1.0\n\n- Old.")
        assertEquals(Release("2.0", listOf(Change("Bold.", "The rest."), Change(null, "Just words."))), release)
    }

    @Test
    fun `every change the app ships with has a title and a text`() {
        val release = newestRelease(File("src/main/assets/whats_new.md").readText())!!
        assertTrue(release.changes.all { it.title != null && it.body.isNotEmpty() && "**" !in it.body })
    }
}
