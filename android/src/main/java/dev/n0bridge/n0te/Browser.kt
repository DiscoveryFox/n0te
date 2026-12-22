package dev.n0bridge.n0te

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

/**
 * The browser's own things on the tablet (Einstellungen › Browser, ⋮, ★, the history, zoom, the
 * tabs to bring back): the lists live in [Settings] as the text core `browser` reads and writes
 * (the same formats as the desktop's settings file), the logic is core's (FFI `browser_*`).
 */
object Browser {
    /** The search engine's name ("Google" …) for the address bar's placeholder. */
    fun engineName(): String = uniffi.n0te_ffi.browserEngineName(Settings.webEngine)

    /** Where new tabs and "+ → Browser" start: the start page set, else the search engine's. */
    fun start(): String = uniffi.n0te_ffi.browserStart(Settings.webEngine, Settings.webHome)

    /** Where tabs start (the address bar opens empty there). */
    fun isStart(url: String): Boolean = uniffi.n0te_ffi.browserIsStart(url, Settings.webEngine, Settings.webHome)

    /** What the address bar opens for what was typed (an address, else a search); null for nothing. */
    fun address(typed: String): String? = uniffi.n0te_ffi.browserAddress(Settings.webEngine, typed)

    // --- the history ---------------------------------------------------------------------------

    /** Page [url] titled [title] was seen now: first in the history, once. */
    fun visited(url: String, title: String) {
        if (!WebLinks.isWeb(url)) return
        Settings.set("web_history", uniffi.n0te_ffi.browserVisited(Settings.webHistory, url, title, System.currentTimeMillis()))
        changed()
    }

    /** Page [url]'s title came (after its address). */
    fun retitle(url: String, title: String) {
        val now = Settings.webHistory
        val next = uniffi.n0te_ffi.browserRetitle(now, url, title)
        if (next != now) Settings.set("web_history", next)
    }

