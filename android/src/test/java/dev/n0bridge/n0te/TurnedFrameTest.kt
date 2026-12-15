package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TurnedFrameTest {
    private fun near(a: FloatArray, x: Float, y: Float) {
        assertEquals(x, a[0], 1e-3f); assertEquals(y, a[1], 1e-3f)
    }

    @Test fun aQuarterTurnedPictureHasItsKnobOnTheSideThatWasItsTop() {
        // 100 × 40 about (50, 20), a quarter turn clockwise: its top side faces right now.
        val f = TurnedFrame(50f, 20f, 100f, 40f, (Math.PI / 2).toFloat())
        near(f.topMiddle(), 70f, 20f)
        near(f.knob(30f), 100f, 20f)
        val q = f.corners()
        near(floatArrayOf(q[0], q[1]), 70f, -30f)
        near(floatArrayOf(q[4], q[5]), 30f, 70f)
        assertTrue(f.contains(50f, 65f))
        assertFalse(f.contains(80f, 60f))
        // A slanted frame: a corner of the upright box around it is not in it.
        val t = TurnedFrame(0f, 0f, 100f, 20f, 0.5f)
        val q2 = t.corners()
        val maxX = maxOf(q2[0], q2[2], q2[4], q2[6]); val minY = minOf(q2[1], q2[3], q2[5], q2[7])
        assertFalse(t.contains(maxX - 1f, minY + 1f))
        assertTrue(t.contains(0f, 0f))
        val g = f.grown(5f)
        assertEquals(110f, g.w, 1e-3f); assertEquals(50f, g.h, 1e-3f)
        near(f.local(70f, 20f), 0f, -20f)
    }

    @Test fun builtFromTheCoresCornersAndNoneWhenUpright() {
        val f = TurnedFrame(50f, 20f, 100f, 40f, 0.5f)
        val back = TurnedFrame.of(f.corners().toList(), 0.5f)!!
        assertEquals(50f, back.cx, 1e-3f); assertEquals(20f, back.cy, 1e-3f)
        assertEquals(100f, back.w, 1e-3f); assertEquals(40f, back.h, 1e-3f)
        assertNull(TurnedFrame.of(f.corners().toList(), 0f))
    }
}
