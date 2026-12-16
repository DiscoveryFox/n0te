package dev.n0bridge.n0te

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.foundation.background
import androidx.compose.ui.focus.focusRequester
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The rules of live web pages that need no Android (tested on the JVM): where a page point is
 * on the web page's own view, where its bar goes.
 */
object WebPageRules {
    /** Page point ([x], [y]) of a [pageW] × [pageH] page on its web view of [viewW] × [viewH] px. */
    fun toView(x: Float, y: Float, pageW: Float, pageH: Float, viewW: Int, viewH: Int): Pair<Float, Float> {
        if (pageW <= 0f || pageH <= 0f) return 0f to 0f
        return (x / pageW * viewW).coerceIn(0f, viewW.toFloat()) to (y / pageH * viewH).coerceIn(0f, viewH.toFloat())
    }

    /**
     * Where a page's bar ([barW] × [barH] px) goes: right-aligned above the page's top right
     * corner, on the page while its top is out of view, always inside the view ([viewW] × [viewH]).
     * Null when the page is out of view or too small on the screen to use.
     */
    fun barAt(left: Float, top: Float, right: Float, bottom: Float, viewW: Float, viewH: Float, barW: Float, barH: Float, minPageW: Float): Pair<Float, Float>? {
        if (right < 0f || left > viewW || bottom < 0f || top > viewH || right - left < minPageW) return null
        val x = (right - barW).coerceIn(4f, (viewW - barW - 4f).coerceAtLeast(4f))
        val y = (top - barH - 2f).coerceIn(4f, (bottom - barH).coerceAtLeast(4f))
        return x to y
    }

    /** The host a page's bar shows ("wikipedia.org"). */
    fun title(url: String): String = WebLinks.shown(url)

    /** Whether a picture's pixels looked at are all one colour (the engine drew nothing into it). */
    fun blank(px: IntArray): Boolean = px.isEmpty() || px.all { it == px[0] }
}

/**
 * Live web pages as pages of the notebook (core `webpage`; n0te Laptop/Tablet: webpages.rs): a
 * page of a fixed format (A4, a tablet's or a laptop's screen, a square) whose paper is a web
 * page, live on every device that shows it.
 *
 * How it shows: each running page is a real [WebView] laid out at the format's CSS size, BEHIND
 * the page view (first child of the pane's frame) and moved and scaled with the camera before
 * every frame is drawn ([onPreDraw]: it never lags behind the page). The page view leaves the
 * page clear where the web page shows ([NotebookView.WebLayer]) and draws the ink over it; the
 * pen's live stroke stays on the low-latency layer on top. So the pen writes as fast as anywhere,
 * moving the notebook only moves the web view (nothing is drawn again), and the page's own
 * scrolling, video and typing are the WebView's own. One finger on it goes into it (forwarded by
 * the page view, [touch]); two fingers move and zoom the notebook.
 *
 * At most [uniffi.n0te_ffi.webMaxLive] run (the nearest the middle of the view; the one full
 * screen always); the others show their last picture ([SheetState.webSnap]), which this device
 * takes once a page settled, when it stops and on "Aktualisieren" (at most every 30 s
 * otherwise) and keeps in the notebook. Where a page goes inside (a link, back, forward) becomes
 * its address, so every device shows the same page.
 */
class LivePages(private val context: Context, private val view: NotebookView) : NotebookView.WebLayer, ViewTreeObserver.OnPreDrawListener {

