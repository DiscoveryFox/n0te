package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.toolbarCanHide
import uniffi.n0te_ffi.toolbarDefault
import uniffi.n0te_ffi.toolbarIds
import uniffi.n0te_ffi.toolbarMigrated
import uniffi.n0te_ffi.toolbarMoved
import uniffi.n0te_ffi.toolbarOldSwitches
import uniffi.n0te_ffi.toolbarParse
import uniffi.n0te_ffi.toolbarRows
import uniffi.n0te_ffi.toolbarSettingsInOutline
import uniffi.n0te_ffi.toolbarShown
import uniffi.n0te_ffi.toolbarText
import uniffi.n0te_ffi.toolbarWithLower
import uniffi.n0te_ffi.toolbarWithShown

/** "Leiste anpassen": the core's bar as the app uses it, the editor's names and its drag. */
class BarLayoutTest {
    @Test fun theDefaultBarIsTheOldOne() {
        val d = toolbarDefault()
        val two = toolbarRows(d, BarItems.has, true, false)
        assertEquals(listOf("back", "outline", "title", "settings", "split", "present", "|", "undo", "redo", "|", "hand", "instrument", "loupe", "add", "share"), two[0])
        assertEquals("pen", two[1].first())
        assertFalse("no board button on the tablet", toolbarRows(d, BarItems.has, false, false)[0].contains("board"))
        assertEquals(6, d.colors.toInt())
        assertEquals(4, d.widths.toInt())
        assertFalse(d.oneRow)
    }

    /** 0.53.0's Präsentieren: shown in a bar as it came, switched off in one the user arranged. */
    @Test fun presentComesQuietlyIntoAnArrangedBar() {
        val old = toolbarText(toolbarDefault()).replace("present,", "")
        assertTrue(toolbarShown(toolbarParse(old), "present"))
        val arranged = toolbarParse(old.replace("items=back,", "items=-title,back,").replaceFirst(",title,", ","))
        assertFalse(toolbarShown(arranged, "present"))
        assertTrue("listed after ⧉ in the editor", arranged.items.indexOfFirst { it.id == "present" } == arranged.items.indexOfFirst { it.id == "split" } + 1)
        assertEquals("Präsentieren", BarItems.label("present"))
    }

    @Test fun theOldSwitchesCarryOver() {
        // tool_marker and tool_tape were switched off before the bar could be arranged.
        val off = listOf("tool_marker", "tool_tape")
        assertTrue(toolbarOldSwitches().containsAll(off + listOf("tool_lasso", "tool_ruler", "tool_loupe", "tool_laser", "tool_favourites")))
        val b = toolbarMigrated(off)
        assertFalse(toolbarShown(b, "marker"))
        assertFalse(toolbarShown(b, "tape"))
        assertTrue(toolbarShown(b, "select"))
        assertEquals(toolbarDefault(), toolbarMigrated(emptyList()))
    }

    @Test fun editsSurviveASave() {
        var b = toolbarWithShown(toolbarDefault(), "title", false)
        b = toolbarWithLower(b, "undo", true)
        b = toolbarMoved(b, 6u, 0u)
        b = b.copy(colors = 3u, widths = 2u, oneRow = true)
        assertEquals(b, toolbarParse(toolbarText(b)))
        // Rows too wide: as the app does it (unset: Android slides them), slide, or flow on.
        assertEquals(null, b.scroll)
        for (s in listOf(true, false)) assertEquals(b.copy(scroll = s), toolbarParse(toolbarText(b.copy(scroll = s))))
        assertEquals("pen", b.items[0].id)
        val row = toolbarRows(b, BarItems.has, false, false)[0]
        assertFalse(row.contains("title"))
        assertEquals("pen", row[0])
        // Back can't go; settings goes into the outline.
        assertFalse(toolbarCanHide("back"))
        assertTrue(toolbarShown(toolbarWithShown(b, "back", false), "back"))
        val noGear = toolbarWithShown(b, "settings", false)
        assertTrue(toolbarSettingsInOutline(noGear))
        assertFalse(toolbarSettingsInOutline(toolbarWithShown(noGear, "outline", false)))
    }

    @Test fun whileTypingTheTextToolsStandWhereThePensAre() {
        val rows = toolbarRows(toolbarDefault(), BarItems.has, true, true)
        assertEquals(listOf("text_tools"), rows[1])
        val nav = toolbarRows(toolbarDefault(), BarItems.nav, false, false)[0]
        assertEquals(BarItems.nav, nav)
    }

    @Test fun everyItemHasANameAndAPicture() {
        for (id in toolbarIds()) {
            assertNotEquals(id, BarItems.label(id))
            assertTrue(id, BarItems.glyph(id) != null || id in listOf("colors", "widths", "title"))
        }
        assertEquals(toolbarIds().size - 1, BarItems.has.size)
    }

    @Test fun aDragLandsWhereTheRowIsLetGo() {
        val h = 52f
        assertEquals(3, BarItems.dragTarget(3, 10f, h, 10))
        assertEquals(4, BarItems.dragTarget(3, 30f, h, 10))
        assertEquals(1, BarItems.dragTarget(3, -2 * h, h, 10))
        assertEquals(0, BarItems.dragTarget(3, -20 * h, h, 10))
        assertEquals(9, BarItems.dragTarget(3, 20 * h, h, 10))
        // Held from 2 over 4: 3 and 4 step up, the rest stays; from 4 over 2: 2 and 3 step down.
        assertEquals(listOf(0, 0, 0, -1, -1, 0), (0..5).map { BarItems.shift(it, 2, 4) })
        assertEquals(listOf(0, 0, 1, 1, 0, 0), (0..5).map { BarItems.shift(it, 4, 2) })
        assertEquals(listOf(0, 0, 0), (0..2).map { BarItems.shift(it, -1, -1) })
    }
}
