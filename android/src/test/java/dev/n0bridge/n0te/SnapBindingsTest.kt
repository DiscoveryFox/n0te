package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiLineStroke
import uniffi.n0te_ffi.FfiSnapOptions
import uniffi.n0te_ffi.SnapRest
import uniffi.n0te_ffi.snapOnHold
import uniffi.n0te_ffi.snapOnLift
import uniffi.n0te_ffi.snapStill

/**
 * Shapes and arrowheads come from the core (the same rules as n0te Tablet; the core's own tests
 * cover the recognisers): the bindings the view uses while the pen draws and when it lifts.
 */
class SnapBindingsTest {
    private val on = FfiSnapOptions(shapes = true, arrows = true, pen = true)

    /** A path through [pts] (x, y pairs), a sample every 5 pt, 8 ms apart, the pen resting [rest] samples at its end. */
    private fun path(vararg pts: Float, rest: Int = 10): FloatArray {
        val out = ArrayList<Float>()
        var t = 0f
        for (i in 0 until pts.size / 2 - 1) {
            val ax = pts[2 * i]; val ay = pts[2 * i + 1]; val bx = pts[2 * i + 2]; val by = pts[2 * i + 3]
            val steps = maxOf(1, (kotlin.math.hypot(bx - ax, by - ay) / 5f).toInt())
            for (k in 0 until steps) { val f = k.toFloat() / steps; out += listOf(ax + (bx - ax) * f, ay + (by - ay) * f, 0.5f, t); t += 8f }
        }
        repeat(rest + 1) { out += listOf(pts[pts.size - 2], pts[pts.size - 1], 0.5f, t); t += 8f }
        return out.toFloatArray()
    }

    @Test
    fun aHeldRectangleSnapsAndItsCornerFollowsThePen() {
        val rect = path(100f, 100f, 300f, 100f, 300f, 220f, 100f, 220f, 100f, 100f)
        val snap = snapOnHold(false, bytesOf(rect), snapStill(1f, 0f), emptyList(), on)
        assertNotNull(snap)
        assertEquals("rectangle", snap!!.kind)
        val held = snap.held!!
        assertNull("a little play", held.penAt(102f, 101f, 900u, 1f, 1f).samples)
        val moved = floatsOf(held.penAt(80f, 90f, 950u, 1f, 1f).samples!!)
        assertTrue(moved.size >= 16)
        // Lifting: only after a rest, and then the same shape (no held part).
        assertNull(snapOnLift(bytesOf(rect), 6f, 200u, emptyList(), on))
        assertEquals("rectangle", snapOnLift(bytesOf(rect), 6f, 700u, emptyList(), on)?.kind)
        assertNull("shapes off", snapOnHold(false, bytesOf(rect), 6f, emptyList(), on.copy(shapes = false)))
    }

    @Test
    fun aVeeAtALineEndWaitsForTheArrowHold() {
        val line = FfiLineStroke(listOf(100f, 198f, 300f, 204f), listOf(100f, 200f, 1f, 0f, 300f, 202f, -1f, 0f, 200f))
        val vee = path(282f, 186f, 302f, 199f, 279f, 217f, rest = 0)
        assertNull(snapOnHold(false, bytesOf(vee), 6f, listOf(line), on))
        val head = snapOnHold(true, bytesOf(vee), 6f, listOf(line), on)
        assertEquals("arrow", head?.kind)
        assertNull("an arrow stays as it is", head?.held)
    }

    @Test
    fun theRestSaysWhenToLookAgain() {
        val r = SnapRest(0f, 0f, 0u)
        assertEquals(500u, r.nextDue())
        assertNull(r.due(450u, true))
        assertEquals(0.toUByte(), r.due(500u, true))
        assertEquals(600u, r.nextDue())
        assertEquals(1.toUByte(), r.due(920u, true))
        assertTrue(r.moved(20f, 0f, 1000u, 6f))
        assertEquals(150u, r.heldMs(1150u))
        // A dense screen: a millimetre of glass is more than 6 px.
        assertEquals(6.3f, snapStill(2f, 12.6f), 1e-4f)
    }
}