    /** One web page running here. */
    inner class Live(val sheetId: String, var url: String, var cssW: Int, var cssH: Int) {
        /** The page drew since it started (until then its picture shows). */
        var shown = false
        var loading by mutableStateOf(true)
        var canBack by mutableStateOf(false)
        var canForward by mutableStateOf(false)
        var changedAt = SystemClock.uptimeMillis()
        val openedAt = changedAt
        var snappedAt = -1L
        var asked = false
        var busy = false
        /** When its picture last came out blank (the engine drew nothing): not tried again for a while. */
        var blankAt = -1L
        /** When the page was last touched (a download or a mail link counts as asked for then). */
        var touchedAt = 0L

        /** pkg2 K: the page's address as the blocker sees it, the CSS that hides what it hides (made once per page). */
        @Volatile private var page = url
        private var cosmeticFor = "" to ""

        @SuppressLint("SetJavaScriptEnabled")
        val web: WebView = object : WebView(context) {
            override fun onDraw(canvas: Canvas) {
                super.onDraw(canvas)
                changedAt = SystemClock.uptimeMillis()
            }
            override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) {
                super.onScrollChanged(l, t, oldl, oldt)
                changedAt = SystemClock.uptimeMillis()
            }
        }.apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            // Laid out exactly as wide as the format asks (its CSS width), as on the laptop.
            settings.useWideViewPort = false
            settings.loadWithOverviewMode = false
            settings.builtInZoomControls = false
            settings.setSupportMultipleWindows(false)
            isFocusable = true
            isFocusableInTouchMode = true
            setBackgroundColor(android.graphics.Color.WHITE)
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    val u = request.url.toString()
                    if (WebLinks.isWeb(u)) return false
                    if (WebLinks.goesOutside(u) && request.hasGesture()) outside(request.url)
                    return true
                }
                override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) { loading = true; url?.let { page = it }; hide(view) }
                // pkg2 K: the browser's blocker here too (requests asked about on WebView's threads; what it hides).
                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): android.webkit.WebResourceResponse? = WebBlock.intercept(request, page) {}
                override fun onPageCommitVisible(view: WebView, url: String?) { shown = true; this@LivePages.view.invalidate(); hide(view) }
                override fun onPageFinished(view: WebView, url: String?) {
                    hide(view)
                    loading = false
                    shown = true
                    history(view)
                    this@LivePages.view.invalidate()
                    url?.let { moved(this@Live, it) }
                }
                override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) { history(view) }
            }
            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView, newProgress: Int) { if (newProgress >= 100) loading = false }
            }
            setDownloadListener { u, _, _, _, _ ->
                if (WebLinks.isWeb(u) && WebLinks.recentlyTouched(touchedAt, SystemClock.uptimeMillis())) outside(android.net.Uri.parse(u))
            }
            WebBlock.wanted(context)
            loadUrl(this@Live.url)
        }

        private fun hide(v: WebView) {
            val p = page
            val js = if (cosmeticFor.first == p) cosmeticFor.second else WebBlock.cosmetic(p).also { cosmeticFor = p to it }
            if (js.isNotEmpty()) v.evaluateJavascript(js, null)
        }

        private fun history(v: WebView) {
            canBack = v.canGoBack()
            canForward = v.canGoForward()
        }
    }

    private val live = HashMap<String, Live>()
    private var host: FrameLayout? = null
    /** The page the keyboard goes to (touched last). */
    var focus: String? = null; private set
    /** Counts changes of what runs (the bars follow). */
    var tick by mutableIntStateOf(0); private set
    /** Every bar's place on the screen (px), by sheet id: read while laid out only (moving costs no composition). */
    val bars = HashMap<String, androidx.compose.runtime.MutableState<IntOffset?>>()

    /** Mail, phone, maps, a download: to the system (the activity's). */
    var outside: (android.net.Uri) -> Unit = {}
    /** Guests who may only read keep no pictures and move no page. */
    var readOnly: () -> Boolean = { false }
    /** Off (the pane paused, slides shown): nothing runs. */
    var paused = false
        set(v) { field = v; follow() }

    /** Puts the web views into the pane's frame (behind the page view). */
    fun attach(frame: FrameLayout) {
        host = frame
        frame.viewTreeObserver.addOnPreDrawListener(this)
        view.webLayer = this
    }

    /** Everything stops (the pane closes). */
    fun destroy() {
        host?.viewTreeObserver?.takeIf { it.isAlive }?.removeOnPreDrawListener(this)
        host?.removeCallbacks(ticker)
        live.keys.toList().forEach { stop(it, keep = false) }
        host = null
    }

    fun live(sheetId: String): Live? = live[sheetId]

    override fun shows(sheetId: String): Boolean = live[sheetId]?.shown == true

    override fun touch(sheetId: String, action: Int, x: Float, y: Float, downTime: Long, eventTime: Long) {
        val l = live[sheetId] ?: return
        val p = view.webPlaces().firstOrNull { it.sheetId == sheetId } ?: return
        val lp = l.web.layoutParams ?: return
        val (lx, ly) = WebPageRules.toView(x, y, p.rect.width(), p.rect.height(), lp.width, lp.height)
        if (action == MotionEvent.ACTION_DOWN) {
            focus = sheetId
            l.touchedAt = SystemClock.uptimeMillis()
            if (!l.web.hasFocus()) l.web.requestFocus()
        }
        val props = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_FINGER })
        val coords = arrayOf(MotionEvent.PointerCoords().apply { this.x = lx; this.y = ly; pressure = 1f; size = 1f })
        val e = MotionEvent.obtain(downTime, eventTime, action, 1, props, coords, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
        l.web.dispatchTouchEvent(e)
        e.recycle()
    }

    override fun elsewhere() {
        val f = focus ?: return
        focus = null
        live[f]?.web?.let { w ->
            w.clearFocus()
            (context.getSystemService(Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager)?.hideSoftInputFromWindow(w.windowToken, 0)
        }
    }

    /** Before every frame: the web views where their pages are; what should run, runs. */
    override fun onPreDraw(): Boolean {
        place()
        // What runs changes only when the view, the pages or the focus did.
        val key = listOf(view.scale, view.tx, view.ty, view.width, view.height, view.board?.sheetId, focus, paused, view.model?.placed)
        if (key != lastKey) {
            lastKey = key
            if (wanted() != live.keys) host?.post { follow() }
        }
        return true
    }
    private var lastKey: List<Any?>? = null

    /** The pages to run now. */
    private fun wanted(): Set<String> {
        if (paused || view.width <= 0) return emptySet()
        val places = view.webPlaces()
        if (places.isEmpty()) return emptySet()
        val v = view.worldView()
        val keep = view.board?.sheetId ?: focus
        return uniffi.n0te_ffi.webLivePages(places.map { it.sheetId }, places.flatMap { listOf(it.rect.left, it.rect.top, it.rect.right, it.rect.bottom) },
            listOf(v.left, v.top, v.right, v.bottom), uniffi.n0te_ffi.webMaxLive(), keep).toSet()
    }

    /** Starts the pages in or near view and stops the others (their last picture kept); a page another device moved goes there. */
    fun follow() {
        val frame = host ?: return
        val want = wanted()
        for (id in live.keys - want) stop(id, keep = true)
        val places = view.webPlaces()
        for (id in want) {
            val p = places.firstOrNull { it.sheetId == id } ?: continue
            val url = p.spec.webUrl ?: continue
            val css = uniffi.n0te_ffi.webViewport(p.spec.width, p.spec.height)
            val (cw, ch) = css[0].toInt() to css[1].toInt()
            val d = context.resources.displayMetrics.density
            val l = live[id]
            if (l == null) {
                val n = Live(id, url, cw, ch)
                live[id] = n
                frame.addView(n.web, 0, FrameLayout.LayoutParams((cw * d).toInt(), (ch * d).toInt()))
                n.web.pivotX = 0f; n.web.pivotY = 0f
            } else {
                if (l.cssW != cw || l.cssH != ch) {
                    l.cssW = cw; l.cssH = ch
                    l.web.layoutParams = FrameLayout.LayoutParams((cw * d).toInt(), (ch * d).toInt())
                }
                // Moved elsewhere (another device, "Adresse ändern"): it goes there.
                if (l.url != url) { l.url = url; l.asked = true; l.web.loadUrl(url) }
            }
        }
        frame.removeCallbacks(ticker)
        if (live.isNotEmpty()) frame.postDelayed(ticker, 1000)
        tick++
        place()
        view.invalidate()
    }

    private fun stop(id: String, keep: Boolean) {
        val l = live.remove(id) ?: return
        if (keep && l.shown) snapshot(l, "leaving")
        if (focus == id) elsewhere()
        bars.remove(id)
        l.web.stopLoading()
        (l.web.parent as? ViewGroup)?.removeView(l.web)
        l.web.destroy()
    }

    /** The web views follow their pages (the camera), and the bars too. */
    private fun place() {
        val places = view.webPlaces()
        if (live.isEmpty() && bars.isEmpty() && places.isEmpty()) return
        val d = context.resources.displayMetrics.density
        for (l in live.values) {
            val p = places.firstOrNull { it.sheetId == l.sheetId }
            val lp = l.web.layoutParams
            if (p == null || lp == null || lp.width <= 0 || lp.height <= 0) { l.web.translationX = -100000f; continue }
            val r = view.screenRect(p)
            l.web.scaleX = r.width() / lp.width
            l.web.scaleY = r.height() / lp.height
            l.web.translationX = r.left
            l.web.translationY = r.top
        }
        for (p in places) {
            val r = view.screenRect(p)
            val at = WebPageRules.barAt(r.left, r.top, r.right, r.bottom, view.width.toFloat(), view.height.toFloat(), BAR_W_DP * d, BAR_H_DP * d, MIN_PAGE_DP * d)
            val pos = at?.let { IntOffset(it.first.toInt(), it.second.toInt()) }
            val st = bars.getOrPut(p.sheetId) { tick++; mutableStateOf(null) }
            if (st.value != pos) st.value = pos
        }
        if (bars.keys.any { k -> places.none { it.sheetId == k } }) { bars.keys.retainAll(places.map { it.sheetId }.toSet()); tick++ }
    }

    private val ticker = object : Runnable {
        override fun run() {
            due()
            if (live.isNotEmpty()) host?.postDelayed(this, 1000)
        }
    }

    /** Pictures due: pages that settled (or never rest) and pages asked to ("Aktualisieren"). */
    private fun due() {
        val now = SystemClock.uptimeMillis()
        for (l in live.values.toList()) {
            if (!l.shown || l.loading || l.busy) continue
            val quiet = now - l.changedAt >= uniffi.n0te_ffi.webSettleMs()
            val restless = now - (if (l.snappedAt >= 0) l.snappedAt else l.openedAt) >= RESTLESS_MS
            if (!quiet && !restless) continue
            snapshot(l, if (l.asked) "asked" else "settled")
        }
    }

    /** Takes and keeps a picture of [l] when one is due ([why]: "settled", "leaving", "asked"). */
    private fun snapshot(l: Live, why: String) {
        val m = view.model ?: return
        if (readOnly() || l.busy) return
        val now = SystemClock.uptimeMillis()
        if (why != "asked" && l.blankAt >= 0 && now - l.blankAt < BLANK_WAIT_MS) return
        val hasOne = m.sheets[l.sheetId]?.webSnap() != null
        if (!uniffi.n0te_ffi.webSnapshotDue(why, if (l.snappedAt >= 0) now - l.snappedAt else -1L, hasOne)) return
        val p = view.webPlaces().firstOrNull { it.sheetId == l.sheetId } ?: m.placed.firstOrNull { it.sheetId == l.sheetId } ?: return
        val size = uniffi.n0te_ffi.webSnapshotSize(l.cssW.toUInt(), l.cssH.toUInt())
        val (w, h, q) = Triple(size[0].toInt(), size[1].toInt(), size[2].toInt())
        val lp = l.web.layoutParams ?: return
        if (lp.width <= 0 || lp.height <= 0 || l.web.width <= 0) return
        val bmp = runCatching { Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888) }.getOrNull() ?: return
        // The page as it is, drawn into the picture (the web view's own drawing, not the screen:
        // the ink and the page view in front of it stay out).
        val ok = runCatching {
            val c = Canvas(bmp)
            c.scale(w / lp.width.toFloat(), h / lp.height.toFloat())
            l.web.draw(c)
        }.isSuccess
        // Nothing drawn (one colour all over): not kept over a picture that shows something.
        val blank = !ok || WebPageRules.blank(IntArray(BLANK_GRID * BLANK_GRID) { i -> bmp.getPixel((i % BLANK_GRID) * (w - 1) / (BLANK_GRID - 1), (i / BLANK_GRID) * (h - 1) / (BLANK_GRID - 1)) })
        if (blank) {
            android.util.Log.w(N0te.TAG, "web page ${l.sheetId}: its picture came out blank (drawn: $ok, ${w}×$h)")
            l.blankAt = now
            bmp.recycle()
            return
        }
        l.busy = true
        l.asked = false
        l.snappedAt = now
        val (pw, ph) = p.spec.width to p.spec.height
        // pkg2 Q: its source and the text it shows (the "Quellen", the search).
        uniffi.n0te_ffi.webSourceNow(l.web.title ?: "", l.web.url ?: l.url)?.let { src ->
            l.web.evaluateJavascript(uniffi.n0te_ffi.webTextScript(true)) { text -> m.setWebPage(l.sheetId, src, text ?: "", l.cssW.toFloat(), pw, ph) }
        }
        N0te.background({
            java.io.ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.JPEG, q, it) }.toByteArray()
        }) { r ->
            l.busy = false
            val jpeg = r.getOrNull() ?: run { bmp.recycle(); return@background }
            m.setWebSnapshot(l.sheetId, jpeg, pw, ph) { blob ->
                android.util.Log.i(N0te.TAG, "web page ${l.sheetId}: picture kept (${w}×$h, ${jpeg.size} bytes, $blob)")
                // Shown at once (outline, the page while it doesn't run) without decoding it again.
                if (blob != null) Images.prime(blob, bmp) else bmp.recycle()
            }
        }
    }

    /** Page [l] loaded [url]: where it went inside becomes its address (quietly; not for guests who only read). */
    private fun moved(l: Live, url: String) {
        if (!WebLinks.isWeb(url) || url == l.url || readOnly()) return
        val p = view.webPlaces().firstOrNull { it.sheetId == l.sheetId } ?: return
        l.url = url
        view.model?.setWebUrl(p.node, url, false)
    }

    // --- the bar's actions ----------------------------------------------------------------------

    fun reload(sheetId: String) { live[sheetId]?.let { it.asked = true; it.web.reload() } }
    fun back(sheetId: String) { live[sheetId]?.web?.let { if (it.canGoBack()) it.goBack() } }
    fun forward(sheetId: String) { live[sheetId]?.web?.let { if (it.canGoForward()) it.goForward() } }

    /** Where page [sheetId] is now (the running page's address, else the notebook's). */
    fun urlOf(p: Placed): String? = live[p.sheetId]?.web?.url?.takeIf { WebLinks.isWeb(it) } ?: p.spec.webUrl

    /** "Als Bild festhalten": its picture as it is now, kept, then [then] (the page stops). */
    fun freeze(sheetId: String, then: () -> Unit) {
        val l = live[sheetId]
        if (l != null && l.shown) {
            l.asked = true
            snapshot(l, "asked")
        }
        // The picture is made in the background: the page becomes a picture once it is kept.
        fun go(tries: Int) {
            val busy = live[sheetId]?.busy == true
            if (busy && tries > 0) host?.postDelayed({ go(tries - 1) }, 150) else { stop(sheetId, keep = false); then() }
        }
        go(40)
    }

    companion object {
        /** A page that never rests (a video) gets its picture after this long anyway. */
        const val RESTLESS_MS = 20_000L
        /** After a blank picture, the next try (ms). */
        const val BLANK_WAIT_MS = 10_000L
        /** Pixels looked at to tell a blank picture: this many across and down. */
        const val BLANK_GRID = 9
        const val BAR_W_DP = 270f
        const val BAR_H_DP = 44f
        /** A page this narrow on the screen (dp) gets no bar. */
        const val MIN_PAGE_DP = 220f
    }
}

