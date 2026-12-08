package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Following in the guests menu: who follows this view, which switch can change, the chip. */
class FollowTest {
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
}
