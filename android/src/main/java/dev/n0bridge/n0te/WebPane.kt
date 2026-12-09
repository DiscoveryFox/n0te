package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Outline
import android.graphics.Rect
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.Window
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Which links stay in n0te's web pane and which go to the system (pure: tested on the JVM). */
object WebLinks {
    /** A web page: shown in the pane. */
    fun isWeb(url: String): Boolean = url.trim().lowercase().let { it.startsWith("https://") || it.startsWith("http://") }

    /** Handed to the system when a page links to it (mail, phone, maps, the store); anything else is dropped. */
    fun goesOutside(url: String): Boolean = url.trim().lowercase().let { u -> OUTSIDE.any { u.startsWith(it) } }

    /** What the bar shows of an address: the host without "www." (the whole thing if it has none). */
    fun shown(url: String): String {
        val rest = url.trim().substringAfter("://", url.trim())
        val host = rest.substringBefore('/').substringBefore('?').substringBefore('#').substringAfter('@')
        return host.removePrefix("www.").ifBlank { url.trim() }
    }

    /** Text for sharing or a note: the title, then the address (just the address when the title is it). */
    fun text(title: String, url: String): String = if (title.isBlank() || title == url) url else "$title\n$url"

    private val OUTSIDE = listOf("mailto:", "tel:", "geo:", "market:")

    /** What happens to a link that leaves n0te (mail, phone, maps, the store) or a download. */
    enum class Leave { OPEN, ASK, DROP }

    /**
     * Only when tapped for ([gesture]; a page can't open them by itself); while the page is
     * shared with guests ([shared]) the owner is asked first (a guest may have tapped).
     */
    fun leave(gesture: Boolean, shared: Boolean): Leave = when {
        !gesture -> Leave.DROP
        shared -> Leave.ASK
        else -> Leave.OPEN
    }

    /** A download counts as tapped for when the page was touched at most this long before (ms). */
    const val GESTURE_MS = 3000L
    fun recentlyTouched(touchedAt: Long, now: Long): Boolean = touchedAt > 0 && now - touchedAt in 0..GESTURE_MS

    /** What the owner is asked about: "Die Seite möchte <this> öffnen". */
    fun asking(url: String, download: Boolean): String {
        val u = url.trim()
        val rest = u.substringAfter(':').substringBefore('?')
        return when {
            download -> "einen Download (${shown(u)})"
            u.startsWith("mailto:", ignoreCase = true) -> "eine E-Mail an ${rest.ifBlank { "…" }}"
            u.startsWith("tel:", ignoreCase = true) -> "einen Anruf bei ${rest.ifBlank { "…" }}"
            u.startsWith("geo:", ignoreCase = true) -> "eine Karte"
            u.startsWith("market:", ignoreCase = true) -> "den Play Store"
            else -> shown(u)
        }
    }

    /** `[text](https://…)` in a text box. */
    val MD_LINK = Regex("\\[([^\\]]+)]\\((https?://[^)\\s]+)\\)")
    /** A bare web address: up to a space or bracket, without a full stop or comma after it. */
    val BARE_URL = Regex("https?://[^\\s<>()\\[\\]]+[^\\s<>()\\[\\].,;:!?\"']")
}

/**
 * A web page beside a notebook, as a pane of the split screen: a link in a PDF followed with
 * Einstellungen › Seiten & Ansicht › Links in PDFs öffnen: Daneben. Web pages only; mail,
 * phone and store links on it go to the system ([outside]), downloads too. No access to files
 * or content, no bridge from the page into n0te.
 */
class WebPane(context: Context, url: String, private val outside: (Uri) -> Unit) {
    var title by mutableStateOf(url)
    var url by mutableStateOf(url)
    /** Loading: 0–100. */
    var progress by mutableIntStateOf(0)
    var loading by mutableStateOf(true)
    var canBack by mutableStateOf(false)
    var canForward by mutableStateOf(false)
    /** Going away (slides out, then the activity removes it). */
    var closing by mutableStateOf(false)
    /** Its place in the split: 0 left (top when upright), 1 right (bottom). */
    var slot = 1
    /** The page drew (or scrolled) since a picture was last taken: shared with guests, a new one is due. */
    @Volatile var dirty = false
    /** Shared with the notebook's guests (a live picture; guests with write rights may use it), or null. */
    var sharer by mutableStateOf<WebSharer?>(null)
    /** When the page was last touched (by the owner or, while shared, a guest). */
    private var touchedAt = 0L
    /** A link out or a download the owner is asked about (shared with guests), or null. */
    data class Asked(val uri: Uri, val download: Boolean)
    var asking by mutableStateOf<Asked?>(null)
        private set
    /** After a "Nein": no new question until then (a page asking again and again). */
    private var quietUntil = 0L

