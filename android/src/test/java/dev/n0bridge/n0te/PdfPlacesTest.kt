package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** "PDF einfügen": the place chips' words, the PDFs taken in lately as kept, the core's rules through the FFI. */
class PdfPlacesTest {
    private val pages = listOf(PdfPlaces.PageRef("n1", 1, "Titel"), PdfPlaces.PageRef("n2", 2, ""))

    @Test fun thePlaceChipsSayWhereThePagesGo() {
        assertEquals("Am Anfang", PdfPlaces.label("start", pages))
        assertEquals("Am Ende", PdfPlaces.label("end", pages))
        assertEquals("Nach Seite 2", PdfPlaces.label(PdfPlaces.after("n2"), pages))
        assertEquals("Nach einer Seite …", PdfPlaces.label("after:gone", pages))
        assertEquals("Wo zuletzt offen", PdfPlaces.label("", pages))
    }

    @Test fun thePdfsTakenInLatelySurviveTheSettings() {
        val list = listOf(uniffi.n0te_ffi.FfiFileAt("content://a/b%7C1", 30u), uniffi.n0te_ffi.FfiFileAt("content://x;y:z", 20u))
        assertEquals(list, PdfPlaces.parseUsed(PdfPlaces.formatUsed(list)))
        assertTrue(PdfPlaces.parseUsed("").isEmpty())
        assertTrue(PdfPlaces.parseUsed("junk\u001ex\u001f").isEmpty())
    }

    @Test fun recentPdfsComeFromTheCore() {
        // Taken in lately first (a gone one left out), then the newest found; each once.
        val used = listOf(uniffi.n0te_ffi.FfiFileAt("u:a", 50u), uniffi.n0te_ffi.FfiFileAt("u:gone", 60u))
        val found = listOf(uniffi.n0te_ffi.FfiFileAt("u:new", 90u), uniffi.n0te_ffi.FfiFileAt("u:a", 95u))
        val r = uniffi.n0te_ffi.recentFiles(used, found, listOf("u:gone"), 5u)
        assertEquals(listOf("u:a" to true, "u:new" to false), r.map { it.path to it.used })
        val noted = uniffi.n0te_ffi.noteUsedFile(used, "u:b", 99u, 2u)
        assertEquals(listOf("u:b", "u:a"), noted.map { it.path })
        // Folders: the recent ones first, then the tree.
        val c = uniffi.n0te_ffi.folderChoices(listOf("Uni/WS26", "Privat"), listOf("", "Privat"), "", 3u)
        assertEquals(listOf("Privat"), c.recent.map { it.path })
        assertEquals(listOf("Privat", "Uni", "Uni/WS26"), c.all.map { it.path })
        assertEquals(1u, c.all[2].depth)
        // Slides: halfway through a fade both are half there.
        val l = uniffi.n0te_ffi.presentLooks("fade", 0.5f, true, false)
        assertEquals(0.5f, l[3], 1e-6f); assertEquals(0.5f, l[7], 1e-6f)
    }
}
