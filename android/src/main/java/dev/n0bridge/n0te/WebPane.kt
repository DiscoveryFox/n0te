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
import androidx.compose.ui.graphics.asImageBitmap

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
class WebTab(context: Context, url: String, private val pane: WebPane, val private: Boolean = false) {
    // pkg2 T: one of the notebook's own tabs (its workspace); its picture for the overview.
    var nb by mutableStateOf(false)
    var thumb by mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null)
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
    /** pkg2 R: what its page said after it loaded (an article, the reader page, its language; WebReader.kt). */
    val read = TabReading()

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
        // The page wouldn't scroll further up (nothing in it took the pull): pull to refresh may start (pkg2 T).
        override fun onOverScrolled(scrollX: Int, scrollY: Int, clampedX: Boolean, clampedY: Boolean) {
            super.onOverScrolled(scrollX, scrollY, clampedX, clampedY)
            if (clampedY && scrollY == 0) pane.overTop = true
        }
        // pkg2 Q + R: n0te's items in the page's text selection menu: "Ins Notizbuch" (WebSelect)
        // around Nachschlagen, Übersetzen, Vorlesen (WebSelectionMenu).
        override fun startActionMode(callback: android.view.ActionMode.Callback?, type: Int): android.view.ActionMode? =
            super.startActionMode(callback?.let { cb -> WebSelect.wrap(WebSelectionMenu.wrap(cb) { id, mode -> pane.reading.selectionItem(this@WebTab, id, mode) }, this, pane) }, type)
    }.apply {
        // A private tab: a WebView profile of its own (cookies, storage, cache apart; gone when the last one closes).
        if (private) PrivateWeb.use(this)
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
                pane.reading.started(this@WebTab)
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
                pane.reading.loaded(this@WebTab)
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                this@WebTab.progress = newProgress
                if (newProgress >= 100) this@WebTab.loading = false
            }
            override fun onReceivedTitle(view: WebView, t: String?) { if (!t.isNullOrBlank()) this@WebTab.title = t }
            // A file field (Moodle's hand-in): "Aus n0te" or a file of one's own (pkg2 T; the activity asks).
            override fun onShowFileChooser(view: WebView, callback: android.webkit.ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean =
                pane.onFileAsk(FileAsk(callback, params, this@WebTab))
            override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: android.os.Message): Boolean {
                // Only for a click (a page can't open tabs by itself), and not too many.
                if (!isUserGesture) return false
                val t = pane.newTab(null, this@WebTab.nb, this@WebTab.private) ?: return false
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
            // Other files: into Downloads by n0te (pkg2 T), after a touch on the page or the owner's yes.
            else pane.leaveDownload(DownloadAsk(u, ua ?: "", disposition ?: "", mime ?: "", this@WebTab.private), WebLinks.recentlyTouched(touchedAt, android.os.SystemClock.uptimeMillis()))
        }
        setOnTouchListener { v, e ->
            if (e.actionMasked == android.view.MotionEvent.ACTION_DOWN) pane.touchAt = e.x to e.y
            if (e.actionMasked == android.view.MotionEvent.ACTION_UP) touchedAt = android.os.SystemClock.uptimeMillis()
            pane.touched(v, e)
            // Swipes from the edges (back / forward) and pull to refresh (pkg2 T).
            pane.gesture(v as WebView, e)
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

    /** A small picture of the page as it shows now (the tab overview), pkg2 T. */
    fun snap() {
        val w = web.width; val h = web.height
        if (w < 8 || h < 8) return
        runCatching {
            val k = 0.3f
            val b = Bitmap.createBitmap((w * k).toInt().coerceAtLeast(1), (h * k).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
            val c = android.graphics.Canvas(b)
            c.scale(k, k)
            c.translate(-web.scrollX.toFloat(), -web.scrollY.toFloat())
            web.draw(c)
            thumb = b.asImageBitmap()
        }
    }

    fun destroy() {
        web.stopLoading()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }
}

/** A page's file field asks (pkg2 T): where the answer goes, what it takes, which tab. */
class FileAsk(val callback: android.webkit.ValueCallback<Array<Uri>>, val params: WebChromeClient.FileChooserParams, val tab: WebTab) {
    /** What it accepts, comma-separated (MIME types and extensions). */
    val accept: String get() = params.acceptTypes?.filter { it.isNotBlank() }?.joinToString(",") ?: ""
    val multiple: Boolean get() = params.mode == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE
    private var answered = false
    /** The answer, once (nothing: the field stays empty). */
    fun answer(uris: Array<Uri>?) { if (!answered) { answered = true; runCatching { callback.onReceiveValue(uris) } } }
}

/** A file (not a page) the page leads to (pkg2 T): n0te downloads it into Downloads. */
data class DownloadAsk(val url: String, val userAgent: String, val disposition: String, val mime: String, val private: Boolean)

/**
 * Private tabs (pkg2 T): a WebView profile of their own (androidx.webkit's multi-profile, WebView
 * 117+), so cookies, storage and the cache stay apart and go when the last private tab closes.
 * Without it (an older WebView) there are no private tabs: "Neuer privater Tab" says so.
 */
object PrivateWeb {
    const val NAME = "n0te-private"

    fun supported(): Boolean = runCatching { androidx.webkit.WebViewFeature.isFeatureSupported(androidx.webkit.WebViewFeature.MULTI_PROFILE) }.getOrDefault(false)

    fun use(web: WebView) {
        if (!supported()) return
        runCatching {
            androidx.webkit.ProfileStore.getInstance().getOrCreateProfile(NAME)
            androidx.webkit.WebViewCompat.setProfile(web, NAME)
        }
    }

    /** The private profile's cookies for [url] (downloads from a private tab). */
    fun cookies(url: String): String? = runCatching { androidx.webkit.ProfileStore.getInstance().getProfile(NAME)?.cookieManager?.getCookie(url) }.getOrNull()

    /** The last private tab closed: everything of the profile goes (once no WebView uses it). */
    fun forget() {
        if (!supported()) return
        for (delay in longArrayOf(300, 1500, 5000)) {
            Handler(Looper.getMainLooper()).postDelayed({ runCatching { androidx.webkit.ProfileStore.getInstance().deleteProfile(NAME) } }, delay)
        }
    }
}

/** Edge swipes and pull to refresh, the numbers (pure: tested on the JVM). */
object WebGestures {
    /** How near the side a finger starts a swipe (dp), how far it must come (dp). */
    const val EDGE_DP = 24f
    const val GO_DP = 90f
    /** How far pulling down must come to reload (dp). */
    const val PULL_DP = 110f

    /** Where a finger went down: from the left edge (back), the right (forward), or neither. */
    fun edge(x: Float, width: Float, density: Float): Boolean? = when {
        x <= EDGE_DP * density -> true
        x >= width - EDGE_DP * density -> false
        else -> null
    }

    /** A swipe from the edge counts once it moved more sideways (the right way) than up or down. */
    fun sideways(back: Boolean, dx: Float, dy: Float, slop: Float): Boolean = kotlin.math.abs(dx) > slop && kotlin.math.abs(dx) > kotlin.math.abs(dy) && (if (back) dx > 0 else dx < 0)

    /** Letting go: back / forward when it came far enough. */
    fun goes(dx: Float, density: Float): Boolean = kotlin.math.abs(dx) >= GO_DP * density
}

/**
 * A web page beside a notebook, as a pane of the split screen, with tabs: a link in a PDF
 * followed with Einstellungen › Seiten & Ansicht › Links in PDFs öffnen: Daneben. The tab shown
 * ([current]) is what the bar controls and what is shared with guests; the others run on behind.
 */
class WebPane(private val context: Context, url: String, private val outside: (Uri) -> Unit) {
    /** pkg2 R: reader view, reading aloud, looking up, translating (WebReader.kt). */
    val reading = WebReading(context, this)
    /** The tabs in the strip's order. */
    val tabs = androidx.compose.runtime.mutableStateListOf<WebTab>()
    /** The tab shown. */
    var current by mutableStateOf(WebTab(context, url, this).also { tabs.add(it) })
        private set
    /** The last tab was closed: the pane goes (set by the activity). */
    var onEmpty: () -> Unit = {}
    /** A tab's page offers a PDF: asked whether it goes into the notebook (set by the activity, WebInto.kt). */
    var onPdf: (PdfAsk) -> Unit = {}
    // pkg2 T: the notebook beside (its own tabs), a page's file field, downloads, gestures
    /** The notebook beside: its id (its tabs are kept with it). */
    var notebook = ""
    /** A page's file field asks: the activity offers "Aus n0te" (false: no answer here, the page gets nothing). */
    var onFileAsk: (FileAsk) -> Boolean = { it.answer(null); true }
    /** A file the page leads to, to download (set by the activity: DownloadManager). */
    var onDownload: (DownloadAsk) -> Unit = {}
    /** A swipe from an edge under way: back (true) or forward, how far (px), where (y px); null: none. */
    data class Swipe(val back: Boolean, val dx: Float, val y: Float)
    var swipe by mutableStateOf<Swipe?>(null)
        private set
    /** Pulling down at the page's top: how far (px; 0: not). */
    var pull by androidx.compose.runtime.mutableFloatStateOf(0f)
        private set
    /** The page reported it can't scroll further up during this touch (WebTab.onOverScrolled). */
    internal var overTop = false
    private var gDown: Pair<Float, Float>? = null
    private var gEdge: Boolean? = null
    private var gTaking = false

    /**
     * A finger on the page: from the left / right edge sideways → back / forward (an arrow grows
     * with it); at the page's top pulled down → reload. Not while marking (the pen marks there) and
     * not for a guest's injected input. True: the gesture is n0te's (the page gets a cancel).
     */
    internal fun gesture(v: WebView, e: android.view.MotionEvent): Boolean {
        if (injecting || marking != null || e.pointerCount > 1) {
            if (gTaking) endGesture(v, e, cancel = true)
            return false
        }
        val d = v.resources.displayMetrics.density
        val slop = 12f * d
        when (e.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> {
                gDown = e.x to e.y
                gEdge = WebGestures.edge(e.x, v.width.toFloat(), d)
                gTaking = false
                // (Only what the page itself didn't take counts: a map or a list in it pans first.)
                overTop = false
            }
            android.view.MotionEvent.ACTION_MOVE -> {
                val (x0, y0) = gDown ?: return false
                val dx = e.x - x0; val dy = e.y - y0
                val edge = gEdge
                if (!gTaking) {
                    val side = edge != null && WebGestures.sideways(edge, dx, dy, slop)
                    val down = edge == null && overTop && dy > slop && dy > kotlin.math.abs(dx) * 1.5f
                    if (side || down) {
                        gTaking = true
                        // The page lets go of this touch (it scrolled or pressed nothing yet).
                        val c = android.view.MotionEvent.obtain(e).apply { action = android.view.MotionEvent.ACTION_CANCEL }
                        v.onTouchEvent(c); c.recycle()
                    } else if (kotlin.math.abs(dx) > slop * 2 || kotlin.math.abs(dy) > slop * 2) {
                        gEdge = null
                        if (dy < 0) overTop = false
                    }
                }
                if (gTaking) {
                    if (edge != null) swipe = Swipe(edge, kotlin.math.abs(dx), e.y) else pull = dy.coerceAtLeast(0f)
                    return true
                }
            }
            android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> if (gTaking) { endGesture(v, e, cancel = e.actionMasked == android.view.MotionEvent.ACTION_CANCEL); return true }
        }
        return false
    }

    private fun endGesture(v: WebView, e: android.view.MotionEvent, cancel: Boolean) {
        val d = v.resources.displayMetrics.density
        val sw = swipe
        val pulled = pull
        swipe = null; pull = 0f; gTaking = false; gDown = null; gEdge = null
        if (cancel) return
        if (sw != null && WebGestures.goes(sw.dx, d)) { if (sw.back) back() else forward() }
        else if (sw == null && pulled >= WebGestures.PULL_DP * d) reload()
    }

    /** A download: after a touch (or the owner's yes while shared) to [onDownload]; else dropped. */
    internal fun leaveDownload(a: DownloadAsk, gesture: Boolean) {
        when (WebLinks.leave(gesture, sharer != null)) {
            WebLinks.Leave.OPEN -> onDownload(a)
            WebLinks.Leave.ASK -> if (asking == null && android.os.SystemClock.uptimeMillis() >= quietUntil) { asking = Asked(Uri.parse(a.url), true); askedDownload = a }
            WebLinks.Leave.DROP -> {}
        }
    }
    private var askedDownload: DownloadAsk? = null
    /** pkg2 Q: text selected on the page goes into the notebook as a quote (set by the activity). */
    var onQuote: (String) -> Unit = {}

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

    /** A long press on a link: [url] and where (px in the page view); pkg2 Q: on a picture, its address [image] ([url] "" without a link). */
    data class LinkMenu(val url: String, val x: Float, val y: Float, val image: String? = null)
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
            // A picture in a link: its address comes asynchronously (pkg2 Q: the picture's too).
            WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                val src = r.extra
                val h = Handler(Looper.getMainLooper()) { m -> m.data.getString("url")?.takeIf { WebLinks.isWeb(it) }?.let { linkMenu = LinkMenu(it, x, y, src) }; true }
                v.requestFocusNodeHref(h.obtainMessage())
                true
            }
            // pkg2 Q: a picture: "Bild ins Notizbuch".
            WebView.HitTestResult.IMAGE_TYPE -> r.extra?.takeIf { it.isNotBlank() }?.let { linkMenu = LinkMenu("", x, y, it); true } ?: false
            else -> false
        }
    }

    /**
     * A new tab, shown: [url] loaded (null: the page fills it, a new window it opened), one of the
     * notebook's ([nb]) or a general one, private or not; right of the one shown when it is in
     * that group, else at the group's end (general tabs first). Null when there are [MAX_TABS].
     */
    fun newTab(url: String?, nb: Boolean = current.nb, private: Boolean = current.private): WebTab? {
        if (tabs.size >= MAX_TABS) return null
        if (private && !PrivateWeb.supported()) return null
        val t = WebTab(context, url ?: "", this, private)
        t.nb = nb && !private
        t.setDark(dark)
        if (desktop) t.askDesktop(true)
        tabs.add(TabGroups.place(tabs.map { it.nb }, tabs.indexOf(current), t.nb), t)
        show(t)
        return t
    }

    /** Tab [t] into the notebook's tabs ([nb]) or the general ones: first of the notebook's, last of the general ones. */
    fun moveTab(t: WebTab, nb: Boolean) {
        if (t.nb == nb || t.private || t !in tabs) return
        tabs.remove(t)
        t.nb = nb
        tabs.add(tabs.count { !it.nb }, t)
    }

    /** Shows tab [t]. */
    fun show(t: WebTab) {
        if (t === current || t !in tabs) return
        // Its picture for the tab overview, as it looked (pkg2 T).
        current.snap()
        card.removeView(current.web)
        current.web.onPause()
        current = t
        // (Under the marks' overlay.)
        if (t.web.parent == null) card.addView(t.web, 0, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        marking?.cancel()
        t.web.onResume()
        t.dirty = true
        reading.tabChanged()
    }

    /** Closes tab [t] (its right neighbour shows, the left one at the end); the last one closes the pane. */
    fun close(t: WebTab) {
        val i = tabs.indexOf(t)
        if (i < 0) return
        // Remembered ("Zuletzt geschlossen"; never a private one), pkg2 T.
        Browser.closedTab(t.url, t.title, if (t.nb) notebook else "", t.private)
        if (tabs.size == 1) { onEmpty(); return }
        if (reading.speaking?.tab === t) reading.hush()
        if (t === current) show(tabs[if (i + 1 < tabs.size) i + 1 else i - 1])
        tabs.remove(t)
        t.destroy()
        if (t.private && tabs.none { it.private }) PrivateWeb.forget()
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
        val dl = askedDownload.also { askedDownload = null }
        if (open) { if (a.download && dl != null) onDownload(dl) else outside(a.uri) } else quietUntil = android.os.SystemClock.uptimeMillis() + 3000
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
        reading.destroy()
        sharer?.stop()
        sharer = null
        val private = tabs.any { it.private }
        tabs.toList().forEach { it.destroy() }
        tabs.clear()
        if (private) PrivateWeb.forget()
    }

    companion object {
        /** At most this many tabs. */
        /** At most this many tabs (core `browser::TABS_MAX`: general and the notebook's together). */
        const val MAX_TABS = 12
    }
}

/** Where a new tab goes among the groups (pure: tested on the JVM): general tabs first, then the notebook's. */
object TabGroups {
    /** The index for a new tab of group [nb] among tabs whose groups are [groups], the one shown at [shown]. */
    fun place(groups: List<Boolean>, shown: Int, nb: Boolean): Int = when {
        shown in groups.indices && groups[shown] == nb -> shown + 1
        nb -> groups.size
        else -> groups.count { !it }
    }
}