    fun forget(url: String) {
        Settings.set("web_history", uniffi.n0te_ffi.browserForget(Settings.webHistory, url))
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerForgot(Settings.webLedger, url, System.currentTimeMillis()))
        changed()
    }

    /** The pages seen that fit [query] (title or address), newest first. */
    fun history(query: String, max: Int = 200): List<uniffi.n0te_ffi.FfiWebVisit> = uniffi.n0te_ffi.browserHistoryFind(Settings.webHistory, query, max.toUInt())

    fun clearHistory() {
        Settings.set("web_history", "")
        Settings.set("web_recent", "")
        // Everywhere: what the own devices saw before now goes there too (pkg2 T).
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerCleared(Settings.webLedger, System.currentTimeMillis()))
        changed()
    }

    // --- bookmarks -----------------------------------------------------------------------------

    fun bookmarks(): List<uniffi.n0te_ffi.FfiWebBookmark> = uniffi.n0te_ffi.browserBookmarks(Settings.webBookmarks)

    fun isBookmark(url: String): Boolean = uniffi.n0te_ffi.browserIsBookmark(Settings.webBookmarks, url)

    /** ★: page [url] becomes a bookmark or no longer is one; whether it is one now. */
    fun toggleStar(url: String, title: String): Boolean {
        Settings.set("web_bookmarks", uniffi.n0te_ffi.browserToggleBookmark(Settings.webBookmarks, url, title))
        val on = isBookmark(url)
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerStarred(Settings.webLedger, url, on, System.currentTimeMillis()))
        changed()
        return on
    }

    fun unstar(url: String) {
        Settings.set("web_bookmarks", uniffi.n0te_ffi.browserRemoveBookmark(Settings.webBookmarks, url))
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerStarred(Settings.webLedger, url, false, System.currentTimeMillis()))
        changed()
    }

    /** What the address bar suggests: bookmarks first, then the pages seen (titles too). */
    fun suggestions(typed: String, max: Int = 6): List<uniffi.n0te_ffi.FfiWebSuggestion> =
        uniffi.n0te_ffi.browserSuggestions(Settings.webBookmarks, Settings.webHistory, typed, max.toUInt())

    // --- zoom per host -------------------------------------------------------------------------

    fun zoomOf(url: String): Int = uniffi.n0te_ffi.browserZoomOf(Settings.webZoom, url).toInt()

    fun setZoom(url: String, zoom: Int) = Settings.set("web_zoom", uniffi.n0te_ffi.browserSetZoom(Settings.webZoom, url, zoom.coerceAtLeast(1).toUInt()))

    fun zoomStep(now: Int, up: Boolean): Int = uniffi.n0te_ffi.browserZoomStep(now.coerceAtLeast(1).toUInt(), up).toInt()

    // --- tabs to bring back --------------------------------------------------------------------

    // --- pkg2 T: Schnellzugriff, the notebooks' own tabs, tabs closed lately --------------------

    /** The tiles that show beside notebook [nb] filed in [folder] (most specific first). */
    fun quickShown(nb: String, folder: String): List<uniffi.n0te_ffi.FfiQuick> = uniffi.n0te_ffi.quickShown(Settings.webQuick, nb, folder)

    fun quickAll(): List<uniffi.n0te_ffi.FfiQuick> = uniffi.n0te_ffi.quickAll(Settings.webQuick)

    /** The tiles that fit what is typed (first among the suggestions), at most 3. */
    fun quickFitting(typed: String, nb: String, folder: String): List<uniffi.n0te_ffi.FfiQuick> = QuickFit.fitting(quickShown(nb, folder), typed)

    /** Page [url] pinned as [name] in [scope] ("*", "f:<folder>", "n:<notebook>", [label] its name); false: too many. */
    fun pin(url: String, name: String, scope: String, label: String): Boolean {
        val before = Settings.webQuick
        val after = uniffi.n0te_ffi.quickPin(before, url, name, scope, label, System.currentTimeMillis())
        if (after == before && uniffi.n0te_ffi.quickAll(before).none { it.key == uniffi.n0te_ffi.quickKey(url, scope) }) return false
        Settings.set("web_quick", after)
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerTile(Settings.webLedger, uniffi.n0te_ffi.quickKey(url, scope), false, 0))
        changed()
        return true
    }

    /** Tile [key] renamed / moved to [scope]; false: one is there already. */
    fun editTile(key: String, name: String, scope: String, label: String): Boolean {
        val old = quickAll().firstOrNull { it.key == key } ?: return false
        val after = uniffi.n0te_ffi.quickEdit(Settings.webQuick, key, name, scope, label, System.currentTimeMillis())
        val newKey = uniffi.n0te_ffi.quickKey(old.url, scope)
        if (newKey != key && uniffi.n0te_ffi.quickAll(after).none { it.key == newKey }) return false
        Settings.set("web_quick", after)
        if (newKey != key) {
            Settings.set("web_ledger", uniffi.n0te_ffi.ledgerTile(uniffi.n0te_ffi.ledgerTile(Settings.webLedger, key, true, System.currentTimeMillis()), newKey, false, 0))
        }
        changed()
        return true
    }

    fun unpin(key: String) {
        Settings.set("web_quick", uniffi.n0te_ffi.quickUnpin(Settings.webQuick, key))
        Settings.set("web_ledger", uniffi.n0te_ffi.ledgerTile(Settings.webLedger, key, true, System.currentTimeMillis()))
        changed()
    }

    /** Notebook [nb]'s own tabs (null: none). */
    fun nbTabs(nb: String): uniffi.n0te_ffi.FfiNbTabs? = if (nb.isEmpty()) null else uniffi.n0te_ffi.nbTabsOf(Settings.webNbTabs, nb)

    /** Notebook [nb]'s tabs are [urls] now ([shown] the one shown among them, -1: none). */
    fun keepNbTabs(nb: String, urls: List<String>, shown: Int) {
        if (nb.isEmpty()) return
        val before = Settings.webNbTabs
        val after = uniffi.n0te_ffi.nbTabsSet(before, nb, urls, shown, System.currentTimeMillis())
        if (after != before) { Settings.set("web_nb_tabs", after); changed() }
    }

    /** Tabs closed lately (while the app runs; never private ones), newest first. */
    var closed: List<uniffi.n0te_ffi.FfiClosedTab> = emptyList()
        private set

    fun closedTab(url: String, title: String, nb: String, private: Boolean) {
        closed = uniffi.n0te_ffi.closedTabPush(closed, url, title, nb, private)
    }

    /** The newest closed tab (or the one at [i]), taken off the list. */
    fun reopen(i: Int = 0): uniffi.n0te_ffi.FfiClosedTab? = closed.getOrNull(i)?.also { closed = closed.filterIndexed { k, _ -> k != i } }

    // --- pkg2 T: the lists between own devices (n0te-sync, never guests) ---------------------

    private fun lists() = uniffi.n0te_ffi.FfiBrowserLists(Settings.webBookmarks, Settings.webHistory, Settings.webQuick, Settings.webNbTabs, Settings.webLedger)

    /** Counts changes the lists got from other devices (what shows them redraws). */
    var came by androidx.compose.runtime.mutableIntStateOf(0)
        private set

    private val handler by lazy { android.os.Handler(android.os.Looper.getMainLooper()) }
    private val push = Runnable { pushNow() }

    /** The lists changed here: to n0te-sync in a moment (several changes go as one). */
    fun changed() {
        runCatching { handler.removeCallbacks(push); handler.postDelayed(push, 1500) }
    }

    /** Which lists go to and come from the own devices: none while "Browser" is "Je Gerät" (pkg G). */
    private fun kinds(): Pair<Boolean, Boolean> = (Together.known && Together.topicSame("browser")).let { same -> (same && Settings.webSyncMarks) to (same && Settings.webSyncHistory) }

    /** To n0te-sync now (it keeps them, hands them to the own devices and answers with all it keeps). */
    fun pushNow() {
        val e = SyncHub.engine ?: return
        val (marks, history) = kinds()
        if (!marks && !history) return
        val json = uniffi.n0te_ffi.browserSnapshot(lists(), marks, history, System.currentTimeMillis())
        N0te.io.execute {
            val back = runCatching { e.browserPut(json) }.getOrNull() ?: return@execute
            N0te.main.post { take(back) }
        }
    }

    /** What n0te-sync keeps (another device's news) merged into the lists here. */
    fun take(data: String) {
        val (marks, history) = kinds()
        if (!marks && !history) return
        val l = uniffi.n0te_ffi.browserTake(lists(), data, marks, history, System.currentTimeMillis()) ?: return
        Settings.set("web_bookmarks", l.bookmarks)
        Settings.set("web_history", l.history)
        Settings.set("web_quick", l.quick)
        Settings.set("web_nb_tabs", l.tabs)
        Settings.set("web_ledger", l.ledger)
        came++
    }

    // --- pkg2 T: downloads ---------------------------------------------------------------------

    fun downloads(): List<uniffi.n0te_ffi.FfiDownload> = uniffi.n0te_ffi.webDownloads(Settings.webDownloads)

    fun downloaded(d: uniffi.n0te_ffi.FfiDownload) = Settings.set("web_downloads", uniffi.n0te_ffi.webDownloaded(Settings.webDownloads, d))

    fun forgetDownload(path: String) = Settings.set("web_downloads", uniffi.n0te_ffi.webDownloadForget(Settings.webDownloads, path))

    fun keepTabs(urls: List<String>, at: Int) {
        val t = uniffi.n0te_ffi.browserTabsText(urls, at.coerceAtLeast(0).toUInt())
        if (t != Settings.webTabs) Settings.set("web_tabs", t)
    }

    fun keptTabs(): Pair<List<String>, Int> = uniffi.n0te_ffi.browserTabs(Settings.webTabs).let { it.urls to it.at.toInt() }

    // --- the desktop version, the data ----------------------------------------------------------

    /** A computer's user agent made from the web view's own (core `browser::desktop_agent`). */
    fun desktopAgent(mobile: String): String = uniffi.n0te_ffi.browserDesktopAgent(mobile)

    /** "Cookies & Anmeldungen löschen": cookies, site storage, saved HTTP logins, the cache. */
    fun clearData(ctx: Context) {
        runCatching {
            android.webkit.CookieManager.getInstance().apply { removeAllCookies(null); flush() }
            android.webkit.WebStorage.getInstance().deleteAllData()
            @Suppress("DEPRECATION") android.webkit.WebViewDatabase.getInstance(ctx).clearHttpAuthUsernamePassword()
            android.webkit.WebView(ctx).apply { clearCache(true); clearFormData(); destroy() }
        }
    }

    /** What the find bar says: "n von m" ([active] counted from 0, as WebView gives it), "Nichts gefunden", or nothing. */
    fun findLabel(typed: String, active: Int, total: Int): String = when {
        typed.isEmpty() || total < 0 -> ""
        total == 0 -> "Nichts gefunden"
        else -> "${(active + 1).coerceIn(1, total)} von $total"
    }
}

