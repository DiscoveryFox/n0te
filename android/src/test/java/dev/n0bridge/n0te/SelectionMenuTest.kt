package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The selection's "Mehr" menu (0.53.0): only what applies, in one order, each with its own glyph. */
class SelectionMenuTest {
    @Test fun oneSelectionOnAPageGetsEverything() {
        assertEquals(
            listOf("send", "text", "latex", "heading", "straighten", "-", "line", "arrows", "graph"),
            SelectionMenu.more(single = true, dashable = true, nearGraph = false, video = false),
        )
        // Beside a graph the handwriting goes into it; written while a video ran: back to that place.
        val near = SelectionMenu.more(single = true, dashable = true, nearGraph = true, video = true)
        assertTrue("into_graph" in near && "graph" !in near)
        assertEquals("video", near.last())
    }

    @Test fun severalPagesOnlyGetWhatWorksAcrossThem() {
        val keys = SelectionMenu.more(single = false, dashable = true, nearGraph = true, video = true)
        for (k in listOf("text", "heading", "straighten", "graph", "into_graph")) assertFalse(k, k in keys)
        assertTrue("send" in keys && "latex" in keys && "arrows" in keys)
    }

    @Test fun noLineChoiceForPencilAndMarker() {
        assertFalse("line" in SelectionMenu.more(single = true, dashable = false, nearGraph = false, video = false))
    }

    @Test fun titlesAndGlyphsAreTheirOwn() {
        val keys = listOf("send", "text", "latex", "heading", "straighten", "line", "arrows", "graph", "into_graph", "video")
        keys.forEach { assertTrue(it, SelectionMenu.title(it).isNotBlank()) }
        // The icons the bar had wrong: LaTeX was the text tool's, "In Text" and the heading shared one.
        assertEquals(Glyph.FORMULA, SelectionMenu.glyph("latex"))
        assertNotEquals(SelectionMenu.glyph("text"), SelectionMenu.glyph("heading"))
        assertEquals(Glyph.STRAIGHTEN, SelectionMenu.glyph("straighten"))
        assertEquals(Glyph.LINE, SelectionMenu.glyph("line"))
    }
}
