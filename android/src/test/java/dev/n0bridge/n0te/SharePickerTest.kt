package dev.n0bridge.n0te

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.NoteLibrary
import uniffi.n0te_ffi.PdfService
import uniffi.n0te_ffi.TileSink
import uniffi.n0te_ffi.FfiTile
import uniffi.n0te_ffi.pageMapLimits
import uniffi.n0te_ffi.pageMapMoved
import uniffi.n0te_ffi.pageMapShare
import uniffi.n0te_ffi.pageMapToggle
import uniffi.n0te_ffi.pageMapZoomAbout
import uniffi.n0te_ffi.pageMapZoomStep
import java.io.File
import java.nio.file.Files

/**
 * "Seiten teilen" as a map (1.0): the notebook laid out by the core through the bindings, the
 * picker's words, picking by row, column, group, frame and preset, the PDF's order (dragged by
 * hand too) and the PDF made in exactly that order.
 */
class SharePickerTest {
    private val dir = Files.createTempDirectory("n0te-share-map").toFile()
    private fun spec(bg: FfiBackground, w: Float = 595f, h: Float = 842f) = FfiSheetSpec(w, h, bg, 20f, null, 0u)
    private val board = FfiSheetSpec(0f, 0f, FfiBackground.DOTS, 20f, null, 0u)

    @After fun cleanUp() { dir.deleteRecursively() }

    /** The board's notebook: 1 with a right side page, 2 with one left and two right, a group with 3 and 4, a board. */
    private fun boardNotebook(lib: NoteLibrary) = lib.createNotebook("Karte").let { nb ->
        val (p1, s1) = nb.addSheet(null, 0u, spec(FfiBackground.GRID))
        val (_, r11) = nb.addSideSheet(p1, true, 0u, spec(FfiBackground.LINES))
        val (p2, s2) = nb.addSheet(null, 1u, spec(FfiBackground.GRID))
        val (_, l21) = nb.addSideSheet(p2, false, 0u, spec(FfiBackground.BLANK))
        val (_, r21) = nb.addSideSheet(p2, true, 0u, spec(FfiBackground.LINES))
        val (_, r22) = nb.addSideSheet(p2, true, 1u, spec(FfiBackground.DOTS, 842f, 595f))
        val g = nb.addGroup(null, 2u, "Kapitel 2 · Integrale")
        val (_, s3) = nb.addSheet(g, 0u, spec(FfiBackground.TEXT))
        val (p4, s4) = nb.addSheet(g, 1u, spec(FfiBackground.GRID))
        val (_, l41) = nb.addSideSheet(p4, false, 0u, spec(FfiBackground.GRID))
        val (_, s5) = nb.addSheet(null, 3u, board)
        nb.setCollapsed(g, true) // folded: its pages are on the map all the same
        nb.setMarked(p4, true)
        Triple(nb, g, listOf(s1, r11, s2, l21, r21, r22, s3, s4, l41, s5))
    }

    @Test fun theMapLaysOutRowsColumnsGroupsAndBoards() {
        val (nb, g, ids) = boardNotebook(NoteLibrary.open(dir.absolutePath))
        val (s1, r11, s2, l21, r21, r22) = ids
        val pick = SharePick.of(nb, nb.outline(true).filterIsInstance<uniffi.n0te_ffi.FfiOutlineRow.Sheet>()[1].right[0].node)
        val map = pick.layout
        // Links · Seiten · Rechts 1 · Rechts 2.
        assertEquals(listOf("Links", "Seiten", "Rechts 1", "Rechts 2"), map.columns.map { SharePicks.columnTitle(it) })
        assertEquals(5, map.rows.size)
        assertEquals(10, map.tiles.size)
        // The page in view was one of row 2's side pages: row 2 is picked, and shown first.
        assertEquals(listOf(l21, s2, r21, r22), pick.first)
        assertEquals(1, pick.focusRow)
        // The words of the PDF's list and the marks on the map.
        val t = pick.tiles
        assertEquals("Seite 1", SharePicks.label(t.getValue(s1)))
        assertEquals("1 · rechts", SharePicks.label(t.getValue(r11)))
        assertEquals("2 · links", SharePicks.label(t.getValue(l21)))
        assertEquals("2 · rechts 1", SharePicks.label(t.getValue(r21)))
        assertEquals("2 · rechts 2", SharePicks.label(t.getValue(r22)))
        assertEquals("5 · Board", SharePicks.label(t.getValue(ids[9])))
        assertEquals(listOf("1", "R1", "L1", "R2", "5 · Board"), listOf(s1, r11, l21, r22, ids[9]).map { SharePicks.mark(t.getValue(it)) })
        assertEquals("Textseite", SharePicks.title(t.getValue(ids[6])))
        assertEquals("A4 quer", SharePicks.format(t.getValue(r22)))
        // The group's frame holds its pages (folded or not); the marked page is offered.
        val frame = map.frames.single()
        assertEquals(g, frame.node)
        assertEquals("Kapitel 2 · Integrale", SharePicks.groupTitle(frame))
        assertEquals(listOf(ids[6], ids[8], ids[7]), frame.ids)
        assertEquals(listOf(ids[7]), pick.marked)
        // Pages lie in their columns, side pages a little smaller; boards wide.
        val main = t.getValue(s2); val side = t.getValue(r21)
        assertTrue(side.x1 - side.x0 < main.x1 - main.x0)
        assertTrue(map.columns[2].x0 <= side.x0 && side.x1 <= map.columns[2].x1)
        val b = t.getValue(ids[9])
        assertTrue(b.x1 - b.x0 > map.columns[1].x1 - map.columns[1].x0)
        // A tap finds a page; the frame from the board picks rows 1 and 2.
        assertEquals(s2, pick.map.tileAt((main.x0 + main.x1) / 2f, (main.y0 + main.y1) / 2f))
        assertNull(pick.map.tileAt(1f, 1f))
        assertEquals(listOf(s1, r11, l21, s2, r21, r22), pick.map.inFrame(0f, map.rows[0].y0 - 5f, map.width, map.rows[1].y1 + 5f))
    }

