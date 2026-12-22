package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.ContinueOffer
import uniffi.n0te_ffi.FfiNow
import uniffi.n0te_ffi.FfiPlace

/** pkg G on Android: what goes to the other devices, their tiles, Weitermachen, a pair's views. */
class TogetherTest {
    private fun place(nb: String, sheet: String, page: Int, at: Long = 1_000) = FfiPlace(nb, "Analysis", sheet, page.toUInt(), listOf(0f, 100f, 595f, 500f), 1.4f, at.toULong())
    private fun now(p: FfiPlace?, last: FfiPlace? = p, closed: Boolean = false, moved: Long = 1_000) = uniffi.n0te_ffi.togetherNow("laptop", p, last, null, false, moved.toULong(), closed)

    @Test fun theSettingsHandedOverAreTheSharedTopicsOnly() {
        val v = Together.values()
        // What the board's topics hold, as the laptop writes it.
        assertEquals("grid", v["paper"])
        assertEquals("nothing", v["theme"])
        assertEquals("595x842", v["new_size"])
        assertEquals("17", v["grid_size"])
        assertEquals("erase", v["pen_button"])
        assertEquals(uniffi.n0te_ffi.barsShared(Settings.barsJson), v["bars"])
        assertEquals("device", v["bars_scope"])
        assertNotNull(v["web_reader_look"])
        // A device's own: its names, its pen, the paper's shown spacing (the three behind it go).
        for (k in listOf("display_name", "person_name", "pen_id", "update_mode", "update_token", "spacing", "web_history", "web_sync_marks")) assertFalse("$k stays here", k in v)
        // (The old line of the bar is only for an older n0te on this tablet.)
        assertFalse("toolbar" in v)
        // Every one belongs to a topic (or is the bar editor's own switch).
        for (k in v.keys) assertTrue("$k has a topic", k == "bars_scope" || uniffi.n0te_ffi.togetherTopicOf(k) != null)
    }

    /** A bar changed on the laptop shows here at once; the bar in use here stays this tablet's own. */
    @Test fun aBarChangedOnTheLaptopShowsHere() {
        val before = Settings.barsJson
        try {
            Settings.setBars(uniffi.n0te_ffi.barsAdd(before, "draw", null, false))
            val mine = Settings.bars.active
            val first = Settings.bars.bars.first { it.id != mine }.id
            val there = uniffi.n0te_ffi.barsRemove(uniffi.n0te_ffi.barsSetActive(Settings.barsJson, first), first, "select")
            val edit = BarEdit(null).apply { pick("undo") }
            val taken = Settings.barsFrom.intValue
            Together.takeBars(uniffi.n0te_ffi.barsShared(there))
            assertFalse(Bars.holds(Settings.bars.bars.first { it.id == first }, "select"))
            assertEquals(mine, Settings.bars.active)
            assertEquals(mine, edit.bar)
            assertEquals("an open editor hears of it", taken + 1, Settings.barsFrom.intValue)
            assertEquals("handed over again as taken", uniffi.n0te_ffi.barsShared(there), Together.more("bars"))
            // Not readable: they stay.
            Together.takeBars("{")
            assertEquals(uniffi.n0te_ffi.barsShared(there), Together.more("bars"))
        } finally { Settings.setBars(before) }
    }

    @Test fun aSizeFromElsewhereMustBeOne() {
        assertEquals(595f to 842f, Together.size("595x842"))
        assertNull(Together.size("595"))
        assertNull(Together.size("0x842"))
        assertNull(Together.size("NaNx842"))
    }

    @Test fun theTopicsStartAsDrawn() {
        val same = uniffi.n0te_ffi.togetherTopics(false).associate { it.name to it.same }
        assertEquals(mapOf("Design" to true, "Leisten" to false, "Stift und Gesten" to false, "Seiten, Papier und Ansicht" to true, "Browser" to true), same)
        assertTrue(Together.topicSame("design"))
        assertTrue(Together.keySame("paper"))
        assertFalse(Together.keySame("pen_button"))
        assertFalse("never leaves the device", Together.keySame("display_name"))
        assertTrue(Together.state.continueOffer && Together.state.clipEverywhere)
        // "Gilt für" shows where it means something.
        assertTrue(SettingsModel.syncs(SettingsModel.entry("paper")!!))
        assertFalse(SettingsModel.syncs(SettingsModel.entry("web_sync_marks")!!))
    }

