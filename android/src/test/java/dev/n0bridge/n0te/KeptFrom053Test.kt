package dev.n0bridge.n0te

import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Nothing of 0.53.0 gets lost: every setting's value for a person who never changed it, as
 * 0.53.0 had it (from its Settings.kt), and small things a check of 1.0 against it found.
 */
class KeptFrom053Test {
    private val defaults: Map<String, Any> = mapOf(
        "handleHoldMs" to 500f, "laserTrail" to "short", "laserSize" to 1f, "lockMomentum" to true,
        "mainColumn" to true, "writeFlow" to false, "selectMode" to "free", "nameAsked" to false,
        "guestFrames" to true, "shareView" to true, "exportSidesAtEnd" to false, "slidesSides" to false,
        "slidesHide" to false, "decorShow" to true, "decorMotion" to true, "sidePages" to true,
        "handles" to true, "boards" to true, "groups" to true, "penOnlyDefault" to true,
        "palmMm" to 30f, "doubleTapFit" to true, "shapes" to true, "handwritingSearch" to true,
        "arrows" to true, "linksOpen" to "beside", "webEngine" to "google", "webHome" to "",
        "webDesktop" to false, "webDark" to false, "webRestore" to false, "webGuestsType" to true,
        "webBookmarks" to "", "webZoom" to "", "webTabs" to "", "webQuick" to "",
        "webNbTabs" to "", "webLedger" to "", "webSyncMarks" to true, "webSyncHistory" to true,
        "webDownloads" to "", "webSources" to true, "webCards" to true, "videoQuality" to "720",
        "videoNotice" to false, "webBlockAds" to true, "webBlockCookies" to true, "webBlockOff" to "",
        "webMarkSnap" to true, "webMarkKeep" to true, "webReaderLook" to "", "webSaySpeed" to 1f,
        "webSayVoice" to "", "webLookup" to true, "webTranslateTo" to "de", "videoInkTime" to true,
        "videoPauseWriting" to false, "videoBack" to 2f, "penEraserEnd" to "erase",
        "scribbleErase" to true, "pdfChapters" to true, "manyPanes" to false, "formulaCenter" to true,
        "remoteFrame" to true, "eraserSize" to 12f, "eraserAuto" to false, "pageNumbers" to true,
        "minimap" to true, "showZoom" to true, "jumpZoom" to 0.75f, "snipPaper" to false,
        "picturePaper" to true, "hoverCursor" to true, "loupeShare" to 0.34f, "loupeHintSeen" to false,
        "tapeHintSeen" to false, "loupePadTop" to -1f, "loupePadH" to 0.3f, "pageGapV" to 36f,
        "pageGapH" to 28f, "toolFill" to true, "fillHatch" to false, "pencilGrain" to 0.7f,
        "pencilSoftness" to 0.4f, "pencilOpacity" to 0.85f, "lineSpacing" to 22f, "gridSize" to 17f,
        "dotSpacing" to 20f,
    )

    @Test fun aSettingNeverChangedIsAsIn053() {
        assertTrue("${defaults.size}", defaults.size > 80)
        for ((name, was) in defaults) {
            val now = Settings.javaClass.getMethod("get" + name.replaceFirstChar { it.uppercase() }).invoke(Settings)
            assertEquals(name, was, now)
        }
        assertEquals("Tablet", Settings.displayName)
        assertEquals(false, Settings.eraserArea)
        assertEquals("width", Settings.pageScale)
        assertEquals("nothing", Settings.theme)
        assertEquals("zoom", Settings.lockMode)
        assertEquals(uniffi.n0te_ffi.FfiBackground.GRID, Settings.defaultPaper)
        assertEquals(595f to 842f, Settings.newSize)
        assertEquals(listOf("erase", "erase", "erase"), listOf(Settings.penButton, Settings.penButton2, Settings.penEraserEnd))
        assertEquals(0, Settings.instrument)
        assertEquals(0.62f, Settings.instrumentOpacity)
        // The bar: what 0.53.0 showed, in its order.
        val old = uniffi.n0te_ffi.toolbarDefault().items.filter { it.shown }.map { it.id }
        val bar = Settings.bars.bars.single().buttons.map { it.kind }.filter { it != "divider" }
        assertEquals(old, bar)
    }

    /** "Seiten teilen" has "Laptop" with n0te Laptop connected or not (n0bridge takes it there); not for a web page or friends. */
    @Test fun theLaptopIsAlwaysOfferedForSharing() {
        assertTrue(SharePicks.toLaptop(upload = false))
        assertFalse(SharePicks.toLaptop(upload = true))
    }

    /** The bar's editor: taking the outline out leaves ⚙, which then stays. */
    @Test fun theSettingsStayInReach() {
        val json = uniffi.n0te_ffi.barsLoad(null, null)
        fun kinds(j: String) = uniffi.n0te_ffi.barsView(j, false).bars.single().buttons.map { it.kind }
        val bar = uniffi.n0te_ffi.barsView(json, false).active
        assertFalse(uniffi.n0te_ffi.barsStays(json, bar, "settings"))
        assertTrue(uniffi.n0te_ffi.barsStays(json, bar, "back"))
        val none = uniffi.n0te_ffi.barsRemove(uniffi.n0te_ffi.barsRemove(json, bar, "settings"), bar, "outline")
        assertTrue("settings" in kinds(none) && "outline" !in kinds(none))
        assertTrue(uniffi.n0te_ffi.barsStays(none, bar, "settings"))
        assertEquals(kinds(none), kinds(uniffi.n0te_ffi.barsRemove(none, bar, "settings")))
    }

    @Test fun theBlockersListsAreSaid() {
        assertEquals("Geladen: EasyList, EasyPrivacy", WebBlock.listsText(listOf("EasyList", "EasyPrivacy")))
        assertTrue(WebBlock.listsText(emptyList()).startsWith("Noch keine Liste geladen"))
    }

    /** A design made by hand with an accent as bright as a quiet track: off is still told from on. */
    @Test fun offNeverLooksOn() {
        val was = Ui.theme
        try {
            // The quiet tint, mixed as n0te Laptop does (18 % of the text on the surface).
            assertEquals(Ui.Surface.rgb().zip(Ui.Chalk.rgb()) { a, b -> Math.round(a + (b - a) * 0.18f) }, offTrack.rgb())
            Ui.theme = was.copy(bg = 0xFFEAF2FA, surface = 0xFFFAFCFF, fg = 0xFF101820, muted = 0xFF5A6470, accent = 0xFF11D5A2, dark = false)
            val a = Ui.Red.luminance(); val b = offTrack.luminance()
            assertTrue("$a $b", (maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f) > 1.4f)
        } finally { Ui.theme = was }
    }
    private fun androidx.compose.ui.graphics.Color.rgb() = listOf(red, green, blue).map { Math.round(it * 255) }
}
