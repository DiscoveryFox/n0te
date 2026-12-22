package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Einstellungen 1.0 on Android: the areas from the core's index, values as they read, the log, the pen page. */
class SettingsModelTest {
    private val all = uniffi.n0te_ffi.settingsEntries(SettingsModel.PLATFORM, false)

    @Test fun theStiftAreaHasTheBoardsCards() {
        val cards = SettingsModel.cards(all, "pen", "")
        assertEquals(listOf("", "Seine Tasten", "Beim Schreiben", "Stifte", ""), cards.map { it.first })
        assertEquals(listOf("pen_button", "pen_button2", "pen_eraser_end"), cards[1].second.map { it.key })
        assertEquals(listOf("pen_only", "hover_cursor", "write_flow", "palm_mm"), cards[2].second.map { it.key })
        // What the tablet can't offer goes, and a card left empty goes with it.
        val noButtons = SettingsModel.cards(all, "pen", "") { !it.key.startsWith("pen_button") && it.key != "pen_eraser_end" }
        assertFalse(noButtons.any { it.first == "Seine Tasten" })
        // A topic's own page.
        assertEquals(listOf("pencil_grain", "pencil_softness", "pencil_opacity"), SettingsModel.cards(all, "pen", "pencil").flatMap { p -> p.second.map { it.key } })
        // Only Android's: no touchpad, no laptop language.
        assertFalse(all.any { it.key == "momentum" || it.key == "language" })
    }

    @Test fun everyRowOfTheIndexHasAValueHereOrIsAPieceOfItsOwn() {
        for (e in all) if (e.kind in SettingsModel.VALUE_KINDS || e.kind == "text") assertTrue("${e.key} has a value on Android", SettingsModel.raw(e.key) != null)
        // Defaults as the app had them.
        assertEquals("erase", SettingsModel.raw("pen_button"))
        assertEquals("grid", SettingsModel.raw("paper"))
        assertEquals("card", SettingsModel.raw("hold_menu"))
        assertEquals("0", SettingsModel.raw("update_pre"))
        assertEquals("1", SettingsModel.raw("pen_only"))
        assertEquals("30", SettingsModel.raw("palm_mm"))
        // Selections have choices (the search engines from the browser's list).
        for (e in all.filter { it.kind == "select" || it.kind == "segments" }) assertTrue("${e.key} has choices", SettingsModel.choices(e).isNotEmpty())
    }

    @Test fun valuesReadAsPeopleSayThem() {
        val no = emptyList<Pair<String, String>>()
        assertEquals("An", SettingsModel.shownValue("pen_only", "switch", "", "1", no))
        assertEquals("Aus", SettingsModel.shownValue("pen_only", "switch", "", "0", no))
        assertEquals("Markieren", SettingsModel.shownValue("pen_button", "select", "", "mark", listOf("erase" to "Radieren", "mark" to "Markieren")))
        assertEquals("30 mm", SettingsModel.shownValue("palm_mm", "counter", "mm", "30", no))
        assertEquals("70 %", SettingsModel.shownValue("pencil_grain", "slider", "%", "0.7", no))
        assertEquals("Aus", SettingsModel.shownValue("jump_zoom", "slider", "%", "0", no))
        assertEquals("6,0 mm", SettingsModel.shownValue("spacing", "slider", "mm", "17", no))
        assertEquals("13 mm", SettingsModel.shownValue("page_gap_v", "slider", "mm", "36", no))
        assertEquals("30", SettingsModel.num(30f))
        assertEquals("0.7", SettingsModel.num(0.7f))
    }

    @Test fun aCounterStepsInsideItsRange() {
        assertEquals("31", SettingsModel.step("30", 1, 15f, 50f, 1f))
        assertEquals("29", SettingsModel.step("30", -1, 15f, 50f, 1f))
        assertNull(SettingsModel.step("50", 1, 15f, 50f, 1f))
        assertNull(SettingsModel.step("15", -1, 15f, 50f, 1f))
        // A value from the old slider lands on the next step.
        assertEquals("28", SettingsModel.step("27.3", 1, 15f, 50f, 1f))
    }

