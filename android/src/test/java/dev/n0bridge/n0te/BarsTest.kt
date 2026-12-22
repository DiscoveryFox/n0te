package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.*

/** The bars (1.0, core bars.rs and bar_layout.rs) as the app and its editor use them. */
class BarsTest {
    private val fresh = barsLoad(null, null)
    private fun bar(json: String, id: String = barsView(json, false).active) = barsView(json, false).bars.first { it.id == id }
    private val screen = FfiBarView(1280f, 800f, false)
    private val blue = FfiPen("FOUNTAIN", 0x1F4FD8u, 1.4f, 0u)

    /** Nobody loses a bar with the update: untouched it is the one from before, row for row. */
    @Test fun theUpdateKeepsTheBar() {
        val was = toolbarRows(toolbarDefault(), toolbarIds(), true, false)
        val d = bar(fresh)
        val now = barsRows(fresh, d.id, Bars.has, true, false).map { r -> r.map { id -> d.buttons.firstOrNull { it.id == id }?.kind ?: "|" }.map { if (it == "divider") "|" else it } }
        // (The board's button was never on the tablet.)
        assertEquals(was.map { r -> r.filter { it != "board" } }, now)
        assertEquals(6, d.colors.toInt())
        assertEquals(4, d.widths.toInt())
        assertEquals("top", d.place)
        assertEquals("auto", d.rows)
        assertFalse(Bars.flows(d) || d.folded || d.hideWriting)
        // A guest who may only read: the outline's part.
        assertEquals(Bars.nav, barsRows(fresh, d.id, Bars.nav, false, false)[0])
    }

    /** What the user arranged before comes over: hidden things, rows, counts; the old switches too. */
    @Test fun anArrangedBarComesOver() {
        var old = toolbarWithShown(toolbarMigrated(listOf("tool_marker", "tool_tape")), "title", false)
        old = toolbarWithLower(old, "undo", true).copy(colors = 3u, widths = 2u, oneRow = true, scroll = false)
        val json = barsLoad(null, toolbarText(old))
        val d = bar(json)
        for (gone in listOf("marker", "tape", "title")) assertFalse(gone, Bars.holds(d, gone))
        assertTrue(d.buttons.first { it.kind == "undo" }.lower)
        assertEquals(listOf(3, 2), listOf(d.colors.toInt(), d.widths.toInt()))
        assertEquals("one", d.rows)
        // And back into the line an older n0te reads.
        val again = toolbarParse(barsLegacy(json))
        assertFalse(toolbarShown(again, "marker"))
        assertTrue(toolbarShown(again, "select"))
        assertEquals(3, again.colors.toInt())
        // Stored bars win over the old line; broken ones fall back to it.
        assertEquals(json, barsLoad(json, toolbarText(toolbarDefault())))
        assertFalse(Bars.holds(bar(barsLoad("{", toolbarText(old))), "marker"))
    }

    @Test fun everyTileHasAnIconAndLandsInTheBar() {
        val tiles = barsTiles(null, "", false)
        for (t in tiles) {
            assertTrue(t.name, t.name.isNotBlank())
            assertNotNull("${t.name}: ${t.glyph}", runCatching { Glyph.valueOf(t.glyph) }.getOrNull())
            val r = barsTapTile(fresh, bar(fresh).id, FfiDragged("", t.kind, t.pen), null)
            assertTrue(t.name, r.id.isNotEmpty())
        }
        assertEquals(tiles.size, listOf("pens", "tools", "insert", "actions").sumOf { barsTiles(it, "", false).size })
        assertTrue(barsTiles(null, "geod", false).any { it.kind == "set_square" })
        assertTrue(barsTiles(null, "xyz", false).isEmpty())
        // Every kind has an icon and the touches' choices.
        for (k in Bars.has) {
            val kind = barsKind(k, false)!!
            assertNotNull(k, runCatching { Glyph.valueOf(kind.glyph) }.getOrNull())
            for (e in barsEvents(k, false)) assertTrue("$k ${e.key}", barsChoices(k, e.key, false).isNotEmpty())
        }
    }

