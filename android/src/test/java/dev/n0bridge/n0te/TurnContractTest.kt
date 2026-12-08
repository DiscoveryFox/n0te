package dev.n0bridge.n0te

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.NoteLibrary
import java.nio.file.Files

/**
 * Turning (items 10, 22/23) as the app relies on it: pages turn with what is on them through an
 * open sheet's handle (the view reads them again), turning back undoes it, several pages move
 * and go as one step, the lasso's objects and turned boxes come from the core.
 */
class TurnContractTest {
    private val dir = Files.createTempDirectory("n0te-turn").toFile()
    private val a4 = FfiSheetSpec(595f, 842f, FfiBackground.GRID, 20f, null, 0u)
    private val pen = FfiBrush(2f, 0.6f, 0xFF111111u, 0u)

    @After fun cleanUp() { dir.deleteRecursively() }

    private fun line(x0: Float, y0: Float, x1: Float, y1: Float): ByteArray = bytesOf(floatArrayOf(x0, y0, 0.5f, 0f, x1, y1, 0.5f, 8f))

    @Test fun aPageTurnsWithItsInkInTheOpenHandleAndTurnsBack() {
        val nb = NoteLibrary.open(dir.absolutePath).createNotebook("Drehen")
        val sid = nb.addSheet(null, 0u, a4)[1]
        val node = (nb.outline(true).single() as FfiOutlineRow.Sheet).node
        val h = nb.openSheet(sid)
        h.addStroke(pen, line(10f, 20f, 110f, 20f))
        val r = nb.turnPages(listOf(node), 1)
        assertEquals(listOf(sid), r.sheets)
        val spec = (nb.outline(true).single() as FfiOutlineRow.Sheet).spec
        assertEquals(842f, spec.width, 0f)
        // The open handle holds the turned ink: (10, 20) went to (842 − 20, 10).
        val b = h.allStrokes().single().bounds
        assertTrue("turned: $b", b[0] > 800f && b[1] < 30f && b[3] > 100f)
        // Undo turns it back.
        nb.turnPages(listOf(node), -1)
        assertEquals(595f, (nb.outline(true).single() as FfiOutlineRow.Sheet).spec.width, 0f)
        assertTrue(h.allStrokes().single().bounds[0] < 20f)
    }

    @Test fun undoAfterTurningBackTakesBackTheStrokeNotTheTurn() {
        val nb = NoteLibrary.open(dir.absolutePath).createNotebook("Rückgängig")
        val sid = nb.addSheet(null, 0u, a4)[1]
        val board = nb.addSheet(null, 1u, FfiSheetSpec(0f, 0f, FfiBackground.DOTS, 24f, null, 0u))[0]
        val node = (nb.outline(true).first() as FfiOutlineRow.Sheet).node
        val h = nb.openSheet(sid)
        h.addStroke(pen, line(10f, 20f, 110f, 20f))
        val r = nb.turnPages(listOf(node, board), 1)
        assertEquals("only the page that turned is reported (the board refused)", listOf(node), r.nodes)
        assertEquals(1u, r.refused)
        // The app's undo turns back; the next undo of the page is the stroke.
        nb.turnPages(r.nodes, -1)
        assertTrue(h.undo())
        assertTrue("the stroke is gone, not the turn", h.allStrokes().isEmpty())
        assertEquals(595f, (nb.outline(true).first() as FfiOutlineRow.Sheet).spec.width, 0f)
    }

    @Test fun picturesAndTextBoxesAreLassoedAndTurnAsAWhole() {
        val nb = NoteLibrary.open(dir.absolutePath).createNotebook("Lasso")
        val h = nb.openSheet(nb.addSheet(null, 0u, a4)[1])
        val img = h.addImage("b".repeat(64), 100f, 100f, 80f, 40f)
        val txt = h.addTextBox(100f, 300f, 200f, 14f, "Hallo")
        val around = bytesOf(floatArrayOf(50f, 50f, 400f, 50f, 400f, 400f, 50f, 400f))
        assertEquals(setOf(img, txt), h.lassoObjects(around).toSet())
        h.spin(listOf(img, txt), 140f, 120f, 0f, 1f)
        val turned = h.images().single { it.id == img }
        assertEquals(Math.PI.toFloat() / 2, turned.angle, 1e-4f)
        assertEquals(Math.PI.toFloat() / 2, h.textBoxes().single().angle, 1e-4f)
        // Standing now: the box around it is tall.
        val q = uniffi.n0te_ffi.turnedCorners(turned.x, turned.y, turned.w, turned.h, turned.angle, true)
        val height = maxOf(q[1], q[3], q[5], q[7]) - minOf(q[1], q[3], q[5], q[7])
        assertEquals(80f, height, 0.01f)
    }

    @Test fun pickedPagesMoveAndGoAsOneStep() {
        val nb = NoteLibrary.open(dir.absolutePath).createNotebook("Mehrere")
        repeat(4) { nb.addSheet(null, UInt.MAX_VALUE, a4) }
        val nodes = nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>().map { it.node }
        assertEquals(2u, nb.moveNodes(listOf(nodes[3], nodes[2]), null, 0u))
        assertEquals(listOf(nodes[3], nodes[2], nodes[0], nodes[1]), nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>().map { it.node })
        assertEquals(2u, nb.deleteNodes(listOf(nodes[0], nodes[1])))
        assertEquals(2, nb.outline(true).size)
        assertTrue("one step brings both back", nb.pageUndo())
        assertEquals(4, nb.outline(true).size)
    }

    @Test fun aTurnedPdfPagesLinksAreFoundOnThePageAsPrinted() {
        // A PDF page turned once: 842 wide; its top-right corner is the PDF's top-left.
        val spec = FfiSheetSpec(842f, 595f, FfiBackground.BLANK, 20f, "b".repeat(64), 0u, emptyList(), 1u)
        val p = uniffi.n0te_ffi.pdfPoint(spec, 842f, 0f)
        assertEquals(0f, p[0], 0.01f)
        assertEquals(0f, p[1], 0.01f)
    }
}
