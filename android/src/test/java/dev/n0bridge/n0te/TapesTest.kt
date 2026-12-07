package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiTape

/** Masking tape: the app's hit test agrees with the core's band, taps find the topmost, the eraser finds what it touches. */
class TapesTest {
    private fun band(id: String, x0: Float, y0: Float, x1: Float, y1: Float, w: Float = 20f) =
        uniffi.n0te_ffi.tapePreview(x0, y0, x1, y1, w, 0xFF1E5BD8u)!!.copy(id = id)

    @Test fun theCoreMakesBandsFromDrags() {
        assertNull("a tap is no band", uniffi.n0te_ffi.tapePreview(10f, 10f, 12f, 11f, 20f, 0xFF000000u))
        val t = band("a", 10f, 100f, 210f, 104f)
        assertEquals("nearly level is laid level", t.y0, t.y1)
        assertEquals(8, t.corners.size)
        assertTrue("covering tape has stripes", t.stripes.isNotEmpty() && t.stripes.size % 4 == 0)
        assertEquals(0xFF000000u, t.color and 0xFF000000u)
        assertTrue(uniffi.n0te_ffi.tapeOpenAlpha() in 1u..254u)
        assertTrue(uniffi.n0te_ffi.tapeWidth(2f) > 0f)
    }

    @Test fun theHitTestFollowsTheBand() {
        val t = band("a", 100f, 100f, 300f, 300f)
        assertTrue(Tapes.contains(t, 200f, 200f, 0f))
        assertTrue("half the width to the side", Tapes.contains(t, 200f + 6f, 200f - 6f, 0f))
        assertFalse(Tapes.contains(t, 200f + 12f, 200f - 12f, 0f))
        assertTrue("tolerance counts", Tapes.contains(t, 200f + 12f, 200f - 12f, 8f))
        assertFalse("not past its end", Tapes.contains(t, 320f, 320f, 0f))
        // Agrees with the core's own hit test on a sheet.
        val dir = java.nio.file.Files.createTempDirectory("n0te-tapes").toFile()
        try {
            val nb = uniffi.n0te_ffi.NoteLibrary.open(dir.absolutePath).createNotebook("Abdeckband")
            val ids = nb.addSheet(null, 0u, uniffi.n0te_ffi.FfiSheetSpec(595f, 842f, uniffi.n0te_ffi.FfiBackground.BLANK, 20f, null, 0u))
            val sheet = nb.openSheet(ids[1])
            val id = sheet.addTape(100f, 100f, 300f, 300f, 20f, 0xFFB8C4D6u)
            assertNotNull(id)
            assertNull("a tap lays nothing", sheet.addTape(10f, 10f, 11f, 11f, 20f, 0xFFB8C4D6u))
            val stored = sheet.tapes().single()
            assertEquals(id, stored.id)
            for ((x, y) in listOf(200f to 200f, 206f to 194f, 212f to 188f, 320f to 320f, 95f to 95f, 300f to 305f)) {
                assertEquals("($x, $y)", sheet.tapeAt(x, y, 0f) == id, Tapes.contains(stored, x, y, 0f))
            }
            // Removed like any object, and back with undo (the app's undo steps rely on that).
            sheet.remove(listOf(stored.id))
            assertTrue(sheet.tapes().isEmpty())
            assertTrue(sheet.undo())
            assertEquals(listOf(stored.id), sheet.tapes().map { it.id })
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test fun aTapFindsTheTopmostAndTheEraserAllItTouches() {
        val under = band("under", 0f, 100f, 200f, 100f)
        val over = band("over", 100f, 100f, 300f, 100f)
        val list = listOf(under, over)
        assertEquals("over", Tapes.topAt(list, 150f, 100f, 0f))
        assertEquals("under", Tapes.topAt(list, 50f, 100f, 0f))
        assertEquals("one being erased is passed over", "under", Tapes.topAt(list, 150f, 100f, 0f, skip = setOf("over")))
        assertNull(Tapes.topAt(list, 150f, 200f, 0f))
        assertEquals(listOf("under", "over"), Tapes.touched(list, 150f, 100f, 2f))
        assertEquals(listOf("over"), Tapes.touched(list, 150f, 100f, 2f, skip = setOf("under")))
        assertEquals("the eraser's radius reaches", listOf("under"), Tapes.touched(list, 50f, 125f, 16f))
    }
}
