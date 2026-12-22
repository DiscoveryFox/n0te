package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground

/**
 * 1.0 (package B): moving with "Rückgängig", what a drag would do, covers as kinds on colours,
 * the new notebook's papers and drags: the same words and rules as n0te Laptop/Tablet.
 */
class LibraryMovesTest {
    @Test fun aMoveSaysWhereTheNotebooksLieNow() {
        assertEquals("„Analysis“", LibraryOrg.about(listOf("Analysis")))
        assertEquals("„Analysis“ liegt in WS26", LibraryOrg.movedWords(LibraryOrg.about(listOf("Analysis")), false, "Uni/WS26"))
        assertEquals("2 Notizbücher liegen in keinem Ordner", LibraryOrg.movedWords(LibraryOrg.about(listOf("A", "B")), true, ""))
    }

    @Test fun theHintSaysWhatLettingGoDoes() {
        val one = LibraryOrg.about(listOf("Analysis"))
        assertEquals("Loslassen: „Analysis“ kommt in „Übungen“", LibraryOrg.dropWords(one, false, "tile:Uni/WS26/Übungen"))
        assertEquals("Loslassen: „Analysis“ kommt in „Uni“", LibraryOrg.dropWords(one, false, "crumb:Uni"))
        assertEquals("Loslassen: „Analysis“ kommt in keinen Ordner", LibraryOrg.dropWords(one, false, "crumb:"))
        assertEquals("Loslassen: „Analysis“ kommt in keinen Ordner", LibraryOrg.dropWords(one, false, "top"))
        assertEquals("Loslassen: „Analysis“ kommt in „WS26“", LibraryOrg.dropWords(one, false, "folder:Uni/WS26"))
        assertEquals("Loslassen: 3 Notizbücher werden angeheftet", LibraryOrg.dropWords("3 Notizbücher", true, "pin"))
        assertEquals("Loslassen: „Analysis“ bekommt den Tag „Mathe“", LibraryOrg.dropWords(one, false, "tag:Mathe"))
        assertEquals("Loslassen: „Analysis“ kommt in einen neuen Ordner", LibraryOrg.dropWords(one, false, "newfolder:Uni"))
        assertEquals("Uni/WS26", LibraryOrg.folderOf("folder:Uni/WS26"))
        assertEquals("Uni", LibraryOrg.folderOf("tile:Uni"))
        assertEquals("", LibraryOrg.folderOf("top"))
        assertNull("pinning isn't a folder", LibraryOrg.folderOf("pin"))
        assertNull(LibraryOrg.folderOf("tag:Uni"))
    }

    @Test fun coversAreKindsOnColoursStoredAsTheLaptopDoes() {
        assertEquals("stripes:green", uniffi.n0te_ffi.coverCompose("stripes", "green"))
        assertEquals("initial", uniffi.n0te_ffi.coverCompose("initial", "black"))
        assertEquals("blue", uniffi.n0te_ffi.coverCompose("plain", "blue"))
        val old = uniffi.n0te_ffi.coverParse("initial")
        assertEquals("initial" to "black", old.kind to old.colour)
        assertEquals("page", uniffi.n0te_ffi.coverParse("").kind)
        assertEquals(listOf("blue", "red", "green", "orange", "purple", "black", "cream"), uniffi.n0te_ffi.coverColours().map { it.id })
        assertEquals(listOf("plain", "initial", "stripes", "dots", "page"), uniffi.n0te_ffi.coverKinds().map { it.id })
        assertEquals("Streifen · Grün", uniffi.n0te_ffi.coverDescribe("stripes:green"))
        assertEquals("Bild", CoverKinds.name("page"))
    }

    @Test fun theNewNotebooksPapersAndDrags() {
        assertEquals(listOf("grid4", "grid5", "lines7", "lines85", "dots", "cornell", "blank"), uniffi.n0te_ffi.paperPresets().map { it.id })
        assertEquals("grid5", uniffi.n0te_ffi.paperPresetOf(FfiBackground.GRID, Formats.pt(5f)))
        assertEquals("6 mm squares: Genau", "", uniffi.n0te_ffi.paperPresetOf(FfiBackground.GRID, 17f))
        assertEquals(listOf(595f, 842f), uniffi.n0te_ffi.pageSizeSnap(600f, 830f, 0.04f))
        assertEquals(28f, uniffi.n0te_ffi.paperStretched(14f, 100f, 200f))
        assertEquals("5 mm", uniffi.n0te_ffi.paperSpacingLabel(Formats.pt(5f)))
        assertEquals("8,5 mm", uniffi.n0te_ffi.paperSpacingLabel(Formats.pt(8.5f)))
        // The page's handle spans whole squares, about 240 dp (5 mm squares are 19 dp: 13).
        assertEquals(13, handleSpan(Formats.pt(5f)))
        assertEquals(24, handleSpan(1f))
    }
}
