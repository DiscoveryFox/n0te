package dev.n0bridge.n0te

import android.content.Context
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import uniffi.n0te_ffi.FfiBlockList
import uniffi.n0te_ffi.blockerBlocks
import uniffi.n0te_ffi.blockerBuild
import uniffi.n0te_ffi.blockerCosmeticScript
import uniffi.n0te_ffi.blockerDue
import uniffi.n0te_ffi.blockerFailed
import uniffi.n0te_ffi.blockerSetup
import uniffi.n0te_ffi.blockerStore
import java.io.ByteArrayInputStream
import java.net.HttpURLConnection
import java.net.URL

/**
 * The browser's blocker on the tablet (core `blocker` through the FFI; Einstellungen › Browser:
 * "Werbung und Tracker blockieren", "Cookie-Banner ausblenden"; pkg2 K). The switches go to the
 * core at once ([configure]); the rules are made once a page opens ([wanted]): the lists kept in
 * the app's folder, then the lists due a download, fetched on a thread of their own straight
 * from their authors (easylist.to, secure.fanboy.co.nz: no n0te server), only while the blocker
 * is on. A tab asks [intercept] for each request of its page (WebViewClient's
 * shouldInterceptRequest, any thread) and puts [cosmetic] into the page when it starts.
 */
object WebBlock {
    @Volatile private var built = false
    @Volatile private var running = false

    /** The switches (and the folder of the lists) to the core; nothing is built here. */
    /** What the settings say of the lists on this device. */
    fun lists(ctx: Context): String { configure(ctx); return listsText(uniffi.n0te_ffi.blockerLists()) }
    fun listsText(names: List<String>): String =
        if (names.isEmpty()) "Noch keine Liste geladen: bis dahin eine kleine eigene. Geladen wird, sobald eine Webseite offen ist." else "Geladen: ${names.joinToString(", ")}"

    fun configure(ctx: Context) = blockerSetup(ctx.filesDir.path, Settings.webBlockAds, Settings.webBlockCookies, Settings.webBlockOff)

    /** A page opens: the rules are made if they aren't yet, lists due are downloaded (aside). */
    fun wanted(ctx: Context) {
        configure(ctx)
        if (running || (built && blockerDue(System.currentTimeMillis()).isEmpty())) return
        running = true
        val t = Thread({
            try {
                if (!built) { blockerBuild(); built = true }
                var got = false
                for (l in blockerDue(System.currentTimeMillis())) {
                    // Switched off meanwhile: no more downloads.
                    if (!Settings.webBlockAds && !Settings.webBlockCookies) break
                    got = fetch(l) || got
                }
                if (got) blockerBuild()
            } catch (e: Throwable) {
                android.util.Log.w("n0te", "blocker: ${e.message}")
            } finally {
                running = false
            }
        }, "n0te-blocker")
        t.priority = Thread.MIN_PRIORITY
        t.start()
    }

    /** Downloads list [l] (asking whether it changed since the copy kept); true when there is new text. */
    private fun fetch(l: FfiBlockList): Boolean {
        val now = System.currentTimeMillis()
        return try {
            val c = URL(l.url).openConnection() as HttpURLConnection
            c.connectTimeout = 20_000
            c.readTimeout = 60_000
            c.setRequestProperty("User-Agent", "n0te")
            if (l.etag.isNotEmpty()) c.setRequestProperty("If-None-Match", l.etag)
            if (l.modified.isNotEmpty()) c.setRequestProperty("If-Modified-Since", l.modified)
            try {
                val etag = c.getHeaderField("ETag") ?: ""
                val modified = c.getHeaderField("Last-Modified") ?: ""
                when (c.responseCode) {
                    HttpURLConnection.HTTP_NOT_MODIFIED -> blockerStore(l.id, null, etag, modified, now)
                    HttpURLConnection.HTTP_OK -> {
                        val bytes = c.inputStream.use { read(it, MAX_BYTES) } ?: return blockerStore(l.id, "", etag, modified, now)
                        blockerStore(l.id, String(bytes, Charsets.UTF_8), etag, modified, now)
                    }
                    else -> { blockerFailed(l.id, now); false }
                }
            } finally {
                c.disconnect()
            }
        } catch (e: Exception) {
            blockerFailed(l.id, now)
            false
        }
    }

    /** A list is at most this big (core `blocker::MAX_LIST_BYTES`): beyond that it isn't kept. */
    private const val MAX_BYTES = 12 shl 20

    /** All of [input], null when it is longer than [max] bytes. */
    internal fun read(input: java.io.InputStream, max: Int): ByteArray? {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(buf)
            if (n < 0) return out.toByteArray()
            out.write(buf, 0, n)
            if (out.size() > max) return null
        }
    }

    /** What a blocked request gets: an empty answer (403). */
    private fun empty() = WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))

    /** Request [r] of page [page]: an empty answer when it is blocked (counted with [blocked]), else null (it loads). */
    fun intercept(r: WebResourceRequest, page: String, blocked: () -> Unit): WebResourceResponse? {
        if (r.isForMainFrame) return null
        val u = r.url.toString()
        if (!WebLinks.isWeb(u) || !WebLinks.isWeb(page)) return null
        val accept = r.requestHeaders.entries.firstOrNull { it.key.equals("Accept", ignoreCase = true) }?.value ?: ""
        if (!blockerBlocks(u, page, accept, false)) return null
        blocked()
        return empty()
    }

    /** The script that hides what is hidden on [page] ("" for nothing). */
    fun cosmetic(page: String): String = if (WebLinks.isWeb(page)) blockerCosmeticScript(page) else ""
}
