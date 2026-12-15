package dev.n0bridge.n0te

import android.view.KeyEvent
import android.view.MotionEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiWebInput
import uniffi.n0te_ffi.webFit
import uniffi.n0te_ffi.webForGuest
import uniffi.n0te_ffi.webFrameDue
import uniffi.n0te_ffi.webFrameSize
import uniffi.n0te_ffi.webNextShot
import uniffi.n0te_ffi.webRules
import uniffi.n0te_ffi.webShot
import uniffi.n0te_ffi.webTextPieces
import uniffi.n0te_ffi.webTilesOk

/** Sharing the web page with guests: where a tap lands, the pictures' pace and size, keys both ways. */
class WebShareTest {
    @Test fun aTapOnThePictureLandsWhereItIsOnTheOwnersPage() {
        // A 1280 × 800 picture of a 2560 × 1600 page in a 640 × 600 room: 640 × 400, centred.
        val shown = webFit(1280f, 800f, 640f, 600f)
        assertEquals(listOf(0f, 100f, 640f, 400f), shown)
        val tap = WebInputs.pointer("down", 320f, 300f, shown, 2560, 1600) as FfiWebInput.Pointer
        assertEquals(1280f, tap.x)
        assertEquals(800f, tap.y)
        assertEquals("left", tap.button)
        assertNull("a touch starting beside the picture", WebInputs.pointer("down", 320f, 50f, shown, 2560, 1600))
        // A drag that leaves the picture goes on (the owner's side keeps it on the page).
        val move = WebInputs.pointer("move", 320f, 50f, shown, 2560, 1600) as FfiWebInput.Pointer
        assertTrue(move.y < 0f)
        assertNull("given up: nothing goes", WebInputs.pointer("cancel", 320f, 300f, shown, 2560, 1600))
        assertEquals("down", WebInputs.phase(MotionEvent.ACTION_DOWN))
        assertEquals(MotionEvent.ACTION_UP, WebInputs.action("up"))
        assertNull(WebInputs.phase(MotionEvent.ACTION_HOVER_MOVE))
    }

    @Test fun picturesGoUpToThirtyASecondRoughWhileMovingAndAtMost1280Wide() {
        assertEquals(listOf(1280u, 800u), webFrameSize(2560u, 1600u))
        assertEquals(listOf(800u, 1200u), webFrameSize(800u, 1200u))
        assertTrue("the first at once", webFrameDue(-1, false, false))
        assertFalse("not while one is on its way", webFrameDue(500, true, true))
        assertFalse("at most thirty a second", webFrameDue(20, true, false))
        assertTrue(webFrameDue(40, true, false))
        assertFalse("unchanged: not yet", webFrameDue(1500, false, false))
        assertTrue("now and then anyway", webFrameDue(webRules().refreshMs, false, false))
        assertEquals(1280u, webRules().maxW)
        assertEquals(30u, webRules().maxFps)
        assertEquals("sharp", webNextShot(-1, true, false, false))
        assertEquals("rough", webNextShot(40, true, false, false))
        assertEquals("sharp", webNextShot(300, false, false, true))
        assertNull(webNextShot(10, true, false, false))
        assertEquals(listOf(960u, 600u), webShot(2560u, 1600u, true).take(2))
        assertTrue(webShot(2560u, 1600u, true)[2] < webShot(2560u, 1600u, false)[2])
    }

    @Test fun keysGoBothWaysAndAPasteNeverReachesTheOwnersPage() {
        assertEquals(KeyEvent.KEYCODE_ENTER, WebInputs.keyCode("Enter"))
        assertEquals(KeyEvent.KEYCODE_DEL, WebInputs.keyCode("Backspace"))
        assertEquals(0, WebInputs.keyCode("F13"))
        assertEquals("ArrowLeft", WebInputs.keyName(KeyEvent.KEYCODE_DPAD_LEFT))
        assertEquals(FfiWebInput.Key("Enter", true, 0u), WebInputs.fromKey(KeyEvent.KEYCODE_ENTER, 0, 0, true))
        assertEquals(FfiWebInput.Key("Enter", false, 0u), WebInputs.fromKey(KeyEvent.KEYCODE_ENTER, 0, 0, false))
        assertEquals(FfiWebInput.Text("ä"), WebInputs.fromKey(KeyEvent.KEYCODE_A, 'ä'.code, 0, true))
        assertNull("typed text has no letting go", WebInputs.fromKey(KeyEvent.KEYCODE_A, 'a'.code, 0, false))
        assertNull(WebInputs.fromKey(KeyEvent.KEYCODE_SHIFT_LEFT, 0, KeyEvent.META_SHIFT_ON, true))
        val paste = WebInputs.fromKey(KeyEvent.KEYCODE_V, 'v'.code, KeyEvent.META_CTRL_ON, true)
        assertEquals(FfiWebInput.Key("v", true, 2u), paste)
        assertNull("the owner's side drops a paste", webForGuest(paste!!, 100u, 100u))
        assertEquals(FfiWebInput.Key("a", true, 2u), webForGuest(FfiWebInput.Key("a", true, 2u), 100u, 100u))
        assertEquals("guests type freely: bold", FfiWebInput.Key("b", true, 2u), webForGuest(FfiWebInput.Key("b", true, 2u), 100u, 100u))
        // A guest's own paste goes as text, in pieces the owner takes.
        val pieces = webTextPieces("x".repeat(600))
        assertEquals(listOf(256, 256, 88), pieces.map { it.length })
        assertEquals(3u, WebInputs.mods(KeyEvent.META_SHIFT_ON or KeyEvent.META_CTRL_ON))
        assertEquals(KeyEvent.META_META_ON, WebInputs.meta(8u))
        assertEquals(listOf(FfiWebInput.Key("Enter", true, 0u), FfiWebInput.Key("Enter", false, 0u)), WebInputs.press("Enter"))
    }