/** Which tiles fit what is typed (pure: tested on the JVM): the address starts with it or a word of the name does. */
object QuickFit {
    fun fitting(tiles: List<uniffi.n0te_ffi.FfiQuick>, typed: String): List<uniffi.n0te_ffi.FfiQuick> {
        val t = typed.trim().lowercase()
        if (t.isEmpty()) return emptyList()
        fun bare(u: String) = u.lowercase().substringAfter("://").removePrefix("www.")
        return tiles.filter { q -> bare(q.url).startsWith(t) || q.title.lowercase().split(Regex("[^\\p{L}\\p{N}]+")).any { it.isNotEmpty() && it.startsWith(t) } }.take(3)
    }

    /** Where a scope shows, as the tile's menu says it. */
    fun scopeLabel(scope: String, label: String): String = when {
        scope.startsWith("f:") -> "Ordner „${scope.removePrefix("f:").substringAfterLast('/')}“"
        scope.startsWith("n:") -> "Notizbuch „${label.ifBlank { "…" }}“"
        else -> "Überall"
    }

    /** The scopes a tile beside notebook [nb] ([title]) filed in [folder] can have: (key, title, sub). */
    fun scopes(nb: String, title: String, folder: String): List<Triple<String, String, String>> {
        val out = mutableListOf(Triple("*", "Überall", "In jedem Notizbuch"))
        var path = ""
        for (part in folder.split('/').map { it.trim() }.filter { it.isNotEmpty() }) {
            path = if (path.isEmpty()) part else "$path/$part"
            out += Triple("f:$path", "Ordner „$part“", "Und seine Unterordner")
        }
        if (nb.isNotEmpty()) out += Triple("n:$nb", "Notizbuch „$title“", "Nur in diesem Notizbuch")
        return out
    }
}
