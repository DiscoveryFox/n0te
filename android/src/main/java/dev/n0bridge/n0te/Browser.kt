package dev.n0bridge.n0te

import android.content.Context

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
    }

    /** Page [url]'s title came (after its address). */
    fun retitle(url: String, title: String) {
        val now = Settings.webHistory
        val next = uniffi.n0te_ffi.browserRetitle(now, url, title)
        if (next != now) Settings.set("web_history", next)
    }

    fun forget(url: String) = Settings.set("web_history", uniffi.n0te_ffi.browserForget(Settings.webHistory, url))

    /** The pages seen that fit [query] (title or address), newest first. */
    fun history(query: String, max: Int = 200): List<uniffi.n0te_ffi.FfiWebVisit> = uniffi.n0te_ffi.browserHistoryFind(Settings.webHistory, query, max.toUInt())

    fun clearHistory() {
        Settings.set("web_history", "")
        Settings.set("web_recent", "")
    }

    // --- bookmarks -----------------------------------------------------------------------------

    fun bookmarks(): List<uniffi.n0te_ffi.FfiWebBookmark> = uniffi.n0te_ffi.browserBookmarks(Settings.webBookmarks)

    fun isBookmark(url: String): Boolean = uniffi.n0te_ffi.browserIsBookmark(Settings.webBookmarks, url)

    /** ★: page [url] becomes a bookmark or no longer is one; whether it is one now. */
    fun toggleStar(url: String, title: String): Boolean {
        Settings.set("web_bookmarks", uniffi.n0te_ffi.browserToggleBookmark(Settings.webBookmarks, url, title))
        return isBookmark(url)
    }

    fun unstar(url: String) = Settings.set("web_bookmarks", uniffi.n0te_ffi.browserRemoveBookmark(Settings.webBookmarks, url))

    /** What the address bar suggests: bookmarks first, then the pages seen (titles too). */
    fun suggestions(typed: String, max: Int = 6): List<uniffi.n0te_ffi.FfiWebSuggestion> =
        uniffi.n0te_ffi.browserSuggestions(Settings.webBookmarks, Settings.webHistory, typed, max.toUInt())

    // --- zoom per host -------------------------------------------------------------------------

    fun zoomOf(url: String): Int = uniffi.n0te_ffi.browserZoomOf(Settings.webZoom, url).toInt()

    fun setZoom(url: String, zoom: Int) = Settings.set("web_zoom", uniffi.n0te_ffi.browserSetZoom(Settings.webZoom, url, zoom.coerceAtLeast(1).toUInt()))

    fun zoomStep(now: Int, up: Boolean): Int = uniffi.n0te_ffi.browserZoomStep(now.coerceAtLeast(1).toUInt(), up).toInt()

    // --- tabs to bring back --------------------------------------------------------------------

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
