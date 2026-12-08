package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

/** A new folder is made at once ("Neuer Ordner"): its name comes from the core, free among the folders there. */
class NewFolderTest {
    @Test fun aNewFolderGetsAFreeName() {
        assertEquals("Neuer Ordner", uniffi.n0te_ffi.freeFolderPath(emptyList(), "", "Neuer Ordner"))
        assertEquals("Neuer Ordner 2", uniffi.n0te_ffi.freeFolderPath(listOf("Neuer Ordner", "Uni"), "", "Neuer Ordner"))
        // In a folder; a folder only there as the parent of another counts too.
        assertEquals("Uni/Neuer Ordner 3", uniffi.n0te_ffi.freeFolderPath(listOf("Uni/Neuer Ordner", "Uni/Neuer Ordner 2/Alt"), "Uni", "Neuer Ordner"))
        // As the library knows them (LibraryOrg), extra (empty) folders included.
        val existing = LibraryOrg.allFolders(listOf("Uni/WS26", ""), listOf("Neuer Ordner"))
        assertEquals("Neuer Ordner 2", uniffi.n0te_ffi.freeFolderPath(existing, "", "Neuer Ordner"))
    }
}
