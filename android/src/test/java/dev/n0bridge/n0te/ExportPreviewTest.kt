package dev.n0bridge.n0te

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.NoteLibrary
import java.nio.file.Files

/**
 * The export's preview names each page as the picker shows it and lists the picked pages in the
 * order the PDF will have them, side pages after their page or all at the end.
 */
class ExportPreviewTest {
    private val dir = Files.createTempDirectory("n0te-export-preview").toFile()
    private val a4 = FfiSheetSpec(595f, 842f, FfiBackground.GRID, 20f, null, 0u)
    private val a4across = FfiSheetSpec(842f, 595f, FfiBackground.BLANK, 20f, null, 0u)

    @After fun cleanUp() { dir.deleteRecursively() }

    @Test fun thePreviewNamesThePagesAndKeepsThePdfsOrder() {
        val nb = NoteLibrary.open(dir.absolutePath).createNotebook("Vorschau")
        val (p1, s1) = nb.addSheet(null, 0u, a4)
        val (_, s2) = nb.addSheet(null, 1u, a4across)
        val (_, l1) = nb.addSideSheet(p1, false, 0u, a4)
        val (_, l2) = nb.addSideSheet(p1, false, 1u, a4)
        val (_, r1) = nb.addSideSheet(p1, true, 0u, a4)
        val rows = nb.outline(true)

        val facts = pageFacts(rows)
        assertEquals(mapOf(s1 to "1", l1 to "1 L1", l2 to "1 L2", r1 to "1 R1", s2 to "2"), facts.label)
        assertEquals(842f, facts.spec.getValue(s2).width, 0f)

        // Picked in any order: the export gets them as they lie (left side pages outermost first).
        val picked = pickedInOrder(rows, setOf(s2, r1, s1, l1, l2))
        assertEquals(listOf(l2, l1, s1, r1, s2), picked)
        // What the preview shows is what the PDF holds: side pages after theirs, or at the end.
        assertEquals(listOf(l2, l1, s1, r1, s2), nb.exportList(picked, false))
        assertEquals(listOf(s1, s2, l2, l1, r1), nb.exportList(picked, true))
        // Nothing picked: nothing to show.
        assertEquals(emptyList<String>(), pickedInOrder(rows, emptySet()))
    }
}