    @Test fun theLogKeepsEachChangeAndUndoesExactlyOne() {
        var log = uniffi.n0te_ffi.settingsLogRecord("", "pen_button2", "erase", "mark", "Radieren", "Markieren", 1_000uL)
        log = uniffi.n0te_ffi.settingsLogRecord(log, "page_numbers", "0", "1", "Aus", "An", 600_000uL)
        val c = uniffi.n0te_ffi.settingsLogChanges(log)
        assertEquals(listOf("page_numbers", "pen_button2"), c.map { it.key })
        assertEquals("Radieren" to "Markieren", c[1].was to c[1].now)
        log = uniffi.n0te_ffi.settingsLogUndo(log, 1u)
        assertEquals(listOf("page_numbers"), uniffi.n0te_ffi.settingsLogChanges(log).map { it.key })
        // "Oft gebraucht": what was changed, then the core's defaults (only what the tablet has).
        assertEquals(listOf("pen_button2", "page_numbers", "pen_only"), uniffi.n0te_ffi.settingsOften(log, listOf("pen_only", "page_numbers", "pen_button2"), 3u))
    }

    @Test fun theSearchFindsTheEraserByOtherWords() {
        for (q in listOf("radier", "Gummi", "löschen", "Stift & Eingabe")) {
            val f = uniffi.n0te_ffi.settingsSearch(q, SettingsModel.PLATFORM, false, emptyList())
            assertTrue("$q: ${f.hits.map { it.key }}", f.hits.isNotEmpty())
        }
        val f = uniffi.n0te_ffi.settingsSearch("radier", SettingsModel.PLATFORM, false, emptyList())
        assertEquals("pen_eraser_end", f.hits[0].key)
        assertEquals(0 to 6, f.hits[0].markStart to f.hits[0].markEnd)
    }

    @Test fun thePenPageErasesWhatTheEraserTouches() {
        val xs = floatArrayOf(0f, 100f, 100f); val ys = floatArrayOf(0f, 0f, 100f)
        assertTrue(PenPage.touches(xs, ys, 3, 50f, 8f, 10f))
        assertTrue("the second segment", PenPage.touches(xs, ys, 3, 108f, 50f, 10f))
        assertFalse(PenPage.touches(xs, ys, 3, 50f, 50f, 10f))
        assertTrue("a dot", PenPage.touches(floatArrayOf(5f), floatArrayOf(5f), 1, 8f, 9f, 6f))
    }

    @Test fun thePenDisplayComesFromTheCore() {
        val d = uniffi.n0te_ffi.penDots(374f, 400f, 1u, false, 0.5f)
        assertEquals(d.xs.size, d.parts.size)
        assertTrue("button 1 lit", d.parts.indices.any { d.parts[it].toInt() == 7 && d.lit[it].toInt() == 1 })
        val w = uniffi.n0te_ffi.penWords("input", 1u, "erase", false)
        assertEquals(Triple("Taste 1", "radiert", true), Triple(w.first, w.second, w.red))
        assertEquals("Halte ihn", uniffi.n0te_ffi.penWords("waiting", 0u, "none", false).first)
    }

    @Test fun devicesAreToldApartByTheirNames() {
        fun kind(name: String) = deviceTile(name, true, 0uL, "", 0).kind
        assertEquals("ipad", kind("Alex' iPad"))
        assertEquals("pc", kind("Windows-PC"))
        assertEquals("laptop", kind("ThinkPad"))
        assertEquals("tablet", kind("Galaxy Tab S9"))
        // One that tells nothing (0.53) is simply connected.
        assertEquals("Verbunden", deviceTile("ThinkPad", true, 0uL, "", 0).line1)
        assertEquals("12 Änderungen warten", deviceTile("iPad", false, 5uL, "", 12).line2)
    }
}
