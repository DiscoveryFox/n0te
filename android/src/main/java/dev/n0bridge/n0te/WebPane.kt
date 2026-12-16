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
 * One tab of the [WebPane]: its WebView and what it shows (Compose state). Web pages only;
 * mail, phone and store links on it go to the system, downloads too; a link a click opens in a
 * new window becomes a new tab. No access to files or content, no bridge from the page into n0te.
 */
class WebTab(context: Context, url: String, private val pane: WebPane) {
    var title by mutableStateOf(url)
    var url by mutableStateOf(url)
    /** Loading: 0–100. */
    var progress by mutableIntStateOf(0)
    var loading by mutableStateOf(url.isNotEmpty())
    var canBack by mutableStateOf(false)
    var canForward by mutableStateOf(false)
    /** The page drew (or scrolled) since a picture was last taken: shared with guests, a new one is due. */
    @Volatile var dirty = false
    /** When the page was last touched (by the owner or, while shared, a guest). */
    var touchedAt = 0L
    // pkg B: find, zoom, the desktop version, dark pages
    /** "Auf der Seite suchen": the match shown (from 0) and how many there are (-1: no search). */
    var findActive by mutableIntStateOf(0)
    var findTotal by mutableIntStateOf(-1)
    /** The page's text zoom (%: Einstellungen keep one per host). */
    var zoom by mutableIntStateOf(100)
        private set
    /** The desktop version is asked for (this tab). */
    var desktop by mutableStateOf(false)
        private set
    // pkg2 K: the blocker
    /** The page's address as the blocker sees it (read on WebView's threads). */
    @Volatile private var page = url
    /** Requests of the page the blocker blocked (since it started; counted on WebView's threads). */
    private val blockedCount = java.util.concurrent.atomic.AtomicInteger()
    val blocked: Int get() = blockedCount.get()
    /** The CSS that hides what is hidden on [page] (made once per page). */
    private var cosmeticFor = "" to ""

    val web: WebView = object : WebView(context) {
        override fun onDraw(canvas: android.graphics.Canvas) {
            super.onDraw(canvas)
            dirty = true
        }
        // A field a guest focused is theirs: no keyboard here (see WebPane.guestFocus).
        override fun onCheckIsTextEditor(): Boolean = !pane.guestFocus && super.onCheckIsTextEditor()
        override fun onCreateInputConnection(outAttrs: android.view.inputmethod.EditorInfo): android.view.inputmethod.InputConnection? =
            if (pane.guestFocus) null else super.onCreateInputConnection(outAttrs)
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
        // A new window (target="_blank", window.open after a click) is a new tab.
        settings.setSupportMultipleWindows(true)
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val u = request.url.toString()
                if (WebLinks.isWeb(u)) return false
                if (WebLinks.goesOutside(u)) pane.leave(request.url, request.hasGesture(), false)
                return true
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                // Another address (also within the page): its marks go.
                url?.let { if (it != this@WebTab.url) pane.addressChanged(this@WebTab); this@WebTab.url = it; page = it }
                history(view)
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                this@WebTab.loading = true
                // pkg2 K: the blocker for the new page, its count anew, what it hides.
                url?.let { page = it }
                blockedCount.set(0)
                hide(view)
            }