    @Test fun linksOutAndDownloadsNeedATapAndWhileSharedTheOwnerIsAsked() {
        assertEquals(WebLinks.Leave.DROP, WebLinks.leave(gesture = false, shared = false))
        assertEquals(WebLinks.Leave.DROP, WebLinks.leave(gesture = false, shared = true))
        assertEquals(WebLinks.Leave.OPEN, WebLinks.leave(gesture = true, shared = false))
        assertEquals(WebLinks.Leave.ASK, WebLinks.leave(gesture = true, shared = true))
        assertTrue(WebLinks.recentlyTouched(10_000, 12_000))
        assertFalse("too long ago", WebLinks.recentlyTouched(10_000, 10_000 + WebLinks.GESTURE_MS + 1))
        assertFalse("never touched", WebLinks.recentlyTouched(0, 500))
        assertEquals("eine E-Mail an a@b.de", WebLinks.asking("mailto:a@b.de?subject=x", false))
        assertEquals("einen Anruf bei +49123", WebLinks.asking("tel:+49123", false))
        assertEquals("den Play Store", WebLinks.asking("market://details?id=x", false))
        assertEquals("einen Download (example.org)", WebLinks.asking("https://www.example.org/a.zip", true))
    }

    @Test fun picturesFromTheOwnerAreDecodedOnlyWhenTheyAreSaneJpegs() {
        assertTrue(WebInputs.frameFits("image/jpeg", 1280, 800, 150_000))
        assertFalse(WebInputs.frameFits("image/png", 10, 10, 100))
        assertFalse(WebInputs.frameFits(null, 10, 10, 100))
        assertFalse("too wide", WebInputs.frameFits("image/jpeg", 5000, 10, 100))
        assertFalse("not read", WebInputs.frameFits("image/jpeg", -1, -1, 100))
        assertFalse("too many bytes", WebInputs.frameFits("image/jpeg", 100, 100, (4 shl 20) + 1))
        assertEquals(256, WebInputs.textMax)
    }

    @Test fun aGuestsFloodCantPileUpOnTheMainThread() {
        val b = Backlog(3)
        assertEquals(listOf(true, true, true, false, false), (1..5).map { b.take() })
        assertEquals(3, b.waiting)
        b.done()
        assertTrue(b.take())
        assertFalse(b.take())
    }

    @Test fun changedPartsFromTheOwnerArePaintedOnlyInsideThePicture() {
        val part = { x: UInt, w: UInt -> uniffi.n0te_ffi.FfiWebTile(x, 0u, w, 32u, byteArrayOf(-1, -40)) }
        assertTrue(webTilesOk(listOf(part(0u, 32u), part(32u, 32u)), 64u, 48u))
        assertFalse("past the edge", webTilesOk(listOf(part(48u, 32u)), 64u, 48u))
        assertFalse("empty", webTilesOk(listOf(part(0u, 0u)), 64u, 48u))
    }

    @Test fun theBadgeSaysWhoTypesAndOnlyTypingCounts() {
        assertEquals("Geteilt", WebInputs.badge(null))
        assertEquals("Mia tippt", WebInputs.badge("Mia"))
        assertTrue(WebInputs.typing(FfiWebInput.Text("a")) && WebInputs.typing(FfiWebInput.Key("Enter", true, 0u)))
        assertFalse(WebInputs.typing(FfiWebInput.Pointer("down", 1f, 1f, "left", 0u)))
    }

    @Test fun theBarSaysWhoSharesWhere() {
        assertEquals("geteilt von Alex · example.org", WebInputs.caption("Alex", "https://www.example.org/x"))
        assertEquals("geteilt · example.org", WebInputs.caption("", "https://example.org"))
    }
}
