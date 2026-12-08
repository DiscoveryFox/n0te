package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.NoteLibrary
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files

/** "In Seiten umwandeln" through the bindings: the plan the dialog shows, the conversion, one undo. */
class BoardPagesTest {
    private fun pack(vararg f: Float): ByteArray =
        ByteBuffer.allocate(f.size * 4).order(ByteOrder.LITTLE_ENDIAN).apply { asFloatBuffer().put(f) }.array()

    @Test
    fun aBoardBecomesPagesAndComesBack() {
        val dir = Files.createTempDirectory("n0te-board").toFile()
        try {
            val lib = NoteLibrary.open(dir.absolutePath)
            val nb = lib.createNotebook("Board")
            val a4 = FfiSheetSpec(595f, 842f, FfiBackground.GRID, 20f, null, 0u)
            nb.addSheet(null, 0u, a4)
            val board = nb.addSheet(null, 1u, FfiSheetSpec(0f, 0f, FfiBackground.DOTS, 24f, null, 0u))
            val sheet = nb.openSheet(board[1])
            val brush = FfiBrush(2f, 0.6f, 0xFF111111u, 0u)
            // Two strokes far apart, one row below the other; unsaved: the open sheet counts.
            sheet.addStroke(brush, pack(0f, 0f, 0.5f, 0f, 100f, 0f, 0.5f, 8f))
            sheet.addStroke(brush, pack(0f, 2000f, 0.5f, 0f, 100f, 2000f, 0.5f, 8f))
            val (w, h) = BoardPages.size("a4", false)
            val plan = nb.boardPlan(board[1], w, h)
            assertEquals(listOf(2f, 2f, 1f), plan.take(3))
            assertEquals("Ergibt 2 Seiten untereinander.", BoardPages.describe(plan, false))
            assertTrue(BoardPages.describe(nb.boardPlan(board[1], 0f, 0f), true)!!.startsWith("Ergibt eine Seite ("))
            val made = nb.boardToPages(board[0], board[1], w, h, FfiBackground.LINES, BoardPages.spacing(FfiBackground.LINES))
            assertEquals(2, made.size)
            val mains = nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>()
            assertEquals(3, mains.size)
            assertEquals(made, mains.drop(1).map { it.sheetId })
            assertEquals(FfiBackground.LINES, mains[1].spec.background)
            assertEquals(1, nb.openSheet(made[1]).allStrokes().size)
            // One undo: the board is back, the pages are gone.
            assertTrue(nb.undoDelete())
            val back = nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>()
            assertEquals(listOf(board[1]), back.drop(1).map { it.sheetId })
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun anEmptyBoardMakesNothing() {
        assertNull(BoardPages.describe(emptyList(), false))
        assertTrue(BoardPages.describe(listOf(-1f, 820f), false)!!.startsWith("Zu viele Seiten (820"))
        assertEquals(17f, BoardPages.spacing(FfiBackground.GRID))
    }
}