            // pkg2 K: the page's requests asked about (any thread).
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): android.webkit.WebResourceResponse? =
                WebBlock.intercept(request, page) { blockedCount.incrementAndGet() }

            override fun onPageCommitVisible(view: WebView, url: String?) = hide(view)

            override fun onPageFinished(view: WebView, url: String?) {
                this@WebTab.loading = false
                history(view)
                view.title?.takeIf { it.isNotBlank() }?.let { this@WebTab.title = it }
                hide(view)
                // pkg2 K: the marks kept for the page come back.
                pane.loaded(this@WebTab)
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                this@WebTab.progress = newProgress
                if (newProgress >= 100) this@WebTab.loading = false
            }
            override fun onReceivedTitle(view: WebView, t: String?) { if (!t.isNullOrBlank()) this@WebTab.title = t }
            override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: android.os.Message): Boolean {
                // Only for a click (a page can't open tabs by itself), and not too many.
                if (!isUserGesture) return false
                val t = pane.newTab(null) ?: return false
                (resultMsg.obj as? WebView.WebViewTransport)?.webView = t.web
                resultMsg.sendToTarget()
                return true
            }
        }
        setFindListener { active, total, _ -> findActive = active; findTotal = total }
        // A long press on a link: new tab, copy, share (WebPane.linkMenu).
        setOnLongClickListener { pane.longPress(this) }
        // A download only right after a touch on the page (it has no gesture of its own); a PDF
        // asks whether it goes into the notebook (WebInto.kt).
        setDownloadListener { u, ua, disposition, mime, _ ->
            if (!WebLinks.isWeb(u)) return@setDownloadListener
            if (WebInto.isPdf(u, mime ?: "", disposition ?: "")) pane.onPdf(PdfAsk(u, ua ?: "", disposition ?: "", mime ?: ""))
            else pane.leave(Uri.parse(u), WebLinks.recentlyTouched(touchedAt, android.os.SystemClock.uptimeMillis()), true)
        }
        setOnTouchListener { v, e ->
            if (e.actionMasked == android.view.MotionEvent.ACTION_DOWN) pane.touchAt = e.x to e.y
            if (e.actionMasked == android.view.MotionEvent.ACTION_UP) touchedAt = android.os.SystemClock.uptimeMillis()
            pane.touched(v, e)
            false
        }
        // pkg2 K: the blocker's rules are made once a page opens.
        WebBlock.wanted(context)
        if (url.isNotEmpty()) loadUrl(url)
    }

    private fun history(v: WebView) {
        canBack = v.canGoBack()
        canForward = v.canGoForward()
    }

    /** pkg2 K: the CSS that hides what the blocker hides on the page, into it (again changes nothing). */
    private fun hide(v: WebView) {
        val p = page
        val js = if (cosmeticFor.first == p) cosmeticFor.second else WebBlock.cosmetic(p).also { cosmeticFor = p to it }
        if (js.isNotEmpty()) v.evaluateJavascript(js, null)
    }

    /** Text at [z] % (WebView's page zoom for text; pinching zooms everything). */
    fun zoomTo(z: Int) {
        zoom = z
        web.settings.textZoom = z
    }

    /** The desktop version: a computer's user agent (core `browser::desktop_agent`), the page again. */
    fun askDesktop(on: Boolean) {
        if (on == desktop) return
        desktop = on
        web.settings.userAgentString = if (on) Browser.desktopAgent(android.webkit.WebSettings.getDefaultUserAgent(web.context)) else null
        if (url.isNotEmpty()) web.reload()
    }

    /** Pages darkened by the WebView (Android 13+, the app's theme is dark). */
    fun setDark(on: Boolean) {
        if (android.os.Build.VERSION.SDK_INT >= 33) web.settings.isAlgorithmicDarkeningAllowed = on
    }

    fun destroy() {
        web.stopLoading()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }
}

/**
 * A web page beside a notebook, as a pane of the split screen, with tabs: a link in a PDF
 * followed with Einstellungen › Seiten & Ansicht › Links in PDFs öffnen: Daneben. The tab shown
 * ([current]) is what the bar controls and what is shared with guests; the others run on behind.
 */
class WebPane(private val context: Context, url: String, private val outside: (Uri) -> Unit) {
    /** The tabs in the strip's order. */
    val tabs = androidx.compose.runtime.mutableStateListOf<WebTab>()
    /** The tab shown. */
    var current by mutableStateOf(WebTab(context, url, this).also { tabs.add(it) })
        private set
    /** The last tab was closed: the pane goes (set by the activity). */
    var onEmpty: () -> Unit = {}
    /** A tab's page offers a PDF: asked whether it goes into the notebook (set by the activity, WebInto.kt). */
    var onPdf: (PdfAsk) -> Unit = {}