    /** A tile dragged into a gap, a button along the bar and out of it, a dropped one in a Fach. */
    @Test fun theEditorsDrag() {
        val id = bar(fresh).id
        val tile = FfiDragged("", "mark", null)
        val geo = barsGeo(fresh, id, screen, null, null, null)!!
        val undo = geo.spots.first { it.id == "undo" }.area
        val to = barsLand(fresh, id, screen, tile, null, undo.x + 2, undo.y + undo.h / 2)
        assertEquals("gap", to.what)
        assertNotNull("the gap shows", barsGeo(fresh, id, screen, null, to, null)!!.gap)
        val put = barsDrop(fresh, id, screen, tile, to)
        val order = bar(put.json).buttons.map { it.id }
        assertEquals(order.indexOf("undo") - 1, order.indexOf(put.id))
        // Out of the bar it is taken out, "Zurück" stays.
        val what = FfiDragged(put.id, "mark", null)
        val out = barsLand(put.json, id, screen, what, null, 640f, 600f)
        assertEquals("out", out.what)
        assertFalse(Bars.holds(bar(barsDrop(put.json, id, screen, what, out).json), "mark"))
        assertTrue(Bars.holds(bar(barsDrop(fresh, id, screen, FfiDragged("back", "back", null), out).json), "back"))
        // A Fach takes what is let go on it.
        val f = barsTapTile(fresh, id, FfiDragged("", "fach", null), null)
        val at = barsGeo(f.json, id, screen, null, null, f.id)!!
        val box = at.spots.first { it.id == f.id }.area
        val into = barsLand(f.json, id, screen, tile, null, box.x + box.w / 2, box.y + box.h / 2)
        assertEquals("fach", into.what)
        assertEquals(f.id, into.fach)
        assertTrue(bar(barsDrop(f.json, id, screen, tile, into).json).buttons.first { it.id == f.id }.inner.any { it.kind == "mark" })
        assertNotNull(at.popover)
    }

    @Test fun whatATouchDoes() {
        val b = Bars.plain("marker").copy(again = "menu", double = "undo")
        assertEquals("tap", Bars.event(b, false, null, 1000))
        assertEquals("again", Bars.event(b, true, null, 1000))
        assertEquals("double", Bars.event(b, true, "marker" to 800L, 1000))
        assertEquals("again", Bars.event(b, true, "marker" to 500L, 1000))
        assertEquals("tap", Bars.event(b, false, "pen" to 900L, 1000))
        assertEquals("nothing for it", "tap", Bars.event(b.copy(double = "none"), false, "marker" to 900L, 1000))
        assertEquals("undo", Bars.action(b, "double"))
        assertEquals("menu", Bars.action(b, "again"))
        // Pulled sideways: thicker, thinner, never past the ends.
        assertEquals(1f, Bars.pulled(1f, 0f))
        assertTrue(Bars.pulled(1f, 80f) > 1.5f && Bars.pulled(1f, -80f) < 0.7f)
        assertEquals(24f, Bars.pulled(20f, 4000f))
    }

    @Test fun aPenOfItsOwn() {
        val f = Bars.favourite(blue)
        assertTrue(Bars.writesAs(blue, f))
        assertFalse(Bars.writesAs(blue, f.copy(color = 0xFF000000.toInt())))
        assertFalse(Bars.writesAs(blue, f.copy(width = 2f)))
        assertFalse(Bars.writesAs(blue, null))
        // A marker is its colour and width.
        val m = barsPenAs(blue, "MARKER")
        assertTrue(Bars.favourite(m).marker)
        assertTrue(Bars.writesAs(m, Bars.favourite(m).copy(dash = 2)))
    }

    @Test fun rulesAndPlaces() {
        val two = barsAdd(fresh, "empty", null, false)
        val other = barsView(two, false).active
        val first = barsView(two, false).bars.first().id
        var json = barsSetActive(two, first)
        json = barsSetRule(json, null, "folder", "Schule/Mathe", other, true, false)
        assertEquals(other, barsPick(json, "Schule/Mathe", false, false, false).bar)
        assertTrue(barsPick(json, "Schule/Mathe", false, false, false).small)
        assertEquals(first, barsPick(json, "Schule", false, false, false).bar)
        assertEquals(first, barsPick(barsSetRule(json, 0u, "folder", "", "", false, true), "Schule/Mathe", false, false, false).bar)
        // Left-handed: a bar at the left stands at the right.
        val left = bar(barsSetBar(fresh, bar(fresh).id, FfiBarSet(null, "left", null, null, null, null, null, null, null, null)))
        assertEquals("left", Bars.place(left, false))
        assertEquals("right", Bars.place(left, true))
        assertEquals("float", barsDockAt(1280f, 800f, 640f, 400f, 120f).place)
        assertEquals("bottom", barsDockAt(1280f, 800f, 640f, 780f, 120f).place)
    }

    @Test fun aSharedBarComesIn() {
        val text = barsShare(fresh, bar(fresh).id)!!
        val json = barsImport(fresh, text)!!
        assertEquals(barsView(fresh, false).bars.size + 1, barsView(json, false).bars.size)
        assertNull(barsImport(fresh, "nichts"))
    }

    @Test fun theTimersWords() {
        assertEquals("25:00", barsTimerText(1500u))
        assertEquals("0:00", barsTimerText(0u))
        assertFalse(BarTimer.runs)
    }
}
