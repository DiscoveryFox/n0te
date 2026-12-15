package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.laserColour
import uniffi.n0te_ffi.laserLook
import uniffi.n0te_ffi.laserPreview

/** The laser's look: the choices (from the core), made safe, others' looks and the fallbacks. */
class LaserTest {
    private val green = 0xFF30D158.toInt()

    @Test fun theChoicesComeFromTheCoreAndTheDefaultIsTheRedShortOne() {
        assertEquals(6, Laser.colours.size)
        assertEquals(0xFFFF3B30.toInt(), Laser.red)
        assertEquals(Laser.red, Laser.colours[0])
        assertEquals(listOf(0.7f, 1f, 1.6f), Laser.sizes)
        assertEquals(listOf("dot", "short", "long", "keep", "hover", "hold"), Laser.trails)
        assertEquals(listOf("Nur Punkt", "Kurz", "Lang", "Ganzer Weg", "Solange der Stift da ist", "Bis Taste"), Laser.trails.map { Laser.trailName(it) })
        // The two that keep what was pointed until let go, as the core says.
        assertEquals(Laser.trails.map { uniffi.n0te_ffi.laserTrailStays(it) }, Laser.trails.map { Laser.stays(it) })
        assertEquals(listOf("hover", "hold"), Laser.trails.filter { Laser.trailNote(it) != null })
        assertEquals(listOf("Klein", "Mittel", "Groß"), Laser.sizes.indices.map { Laser.sizeName(it) })
        // Nothing set (settings not loaded): red, standard size, short trail.
        assertEquals(Laser.Look(Laser.red, 1f, "short"), Laser.own)
    }

    /** "Bis Taste": another device's strokes stay, without a dot, until it lets go of them; then they fade. */
    @Test fun strokesThatStayGoWhenLetGo() {
        val r = uniffi.n0te_ffi.LaserReplay()
        fun stroke(y: Float, t0: Float) = (0 until 10).flatMap { listOf(it * 5f, y, t0 + it * 16f) }
        r.stays(true)
        r.add(stroke(0f, 1000f), false, 100f)
        r.add(stroke(40f, 3000f), false, 2100f)
        val held = r.looks(60_000f, "hold", 1f, 1f)
        assertEquals(2, held.size)
        assertEquals(true, held.all { it.dot.isEmpty() && !it.gone })
        r.release(60_000f)
        val gone = r.looks(70_000f, "hold", 1f, 1f)
        assertEquals(true, gone.last().gone)
        // This tablet's own stroke that stays: whole, no dot, until let go.
        val own = uniffi.n0te_ffi.laserKeptLook(stroke(0f, 0f), 60_000f, -1f, "hover", 1f, 1f)
        assertEquals(true, own.dot.isEmpty() && own.core.isNotEmpty() && !own.gone)
    }

    @Test fun hostileValuesAreMadeSafe() {
        assertEquals(Laser.Look(0xFF00FF00.toInt(), 1f, "short"), Laser.look(0x0000FF00, Float.NaN, "sparkle"))
        assertEquals(4f, Laser.look(green, 99f, "dot").size)
        assertEquals(0.25f, Laser.look(green, 0f, "dot").size)
    }

    @Test fun othersAreDrawnAsTheyToldElseRedWithThisTabletsTrail() {
        Laser.heard("tab", green, 1.6f, "long")
        assertEquals(Laser.Look(green, 1.6f, "long"), Laser.shown("tab", Laser.red))
        // Automatic (a guest who chose nothing): its guest colour stays.
        val auto = laserColour("mia", true).toInt()
        Laser.heard("mia", 0, 0.7f, "dot")
        assertEquals(Laser.Look(auto, 0.7f, "dot"), Laser.shown("mia", auto))
        // An app that tells nothing (older than 0.48): red, standard size, this tablet's trail.
        assertEquals(Laser.Look(Laser.red, 1f, "short"), Laser.shown("old", Laser.red))
    }

    @Test fun theDotOnlyTrailDrawsNoTrailAndTheSizeScalesIt() {
        val samples = (0 until 10).flatMap { listOf(it * 5f, 0f, it * 16f) }
        val dot = laserLook(samples, 144f, -1f, "dot", 1.6f, 1f)
        assertTrue(dot.core.isEmpty() && dot.dot.size == 3)
        val small = laserLook(samples, 144f, -1f, "short", 0.7f, 1f)
        val large = laserLook(samples, 144f, -1f, "short", 1.6f, 1f)
        // The last piece's width at the pen: corners 2 and 3 (x, y at 4, 5 and 6, 7).
        fun width(q: List<Float>): Float { val i = q.size - 9; return kotlin.math.hypot(q[i + 2] - q[i + 4], q[i + 3] - q[i + 5]) }
        assertTrue(width(large.core) > width(small.core) * 2f)
        val preview = laserPreview(1f, "long", 200f, 56f)
        assertTrue(preview.core.isNotEmpty() && preview.dot.size == 3)
    }
}