    // What the bar shows: the tab shown's.
    val title: String get() = current.title
    val url: String get() = current.url
    val progress: Int get() = current.progress
    val loading: Boolean get() = current.loading
    val canBack: Boolean get() = current.canBack
    val canForward: Boolean get() = current.canForward
    /** The tab shown drew since a picture was last taken (sharing). */
    var dirty: Boolean
        get() = current.dirty
        set(v) { current.dirty = v }
    /** The tab shown's page. */
    val web: WebView get() = current.web

    /** Going away (slides out, then the activity removes it). */
    var closing by mutableStateOf(false)
    /** Its place in the split: 0 left (top when upright), 1 right (bottom). */
    var slot = 1
    /** Shared with the notebook's guests (a live picture; guests with write rights may use it), or null. */
    var sharer by mutableStateOf<WebSharer?>(null)

    /**
     * The last press on the page was a guest's (injected while shared): a field it focuses is
     * theirs, so this tablet's keyboard stays away (no input connection, hidden if the page
     * asks for it). The owner's own touch takes the focus back.
     */
    var guestFocus = false
        private set
    /** A guest's input is being put in right now (its touches aren't the owner's). */
    private var injecting = false

    /** Runs [put] (a guest's input into the page) as theirs: see [guestFocus]. */
    fun asGuest(down: Boolean, put: () -> Unit) {
        injecting = true
        try {
            if (down) guestFocus = true
            put()
        } finally {
            injecting = false
        }
        if (down) keepKeyboardAway()
    }