/** What a web page's bar does (the activity's). */
class WebPageActions(
    val full: (Placed, Boolean) -> Unit,
    val reload: (Placed) -> Unit,
    val back: (Placed) -> Unit,
    val forward: (Placed) -> Unit,
    val address: (Placed) -> Unit,
    val beside: (Placed) -> Unit,
    val browser: (Placed) -> Unit,
    val freeze: (Placed) -> Unit,
)

/**
 * Each web page's bar above its top right corner (the desktop's too): its host, back, forward,
 * Aktualisieren, Vollbild (or back from it), "…" (Adresse ändern, Im Browser daneben, Im Browser
 * öffnen, Als Bild festhalten).
 */
@Composable
fun WebPageBars(lp: LivePages, places: List<Placed>, full: String?, readOnly: Boolean, act: WebPageActions) {
    @Suppress("UNUSED_VARIABLE") val t = lp.tick
    for (p in places) androidx.compose.runtime.key(p.sheetId) {
        val pos = lp.bars[p.sheetId]
        if ((full == null || p.sheetId == full) && pos != null && pos.value != null) WebPageBar(lp, p, pos, full, readOnly, act)
    }
}

@Composable
private fun WebPageBar(lp: LivePages, p: Placed, pos: androidx.compose.runtime.State<IntOffset?>, full: String?, readOnly: Boolean, act: WebPageActions) {
    run {
        val l = lp.live(p.sheetId)
        var menu by androidx.compose.runtime.remember(p.sheetId) { mutableStateOf(false) }
        @Composable
        fun B(g: Glyph, label: String, enabled: Boolean = true, on: Boolean = false, onClick: () -> Unit) =
            Box(Modifier.size(38.dp).clip(CircleShape).background(if (on) Ui.Chalk.copy(alpha = 0.14f) else androidx.compose.ui.graphics.Color.Transparent)
                .clickable(enabled = enabled, onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) {
                GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
            }
        Box(Modifier.offset { pos.value ?: IntOffset.Zero }) {
            Row(Modifier.width(LivePages.BAR_W_DP.dp).height(LivePages.BAR_H_DP.dp).clip(RoundedCornerShape(22.dp)).background(Ui.Black.copy(alpha = 0.94f)).padding(horizontal = 3.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(WebPageRules.title(p.spec.webUrl ?: ""), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 6.dp))
                B(Glyph.BACK, "Zurück", l?.canBack == true) { act.back(p) }
                B(Glyph.FORWARD, "Vor", l?.canForward == true) { act.forward(p) }
                B(Glyph.RELOAD, "Aktualisieren", on = l?.loading == true) { act.reload(p) }
                if (full == p.sheetId) B(Glyph.RESTORE, "Vollbild beenden", on = true) { act.full(p, false) } else B(Glyph.MAXIMIZE, "Vollbild") { act.full(p, true) }
                Box {
                    B(Glyph.MENU, "Mehr", on = menu) { menu = !menu }
                    if (menu) androidx.compose.ui.window.Popup(alignment = Alignment.TopEnd, offset = IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 44.dp.roundToPx() }),
                        onDismissRequest = { menu = false }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                        N0teType {
                            Column(Modifier.width(320.dp).panel().padding(vertical = 8.dp)) {
                                @Composable
                                fun Item(g: Glyph, title: String, sub: String, onClick: () -> Unit) =
                                    Row(Modifier.fillMaxWidth().clickable { menu = false; onClick() }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                        GlyphIcon(g, Ui.Chalk, 22.dp)
                                        Column(Modifier.padding(start = 14.dp)) {
                                            Text(title, color = Ui.Chalk, fontSize = 15.sp)
                                            Text(sub, color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
                                        }
                                    }
                                Text(Voice.cased("Webseite"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                                if (!readOnly) Item(Glyph.LINK, "Adresse ändern", "Eine andere Seite oder ein anderes Format") { act.address(p) }
                                Item(Glyph.SPLIT, "Im Browser daneben", "Die Seite im Browser neben dem Notizbuch") { act.beside(p) }
                                Item(Glyph.GLOBE, "Im Browser öffnen", "Im Browser des Systems") { act.browser(p) }
                                if (!readOnly) {
                                    Box(Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
                                    Item(Glyph.PICTURE, "Als Bild festhalten", "Die Seite bleibt, wie sie jetzt ist (ein Bild)") { act.freeze(p) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** "Webseite einfügen" / "Adresse ändern": an address or a search, the format. */
class WebPageAsk(val typed: String, val format: String, /** Changing this page (null: a new one). */ val page: Placed?)

@Composable
fun WebPageDialog(ask: WebPageAsk, onDone: (url: String, format: String) -> Unit, onCancel: () -> Unit) {
    var typed by androidx.compose.runtime.remember(ask) { mutableStateOf(ask.typed) }
    var format by androidx.compose.runtime.remember(ask) { mutableStateOf(ask.format) }
    val url = uniffi.n0te_ffi.webAddress(typed)
    androidx.compose.ui.window.Dialog(onDismissRequest = onCancel) {
        N0teType {
            Column(Modifier.width(560.dp).panel().padding(22.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Caption(if (ask.page != null) "Adresse ändern" else "Webseite einfügen")
                // The address field takes the typing at once (the keyboard comes up); Enter inserts.
                val focus = androidx.compose.runtime.remember { androidx.compose.ui.focus.FocusRequester() }
                val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
                var field by androidx.compose.runtime.remember(ask) { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(ask.typed, androidx.compose.ui.text.TextRange(0, ask.typed.length))) }
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    if (field.text.isEmpty()) Text("Adresse oder Suche", color = Ui.Muted, fontSize = 15.sp)
                    androidx.compose.foundation.text.BasicTextField(field, { field = it; typed = it.text }, singleLine = true,
                        textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 15.sp),
                        cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri, imeAction = androidx.compose.ui.text.input.ImeAction.Go),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { url?.let { onDone(it, format) } }),
                        modifier = Modifier.fillMaxWidth().focusRequester(focus))
                }
                androidx.compose.runtime.LaunchedEffect(ask) {
                    // (The dialog's window first: a moment after it opens.)
                    kotlinx.coroutines.delay(80)
                    runCatching { focus.requestFocus() }
                    keyboard?.show()
                }
                Caption("Format")
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (f in uniffi.n0te_ffi.webFormats()) SmallChoice(f.name, format == f.id) { format = f.id }
                }
                Text("Die Seite läuft im Notizbuch mit: mit dem Finger bedienen, mit dem Stift darauf schreiben.", color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalAlignment = Alignment.CenterVertically) {
                    Btn("Abbrechen", BtnKind.QUIET, onClick = onCancel)
                    Spacer(Modifier.width(2.dp))
                    Btn(if (ask.page != null) "Ändern" else "Einfügen", BtnKind.PRIMARY, enabled = url != null) { url?.let { onDone(it, format) } }
                }
            }
        }
    }
}
