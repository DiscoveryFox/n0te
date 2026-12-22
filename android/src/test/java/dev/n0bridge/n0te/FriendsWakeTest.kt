package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

class FriendsWakeTest {
    @Test
    fun nothingRunsWithoutFriends() {
        assertEquals(FriendsWake.Plan.Nothing, FriendsWake.plan(0, false))
        // "Sofort" left on, and the last friend is gone.
        assertEquals(FriendsWake.Plan.Nothing, FriendsWake.plan(0, true))
        assertEquals(FriendsWake.Plan.Look, FriendsWake.plan(900, false))
        assertEquals(FriendsWake.Plan.Line, FriendsWake.plan(900, true))
    }
}