    /** A touch on a tab's page: the owner's own takes the page's focus back. */
    internal fun touched(v: View, e: android.view.MotionEvent) {
        if (!injecting && e.actionMasked == android.view.MotionEvent.ACTION_DOWN && guestFocus) {
            guestFocus = false
            (v.context.getSystemService(Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager)?.restartInput(v)
        }
    }

    private fun keepKeyboardAway() {
        val w = web
        val imm = w.context.getSystemService(Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager ?: return
        // The page asks for the keyboard a moment after the field took the focus.
        for (delay in longArrayOf(0, 120, 400)) w.postDelayed({ if (guestFocus) imm.hideSoftInputFromWindow(w.windowToken, 0) }, delay)
    }

    /** A link out or a download the owner is asked about (shared with guests), or null. */
    data class Asked(val uri: Uri, val download: Boolean)
    var asking by mutableStateOf<Asked?>(null)
        private set
    /** After a "Nein": no new question until then (a page asking again and again). */
    private var quietUntil = 0L

    // pkg B: prefs for new tabs, finding, the long-press menu on links
    /** New tabs come dark / in the desktop version (Einstellungen › Browser). */
    private var dark = false
    private var desktop = false

    /** Every tab dark / in the desktop version from now on (the settings, the design). */
    fun applyPrefs(dark: Boolean, desktop: Boolean) {
        val changed = desktop != this.desktop
        this.dark = dark
        this.desktop = desktop
        tabs.forEach { t -> t.setDark(dark); if (changed) t.askDesktop(desktop) }
    }

    /** "Auf der Seite suchen" in the tab shown ("" ends it: the marking goes). */
    fun find(q: String) {
        val t = current
        if (q.isEmpty()) { t.web.clearMatches(); t.findTotal = -1 } else t.web.findAllAsync(q)
    }

    fun findNext(forward: Boolean) = current.web.findNext(forward)

    /** A long press on a link: [url] and where (px in the page view). */
    data class LinkMenu(val url: String, val x: Float, val y: Float)
    var linkMenu by mutableStateOf<LinkMenu?>(null)
    /** Where the page was last pressed (px in the page view). */
    internal var touchAt = 0f to 0f

    /** The owner's long press on a link offers it ([linkMenu]); else the page's own (text selection). */
    internal fun longPress(v: WebView): Boolean {
        if (injecting) return false
        val r = v.hitTestResult
        val (x, y) = touchAt
        return when (r.type) {
            WebView.HitTestResult.SRC_ANCHOR_TYPE -> r.extra?.takeIf { WebLinks.isWeb(it) }?.let { linkMenu = LinkMenu(it, x, y); true } ?: false
            // A picture in a link: its address comes asynchronously.
            WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                val h = Handler(Looper.getMainLooper()) { m -> m.data.getString("url")?.takeIf { WebLinks.isWeb(it) }?.let { linkMenu = LinkMenu(it, x, y) }; true }
                v.requestFocusNodeHref(h.obtainMessage())
                true
            }
            else -> false
        }
    }

    /** A new tab right of the one shown, shown: [url] loaded (null: the page fills it, a new window it opened); null when there are [MAX_TABS] already. */
    fun newTab(url: String?): WebTab? {
        if (tabs.size >= MAX_TABS) return null
        val t = WebTab(context, url ?: "", this)
        t.setDark(dark)
        if (desktop) t.askDesktop(true)
        tabs.add(tabs.indexOf(current) + 1, t)
        show(t)
        return t
    }

    /** Shows tab [t]. */
    fun show(t: WebTab) {
        if (t === current || t !in tabs) return
        card.removeView(current.web)
        current.web.onPause()
        current = t
        // (Under the marks' overlay.)
        if (t.web.parent == null) card.addView(t.web, 0, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        marking?.cancel()
        t.web.onResume()
        t.dirty = true
    }

    /** Closes tab [t] (its right neighbour shows, the left one at the end); the last one closes the pane. */
    fun close(t: WebTab) {
        val i = tabs.indexOf(t)
        if (i < 0) return
        if (tabs.size == 1) { onEmpty(); return }
        if (t === current) show(tabs[if (i + 1 < tabs.size) i + 1 else i - 1])
        tabs.remove(t)
        t.destroy()
    }

    /** A link out or a download: opened, asked about (one question at a time) or dropped. */
    internal fun leave(uri: Uri, gesture: Boolean, download: Boolean) {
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

    /** Marking the page with the pen ("Markieren", WebMarks.kt), while on; how it marks (kept while the pane is open). */
    var marking by mutableStateOf<Marking?>(null)
        private set
    var markKind by mutableStateOf("marker")
    var markColour by mutableIntStateOf(WebMarks.colours[0])
    /** Over the page while marking: takes the pen, shows the stroke at once. */
    val marksView = MarkOverlay(context, this)
    /** Guests' numbers in the page's marks (0 is this tablet). */
    private val markers = ArrayList<String>()
    // pkg2 K: marks that snap to text and are kept
    /** The notebook the pane belongs to (its marks are kept per notebook; "": not kept). */
    var notebookId = ""
    /** "Marker rastet auf Text ein", "Markierungen merken" (the activity sets them). */
    var markSnap = true
    var markKeep = true
    private val marksDir = WebMarks.dir(context)

    /** "Markieren" on or off. */
    fun mark(on: Boolean) {
        marking?.cancel()?.let { web.evaluateJavascript(uniffi.n0te_ffi.webMarkDropScript(0u, it.toUInt()), null) }
        marking = if (on) Marking(markKind, markColour) else null
        marksView.visibility = if (on) View.VISIBLE else View.GONE
        marksView.invalidate()
    }

    fun markLook(kind: String = markKind, colour: Int = markColour) {
        markKind = kind; markColour = colour
        marking?.let { it.kind = kind; it.colour = colour }
    }

    /** Into the page: marks of this tablet (who 0) or a guest's; a stroke that ended snaps and is kept (pkg2 K). */
    private fun put(who: Int, marks: List<uniffi.n0te_ffi.FfiWebMark>) {
        val w = web
        for (m in marks) {
            w.evaluateJavascript(uniffi.n0te_ffi.webMarkScript(who.toUInt(), m, w.width.toFloat(), w.height.toFloat()), null)
            uniffi.n0te_ffi.webMarkEnded(m)?.let { finish(w, who, it.toInt()) }
        }
        marksView.invalidate()
    }

    /** pkg2 K: stroke [stroke] of [who] ended on [w]: the marker snaps to the words it crossed, what to remember is kept. */
    private fun finish(w: WebView, who: Int, stroke: Int) {
        val keep = markKeep && notebookId.isNotEmpty()
        if (!markSnap && !keep) return
        val (nb, url, dir) = Triple(notebookId, current.url, marksDir)
        w.evaluateJavascript(uniffi.n0te_ffi.webMarkFinishScript(who.toUInt(), stroke.toUInt(), markSnap, keep)) { answer ->
            if (keep && answer != null) N0te.background({ uniffi.n0te_ffi.webMarksKeep(dir, nb, url, answer, System.currentTimeMillis()) }) {}
        }
    }

    /** pkg2 K: tab [t]'s page loaded: the marks kept for it come back (a moment later, its text is there then). */
    internal fun loaded(t: WebTab) {
        if (!markKeep || notebookId.isEmpty() || !WebLinks.isWeb(t.url)) return
        val (nb, url, dir) = Triple(notebookId, t.url, marksDir)
        N0te.background({ if (uniffi.n0te_ffi.webMarksKept(dir, nb, url) > 0u) uniffi.n0te_ffi.webMarksNeedText(dir, nb, url) else null }) { r ->
            val needsText = r.getOrNull() ?: return@background
            t.web.postDelayed({
                if (t.url != url) return@postDelayed
                val put = { text: String? -> N0te.background({ uniffi.n0te_ffi.webMarksRestoreScript(dir, nb, url, text) }) { js -> js.getOrNull()?.takeIf { it.isNotEmpty() }?.let { t.web.evaluateJavascript(it, null) } } }
                if (needsText) t.web.evaluateJavascript(uniffi.n0te_ffi.webMarksTextScript()) { put(it) } else put(null)
            }, WebMarks.RESTORE_MS)
        }
    }

    // The pen on the overlay (view px = the page view's px).
    internal fun markDown(x: Float, y: Float) { marking?.let { put(0, it.down(x, y)) } }
    internal fun markAdd(x: Float, y: Float) { marking?.add(x, y) }
    internal fun markFlush() { marking?.let { put(0, it.flush()) } }
    internal fun markUp(x: Float, y: Float) { marking?.let { put(0, it.up(x, y)) } }
    internal fun markCancel() { marking?.cancel()?.let { web.evaluateJavascript(uniffi.n0te_ffi.webMarkDropScript(0u, it.toUInt()), null); marksView.invalidate() } }

    /** "Markierungen dieser Seite löschen": every mark off the page, and what is kept of it (pkg2 K). */
    fun clearMarks() {
        web.evaluateJavascript(uniffi.n0te_ffi.webMarksClearScript(), null)
        if (notebookId.isNotEmpty()) {
            val (nb, url, dir) = Triple(notebookId, current.url, marksDir)
            N0te.background({ uniffi.n0te_ffi.webMarksForget(dir, nb, url) }) {}
        }
    }

    /** A guest's mark (checked by the engine: write rights, this share) into the page, as theirs. */
    fun guestMark(guest: String, mark: uniffi.n0te_ffi.FfiWebMark) {
        val m = uniffi.n0te_ffi.webMarkForGuest(mark, web.width.toUInt(), web.height.toUInt()) ?: return
        val i = markers.indexOf(guest).let { if (it >= 0) it else { if (markers.size < 255) markers.add(guest); markers.size - 1 } }
        put(i + 1, listOf(m))
    }

    /** Tab [t] went to another address: its marks go (a stroke being drawn on it ends). */
    internal fun addressChanged(t: WebTab) {
        if (t === current) marking?.cancel()
        t.web.evaluateJavascript(uniffi.n0te_ffi.webMarksClearScript(), null)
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
        addView(current.web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        addView(marksView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    }

    /** What the split lays out: the design's background, the bar's room at the top ([topRoom]), the card. */
    val container = FrameLayout(context).apply {
        val m = (8 * context.resources.displayMetrics.density).toInt()
        addView(card, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT).apply { setMargins(m, 0, m, m) })
    }

    fun load(u: String) {
        current.url = u
        current.title = u
        web.loadUrl(u)
    }

    fun back(): Boolean = if (web.canGoBack()) { web.goBack(); true } else false
    fun forward() { if (web.canGoForward()) web.goForward() }
    fun reload() = web.reload()
    fun stop() { web.stopLoading(); current.loading = false }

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
        tabs.toList().forEach { it.destroy() }
        tabs.clear()
    }

    companion object {
        /** At most this many tabs. */
        const val MAX_TABS = 8
    }
}
