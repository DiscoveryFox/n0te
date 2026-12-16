package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** pkg2 T on the tablet: tab groups, gestures, Schnellzugriff, the lists between devices, downloads and uploads. */
class WebTabsTest {
    @Test fun newTabsGoIntoTheirGroupGeneralFirst() {
        // [g g* n]: a general one right of the one shown, a notebook one at the end.
        assertEquals(2, TabGroups.place(listOf(false, false, true), 1, false))
        assertEquals(3, TabGroups.place(listOf(false, false, true), 1, true))
        // Shown is the notebook's: a general one after the general ones.
        assertEquals(1, TabGroups.place(listOf(false, true, true), 2, false))
        assertEquals(3, TabGroups.place(listOf(false, true, true), 2, true))
        assertEquals(0, TabGroups.place(emptyList(), -1, false))
    }

    @Test fun edgeSwipesStartAtTheSidesAndGoFarEnough() {
        val d = 2f
        assertEquals(true, WebGestures.edge(10f, 1000f, d))
        assertEquals(false, WebGestures.edge(990f, 1000f, d))
        assertNull(WebGestures.edge(500f, 1000f, d))
        assertTrue(WebGestures.sideways(true, 40f, 5f, 24f))
        assertFalse(WebGestures.sideways(true, -40f, 5f, 24f))
        assertFalse(WebGestures.sideways(false, 40f, 5f, 24f))
        assertFalse(WebGestures.sideways(true, 40f, 60f, 24f))
        assertTrue(WebGestures.goes(180f, d) && !WebGestures.goes(179f, d))
    }

    @Test fun tilesShowWhereTheirScopeAppliesAndTheDialogOffersTheFolderChain() {
        var q = uniffi.n0te_ffi.quickPin("", "https://mathe-plattform.de/", "Mathe-Plattform", "*", "", 1)
        q = uniffi.n0te_ffi.quickPin(q, "https://buch.de/mathe5", "Mathebuch 5", "f:Schule/Mathe", "Mathe", 2)
        assertEquals(listOf("Mathebuch 5", "Mathe-Plattform"), uniffi.n0te_ffi.quickShown(q, "nb", "Schule/Mathe/5a").map { it.title })
        assertEquals(listOf("Mathe-Plattform"), uniffi.n0te_ffi.quickShown(q, "nb", "Deutsch").map { it.title })
        val shown = uniffi.n0te_ffi.quickShown(q, "nb", "Schule/Mathe")
        assertEquals(listOf("Mathebuch 5"), QuickFit.fitting(shown, "buch").map { it.title })
        assertEquals(listOf("Mathe-Plattform"), QuickFit.fitting(shown, "plattform").map { it.title })
        assertTrue(QuickFit.fitting(shown, "").isEmpty())
        val scopes = QuickFit.scopes("nb-1", "Mathe 5a", " Schule / Mathe ")
        assertEquals(listOf("*", "f:Schule", "f:Schule/Mathe", "n:nb-1"), scopes.map { it.first })
        assertEquals("Ordner „Mathe“", QuickFit.scopeLabel("f:Schule/Mathe", ""))
        assertEquals("Notizbuch „Heft“", QuickFit.scopeLabel("n:x", "Heft"))
        assertEquals("M", shown[0].letter)
    }

    @Test fun theListsGoBetweenDevicesAndADeletionStays() {
        val empty = uniffi.n0te_ffi.FfiBrowserLists("", "", "", "", "")
        val laptop = empty.copy(bookmarks = uniffi.n0te_ffi.browserToggleBookmark("", "https://moodle.uni.de/", "Moodle"),
            ledger = uniffi.n0te_ffi.ledgerStarred("", "https://moodle.uni.de/", true, 10))
        val snap = uniffi.n0te_ffi.browserSnapshot(laptop, true, true, 11)
        val tablet = uniffi.n0te_ffi.browserTake(empty, snap, true, true, 12)
        assertNotNull(tablet)
        assertTrue(uniffi.n0te_ffi.browserIsBookmark(tablet!!.bookmarks, "https://moodle.uni.de/"))
        assertNull("nothing new", uniffi.n0te_ffi.browserTake(tablet, snap, true, true, 13))
        // Unstarred on the laptop: gone on the tablet, not back from its older copy.
        val gone = laptop.copy(bookmarks = "", ledger = uniffi.n0te_ffi.ledgerStarred(laptop.ledger, "https://moodle.uni.de/", false, 20))
        val after = uniffi.n0te_ffi.browserTake(tablet, uniffi.n0te_ffi.browserSnapshot(gone, true, true, 21), true, true, 22)!!
        assertFalse(uniffi.n0te_ffi.browserIsBookmark(after.bookmarks, "https://moodle.uni.de/"))
        // History switched off here: what comes leaves this tablet's history alone.
        val seen = empty.copy(history = uniffi.n0te_ffi.browserVisited("", "https://x.de/", "X", 5))
        assertNull(uniffi.n0te_ffi.browserTake(empty, uniffi.n0te_ffi.browserSnapshot(seen, true, true, 6), true, false, 7))
        // A notebook's own tabs.
        val t = uniffi.n0te_ffi.nbTabsSet("", "nb", listOf("https://buch.de/"), 0, 5)
        assertEquals(listOf("https://buch.de/"), uniffi.n0te_ffi.nbTabsOf(t, "nb")?.urls)
        assertEquals(t, uniffi.n0te_ffi.nbTabsSet(t, "nb", listOf("https://buch.de/"), 0, 9))
    }

    @Test fun downloadsAndUploadsAreNamedSafely() {
        assertEquals("Blatt 3.docx", uniffi.n0te_ffi.webDownloadName("https://moodle.uni.de/pluginfile.php/1/Blatt%203.docx", "", ""))
        assertEquals("bashrc", uniffi.n0te_ffi.webDownloadName("https://x.de/", "attachment; filename=\"../../.bashrc\"", ""))
        assertTrue(uniffi.n0te_ffi.webRisky("setup.exe") && !uniffi.n0te_ffi.webRisky("a.pdf"))
        val o = uniffi.n0te_ffi.webUploadOffer(listOf(".pdf", "application/pdf"))
        assertTrue(o.pdf && !o.png)
        assertEquals("Mathe 5a_ Blatt.pdf", uniffi.n0te_ffi.webUploadName("Mathe 5a: Blatt", "pdf"))
        val l = uniffi.n0te_ffi.webDownloaded("", uniffi.n0te_ffi.FfiDownload("a.zip", "content://downloads/1", "https://a.de/a.zip", 3, 4))
        assertEquals(1, uniffi.n0te_ffi.webDownloads(l).size)
        assertTrue(uniffi.n0te_ffi.webDownloads(uniffi.n0te_ffi.webDownloadForget(l, "content://downloads/1")).isEmpty())
        // Tabs closed lately: never a private one.
        assertTrue(uniffi.n0te_ffi.closedTabPush(emptyList(), "https://a.de/", "A", "", true).isEmpty())
        assertEquals(1, uniffi.n0te_ffi.closedTabPush(emptyList(), "https://a.de/", "A", "", false).size)
    }
}
