package dev.n0bridge.n0te

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.inkDefaults

/** Pen and marker each have their own palettes and widths, the same as the core's (n0te Tablet). */
class InkSetsTest {
    @Test fun theAppsPalettesAreTheCores() {
        for ((marker, names, palettes, widths) in listOf(
            Quad(false, Palettes.names, Palettes.defaults, Ui.widths.toFloatArray()),
            Quad(true, Palettes.markerNames, Palettes.markerDefaults, Palettes.markerWidths),
        )) {
            val core = inkDefaults(marker)
            assertEquals(core.names, names)
            assertEquals(core.palettes.map { p -> p.map { it.toInt() } }, palettes.map { it.toList() })
            assertArrayEquals(core.widths.toFloatArray(), widths, 1e-6f)
            assertEquals(core.presets.map { it.toInt() }, Palettes.presets)
        }
    }

    @Test fun eachSetKeepsItsOwnColourAndWidth() {
        val pen = Tools.InkSet(false, Palettes.names, Palettes.defaults, Ui.widths.toFloatArray())
        val marker = Tools.InkSet(true, Palettes.markerNames, Palettes.markerDefaults, Palettes.markerWidths)
        pen.color = 2; pen.width = 3
        marker.color = 4; marker.width = 0
        assertEquals(Palettes.defaults[0][2], pen.ink())
        assertEquals(Palettes.markerDefaults[0][4], marker.ink())
        assertEquals(5f, pen.widthNow())
        assertEquals(1.4f, marker.widthNow())
        // Highlighter colours: light ones (the marker draws see-through).
        assertTrue(Palettes.markerDefaults[0].all { c -> ((c shr 16) and 0xFF) + ((c shr 8) and 0xFF) + (c and 0xFF) > 255 })
        marker.free = 0xFF123456.toInt()
        assertEquals(0xFF123456.toInt(), marker.ink())
        assertEquals("m_", marker.key)
        assertEquals("", pen.key)
    }

    @Test fun favouritePensShowTheLineTheyDraw() {
        val brush = uniffi.n0te_ffi.favouriteLine(false, "BRUSH", 2f, 1u)
        val marker = uniffi.n0te_ffi.favouriteLine(true, "FOUNTAIN", 2f, 0u)
        assertEquals(0, brush.segments.size % 5)
        assertTrue(brush.segments.size > 5 && brush.alpha == 1f)
        assertEquals(5, marker.segments.size)
        assertTrue(marker.alpha < 1f)
    }

    private data class Quad(val marker: Boolean, val names: List<String>, val palettes: List<IntArray>, val widths: FloatArray)
}
