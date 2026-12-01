package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WebLinksTest {
    @Test fun webPagesStayInTheWebPane() {
        assertTrue(WebLinks.isWeb("https://de.wikipedia.org/wiki/Analysis"))
        assertTrue(WebLinks.isWeb("  HTTP://example.org "))
        assertFalse(WebLinks.isWeb("file:///sdcard/secret.pdf"))
        assertFalse(WebLinks.isWeb("content://dev.n0bridge.n0te/x"))
        assertFalse(WebLinks.isWeb("javascript:alert(1)"))
        assertFalse(WebLinks.isWeb("intent://x#Intent;end"))
    }

    @Test fun onlyMailPhoneMapsAndTheStoreLeaveForTheSystem() {
        for (u in listOf("mailto:a@b.de", "tel:+49123", "geo:0,0?q=Uni", "market://details?id=x")) assertTrue(u, WebLinks.goesOutside(u))
        for (u in listOf("intent://x#Intent;end", "file:///sdcard/a", "content://x/y", "javascript:alert(1)", "n0te://invite/AAAA", "https://x.org")) assertFalse(u, WebLinks.goesOutside(u))
    }

    @Test fun theBarShowsTheHostAndSharingSaysTitleAndAddress() {
        assertEquals("mo.mathematik.uni-stuttgart.de", WebLinks.shown("https://mo.mathematik.uni-stuttgart.de/tests/test430/"))
        assertEquals("example.org", WebLinks.shown("https://www.example.org/a?b=c#d"))
        assertEquals("host.de", WebLinks.shown("http://user@host.de/x"))
        assertEquals("Titel\nhttps://x.org/", WebLinks.text("Titel", "https://x.org/"))
        assertEquals("https://x.org/", WebLinks.text("https://x.org/", "https://x.org/"))
        assertEquals("https://x.org/", WebLinks.text("", "https://x.org/"))
    }
}