    @Test fun aDevicesTileSaysWhatIsOpenThere() {
        val t = deviceTile("Laptop", true, 0uL, now(place("nb", "s4", 4)), 0)
        assertEquals("Analysis, Seite 4" to "Gerade abgeglichen", t.line1 to t.line2)
        assertEquals("nb", t.notebook)
        assertEquals(listOf(0f, 100f, 595f, 500f), t.viewport)
        assertEquals("Bibliothek", deviceTile("Laptop", true, 0uL, now(null), 0).line1)
        val off = deviceTile("Laptop", false, 5uL, now(place("nb", "s4", 4)), 1)
        assertNull("off: nothing to go on with from the tile", off.notebook)
        assertTrue(off.line1.startsWith("Seit "))
        assertEquals("Akku 82 %", uniffi.n0te_ffi.togetherBatteryLine(82u, false, false))
        assertEquals("Gilt auf 4 Geräten", uniffi.n0te_ffi.togetherAppliesLine(4u, false))
    }

    @Test fun weitermachenOffersTheOtherDevicesPlaceOnce() {
        val c = ContinueOffer()
        val there = listOf(FfiNow("d", now(null, place("nb", "s4", 4, at = 5_000), closed = true, moved = 5_000)))
        val o = c.front(null, 0uL, there, 6_000uL)
        assertNotNull("closed there, still where I was last", o)
        assertEquals("Analysis · Seite 4", TogetherText.offer(o!!, openHere = false))
        assertEquals("Seite 4", TogetherText.offer(o, openHere = true))
        assertEquals(Glyph.LAPTOP, TogetherText.glyph(o.kind))
        c.dismiss()
        assertNull("not again for the same place", c.front(null, 0uL, there, 7_000uL))
        // Already there: nothing to offer.
        assertNull(ContinueOffer().front(place("nb", "s4", 4), 0uL, there, 6_000uL))
    }

    @Test fun aPairFollowsAsItsRolesSay() {
        val mine = listOf(0f, 0f, 595f, 420f)
        // This one is the pen: it turns the page with the big screen, and keeps its own zoom on it.
        assertNull(uniffi.n0te_ffi.togetherPairView(2u, "a", mine, "a", listOf(0f, 300f, 595f, 700f), 595f, 842f, 1.4f, 0uL, 9_000uL))
        assertNotNull(uniffi.n0te_ffi.togetherPairView(2u, "a", mine, "b", listOf(0f, 300f, 595f, 700f), 595f, 842f, 1.4f, 0uL, 9_000uL))
        // Moved by hand a moment ago: this one leads.
        assertNull(uniffi.n0te_ffi.togetherPairView(0u, "a", mine, "b", mine, 595f, 842f, 1.4f, 8_500uL, 9_000uL))
        // The pen here asks the other to be the big screen, and the other way round.
        assertEquals(Together.SCREEN, uniffi.n0te_ffi.togetherRole(uniffi.n0te_ffi.togetherMode(Together.PEN.toUByte())).toInt())
        assertEquals(Together.PEN, uniffi.n0te_ffi.togetherRole(uniffi.n0te_ffi.togetherMode(Together.SCREEN.toUByte())).toInt())
        assertEquals("Schreibfläche für Laptop", TogetherText.pair(Together.PEN, "Laptop"))
        // The big screen: written out of sight, it goes there; in sight, it stays.
        assertNull(uniffi.n0te_ffi.togetherPairInk(mine, 200f, 595f, 842f, 1.4f))
        assertNotNull(uniffi.n0te_ffi.togetherPairInk(mine, 780f, 595f, 842f, 1.4f))
    }
}
