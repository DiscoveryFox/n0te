package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec
import dev.n0bridge.n0te.PageMenuRules.Move

/** The page's and the group's menus (0.53.0): what they offer, their headings, the moves. */
class PageMenusTest {
    @Test fun aPageOffersEverythingButTheLastOneStays() {
        val page = PageMenuRules.offer(board = false, side = 0, readOnly = false, mains = 3, laptop = true)!!
        assertTrue(page.rename && page.beside && page.laptop && page.delete && page.paper && page.turn && page.move)
        assertFalse(page.toPages)
        // The notebook's last page: no delete (greyed, no note paragraph).
        assertFalse(PageMenuRules.offer(false, 0, false, mains = 1, laptop = false)!!.delete)
        // No laptop online (or someone else's notebook): no "Am Laptop".
        assertFalse(PageMenuRules.offer(false, 0, false, 3, laptop = false)!!.laptop)
    }

    @Test fun boardsSidePagesAndGuestsWhoOnlyRead() {
        val board = PageMenuRules.offer(board = true, side = 0, readOnly = false, mains = 2, laptop = false)!!
        assertTrue(board.toPages && board.move && board.rename)
        assertFalse("a board has no paper and doesn't turn", board.paper || board.turn)
        val side = PageMenuRules.offer(board = false, side = -1, readOnly = false, mains = 1, laptop = true)!!
        assertTrue("a side page goes alone, even beside the last page", side.delete)
        assertFalse("it stays with its page", side.move || side.rename || side.beside)
        assertTrue(side.paper && side.turn && side.laptop)
        assertNull("only reading: the menu just says so", PageMenuRules.offer(false, 0, readOnly = true, mains = 3, laptop = true))
    }

    @Test fun headingsSayWhichPageItIs() {
        assertEquals("Seite 3 · A4 hoch · Kästchen", PageMenuRules.heading(false, 0, 3, "3", "A4 hoch", PageMenuRules.paperName(FfiBackground.GRID, pdf = false, web = false)))
        assertEquals("Seite 3 L1 · links", PageMenuRules.heading(false, -1, 3, "3 L1", "A4 hoch", "Linien"))
        assertEquals("Seite 3 R2 · rechts", PageMenuRules.heading(false, 2, 3, "3 R2", "A4 hoch", "Linien"))
        assertEquals("Board", PageMenuRules.heading(true, 0, 4, "4", "", ""))
        assertEquals("PDF", PageMenuRules.paperName(FfiBackground.BLANK, pdf = true, web = false))
        assertEquals("Webseite", PageMenuRules.paperName(FfiBackground.BLANK, pdf = false, web = true))
        assertEquals("Seite 2 · Einleitung", PageMenuRules.outlineHeading(2, "Einleitung"))
        assertEquals("Seite 2", PageMenuRules.outlineHeading(2, "Seite"))
        assertEquals("Gruppe · Ohne Titel", PageMenuRules.groupHeading(" "))
        assertEquals("5,0 mm", PageMenuRules.mm(14.17f).replace('.', ','))
    }

    private val spec = FfiSheetSpec(595f, 842f, FfiBackground.GRID, 17f, null, 0u)
    private fun sheet(n: String, d: Int) = FfiOutlineRow.Sheet(n, d.toUInt(), "s-$n", "", spec, emptyList(), emptyList())
    private fun group(n: String, d: Int) = FfiOutlineRow.Group(n, d.toUInt(), n, false, 0u)

    @Test fun movesAreTheWaysThereAre() {
        // S1, G{ A, B, H{ C } }, S2
        val rows = listOf(sheet("S1", 0), group("G", 0), sheet("A", 1), sheet("B", 1), group("H", 1), sheet("C", 2), sheet("S2", 0))
        assertEquals(listOf(Move.DOWN), PageMenuRules.moves(rows, "S1"))
        assertEquals("the group above takes it", listOf(Move.UP, Move.INTO), PageMenuRules.moves(rows, "S2"))
        assertEquals(listOf(Move.DOWN, Move.OUT), PageMenuRules.moves(rows, "A"))
        assertEquals(listOf(Move.UP, Move.DOWN, Move.OUT), PageMenuRules.moves(rows, "B"))
        assertEquals("alone in its group", listOf(Move.OUT), PageMenuRules.moves(rows, "C"))
        assertEquals("a group moves too", listOf(Move.UP, Move.OUT), PageMenuRules.moves(rows, "H"))
        assertEquals(listOf(Move.UP, Move.DOWN), PageMenuRules.moves(rows, "G"))
        assertEquals(emptyList<Move>(), PageMenuRules.moves(listOf(sheet("only", 0)), "only"))
        assertEquals(emptyList<Move>(), PageMenuRules.moves(rows, "gone"))
        assertEquals("the way NotebookModel.move takes it", listOf("up", "down", "into", "out"), Move.values().map { it.how })
    }
}
