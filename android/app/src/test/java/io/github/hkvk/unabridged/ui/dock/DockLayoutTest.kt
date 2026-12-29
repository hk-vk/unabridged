package io.github.hkvk.unabridged.ui.dock

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DockLayoutTest {
    private val layout = dockLayout(360f, 790f, 24f)

    @Test
    fun `the folding player never crosses the tab bar or search`() {
        for (step in 0..100) {
            val shrunk = step / 100f
            val player = layout.player(shrunk)
            val besideBar = player.left >= layout.left + layout.barWidth(makesRoom(shrunk))
            val besideSearch = player.right <= layout.left + layout.width - layout.searchWidth(0f)
            val above = player.bottom <= layout.barTop
            assertTrue("at $shrunk", above || besideBar && besideSearch)
        }
    }

    @Test
    fun `folded, it sits level with the tab bar`() = assertEquals(layout.barTop, layout.player(1f).top, 0.01f)
}