    @Test fun picksToggleAndThePdfKeepsItsOrderUntilDragged() {
        val (nb, _, ids) = boardNotebook(NoteLibrary.open(dir.absolutePath))
        val (s1, r11, s2, l21, r21, r22) = ids
        val pick = SharePick.of(nb, null)
        assertTrue("nothing in view: nothing picked", pick.first.isEmpty())
        // A row number: all of it; again: none of it. Partly picked rows say so.
        val row = pick.layout.rows[1].ids
        val all = pageMapToggle(emptyList(), row)
        assertEquals(2, pageMapShare(row, all).toInt())
        assertEquals(1, pageMapShare(row, listOf(s2)).toInt())
        assertTrue(pageMapToggle(all, row).isEmpty())
        // Beside their page (left ones before it), or at the end.
        val picked = listOf(r22, s2, s1, l21, r11, r21)
        val inline = pick.map.order(picked, false)
        assertEquals(listOf(s1, r11, l21, s2, r21, r22), inline)
        assertEquals(listOf(s1, s2, r11, l21, r21, r22), pick.map.order(picked, true))
        assertEquals("the export agrees", nb.exportList(picked, false), inline)
        // Dragged by hand: page 2 first. Picking another page keeps that and slots the new one in.
        val hand = pageMapMoved(inline, 3u, 0u)
        assertEquals(listOf(s2, s1, r11, l21, r21, r22), hand)
        assertEquals(listOf(s2, s1, r11, l21, r21, r22, ids[6]), pick.map.merged(hand, picked + ids[6], false))
        // The handle dragged 1.4 rows down from row 0 is over row 1; never past the ends.
        assertEquals(1, SharePicks.dragTarget(0, 1.4f * 47f, 47f, 6))
        assertEquals(5, SharePicks.dragTarget(4, 900f, 47f, 6))
        assertEquals(0, SharePicks.dragTarget(1, -900f, 47f, 6))
        // Presets.
        assertEquals(5, pick.map.mainIds().size)
        assertEquals(10, pick.map.allIds().size)
        // The button's words follow the design's word for sharing.
        assertEquals("7 teilen", SharePicks.shareLabel(7, "Teilen"))
        assertEquals("3 verschicken", SharePicks.shareLabel(3, "Verschicken"))
        assertEquals("Teilen", SharePicks.shareLabel(0, "Teilen"))
        // Formats are named only when they differ.
        assertFalse(SharePicks.showFormats(listOf(s1, s2), pick.tiles))
        assertTrue(SharePicks.showFormats(listOf(s1, r22), pick.tiles))
    }

    @Test fun theListOpensGroupsWhereTheirRowsBegin() {
        assertEquals(listOf(0 to "a", 1 to "b"), SharePicks.opened(emptyList(), listOf("a", "b")))
        assertEquals(listOf(1 to "c"), SharePicks.opened(listOf("a", "b"), listOf("a", "c")))
        assertEquals(emptyList<Pair<Int, String>>(), SharePicks.opened(listOf("a"), listOf("a")))
        assertEquals(emptyList<Pair<Int, String>>(), SharePicks.opened(listOf("a"), emptyList()))
    }

    @Test fun zoomingStepsAndPicturesComeInAFewSizes() {
        val l = pageMapLimits()
        assertTrue(l.minZoom < 0.25f && l.maxZoom >= 1.5f && l.gutterLeft > 0f && l.gutterTop > 0f)
        assertEquals(0.5f, pageMapZoomStep(0.4f, true), 1e-6f)
        assertEquals(0.33f, pageMapZoomStep(0.4f, false), 1e-6f)
        // Zooming about a point keeps the map point under it.
        val (x, y) = pageMapZoomAbout(100f, 200f, 0.4f, 0.8f, 300f, 250f)
        assertEquals((300f - l.gutterLeft) / 0.4f + 100f, (300f - l.gutterLeft) / 0.8f + x, 1e-3f)
        assertEquals((250f - l.gutterTop) / 0.4f + 200f, (250f - l.gutterTop) / 0.8f + y, 1e-3f)
        assertEquals(listOf(64, 64, 128, 256, 512, 512), listOf(10, 64, 65, 200, 300, 2000).map { SharePicks.pictureSize(it) })
    }

    @Test fun thePdfComesInTheListedOrder() {
        val lib = NoteLibrary.open(dir.absolutePath)
        val pdfium = System.getProperty("n0te.pdfium") ?: File("../../n0te/third_party/pdfium/linux-x64/lib/libpdfium.so").absolutePath
        val pdf = PdfService.start(lib, pdfium, emptyList(), object : TileSink { override fun onTile(tile: FfiTile) {} })
        val nb = lib.createNotebook("Reihenfolge")
        val (_, a) = nb.addSheet(null, 0u, spec(FfiBackground.GRID, 400f, 300f))
        val (_, b) = nb.addSheet(null, 1u, spec(FfiBackground.GRID, 300f, 400f))
        nb.save()
        val out = File(dir, "listed.pdf")
        assertEquals(2u, nb.exportListedToFile(pdf, listOf(b, a, b), out.absolutePath, null))
        // Imported again: the 300 × 400 page first, as listed.
        val again = lib.createNotebook("Wieder").importPdf(pdf, out.readBytes(), null, 0u, 0u)
        assertEquals(listOf(300f to 400f, 400f to 300f), again.map { it.width to it.height })
    }
}

private operator fun <T> List<T>.component6(): T = this[5]
