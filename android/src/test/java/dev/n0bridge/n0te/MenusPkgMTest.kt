package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 1.0 (pkg M): the words of the guests and invite menus, what the hold menu offers where (core
 * `hold` through the FFI), what a link says before joining, the QR code an invite shows.
 */
class MenusPkgMTest {
    private fun spot(readOnly: Boolean = false, board: Boolean = false, textPage: Boolean = false, paste: Boolean = false, link: Boolean = false, offPage: Boolean = false) =
        uniffi.n0te_ffi.FfiHoldSpot(readOnly, board, textPage, paste, link, false, true, true, offPage)

    @Test
    fun theInviteMenusSayWhatIsSet() {
        assertEquals("Aus", GuestWords.safety(false, false, null))
        assertEquals("PIN 4821", GuestWords.safety(false, false, "4821"))
        assertEquals("Bestätigen", GuestWords.safety(true, false, null))
        assertEquals("2 an", GuestWords.safety(true, true, null))
        assertEquals("PIN 4821 +1", GuestWords.safety(true, false, "4821"))
        assertEquals(listOf("1 Tag", "7 Tage", "30 Tage", "Unbegrenzt"), GuestWords.DAYS.map { GuestWords.days(it) })
        assertEquals("Ohne Ablauf", GuestWords.until(0, 10))
        assertEquals("Abgelaufen", GuestWords.until(5, 10))
        assertTrue(GuestWords.until(1_766_620_800, 10).startsWith("Bis "))
        assertEquals("Handschrift · nur lesen · 7 Tage", GuestWords.qrLine("Handschrift", false, "7 Tage"))
        assertEquals("von Max · nur lesen", GuestWords.from("Max", false))
        assertEquals("ohne Ablauf · mit Bestätigung", GuestWords.valid(0, true, 10))
        assertTrue(GuestWords.shareText("Handschrift", "L").contains("„Handschrift“") && GuestWords.shareText("", "L").endsWith("L"))
        repeat(20) { assertTrue(GuestWords.newPin().toInt() in 1000..9999) }
    }

    @Test
    fun theHoldMenuShowsOnlyWhatWorksThere() {
        val plain = uniffi.n0te_ffi.holdMenu("", spot())
        assertEquals(listOf("select", "text", "picture", "graph", "space", "loupe", "web", "video"), plain.tiles)
        assertTrue(plain.pageRow && plain.anything)
        assertEquals(8, plain.ring.size)
        assertEquals("", plain.ring.last())
        assertFalse(plain.more.contains("link"))
        assertTrue(uniffi.n0te_ffi.holdMenu("", spot(link = true)).more.contains("link"))
        val text = uniffi.n0te_ffi.holdMenu("", spot(textPage = true)).tiles
        assertFalse(text.contains("graph") || text.contains("space"))
        // (A picture and the magnifier were there in 0.53.0.)
        assertTrue(text.contains("text") && text.contains("picture") && text.contains("loupe"))
        val board = uniffi.n0te_ffi.holdMenu("", spot(board = true)).tiles
        assertTrue(board.contains("select") && board.contains("picture"))
        val read = uniffi.n0te_ffi.holdMenu("", spot(readOnly = true, paste = true))
        assertTrue(read.tiles.isEmpty() && !read.pageRow)
        assertEquals(listOf("browser", "laser"), read.more)
        val beside = uniffi.n0te_ffi.holdMenu("", spot(offPage = true))
        assertFalse(beside.pageRow || beside.tiles.contains("text"))
        assertTrue(beside.tiles.contains("picture"))
        // The user's order, every style shows its share.
        val mine = uniffi.n0te_ffi.holdMenu("video,text,laser", spot())
        assertEquals(listOf("video", "text", "laser"), mine.tiles)
        assertEquals(3, holdShown("card", mine))
        assertEquals(3, holdShown("bar", mine))
        assertEquals(7, holdShown("ring", uniffi.n0te_ffi.holdMenu(uniffi.n0te_ffi.holdTilesText(uniffi.n0te_ffi.holdAllTiles()), spot())))
        assertEquals("card", uniffi.n0te_ffi.holdStyle("?"))
        assertEquals(14, uniffi.n0te_ffi.holdAllTiles().size)
        assertEquals("Auswahl", HoldLook.label("select", short = true))
        uniffi.n0te_ffi.holdAllTiles().forEach { assertTrue(it, HoldLook.glyph(it) != Glyph.MORE) }
    }

    @Test
    fun theRingPicksByDirection() {
        assertEquals(-1, uniffi.n0te_ffi.holdRingWedge(4f, 4f, 8u, HoldLook.RING_INNER))
        assertEquals(0, uniffi.n0te_ffi.holdRingWedge(120f, 0f, 8u, HoldLook.RING_INNER))
        assertEquals(2, uniffi.n0te_ffi.holdRingWedge(0f, 120f, 8u, HoldLook.RING_INNER))
        assertEquals(6, uniffi.n0te_ffi.holdRingWedge(0f, -120f, 8u, HoldLook.RING_INNER))
    }

    @Test
    fun aQrCodeForAnInviteAndNoFactsForWhatIsNone() {
        val q = uniffi.n0te_ffi.qrCode("https://discoveryfox.github.io/n0te/j#ABCDEF")
        assertNotNull(q)
        assertEquals((q!!.size * q.size).toInt(), q.dark.size)
        assertTrue(q.dark[0])
        assertNull(uniffi.n0te_ffi.inviteFacts("kein Link"))
        assertNull(uniffi.n0te_ffi.inviteFacts("https://discoveryfox.github.io/n0te/j#AAAA"))
    }
}
