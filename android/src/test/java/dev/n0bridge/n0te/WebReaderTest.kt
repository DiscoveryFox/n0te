package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiPaper
import uniffi.n0te_ffi.FfiPiece
import uniffi.n0te_ffi.WebFetcher

/** pkg2 R: the reader view, reading aloud, looking up and translating as the tablet calls the core. */
class WebReaderTest {
    @Test fun aPageSaysWhetherItHasAnArticle() {
        val s = uniffi.n0te_ffi.webReaderCheckScript()
        assertTrue(s.contains("isProbablyReaderable"))
        // evaluateJavascript hands strings back as JSON.
        val c = uniffi.n0te_ffi.webReaderCheck("\"{\\\"ok\\\":true,\\\"reader\\\":false,\\\"lang\\\":\\\"de\\\"}\"")!!
        assertTrue(c.readable && !c.reader)
        assertEquals("de", c.lang)
        assertNull(uniffi.n0te_ffi.webReaderCheck("null"))
    }

    @Test fun theReaderPageIsCleanAndKeepsItsLook() {
        val answer = "{\"title\":\"Titel\",\"url\":\"https://a.de/x\",\"lang\":\"de\",\"content\":\"<p onclick=\\\"x()\\\">Ein Satz. <script>evil()</script></p>\"}"
        val paper = FfiPaper(false, 0u, 0xEEEEEEu, 0x999999u, 0xD71921u, 0x333333u, 0xFBFAF6u)
        val p = uniffi.n0te_ffi.webReaderPage(answer, "", paper, false, byteArrayOf(1, 2, 3))!!
        assertEquals("https://a.de/x", p.url)
        assertTrue(p.html.contains("data-n0te-reader=\"1\"") && p.html.contains("default-src 'none'"))
        assertFalse(p.html.contains("evil") || p.html.contains("onclick"))
        assertNull(uniffi.n0te_ffi.webReaderPage("\"\"", "", paper, false, null))
        var look = uniffi.n0te_ffi.webReaderLook("")
        assertEquals("4 serif normal auto", look.key)
        look = uniffi.n0te_ffi.webReaderLookWith(look.key, "bigger")
        look = uniffi.n0te_ffi.webReaderLookWith(look.key, "sepia")
        assertEquals("5 serif normal sepia", look.key)
        assertEquals(20u, look.px)
        assertTrue(uniffi.n0te_ffi.webReaderLookScript(look.key).contains("'sepia'"))
        // The menus' choices are the core's names.
        assertEquals(listOf("serif", "sans"), ReaderLabels.fonts.map { it.first })
        ReaderLabels.themes.forEach { (k, _) -> assertEquals(k, uniffi.n0te_ffi.webReaderLookWith("", k).theme) }
        ReaderLabels.widths.forEach { (k, _) -> assertEquals(k, uniffi.n0te_ffi.webReaderLookWith("", k).width) }
    }

    @Test fun readingAloudGoesSentenceBySentence() {
        val plan = uniffi.n0te_ffi.webSayPlan("[[0,\"Titel\",0,5],[1,\"Erst das. Dann z. B. dies.\",0,26]]")
        assertEquals(listOf("Titel", "Erst das.", "Dann z. B. dies."), plan.map { it.text })
        assertEquals(1u, plan[2].block)
        assertTrue(uniffi.n0te_ffi.webSayMarkScript(plan[1], false).endsWith("(1,0,9,1,0)"))
        assertEquals("en", uniffi.n0te_ffi.webSayLang("en-GB", "", "de"))
        assertEquals(1.25f, uniffi.n0te_ffi.webSayNextSpeed(1f))
        assertEquals("1,25×", uniffi.n0te_ffi.webSaySpeedLabel(1.25f))
    }

