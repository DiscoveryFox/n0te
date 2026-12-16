package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** pkg2 Q: from the web into the notebook with its source — the core's rules as the tablet calls them, and what a drop is. */
class WebSourcesTest {
    @Test fun aDropIsACardAQuoteOrNothing() {
        assertEquals(WebDrop.What.Card("https://a.de/x"), WebDrop.of("  https://a.de/x \n"))
        assertEquals(WebDrop.What.Quote("Ein Satz mit https://a.de drin"), WebDrop.of("Ein Satz mit https://a.de drin"))
        assertEquals(WebDrop.What.Quote("javascript:alert(1)"), WebDrop.of("javascript:alert(1)"))
        assertEquals(WebDrop.What.Nothing, WebDrop.of("   "))
        assertEquals(WebDrop.What.Nothing, WebDrop.of(null))
    }

    @Test fun aSourceIsTakenNowForWebAddressesOnly() {
        val s = uniffi.n0te_ffi.webSourceNow("Der Satz", "https://de.wikipedia.org/wiki/Satz")
        assertNotNull(s)
        assertTrue(s!!.line, s.line.startsWith("Der Satz · de.wikipedia.org · "))
        assertEquals(10, s.day.length)
        assertNull(uniffi.n0te_ffi.webSourceNow("x", "file:///etc/passwd"))
        assertEquals(5000u, uniffi.n0te_ffi.webQuoteMax())
    }

    @Test fun aCardIsReadFromAPageAndLaysOutAsOnTheLaptop() {
        val html = "<title>T</title><meta property='og:title' content='Pythagoras'><meta property='og:image' content='/p.png'><meta name='description' content='Dreiecke'>"
        val meta = uniffi.n0te_ffi.linkCardParseHtml(html, "https://a.de/x")!!
        assertEquals("Pythagoras", meta.title)
        assertEquals("https://a.de/p.png", meta.image)
        val info = uniffi.n0te_ffi.linkCardInfo(meta, "", 0u, 0u)
        assertEquals("a.de", info.site)
        val wide = uniffi.n0te_ffi.linkCardLayout(uniffi.n0te_ffi.linkCardWidth(), uniffi.n0te_ffi.linkCardSize(), 800u, 400u)
        assertEquals(4, wide.pic.size)
        assertEquals(0f, wide.pic[0])
        val none = uniffi.n0te_ffi.linkCardLayout(uniffi.n0te_ffi.linkCardWidth(), uniffi.n0te_ffi.linkCardSize(), 0u, 0u)
        assertTrue(none.pic.isEmpty())
        assertEquals(wide.h, none.h, 0.01f)
        assertNull(uniffi.n0te_ffi.linkCardFromDom("nonsense", "https://a.de/"))
        assertEquals("https://a.de/b/c", uniffi.n0te_ffi.webResolve("https://a.de/b/", "c"))
    }

    @Test fun theSelectionsAnswerIsText() {
        assertEquals("Ein „Satz“", WebSelect.decode("\"Ein „Satz“\""))
        assertEquals("", WebSelect.decode("null"))
        assertEquals("", WebSelect.decode(null))
        assertEquals("a\nb\"c", WebSelect.decode("\"a\\nb\\\"c\""))
        assertEquals("\"x\\u003c/script>\"", WebSelect.quote("x</script>"))
        assertEquals("x</script>", WebSelect.decode(WebSelect.quote("x</script>")))
    }
}
