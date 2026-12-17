package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Following in the guests menu: who follows this view, which switch can change, the chip. */
class FollowTest {
    /** Following eases (core `follow` through the FFI): part of the way each frame, far away a jump. */
    @Test
    fun followingEasesThereFrameByFrameAndJumpsFromFarAway() {
        var cur = listOf(300f, 400f, 1f)
        val to = listOf(300f, 700f, 1.2f)
        val first = uniffi.n0te_ffi.followStep(cur, to, 1f / 60, 1200f, 800f)
        assertTrue("a little, not all the way: $first", first[1] > 400f && first[1] < 480f && first[3] == 0f)
        var frames = 0
        while (frames < 120) {
            val r = uniffi.n0te_ffi.followStep(cur, to, 1f / 60, 1200f, 800f)
            cur = r.take(3)
            frames++
            if (r[3] == 1f) break
        }
        assertEquals(to, cur)
        assertTrue("smooth but quick: $frames frames", frames in 10..70)
        val far = uniffi.n0te_ffi.followStep(listOf(0f, 0f, 1f), listOf(0f, 9000f, 1f), 1f / 60, 1200f, 800f)
        assertEquals(listOf(0f, 9000f, 1f, 1f), far)
    }

    @Test
    fun aGuestFollowsWhenEveryoneDoesOrItAlone() {
        assertTrue(Follow.leads(all = true, guests = emptyList(), guest = "mia"))
        assertTrue(Follow.leads(all = false, guests = listOf("ben", "mia"), guest = "mia"))
        assertFalse(Follow.leads(all = false, guests = listOf("ben"), guest = "mia"))
    }

    @Test
    fun oneGuestsSwitchIsFixedWhileEveryoneFollows() {
        assertFalse(Follow.leadSwitchable(all = true))
        assertTrue(Follow.leadSwitchable(all = false))
    }

    @Test
    fun beingLedGoesBeforeFollowingAndCantBeStopped() {
        assertEquals("● Alex führt" to false, Follow.chip(ledBy = "Alex", following = "Alex"))
        assertEquals("● Folgt Mia" to true, Follow.chip(ledBy = null, following = "Mia"))
        assertNull(Follow.chip(ledBy = null, following = null))
    }

    @Test
    fun theOwnerIsToldWhoFollowsNow() {
        assertEquals("Mia folgt dir", Follow.told("Mia", on = true))
        assertEquals("Mia folgt dir nicht mehr", Follow.told("Mia", on = false))
        assertEquals("Alle folgen dir", Follow.told(null, on = true))
        assertEquals("Alle folgen dir nicht mehr", Follow.told(null, on = false))
    }

    /** 0.53.0: one guest's following as one of three (the guest following me shows first). */
    @Test
    fun aGuestsFollowingIsOneOfThree() {
        assertEquals(listOf("Aus", "Ich folge", "Folgt mir"), Follow.MODES)
        assertEquals(0, Follow.mode(following = false, led = false))
        assertEquals(1, Follow.mode(following = true, led = false))
        assertEquals(2, Follow.mode(following = false, led = true))
        assertEquals(2, Follow.mode(following = true, led = true))
        assertEquals("M", Follow.initial("mia"))
        assertEquals("Ö", Follow.initial(" öz"))
        assertEquals("?", Follow.initial(""))
    }

    /** 0.53.0: the invite's validity picked shows as picked (before, only "Unbegrenzt" could). */
    @Test
    fun theValidityPickedShows() {
        val week = 1_800_000_000uL
        assertTrue(Follow.expiryPicked(7, week, 7u))
        assertFalse(Follow.expiryPicked(1, week, 7u))
        assertFalse(Follow.expiryPicked(30, week, 7u))
        assertFalse(Follow.expiryPicked(0, week, 7u))
        assertTrue(Follow.expiryPicked(0, 0uL, 0u))
        assertTrue("without an end: Unbegrenzt, also from an older engine", Follow.expiryPicked(0, 0uL, null))
        assertFalse("another date: none", Follow.expiryPicked(7, week, null))
        assertFalse(Follow.expiryPicked(1, 0uL, 0u))
    }
}