    @Test fun lookingUpAsksOnlyWikipediaAndWiktionary() {
        val asked = mutableListOf<String>()
        val fetcher = object : WebFetcher {
            override fun get(url: String): String? {
                asked += url
                return if (url.startsWith("https://en.wikipedia.org/")) "{\"query\":{\"pages\":[{\"title\":\"Cat\",\"extract\":\"A small animal.\",\"fullurl\":\"https://en.wikipedia.org/wiki/Cat\"}]}}" else null
            }
        }
        val f = uniffi.n0te_ffi.webLookup("catzz", "en", fetcher)
        assertEquals("Cat", f.summary?.title)
        assertTrue(asked.all { it.startsWith("https://en.wiktionary.org/") || it.startsWith("https://en.wikipedia.org/") })
        assertTrue(uniffi.n0te_ffi.webLookupNote(f).endsWith("Quelle: Wikipedia, https://en.wikipedia.org/wiki/Cat"))
        assertEquals("Haus", uniffi.n0te_ffi.webLookupQuery(" „Haus“, "))
        assertNull(uniffi.n0te_ffi.webLookupQuery("123"))
        val sel = uniffi.n0te_ffi.webSelection("\"{\\\"text\\\":\\\"Haus\\\",\\\"x\\\":10,\\\"y\\\":20,\\\"w\\\":30,\\\"h\\\":12,\\\"vw\\\":400,\\\"vh\\\":300,\\\"lang\\\":\\\"de\\\"}\"")
        assertNotNull(sel)
        assertEquals("Haus", sel!!.text)
    }

    @Test fun cardsGoBesideTheSelection() {
        // A page 400 CSS px wide in a view 800 px wide: everything twice.
        assertEquals(listOf(20f, 40f, 60f, 24f), Reading.inView(10f, 20f, 30f, 12f, 400f, 800).toList())
        // Room below: below; none below: above.
        assertEquals(110f, Reading.cardTop(60f, 100f, 200f, 800f, 10f))
        assertEquals(390f, Reading.cardTop(600f, 640f, 200f, 700f, 10f))
    }

    @Test fun translatingNeedsItsLanguagePacksAndPutsTextInAsData() {
        assertEquals(listOf("fr"), Reading.missingPacks("fr", "en", emptySet()))
        assertEquals(listOf("fr", "de"), Reading.missingPacks("fr", "de", setOf("en")))
        assertEquals(emptyList<String>(), Reading.missingPacks("en", "de", setOf("de")))
        assertEquals("Englisch → Deutsch", Reading.pair("en", "de"))
        assertEquals("en", uniffi.n0te_ffi.webTranslateSource("en-US", ""))
        assertEquals("de", uniffi.n0te_ffi.webTranslateSource("", "Der Hund und die Katze sind im Haus."))
        assertTrue(uniffi.n0te_ffi.webTranslateLangs().any { it.code == "de" && it.name == "Deutsch" })
        assertEquals(listOf(FfiPiece(0u, "Hallo")), uniffi.n0te_ffi.webTranslatePieces("\"[[0,\\\"Hallo\\\"]]\""))
        assertTrue(uniffi.n0te_ffi.webTranslatePutScript(listOf(FfiPiece(2u, "a\"b"))).endsWith("([[2,\"a\\\"b\"]])"))
    }

    @Test fun theSelectionMenuItemsAreOursAndDistinct() {
        val ids = WebSelectionMenu.items.map { it.id }
        assertEquals(ids.size, ids.toSet().size)
        assertTrue(WebSelectionMenu.isOurs(WebSelectionMenu.LOOKUP) && !WebSelectionMenu.isOurs(android.R.id.copy))
        assertEquals(listOf("Nachschlagen", "Übersetzen", "Vorlesen"), WebSelectionMenu.items.take(3).map { it.title })
        // Google Translate's own item is there too: ours says it's n0te's.
        assertEquals("n0te: Übersetzen", WebSelectionMenu.titled("Übersetzen", listOf("Kopieren", "übersetzen")))
        assertEquals("Vorlesen", WebSelectionMenu.titled("Vorlesen", listOf("Kopieren")))
    }
}
