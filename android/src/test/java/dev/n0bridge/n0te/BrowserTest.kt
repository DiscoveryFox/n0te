package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.browserAddress
import uniffi.n0te_ffi.browserBookmarks
import uniffi.n0te_ffi.browserDesktopAgent
import uniffi.n0te_ffi.browserEngineName
import uniffi.n0te_ffi.browserEngines
import uniffi.n0te_ffi.browserForget
import uniffi.n0te_ffi.browserHistory
import uniffi.n0te_ffi.browserHistoryFind
import uniffi.n0te_ffi.browserHistoryFromRecent
import uniffi.n0te_ffi.browserHomePage
import uniffi.n0te_ffi.browserIsBookmark
import uniffi.n0te_ffi.browserIsStart
import uniffi.n0te_ffi.browserRetitle
import uniffi.n0te_ffi.browserSetZoom
import uniffi.n0te_ffi.browserStart
import uniffi.n0te_ffi.browserSuggestions
import uniffi.n0te_ffi.browserTabs
import uniffi.n0te_ffi.browserTabsText
import uniffi.n0te_ffi.browserToggleBookmark
import uniffi.n0te_ffi.browserVisited
import uniffi.n0te_ffi.browserZoomOf
import uniffi.n0te_ffi.browserZoomStep

/** Einstellungen › Browser and the web bar's ⋮, ★, history and zoom: the core's logic as the tablet calls it. */
class BrowserTest {
    @Test fun theEngineChosenSearchesAndTheStartPageFollows() {
        assertEquals(listOf("google", "duckduckgo", "ecosia", "bing", "startpage"), browserEngines().map { it.key })
        assertEquals("DuckDuckGo", browserEngineName("duckduckgo"))
        assertEquals("Google", browserEngineName("nonsense"))
        assertEquals("https://duckduckgo.com/?q=rust+lernen", browserAddress("duckduckgo", "rust lernen"))
        assertEquals("https://wikipedia.org", browserAddress("bing", "wikipedia.org"))
        assertEquals(null, browserAddress("bing", "  "))
        assertEquals("https://www.ecosia.org/", browserStart("ecosia", ""))
        assertEquals("https://moodle.uni.de/", browserStart("ecosia", "https://moodle.uni.de/"))
        assertTrue(browserIsStart("https://www.google.com/", "bing", ""))
        assertEquals("https://moodle.uni.de", browserHomePage("moodle.uni.de"))
        assertEquals(null, browserHomePage("meine seite"))
    }

    @Test fun historyKeepsTitlesAndBookmarksComeFirst() {
        var h = browserVisited("", "https://de.wikipedia.org/wiki/Rust", "", 5)
        h = browserRetitle(h, "https://de.wikipedia.org/wiki/Rust", "Rust – Wikipedia")
        h = browserVisited(h, "https://docs.rs/iced", "iced - Rust", 6)
        h = browserVisited(h, "https://www.google.com/search?q=x", "x", 7)
        assertEquals(listOf("https://docs.rs/iced", "https://de.wikipedia.org/wiki/Rust"), browserHistory(h).map { it.url })
        assertEquals("Rust – Wikipedia", browserHistory(h)[1].title)
        assertEquals(1, browserHistoryFind(h, "wiki", 10u).size)
        assertTrue(browserHistory(browserForget(h, "https://docs.rs/iced")).none { it.url == "https://docs.rs/iced" })
        val b = browserToggleBookmark("", "https://moodle.uni.de/", "Moodle")
        assertTrue(browserIsBookmark(b, "https://moodle.uni.de"))
        assertEquals("Moodle", browserBookmarks(b)[0].title)
        assertFalse(browserIsBookmark(browserToggleBookmark(b, "https://moodle.uni.de/", "Moodle"), "https://moodle.uni.de/"))
        val s = browserSuggestions(b, h, "", 6u)
        assertTrue(s[0].bookmark)
        assertEquals(listOf("https://moodle.uni.de/", "https://docs.rs/iced", "https://de.wikipedia.org/wiki/Rust"), s.map { it.url })
        assertEquals(listOf("https://docs.rs/iced", "https://de.wikipedia.org/wiki/Rust"), browserSuggestions(b, h, "rust", 6u).map { it.url })
        // 0.49.2 kept only addresses ("web_recent"): they become the history.
        assertEquals(listOf("https://a.de/", "https://b.de/"), browserHistory(browserHistoryFromRecent(listOf("https://a.de/", "https://b.de/"))).map { it.url })
    }

    @Test fun zoomPerHostTabsAndTheDesktopVersion() {
        val z = browserSetZoom("", "https://de.wikipedia.org/wiki/A", 125u)
        assertEquals(125u, browserZoomOf(z, "https://de.wikipedia.org/wiki/B"))
        assertEquals(100u, browserZoomOf(z, "https://en.wikipedia.org/"))
        assertEquals(110u, browserZoomStep(100u, true))
        assertEquals(90u, browserZoomStep(100u, false))
        val t = browserTabs(browserTabsText(listOf("https://a.de/", "javascript:x", "https://b.de/"), 1u))
        assertEquals(listOf("https://a.de/", "https://b.de/"), t.urls)
        assertEquals(1u, t.at)
        val ua = browserDesktopAgent("Mozilla/5.0 (Linux; Android 14; SM-X710; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0.6778.135 Safari/537.36")
        assertFalse(ua.contains("Android") || ua.contains("Mobile") || ua.contains("wv"))
        assertTrue(ua.contains("Chrome/131.0.0.0"))
    }

    @Test fun theFindBarSaysNOfM() {
        assertEquals("", Browser.findLabel("", 0, 3))
        assertEquals("", Browser.findLabel("apfel", 0, -1))
        assertEquals("Nichts gefunden", Browser.findLabel("apfel", 0, 0))
        assertEquals("1 von 3", Browser.findLabel("apfel", 0, 3))
        assertEquals("3 von 3", Browser.findLabel("apfel", 2, 3))
    }
}
