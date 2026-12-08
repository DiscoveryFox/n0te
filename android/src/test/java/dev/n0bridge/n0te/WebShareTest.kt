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
import uniffi.n0te_ffi.webRules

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

    @Test fun picturesGoAtMostTenASecondWhileThePageChangesAndAtMost1280Wide() {
        assertEquals(listOf(1280u, 800u), webFrameSize(2560u, 1600u))
        assertEquals(listOf(800u, 1200u), webFrameSize(800u, 1200u))
        assertTrue("the first at once", webFrameDue(-1, false, false))
        assertFalse("not while one is on its way", webFrameDue(500, true, true))
        assertFalse("at most ten a second", webFrameDue(50, true, false))
        assertTrue(webFrameDue(100, true, false))
        assertFalse("unchanged: not yet", webFrameDue(1500, false, false))
        assertTrue("now and then anyway", webFrameDue(webRules().refreshMs, false, false))
        assertEquals(1280u, webRules().maxW)
        assertEquals(10u, webRules().maxFps)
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
        assertEquals(3u, WebInputs.mods(KeyEvent.META_SHIFT_ON or KeyEvent.META_CTRL_ON))
        assertEquals(KeyEvent.META_META_ON, WebInputs.meta(8u))
        assertEquals(listOf(FfiWebInput.Key("Enter", true, 0u), FfiWebInput.Key("Enter", false, 0u)), WebInputs.press("Enter"))
    }

    @Test fun theBarSaysWhoSharesWhere() {
        assertEquals("geteilt von Alex · example.org", WebInputs.caption("Alex", "https://www.example.org/x"))
        assertEquals("geteilt · example.org", WebInputs.caption("", "https://example.org"))
    }
}