    val web: WebView = object : WebView(context) {
        override fun onDraw(canvas: android.graphics.Canvas) {
            super.onDraw(canvas)
            dirty = true
        }
        override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) {
            super.onScrollChanged(l, t, oldl, oldt)
            dirty = true
        }
    }.apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.builtInZoomControls = true
        settings.displayZoomControls = false
        settings.loadWithOverviewMode = true
        settings.useWideViewPort = true
        settings.setSupportMultipleWindows(false)
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val u = request.url.toString()
                if (WebLinks.isWeb(u)) return false
                if (WebLinks.goesOutside(u)) leave(request.url, request.hasGesture(), false)
                return true
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                url?.let { this@WebPane.url = it }
                history(view)
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                this@WebPane.loading = true
            }

            override fun onPageFinished(view: WebView, url: String?) {
                this@WebPane.loading = false
                history(view)
                view.title?.takeIf { it.isNotBlank() }?.let { this@WebPane.title = it }
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                this@WebPane.progress = newProgress
                if (newProgress >= 100) this@WebPane.loading = false
            }
            override fun onReceivedTitle(view: WebView, t: String?) { if (!t.isNullOrBlank()) this@WebPane.title = t }
        }
        // A download only right after a touch on the page (it has no gesture of its own).
        setDownloadListener { u, _, _, _, _ -> if (WebLinks.isWeb(u)) leave(Uri.parse(u), WebLinks.recentlyTouched(touchedAt, android.os.SystemClock.uptimeMillis()), true) }
        setOnTouchListener { _, e -> if (e.actionMasked == android.view.MotionEvent.ACTION_UP) touchedAt = android.os.SystemClock.uptimeMillis(); false }
        loadUrl(url)
    }

    /** A link out or a download: opened, asked about (one question at a time) or dropped. */
    private fun leave(uri: Uri, gesture: Boolean, download: Boolean) {
        when (WebLinks.leave(gesture, sharer != null)) {
            WebLinks.Leave.OPEN -> outside(uri)
            WebLinks.Leave.ASK -> if (asking == null && android.os.SystemClock.uptimeMillis() >= quietUntil) asking = Asked(uri, download)
            WebLinks.Leave.DROP -> {}
        }
    }

    /** The owner's answer to [asking]. */
    fun answer(open: Boolean) {
        val a = asking ?: return
        asking = null
        if (open) outside(a.uri) else quietUntil = android.os.SystemClock.uptimeMillis() + 3000
    }

    private fun history(v: WebView) {
        canBack = v.canGoBack()
        canForward = v.canGoForward()
    }

    /** The page as a card with round corners, inset from the pane's edges. */
    private val card = FrameLayout(context).apply {
        clipToOutline = true
        outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                outline.setRoundRect(0, 0, view.width, view.height, 16f * view.resources.displayMetrics.density)
            }
        }
        setBackgroundColor(android.graphics.Color.WHITE)
        addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    }

    /** What the split lays out: the design's background, the bar's room at the top ([topRoom]), the card. */
    val container = FrameLayout(context).apply {
        val m = (8 * context.resources.displayMetrics.density).toInt()
        addView(card, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT).apply { setMargins(m, 0, m, m) })
    }

    fun load(u: String) {
        url = u
        title = u
        web.loadUrl(u)
    }

    fun back(): Boolean = if (web.canGoBack()) { web.goBack(); true } else false
    fun forward() { if (web.canGoForward()) web.goForward() }
    fun reload() = web.reload()
    fun stop() { web.stopLoading(); loading = false }

    /** Room at the pane's top (px) for the bar over it. */
    fun topRoom(px: Int) {
        val p = px.coerceAtLeast(0)
        if (container.paddingTop != p) container.setPadding(0, p, 0, 0)
    }

    /** The design's background around the card. */
    fun background(color: Int) = container.setBackgroundColor(color)

    /**
     * What is on screen of the page, or of [part] (px in the page view): copied from the
     * window as shown (also video and canvas, which a redraw would miss). Null if it fails.
     */
    fun capture(window: Window, part: Rect? = null, done: (Bitmap?) -> Unit) {
        val at = IntArray(2).also { web.getLocationInWindow(it) }
        val r = part?.let { Rect(it).apply { intersect(0, 0, web.width, web.height) } } ?: Rect(0, 0, web.width, web.height)
        if (r.width() < 8 || r.height() < 8) return done(null)
        r.offset(at[0], at[1])
        val bmp = Bitmap.createBitmap(r.width(), r.height(), Bitmap.Config.ARGB_8888)
        runCatching {
            PixelCopy.request(window, r, bmp, { result -> if (result == PixelCopy.SUCCESS) done(bmp) else { bmp.recycle(); done(null) } }, Handler(Looper.getMainLooper()))
        }.onFailure { bmp.recycle(); done(null) }
    }

    fun pause() = web.onPause()
    fun resume() = web.onResume()

    fun destroy() {
        sharer?.stop()
        sharer = null
        web.stopLoading()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }
}
