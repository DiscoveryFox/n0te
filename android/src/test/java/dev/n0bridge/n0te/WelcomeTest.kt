package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The first start (Welcome) and the configuration in the cloud (AppConfig): their rules. */
class WelcomeTest {
    @Test fun onlyAFreshAppIsAsked() {
        assertTrue(Welcome.fresh(welcomed = false, notebooks = 0, nameAsked = false, newsSeen = false))
        assertFalse(Welcome.fresh(true, 0, false, false))
        assertFalse(Welcome.fresh(false, 3, false, false))
        assertFalse(Welcome.fresh(false, 0, true, false))
        assertFalse(Welcome.fresh(false, 0, false, true))
    }

    @Test fun theStepsFollowTheCloud() {
        fun step(state: String?, setup: Boolean = true, login: Boolean = false, asked: Boolean = false) = Welcome.step(true, state, setup, login, asked)
        assertEquals(Welcome.Step.STARTING, Welcome.step(false, null, false, false, false))
        assertEquals(Welcome.Step.OFFER, step(null))
        assertEquals(Welcome.Step.SIGNING_IN, step(null, login = true))
        assertEquals(Welcome.Step.CONNECTING, step("connecting"))
        assertEquals(Welcome.Step.LOCKED, step("locked"))
        assertEquals(Welcome.Step.CHOOSE, step("ok"))
        assertEquals(Welcome.Step.LOADING, step("ok", asked = true))
        assertEquals(Welcome.Step.LOADING, step("busy"))
        // An error shows also while loading; done only when the account is out of its setup.
        assertEquals(Welcome.Step.FAILED, step("error", asked = true))
        assertEquals(Welcome.Step.DONE, step("ok", setup = false, asked = true))
        assertEquals(Welcome.Step.DONE, step("busy", setup = false))
        // The whole device is here: the app starts again, and only then it is done.
        assertEquals(Welcome.Step.RESTART, Welcome.step(true, "ok", true, false, true, restart = true))
        assertEquals(Welcome.Step.DONE, Welcome.step(true, "ok", false, false, false, restart = false))
    }

    @Test fun aResetDeviceIsKnownByItsModel() {
        fun old(id: String, model: String, at: Long) = Welcome.Old(id, id, model, at, 0)
        val l = listOf(old("phone", "P", 9), old("a", "Tab", 3), old("b", "Tab", 5))
        assertEquals("b", Welcome.same(l, "Tab")?.device)
        assertNull(Welcome.same(l, "Other"))
        assertNull(Welcome.same(emptyList(), "Tab"))
    }

    @Test fun anOlderStateCanBePicked() {
        val o = Welcome.Old("tab", "Tab", "T", 900, 5, listOf(800L to 4L, 700L to 3L))
        assertEquals(900L to 5L, o.state(null))
        assertEquals(700L to 3L, o.state(700))
        assertEquals("gone meanwhile", 900L to 5L, o.state(1))
        assertEquals(listOf("setup", "g", "on", "tab", "700"), Welcome.command("g", true, "tab", 700))
        assertEquals(listOf("setup", "g", "on", "tab"), Welcome.command("g", true, "tab", null))
        assertEquals(listOf("setup", "g", "on"), Welcome.command("g", true, null, 700))
        assertEquals(listOf("setup", "g", "off"), Welcome.command("g", false, "tab", 700))
    }

    @Test fun keysAndHistoryStayOnTheDevice() {
        for (k in listOf("update_token", "other_token", "client_secret", "web_history", "web_tabs", "settings_log", "welcome_done", "welcome_after")) assertFalse(k, AppConfig.goes(k))
        for (k in listOf("theme", "bars", "fav", "web_bookmarks", "person_name", "palm_mm", "p0ink3")) assertTrue(k, AppConfig.goes(k))
    }

    @Test fun preferencesKeepTheirTypes() {
        for (v in listOf<Any>(true, false, 0.62f, -3, 1L shl 40, "", "b1", "a\u001fb;c|d", "ä\n€")) assertEquals(v, AppConfig.unpack(AppConfig.pack(v)!!))
        assertNull(AppConfig.pack(null))
        for (s in listOf("", "fNaN", "ix", "?1")) assertNull(s, AppConfig.unpack(s))
    }

    @Test fun takingOverChangesOnlyWhatDiffers() {
        val now = mapOf<String, Any?>("theme" to "nothing", "decor_show" to false, "palm_mm" to 30f, "update_token" to "mine")
        val then = mapOf("theme" to "snight", "palm_mm" to "f30.0", "update_token" to "stheirs", "hold_pen" to "b1", "broken" to "?")
        assertEquals(mapOf("decor_show" to null, "theme" to "night", "hold_pen" to true), AppConfig.changes(now, then))
    }
}
