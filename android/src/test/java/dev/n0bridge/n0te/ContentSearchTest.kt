package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiHitKind
import uniffi.n0te_ffi.FfiOcrLine
import uniffi.n0te_ffi.FfiPageFound
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.LibrarySearch
import uniffi.n0te_ffi.NoteLibrary
import java.nio.file.Files

/** The library's search in the content through the bindings, and how its results read. */
class ContentSearchTest {
    @Test
    fun everyNotebookIsSearchedAlsoWhatOcrRead() {
        val dir = Files.createTempDirectory("n0te-content").toFile()
        try {
            val lib = NoteLibrary.open(dir.absolutePath)
            val nb = lib.createNotebook("Analysis")
            val text = nb.addSheet(null, 0u, FfiSheetSpec(595f, 842f, FfiBackground.TEXT, 20f, null, 0u))
            val scan = nb.addSheet(null, 1u, FfiSheetSpec(595f, 842f, FfiBackground.BLANK, 20f, "b".repeat(64), 0u))
            nb.save()
            val page = nb.openSheet(text[1])
            page.setPageText("Grenzwerte von Folgen")
            page.save()
            nb.setOcr(scan[1], listOf(FfiOcrLine("Satz über Grenzwerte", 72f, 300f, 400f, 320f)))
            val other = lib.createNotebook("Chemie")
            other.addSheet(null, 0u, FfiSheetSpec(595f, 842f, FfiBackground.GRID, 20f, null, 0u))
            other.save()
            val search = LibrarySearch(lib)
            assertEquals(2, search.notebooks().size)
            val found = search.searchNotebook(nb.id(), "grenzwert", null)!!
            assertEquals("Analysis", found.title)
            assertEquals(listOf(FfiHitKind.TEXT, FfiHitKind.PDF), found.pages.map { it.kind })
            assertEquals(listOf(1u, 2u), found.pages.map { it.number })
            assertEquals(300f, found.pages[1].y0)
            assertNull(search.searchNotebook(other.id(), "grenzwert", null))
        } finally {
            dir.deleteRecursively()
        }
    }

    private fun page(number: Int, side: Int, title: String = "", heading: String = "") =
        FfiPageFound("s", number.toUInt(), side, title, heading, FfiHitKind.INK, "…", 0f, 0f, 1f, 1f)

    @Test
    fun resultsReadAsPagesWithTheirNames() {
        assertEquals("Seite 3", ContentSearch.label(page(3, 0)))
        assertEquals("Seite 3 · links", ContentSearch.label(page(3, -1, title = "egal")))
        assertEquals("Seite 4 · Grenzwerte", ContentSearch.label(page(4, 0, heading = "Grenzwerte")))
        assertEquals("Seite 4 · Kapitel 1", ContentSearch.label(page(4, 0, title = "Kapitel 1", heading = "Grenzwerte")))
        assertEquals("Suche im Inhalt …", ContentSearch.heading(emptyList(), true))
        assertEquals(Glyph.PDF, ContentSearch.glyph(FfiHitKind.PDF))
    }

    @Test
    fun pagesAreDrawnSharpButWithinWhatOcrTakes() {
        val w = OcrRules.widthFor(595f, 842f)
        assertTrue(w >= 1000 && w * 842f / 595f <= 2600.5f)
        assertTrue(OcrRules.widthFor(595f, 8000f) * 8000f / 595f <= 2601f)
        assertEquals(0.5f, OcrRules.scale(595f, 1190))
    }
}
