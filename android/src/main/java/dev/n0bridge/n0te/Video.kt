package dev.n0bridge.n0te

import android.annotation.SuppressLint
import android.graphics.Outline
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.View
import android.view.ViewOutlineProvider
import android.view.ViewTreeObserver
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.n0te_ffi.FfiCue
import uniffi.n0te_ffi.FfiPlayerCmd
import uniffi.n0te_ffi.FfiPlayerState
import uniffi.n0te_ffi.FfiVideo
import uniffi.n0te_ffi.FfiVideoInfo
import java.io.File
import java.io.InputStream

/** pkg2 V: what the video player needs of the notebook screen (NotebookActivity). */
interface VideoHost {
    val activity: android.app.Activity
    /** The pane showing notebook [nbId] (the first one), or null. */
    fun pane(nbId: String): VideoPane?
    /** The pane the tool bar works on. */
    fun activePane(): VideoPane?
    /** A web page beside the notebook, in n0te's browser. */
    fun openWeb(url: String)
    fun flash(text: String)
    /** Below the tool bar (root px): floating things keep clear of it. */
    fun top(): Float
}

/** A pane as the player sees it: its notebook, model and view, where it is (root px). */
class VideoPane(val nbId: String, val model: NotebookModel, val view: NotebookView, val rect: Area, val readOnly: Boolean)

/** Pure geometry of the player (tested on the JVM). */
object VideoGeometry {
    /** The corner nearest to where the floating player ([w] × [h] at [x], [y]) was let go, in a [roomW] × [roomH] room ([edge] off its sides, [top] off its top). */
    fun snap(x: Float, y: Float, w: Float, h: Float, roomW: Float, roomH: Float, edge: Float, top: Float): Pair<Float, Float> {
        val right = x + w / 2f > roomW / 2f
        val bottom = y + h / 2f > roomH / 2f
        return (if (right) roomW - w - edge else edge) to (if (bottom) roomH - h - edge else top)
    }

    /** Kept in the room. */
    fun keep(x: Float, y: Float, w: Float, h: Float, roomW: Float, roomH: Float, edge: Float, top: Float): Pair<Float, Float> =
        x.coerceIn(edge, maxOf(edge, roomW - w - edge)) to y.coerceIn(top, maxOf(top, roomH - h - edge))

    /**
     * How the web view ([viewW] × [viewH] px, [k] px per CSS px) is scaled and moved so that
     * [picture] (CSS px: x, y, w, h; empty: not known — the whole view fits) fills a [fw] × [fh]
     * frame, centred: (scale, dx, dy).
     */
    fun crop(fw: Float, fh: Float, picture: List<Float>, viewW: Float, viewH: Float, k: Float): Triple<Float, Float, Float> {
        if (picture.size < 4 || picture[2] < 1f || picture[3] < 1f) {
            val s = minOf(fw / viewW.coerceAtLeast(1f), fh / viewH.coerceAtLeast(1f))
            return Triple(s, (fw - viewW * s) / 2f, (fh - viewH * s) / 2f)
        }
        val (x, y, w, h) = picture.map { it * k }
        val s = minOf(fw / w, fh / h)
        return Triple(s, (fw - w * s) / 2f - x * s, (fh - h * s) / 2f - y * s)
    }

    /** Where the floating player goes when the pen comes near: the other side, up or down (its new top). */
    fun away(y: Float, h: Float, roomH: Float, edge: Float, top: Float): Float = if (y + h / 2f > roomH / 2f) top else roomH - h - edge

    /** Whether a frame at [r] is in view enough (≥ 60 % inside [pane], at least [minW] wide) for the player to show in it. */
    fun dockable(l: Float, t: Float, r: Float, b: Float, pl: Float, pt: Float, pr: Float, pb: Float, minW: Float): Boolean {
        if (r - l < minW) return false
        val iw = minOf(r, pr) - maxOf(l, pl)
        val ih = minOf(b, pb) - maxOf(t, pt)
        if (iw <= 0f || ih <= 0f) return false
        return iw * ih >= (r - l) * (b - t) * 0.6f
    }
}

/**
 * pkg2 V: the video player of a notebook screen (the desktop's crates/desktop/src/video): a web
 * view of its own showing the video's page (steered by core's player script) or n0te's player
 * page for a local file (answered here, never from the net: [HOST]); its picture is the video's
 * part of the page, scaled into the mini player or a video page's frame. What shows is
 * Compose state ([VideoLayer] draws the controls around the picture).
 */
@SuppressLint("SetJavaScriptEnabled")
class VideoPlayer(private val host: VideoHost, private val root: FrameLayout) {
    private val ctx get() = host.activity
    private val density get() = ctx.resources.displayMetrics.density
    private val handler = Handler(Looper.getMainLooper())

    // --- what shows (Compose) ------------------------------------------------------------------
    var video by mutableStateOf<FfiVideo?>(null); private set
    var state by mutableStateOf<FfiPlayerState?>(null); private set
    /** Counts the state's answers (the time shown follows). */
    var heard by mutableIntStateOf(0); private set
    /** Floating: top left (root px) and width; -1: not placed yet. */
    var x by mutableFloatStateOf(-1f)
    var y by mutableFloatStateOf(-1f)
    var widthPx by mutableFloatStateOf(0f)
    /** In a video page's frame (sheet, picture), and where its picture is while it shows there. */
    var dock by mutableStateOf<Pair<String, String>?>(null); private set
    var dockRect by mutableStateOf<RectF?>(null); private set
    var panel by mutableStateOf<String?>(null)
    var cues by mutableStateOf<List<FfiCue>?>(null); private set
    var cuesNote by mutableStateOf<String?>(null); private set
    var query by mutableStateOf("")
    var picked by mutableStateOf<Set<Int>>(emptySet())
    var note by mutableStateOf<Pair<String, String>?>(null)
    var ends by mutableStateOf(listOf(Double.NaN, Double.NaN)); private set
    var replay by mutableStateOf(false); private set
    var collecting by mutableStateOf(false); private set
    var slideCount by mutableIntStateOf(0); private set
    var scan by mutableStateOf<Int?>(null); private set
    var together by mutableStateOf(false); private set
    var guestsSteer by mutableStateOf(false); private set
    /** "+ → Video": the dialog for the active pane's notebook. */
    var asking by mutableStateOf(false)
    /**
     * Something opaque over the whole browser (the tab overview, 0.51.1): the picture is a view under
     * the Compose layer, so it hides together with its controls (the sound goes on).
     */
    var covered = false
        set(v) { if (field != v) { field = v; clip?.visibility = if (v) View.INVISIBLE else View.VISIBLE } }

    /** The notebook it belongs to. */
    var nbId = ""; private set
    /** "Videodatei einfügen …" in the panel (the activity picks the file). */
    var onPickFile: (() -> Unit)? = null
    /** When it opened (ms, uptime): "Kein Video zu sehen" after a while. */
    val openedAtMs get() = openedAt
    /** Below the tool bar (dp). */
    fun topDp(): Float = host.top() / density
    val isOpen get() = video != null
    val local get() = localFile != null

    // --- the engine ----------------------------------------------------------------------------
    private var web: WebView? = null
    private var clip: FrameLayout? = null
    private var page = ""
    private var token = ""
    private var localFile: File? = null
    private var localName = ""
    private var heardAt = 0L
    private var openedAt = 0L
    private var asked = false
    private var askedAt = 0L
    private var startAt: Double? = null
    private var infoAsked = false
    private var posterAsked = false
    private var embedTried = false
    private var info: FfiVideoInfo? = null
    private val toFetch = ArrayList<String>()
    private var fetchingAt = 0L
    private var savedAt = 0L
    private var savedT = 0.0
    private val pen = uniffi.n0te_ffi.VideoPenPause()
    /** 0.52.0: a page that muted its video by itself (YouTube) gets its sound back; the person's choice stays. */
    private val sound = uniffi.n0te_ffi.VideoSound()
    private val loop = uniffi.n0te_ffi.VideoLoop()
    private var slides: uniffi.n0te_ffi.VideoSlideWatch? = null
    private var slideGroup: String? = null
    private var slideAskedAt = 0L
    @Volatile private var scanStop = false
    private var followingAt = 0L
    private var toldAt = 0L
    private var told: Pair<Boolean, Double>? = null
    private var seq = 0uL
    /** The last word heard from whoever steers ("Gemeinsam schauen"): its seq, from a guest, whether guests may steer. */
    private var heardWatch: Triple<ULong, Boolean, Boolean>? = null
    /** The pen's last stroke (notebook, sheet, its box, when): chips and stills go after it. */
    private var lastInk: Triple<String, String, RectF>? = null
    private var lastInkAt = 0L
    /** A video page just made: its frame, for when the player opens it. */
    private var pendingDock: Triple<String, String, String>? = null

    private val preDraw = ViewTreeObserver.OnPreDrawListener { followDock(); true }

    /** The video's time now: the last answer moved on while it plays. */
    fun now(): Double {
        val s = state ?: return startAt ?: 0.0
        if (!s.playing) return s.t
        val t = s.t + (SystemClock.uptimeMillis() - heardAt) / 1000.0 * s.rate
        return if (s.duration > 0) minOf(t, s.duration) else t
    }

    val aspect: Float get() = state?.aspect?.takeIf { it > 0.2f } ?: (16f / 9f)

    // --- opening, closing ----------------------------------------------------------------------

    /** Opens video [videoId] of notebook [nb] at [t] (null: where it was watched last), in frame [dockAt] (sheet, picture) or floating. */
    fun open(nb: String, videoId: String, t: Double? = null, dockAt: Pair<String, String>? = null) {
        val pane = host.pane(nb) ?: return
        val v = runCatching { pane.model.nb.video(videoId) }.getOrNull() ?: run { host.flash("Dieses Video gibt es im Notizbuch nicht mehr"); return }
        val at = t ?: v.resumeAt
        val d = dockAt ?: pendingDock?.takeIf { it.first == v.id }?.let { it.second to it.third }
        pendingDock = null
        if (video?.id == v.id && nbId == nb) {
            if (d != null) dockInto(d)
            pen.forget()
            // (Into its frame without a time: on where it is.)
            if (t != null) seek(at)
            play()
            return
        }
        close()
        nbId = nb
        video = v
        startAt = at
        openedAt = SystemClock.uptimeMillis()
        infoAsked = false; posterAsked = false; embedTried = false; info = null
        // (Each video starts with sound, as on the laptop: muting one doesn't mute the next.)
        sound.user(false); sound.reset()
        cues = null; cuesNote = null; picked = emptySet(); query = ""; note = null
        loop.clear(); ends = listOf(Double.NaN, Double.NaN)
        savedAt = SystemClock.uptimeMillis(); savedT = at
        // A local copy plays here when it is on this tablet; else the page.
        val file = v.file?.let { f -> runCatching { File(N0te.library.blobPath(f.blob)) }.getOrNull()?.takeIf { it.exists() }?.let { it to f.name } }
        if (file != null) {
            localFile = file.first; localName = file.second
            token = (1..2).joinToString("") { java.lang.Long.toHexString(java.security.SecureRandom().nextLong()).padStart(16, '0') }
            page = "https://$HOST/$token/player.html"
        } else if (v.url.isNotEmpty()) {
            localFile = null
            page = uniffi.n0te_ffi.videoLinkAt(v.url, at)
        } else {
            host.flash("Die Videodatei ist auf diesem Tablet (noch) nicht da")
            video = null
            return
        }
        if (widthPx <= 0f) widthPx = 380f * density
        if (x < 0f || y < 0f) {
            x = root.width - widthPx - EDGE_DP * density
            y = root.height - widthPx / (16f / 9f) - BAR_H_DP * density - EDGE_DP * density
        }
        makeView()
        if (d != null) dockInto(d)
        root.viewTreeObserver.addOnPreDrawListener(preDraw)
        handler.post(poller)
    }

    private fun makeView() {
        val c = FrameLayout(ctx).apply {
            setBackgroundColor(0xFF111114.toInt())
            clipChildren = true
            val r = 12f * density
            outlineProvider = object : ViewOutlineProvider() {
                override fun getOutline(view: View, outline: Outline) = outline.setRoundRect(0, 0, view.width, view.height + r.toInt(), r)
            }
            clipToOutline = true
        }
        val w = object : WebView(ctx) {}.apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            settings.useWideViewPort = false
            settings.loadWithOverviewMode = false
            settings.builtInZoomControls = false
            settings.setSupportMultipleWindows(false)
            if (Settings.webDesktop && localFile == null) settings.userAgentString = Browser.desktopAgent(android.webkit.WebSettings.getDefaultUserAgent(ctx))
            setBackgroundColor(android.graphics.Color.BLACK)
            isFocusable = false
            pivotX = 0f; pivotY = 0f
            webViewClient = client
            android.webkit.CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
        }
        val (cw, ch) = if (localFile != null) 960 to 540 else 1280 to 800
        c.addView(w, FrameLayout.LayoutParams((cw * density).toInt(), (ch * density).toInt()))
        // Over the notebook, under the screen's controls (Compose is the last child).
        root.addView(c, minOf(1, root.childCount), FrameLayout.LayoutParams(1, 1))
        clip = c
        if (covered) c.visibility = View.INVISIBLE
        web = w
        w.loadUrl(page)
        place()
    }

    private val client = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean = !WebLinks.isWeb(request.url.toString())

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            if (request.url.host != HOST) return null
            // n0te's own player page and its file; nothing else of that address, never the net.
            val parts = request.url.pathSegments
            val file = localFile
            if (parts.size != 2 || parts[0] != token || file == null) return status(404, "Not Found")
            return when (parts[1]) {
                "player.html" -> WebResourceResponse("text/html", "utf-8", 200, "OK", mapOf("Cache-Control" to "no-store"), uniffi.n0te_ffi.videoPlayerHtml().byteInputStream())
                "video" -> fileAnswer(file, request.requestHeaders.entries.firstOrNull { it.key.equals("Range", true) }?.value)
                else -> status(404, "Not Found")
            }
        }

        override fun onPageFinished(view: WebView, url: String?) { poll() }
    }

    private fun status(code: Int, reason: String) = WebResourceResponse("text/plain", "utf-8", code, reason, mapOf("Cache-Control" to "no-store"), ByteArray(0).inputStream())

    /** The local file, whole or the part asked for. */
    private fun fileAnswer(file: File, range: String?): WebResourceResponse {
        val len = file.length()
        val r = uniffi.n0te_ffi.videoByteRange(range, len.toULong())
        val mime = uniffi.n0te_ffi.videoMimeOf(localName)
        return when (r.status.toInt()) {
            416 -> WebResourceResponse(mime, null, 416, "Range Not Satisfiable", mapOf("Content-Range" to "bytes */$len"), ByteArray(0).inputStream())
            206 -> {
                val n = r.last.toLong() - r.first.toLong() + 1
                WebResourceResponse(mime, null, 206, "Partial Content", mapOf("Content-Range" to "bytes ${r.first}-${r.last}/$len", "Accept-Ranges" to "bytes", "Content-Length" to "$n", "Cache-Control" to "no-store"), part(file, r.first.toLong(), n))
            }
            else -> WebResourceResponse(mime, null, 200, "OK", mapOf("Accept-Ranges" to "bytes", "Content-Length" to "$len", "Cache-Control" to "no-store"), file.inputStream())
        }
    }

    /** [n] bytes of [file] from [first]. */
    private fun part(file: File, first: Long, n: Long): InputStream {
        val raf = java.io.RandomAccessFile(file, "r")
        raf.seek(first)
        return object : InputStream() {
            var left = n
            override fun read(): Int { if (left <= 0) return -1; val b = raf.read(); if (b >= 0) left--; return b }
            override fun read(b: ByteArray, off: Int, len: Int): Int {
                if (left <= 0) return -1
                val k = raf.read(b, off, minOf(len.toLong(), left).toInt())
                if (k > 0) left -= k
                return k
            }
            override fun close() = raf.close()
        }
    }

    /** Closes the player (the position kept in the notebook). */
    fun close() {
        if (video == null) return
        val t = now()
        if (state?.ok == true && t > 0.0) host.pane(nbId)?.let { p -> video?.id?.let { id -> edit(p) { it.setVideoPosition(id, t) } } }
        if (together) tell(false)
        handler.removeCallbacks(poller)
        root.viewTreeObserver.removeOnPreDrawListener(preDraw)
        web?.let { it.stopLoading(); (it.parent as? android.view.ViewGroup)?.removeView(it); it.destroy() }
        clip?.let { root.removeView(it) }
        web = null; clip = null
        scanStop = true
        replayOn(false)
        video = null; state = null; dock = null; dockRect = null; VideoNotes.docked = null
        panel = null; together = false; collecting = false; slides = null; slideGroup = null; scan = null
        localFile = null
    }

    fun pause() = web?.onPause()
    fun resume() = web?.onResume()

    // --- the page's answers ----------------------------------------------------------------------

    private val poller = Runnable { poll() }

    private fun js(cmd: FfiPlayerCmd, done: ((String) -> Unit)? = null) {
        val w = web ?: return
        w.evaluateJavascript(uniffi.n0te_ffi.videoScript(cmd)) { r -> done?.invoke(r ?: "") }
    }

    /** Asks the page to do [cmd]; its answer is the new state. */
    private fun command(cmd: FfiPlayerCmd) {
        asked = true; askedAt = SystemClock.uptimeMillis()
        js(cmd) { answered(uniffi.n0te_ffi.videoParseState(it)) }
    }

    private fun poll() {
        handler.removeCallbacks(poller)
        if (web == null) return
        val now = SystemClock.uptimeMillis()
        pen.tick(System.currentTimeMillis().toDouble(), Settings.videoBack.toDouble())?.let { back -> seek(maxOf(0.0, now() - back)); play() }
        if (asked && now - askedAt > 7000) asked = false
        if (!asked) { asked = true; askedAt = now; js(FfiPlayerCmd.State) { answered(uniffi.n0te_ffi.videoParseState(it)) } }
        // Slides: a sample about every second while it plays.
        val s = state
        if (s?.playing == true && slides != null && now - slideAskedAt > 900) {
            slideAskedAt = now
            js(FfiPlayerCmd.Thumb) { thumb(it) }
        }
        if (fetchingAt > 0 && now - fetchingAt > 300) js(FfiPlayerCmd.Fetched) { fetched(it) }
        handler.postDelayed(poller, if (s?.playing == true || startAt != null || fetchingAt > 0) 250 else 1000)
    }

    private fun answered(s: FfiPlayerState?) {
        asked = false
        if (s == null || web == null) return
        val before = state
        state = s
        heardAt = SystemClock.uptimeMillis()
        heard++
        val v = video ?: return
        val pane = host.pane(nbId)
        if (s.ok) {
            if (sound.check(s.ok, s.muted, SystemClock.uptimeMillis().toDouble())) command(FfiPlayerCmd.Mute(false))
            if (s.duration > 0 && kotlin.math.abs(v.duration - s.duration) > 1.0 && pane != null) edit(pane) { it.setVideoDuration(v.id, s.duration) }
            startAt?.let { at ->
                startAt = null
                if (kotlin.math.abs(s.t - at) > 1.5) command(FfiPlayerCmd.Seek(at))
                if (!s.playing) command(FfiPlayerCmd.Play)
                if (localFile == null) js(FfiPlayerCmd.Show)
            }
            if (!infoAsked) { infoAsked = true; js(FfiPlayerCmd.Info) { gotInfo(uniffi.n0te_ffi.videoParseInfo(it)) } }
            if (!posterAsked && v.poster.isEmpty() && s.videoW > 0u && s.t > 0.3) {
                posterAsked = true
                js(FfiPlayerCmd.Grab(960u)) { poster(uniffi.n0te_ffi.videoParseGrab(it)) }
            }
            loop.check(s.t, s.ended)?.let { a -> command(FfiPlayerCmd.Seek(a)); if (s.ended) command(FfiPlayerCmd.Play) }
        } else if (!embedTried && localFile == null && SystemClock.uptimeMillis() - openedAt > 3000 && s.embeds.isNotEmpty()) {
            // No video of its own, but a player of another site in the page (Moodle with YouTube): that one.
            embedTried = true
            page = s.embeds[0]
            web?.loadUrl(page)
            openedAt = SystemClock.uptimeMillis()
        }
        // "Weiter bei" on the other devices: on a pause, else every 30 s.
        val pausedNow = before?.playing == true && !s.playing
        if (s.ok && pane != null && (pausedNow || SystemClock.uptimeMillis() - savedAt > 30_000) && kotlin.math.abs(s.t - savedT) >= 2.0) {
            savedAt = SystemClock.uptimeMillis(); savedT = s.t
            edit(pane) { it.setVideoPosition(v.id, s.t) }
        }
        if (replay) replayAt(s.t)
        // Watching together: changes go out at once, else every 5 s while it plays.
        if (together && SystemClock.uptimeMillis() - followingAt > 2000) {
            val changed = told?.let { it.first != s.playing || kotlin.math.abs(it.second - s.rate) > 0.01 } ?: true
            val jumped = before != null && kotlin.math.abs(s.t - before.t - (heardAt - heardAtBefore) / 1000.0 * before.rate) > 2.5
            if (changed || jumped || (s.playing && SystemClock.uptimeMillis() - toldAt > 5000)) tell(true)
        }
        heardAtBefore = heardAt
        place()
    }
    private var heardAtBefore = 0L

    private fun gotInfo(i: FfiVideoInfo?) {
        i ?: return
        info = i
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        edit(pane) { nb ->
            if (v.title.isEmpty() && i.title.isNotEmpty()) nb.setVideoTitle(v.id, i.title)
            if (i.duration > 0) nb.setVideoDuration(v.id, i.duration)
            if (v.chapters.isEmpty() && i.chapters.isNotEmpty()) nb.setVideoChapters(v.id, i.chapters)
        }
    }

    /** The video's picture (its frame when it began playing): kept, and on its video pages. */
    private fun poster(g: uniffi.n0te_ffi.FfiGrab) {
        if (!g.ok) return
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        N0te.background({ N0te.library.putBlob(g.jpeg) }) { r ->
            val blob = r.getOrNull() ?: return@background
            edit(pane) { it.setVideoPoster(v.id, blob) }
            // Its frames show it (instead of the placeholder).
            for (p in pane.model.placed) {
                val st = pane.model.sheets[p.sheetId] ?: continue
                val frames = VideoNotes.refs(st).filter { it.video == v.id && it.kind == uniffi.n0te_ffi.FfiVideoRefKind.FRAME }
                if (frames.isEmpty()) continue
                val h = st.handle ?: continue
                N0te.background({ frames.forEach { f -> h.setVideoPicture(f.id, blob) }; h.images() }) { res -> res.getOrNull()?.let { st.images = it; st.invalidateNode(); pane.view.invalidate() } }
            }
        }
    }

    /** A change to the notebook's videos (not a page edit), saved; the player's copy read again. */
    private fun edit(pane: VideoPane, f: (uniffi.n0te_ffi.NotebookHandle) -> Unit) {
        val id = video?.id
        N0te.background({ f(pane.model.nb); pane.model.nb.save(); id?.let { pane.model.nb.video(it) } }) { r ->
            r.getOrNull()?.let { v -> if (video?.id == v.id) video = v }
            pane.view.invalidate()
        }
    }

    // --- controls ----------------------------------------------------------------------------------

    fun play() = command(FfiPlayerCmd.Play)
    fun toggle() { pen.forget(); command(if (state?.playing == true) FfiPlayerCmd.Pause else FfiPlayerCmd.Play) }
    fun seek(t: Double) { pen.forget(); command(FfiPlayerCmd.Seek(maxOf(0.0, t))) }
    fun skip(dt: Double) { pen.forget(); command(FfiPlayerCmd.Skip(dt)) }
    fun speed(up: Boolean) = command(FfiPlayerCmd.Rate(uniffi.n0te_ffi.videoNextSpeed(state?.rate ?: 1.0, up)))
    fun speedTo(r: Double) = command(FfiPlayerCmd.Rate(r))
    /** The sound button: muted or not, as the person wants it (n0te leaves it so). */
    fun toggleSound() { val m = state?.muted != true; sound.user(m); command(FfiPlayerCmd.Mute(m)) }

    /** "Zur Videoseite": the page at this time beside the notebook (the player pauses). */
    fun toPage() {
        val v = video ?: return
        if (v.url.isEmpty()) { host.flash("Dieses Video ist eine Datei: es hat keine Seite im Netz"); return }
        command(FfiPlayerCmd.Pause)
        host.openWeb(uniffi.n0te_ffi.videoLinkAt(v.url, now()))
    }

    /** A chip, a still, a search hit, a selection: the video at [t]. */
    fun jump(nb: String, videoId: String, t: Double) {
        if (video?.id == videoId && nbId == nb) { pen.forget(); seek(t); play() } else open(nb, videoId, t)
    }

    // --- floating, docked ---------------------------------------------------------------------------

    private fun barH() = BAR_H_DP * density
    private fun edge() = EDGE_DP * density

    /** The floating player's box (root px), kept in the room. */
    fun floatRect(): RectF {
        val w = widthPx.coerceIn(MIN_W_DP * density, maxOf(MIN_W_DP * density, minOf(MAX_W_DP * density, root.width * 0.7f)))
        val h = w / aspect + barH()
        val (fx, fy) = VideoGeometry.keep(x, y, w, h, root.width.toFloat(), root.height.toFloat(), edge(), host.top())
        return RectF(fx, fy, fx + w, fy + h)
    }

    fun moveBy(dx: Float, dy: Float) {
        if (dock != null) undock()
        val r = floatRect()
        x = r.left + dx; y = r.top + dy
        place()
    }

    fun letGo() {
        val r = floatRect()
        val (nx, ny) = VideoGeometry.snap(r.left, r.top, r.width(), r.height(), root.width.toFloat(), root.height.toFloat(), edge(), host.top())
        x = nx; y = ny
        place()
    }

    /** The grip at the corner away from the room's edge: dragged out, it grows. */
    fun resizeBy(dx: Float) {
        val r = floatRect()
        val left = r.centerX() > root.width / 2f
        val nw = (widthPx + if (left) -dx else dx).coerceIn(MIN_W_DP * density, minOf(MAX_W_DP * density, root.width * 0.7f))
        if (left) x = r.right - nw
        if (r.centerY() > root.height / 2f) y = r.bottom - (nw / aspect + barH())
        widthPx = nw
        place()
    }

    private fun dockInto(d: Pair<String, String>) {
        dock = d
        dockRect = null
        followDock()
    }

    fun undock() {
        dock = null; dockRect = null; VideoNotes.docked = null
        host.pane(nbId)?.view?.invalidate()
        place()
    }

    /** The docked frame's picture rect (root px) while it is in view enough. */
    private fun followDock() {
        val d = dock ?: return
        val pane = host.pane(nbId) ?: return
        val p = pane.model.placed.firstOrNull { it.sheetId == d.first } ?: run { if (dockRect != null) { dockRect = null; place() }; return }
        val im = pane.model.sheets[d.first]?.images?.firstOrNull { it.id == d.second }
        val r = im?.let {
            val v = pane.view
            RectF(pane.rect.left + v.toScreenX(p.rect.left + it.x), pane.rect.top + v.toScreenY(p.rect.top + it.y), pane.rect.left + v.toScreenX(p.rect.left + it.x + it.w), pane.rect.top + v.toScreenY(p.rect.top + it.y + it.h))
        }
        val show = r?.takeIf { VideoGeometry.dockable(it.left, it.top, it.right, it.bottom, pane.rect.left.toFloat(), pane.rect.top.toFloat(), pane.rect.right.toFloat(), pane.rect.bottom.toFloat(), 160f * density) }
        if (show != dockRect) {
            dockRect = show
            // The frame's own play button only while the player isn't in it.
            val inIt = if (show != null) d.second else null
            if (VideoNotes.docked != inIt) { VideoNotes.docked = inIt; pane.view.invalidate() }
            place()
        }
    }

    /** The picture's place (root px): in the frame, or floating. */
    fun pictureRect(): RectF = dockRect?.let { RectF(it) } ?: floatRect().apply { bottom -= barH() }

    /** The web view follows the picture's place and the video's part of the page. */
    private fun place() {
        val c = clip ?: return
        val w = web ?: return
        val r = pictureRect()
        val lp = c.layoutParams as FrameLayout.LayoutParams
        if (lp.width != r.width().toInt() || lp.height != r.height().toInt()) {
            lp.width = r.width().toInt().coerceAtLeast(1); lp.height = r.height().toInt().coerceAtLeast(1)
            c.layoutParams = lp
        }
        c.translationX = r.left; c.translationY = r.top
        val wl = w.layoutParams ?: return
        val k = density
        val (s, dx, dy) = VideoGeometry.crop(r.width(), r.height(), state?.picture.orEmpty(), wl.width.toFloat(), wl.height.toFloat(), k)
        w.scaleX = s; w.scaleY = s
        w.translationX = dx; w.translationY = dy
    }

    // --- the pen -------------------------------------------------------------------------------------

    /** A stroke starts at root point (x, y) in notebook [nb]: the video and its time it remembers; the video may pause; the floating player moves away. */
    fun inkStarts(nb: String, rx: Float, ry: Float): Pair<String, Double>? {
        val v = video ?: return null
        if (nb != nbId) return null
        if (dock == null || dockRect == null) {
            val r = floatRect()
            val near = RectF(r).apply { inset(-40f * density, -40f * density) }
            if (near.contains(rx, ry)) { y = VideoGeometry.away(r.top, r.height(), root.height.toFloat(), edge(), host.top()); place() }
        }
        val s = state
        if (Settings.videoPauseWriting && pen.penDown(s?.playing == true)) command(FfiPlayerCmd.Pause)
        return if (Settings.videoInkTime && s?.ok == true && (s.playing || s.t > 0.0)) v.id to now() else null
    }

    fun penUp() = pen.penUp(System.currentTimeMillis().toDouble())

    fun inked(nb: String, sheet: String, bounds: RectF) {
        lastInk = Triple(nb, sheet, RectF(bounds)); lastInkAt = SystemClock.uptimeMillis()
    }

    // --- notes -------------------------------------------------------------------------------------

    /** The active pane when it shows the player's notebook (notes go there), else null (said). */
    private fun notesPane(): VideoPane? {
        val p = host.activePane()
        if (p == null || p.nbId != nbId) { host.flash("Das Video gehört zu dem Notizbuch daneben: erst dort hineintippen"); return null }
        if (p.readOnly) { host.flash("Nur lesen: hier kommt nichts dazu"); return null }
        return p
    }

    /** The page in view: it, its size and the part of it in view (page points). */
    private fun pageInView(p: VideoPane): Triple<Placed, RectF, RectF>? {
        val pl = p.view.focusedSheet() ?: return null
        val w = p.view.worldView()
        val part = RectF(maxOf(0f, w.left - pl.rect.left), maxOf(0f, w.top - pl.rect.top), minOf(pl.rect.width(), w.right - pl.rect.left), minOf(pl.rect.height(), w.bottom - pl.rect.top))
        return Triple(pl, RectF(0f, 0f, pl.rect.width(), pl.rect.height()), part)
    }

    private fun lastInkOn(sheet: String): RectF? = lastInk?.takeIf { it.first == nbId && it.second == sheet && SystemClock.uptimeMillis() - lastInkAt < 180_000 }?.third

    /** A timestamp chip at the pen's last spot (or the top left of the page in view). */
    fun chip() {
        val v = video ?: return
        val p = notesPane() ?: return
        val (pl, size, view) = pageInView(p) ?: return
        val t = now()
        val last = lastInkOn(pl.sheetId)
        val box = uniffi.n0te_ffi.videoChipBox(t)
        val at = uniffi.n0te_ffi.videoChipSpot(last != null, last?.right ?: 0f, last?.centerY() ?: 0f, view.left, view.top, view.width(), view.height(), size.width(), size.height(), box[0], box[1])
        val link = v.url.takeIf { it.isNotEmpty() }?.let { uniffi.n0te_ffi.videoLinkAt(it, t) }
        p.model.editSheet(pl.sheetId, { h -> h.addVideoChip(at[0], at[1], v.id, t, link); 1 }) { ok ->
            if (ok) { lastInk = Triple(nbId, pl.sheetId, RectF(at[0], at[1], at[0] + box[0], at[1] + box[1])); lastInkAt = SystemClock.uptimeMillis() }
        }
    }

    /** A still of the frame now: the video's own picture, or (another site's video) a copy of what shows. */
    fun still() {
        if (notesPane() == null) return
        js(FfiPlayerCmd.Grab(1920u)) { r ->
            val g = uniffi.n0te_ffi.videoParseGrab(r)
            if (g.ok) putStill(g.jpeg, g.w.toInt(), g.h.toInt(), g.t) else shotStill(if (g.hasT) g.t else now())
        }
    }

    /** What shows of the picture, copied from the window. */
    private fun shotStill(t: Double) {
        val r = pictureRect()
        val window = ctx.window
        val rect = android.graphics.Rect(r.left.toInt(), r.top.toInt(), r.right.toInt(), r.bottom.toInt())
        val loc = IntArray(2).also { root.getLocationInWindow(it) }
        rect.offset(loc[0], loc[1])
        if (rect.width() < 8 || rect.height() < 8) return
        val bmp = android.graphics.Bitmap.createBitmap(rect.width(), rect.height(), android.graphics.Bitmap.Config.ARGB_8888)
        runCatching {
            android.view.PixelCopy.request(window, rect, bmp, { res ->
                if (res != android.view.PixelCopy.SUCCESS) { bmp.recycle(); host.flash("Kein Standbild möglich"); return@request }
                val out = java.io.ByteArrayOutputStream()
                bmp.compress(android.graphics.Bitmap.CompressFormat.JPEG, 90, out)
                val (w, h) = bmp.width to bmp.height
                bmp.recycle()
                putStill(out.toByteArray(), w, h, t)
            }, handler)
        }.onFailure { bmp.recycle() }
    }

    private fun putStill(jpeg: ByteArray, w: Int, h: Int, t: Double) {
        val v = video ?: return
        val p = notesPane() ?: return
        val (pl, size, view) = pageInView(p) ?: return
        val last = lastInkOn(pl.sheetId)
        val at = uniffi.n0te_ffi.videoStillSpot(last != null, last?.left ?: 0f, last?.bottom ?: 0f, view.left, view.top, view.width(), view.height(), size.width(), size.height(), w.toFloat() / maxOf(1, h))
        N0te.background({ N0te.library.putBlob(jpeg) }) { r ->
            val blob = r.getOrNull() ?: return@background
            p.model.editSheet(pl.sheetId, { h -> h.addVideoPicture(blob, at[0], at[1], at[2], at[3], v.id, t, false); 1 }) { ok ->
                if (ok) {
                    lastInk = Triple(nbId, pl.sheetId, RectF(at[0], at[1], at[0] + at[2], at[1] + at[3])); lastInkAt = SystemClock.uptimeMillis()
                    host.flash("Standbild bei ${uniffi.n0te_ffi.videoFmtTime(t)}")
                }
            }
        }
    }

    /** "Wichtig" at the time now; its note is asked for in the panel. */
    fun mark() {
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        if (pane.readOnly) { host.flash("Nur lesen: hier kommt nichts dazu"); return }
        val t = now()
        N0te.background({ pane.model.nb.addVideoMark(v.id, t, "").also { pane.model.nb.save() } to pane.model.nb.video(v.id) }) { r ->
            val (mark, fresh) = r.getOrNull() ?: return@background
            fresh?.let { video = it }
            note = mark to ""
            panel = "marks"
            host.flash("Wichtig bei ${uniffi.n0te_ffi.videoFmtTime(t)}")
        }
    }

    fun saveNote() {
        val (mark, text) = note ?: return
        note = null
        val v = video ?: return
        val t = v.marks.firstOrNull { it.id == mark }?.t ?: return
        host.pane(nbId)?.let { p -> edit(p) { it.setVideoMark(v.id, mark, t, text) } }
    }

    fun deleteMark(mark: String) {
        val v = video ?: return
        host.pane(nbId)?.let { p -> edit(p) { it.removeVideoMark(v.id, mark) } }
    }

    fun setKeep(on: Boolean) {
        val v = video ?: return
        host.pane(nbId)?.let { p -> edit(p) { it.setVideoKeep(v.id, on) } }
    }

    // --- the transcript, chapters ---------------------------------------------------------------------

    fun loadCues() {
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        cuesNote = "…"
        N0te.background({ pane.model.nb.videoTranscript(v.id) }) { r ->
            val kept = r.getOrNull().orEmpty()
            if (kept.isNotEmpty()) { cues = kept; cuesNote = null; return@background }
            if (localFile != null) { cuesNote = "Diese Videodatei hat kein Transkript"; return@background }
            // The page's own text tracks first, then the files it offers.
            js(FfiPlayerCmd.Cues) { gotCues(it) }
        }
    }

    private fun lang() = if (java.util.Locale.getDefault().language == "en") "en" else "de"

    private fun gotCues(json: String) {
        val tracks = uniffi.n0te_ffi.videoParseCues(json)
        val chapters = tracks.firstOrNull { it.track.kind == "chapters" && it.cues.isNotEmpty() }?.let { uniffi.n0te_ffi.videoChaptersFromCues(it.cues) }
        val best = tracks.filter { it.cues.isNotEmpty() && it.track.kind != "chapters" && it.track.kind != "metadata" }.maxByOrNull { (if (it.track.lang.startsWith(lang())) 2 else 0) + (if (it.track.lang.startsWith("de")) 1 else 0) }
        if (best != null) { keepCues(best.track.lang, best.cues, chapters); return }
        val i = info ?: run { js(FfiPlayerCmd.Info) { gotInfo(uniffi.n0te_ffi.videoParseInfo(it)); info?.let { gotCues(json) } ?: run { cuesNote = "Für dieses Video gibt es kein Transkript" } }; return }
        val ts = i.tracks.toMutableList()
        toFetch.clear()
        while (true) {
            val k = uniffi.n0te_ffi.videoBestTrack(ts, lang())?.toInt() ?: break
            val t = ts.removeAt(k)
            toFetch += if (t.youtube) uniffi.n0te_ffi.videoYoutubeCaptionUrl(t.src) else t.src
        }
        i.loaded.forEach { toFetch += uniffi.n0te_ffi.videoYoutubeCaptionUrl(it) }
        if (chapters != null && video?.chapters.isNullOrEmpty()) host.pane(nbId)?.let { p -> video?.id?.let { id -> edit(p) { it.setVideoChapters(id, chapters) } } }
        nextFetch()
    }

    private fun nextFetch() {
        if (toFetch.isEmpty()) { fetchingAt = 0; cuesNote = "Für dieses Video gibt es kein Transkript"; return }
        val url = toFetch.removeAt(0)
        fetchingAt = SystemClock.uptimeMillis()
        js(FfiPlayerCmd.Fetch(url))
        poll()
    }

    private fun fetched(json: String) {
        if (fetchingAt == 0L) return
        val f = uniffi.n0te_ffi.videoParseFetched(json)
        when (f.state.toInt()) {
            0 -> if (SystemClock.uptimeMillis() - fetchingAt > 20_000) nextFetch()
            2 -> nextFetch()
            else -> {
                val c = uniffi.n0te_ffi.videoCaptionsParse(f.text)
                if (c.isEmpty()) { nextFetch(); return }
                fetchingAt = 0; toFetch.clear()
                keepCues("", c, null)
            }
        }
    }

    private fun keepCues(lang: String, c: List<FfiCue>, chapters: List<uniffi.n0te_ffi.FfiChapter>?) {
        cues = c; cuesNote = null
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        N0te.background({ N0te.library.putBlob(uniffi.n0te_ffi.videoCaptionsEncode(lang, c).toByteArray()) }) { r ->
            val blob = r.getOrNull() ?: return@background
            edit(pane) { nb -> nb.setVideoTranscript(v.id, blob, lang); if (chapters != null) nb.setVideoChapters(v.id, chapters) }
        }
    }

    /** The lines picked as a quote (a text box) with its chip below, on the page in view. */
    fun quote() {
        val v = video ?: return
        val c = cues ?: return
        val q = uniffi.n0te_ffi.videoQuote(c, picked.map { it.toUInt() }) ?: run { host.flash("Erst Zeilen des Transkripts antippen"); return }
        val p = notesPane() ?: return
        val (pl, size, view) = pageInView(p) ?: return
        picked = emptySet()
        val last = lastInkOn(pl.sheetId)
        val w = (size.width() * 0.6f).coerceIn(160f, 420f)
        val x = last?.left?.coerceIn(0f, maxOf(0f, size.width() - w)) ?: (view.left + 24f)
        val y = last?.let { minOf(it.bottom + 8f, size.height() - 40f) } ?: (view.top + 24f)
        val body = "> „${q.text.replace('\n', ' ')}“"
        val lines = kotlin.math.ceil(body.length * 13f * 0.5f / w).coerceAtLeast(1f)
        val chipY = y + lines * 13f * 1.4f + 10f
        val link = v.url.takeIf { it.isNotEmpty() }?.let { uniffi.n0te_ffi.videoLinkAt(it, q.start) }
        p.model.editSheet(pl.sheetId, { h ->
            val id = h.addTextBox(x, y, w, 13f, body)
            h.addVideoChip(x, chipY, v.id, q.start, link)
            if (id.isNotEmpty()) 2 else 1
        })
    }

    /** "Als Gliederung einfügen": each chapter a chip and its title (a heading) down the page in view. */
    fun outline() {
        val v = video ?: return
        if (v.chapters.isEmpty()) { host.flash("Dieses Video hat keine Kapitel"); return }
        val p = notesPane() ?: return
        val (pl, size, view) = pageInView(p) ?: return
        val x = minOf(36f, size.width() * 0.08f)
        p.model.editSheet(pl.sheetId, { h ->
            var y = view.top + 24f
            var n = 0
            for (c in v.chapters) {
                if (y + 30f > size.height() - 24f) break
                val link = v.url.takeIf { it.isNotEmpty() }?.let { uniffi.n0te_ffi.videoLinkAt(it, c.t) }
                val chip = h.addVideoChip(x, y + 2f, v.id, c.t, link)
                val cw = uniffi.n0te_ffi.videoChipBox(c.t)[0]
                val title = h.addTextBox(x + cw + 8f, y, maxOf(120f, size.width() - x - cw - 44f), 14f, "**${c.title}**")
                h.addHeading(c.title, listOf(title, chip))
                y += 30f; n++
            }
            n * 3
        }) { ok -> if (ok) host.flash("Kapitel eingefügt") }
    }

    // --- the tools ---------------------------------------------------------------------------------

    fun loopA() { loop.setA(now()); ends = loop.ends() }
    fun loopB() { loop.setB(now()); ends = loop.ends() }
    fun loopClear() { loop.clear(); ends = loop.ends() }

    /** "Mit Video abspielen". */
    fun replayOn(on: Boolean) {
        replay = on
        if (on) replayAt(now()) else host.pane(nbId)?.model?.sheets?.values?.forEach { st -> if (st.replayHidden.isNotEmpty()) { st.replayHidden = emptySet(); st.invalidateNode() } }
        host.pane(nbId)?.view?.invalidate()
    }

    /** Strokes written after [t] wait (pages loaded). */
    private val times = java.util.WeakHashMap<SheetState, Pair<Int, Map<String, Pair<String, Double>>>>()
    private fun replayAt(t: Double) {
        val v = video ?: return
        val pane = host.pane(nbId) ?: return
        var any = false
        for (st in pane.model.sheets.values) {
            val h = st.handle ?: continue
            val map = times[st]?.takeIf { it.first == st.version }?.second
                ?: runCatching { h.strokeTimes() }.getOrDefault(emptyList()).associate { it.stroke to (it.video to it.t) }.also { times[st] = st.version to it }
            if (map.isEmpty() && st.replayHidden.isEmpty()) continue
            val hide = map.filter { it.value.first == v.id && it.value.second > t }.keys
            if (hide != st.replayHidden) { st.replayHidden = hide; st.invalidateNode(); times[st] = st.version to map; any = true }
        }
        if (any) pane.view.invalidate()
    }

    fun collectOn(on: Boolean) {
        collecting = on
        slides = if (on) uniffi.n0te_ffi.VideoSlideWatch() else null
        if (!on) slideGroup = null
    }

    private fun thumb(json: String) {
        val sw = slides ?: return
        val th = uniffi.n0te_ffi.videoParseThumb(json) ?: return
        val at = sw.feed(th.t, th.cells) ?: return
        js(FfiPlayerCmd.Grab(1920u)) { r -> val g = uniffi.n0te_ffi.videoParseGrab(r); if (g.ok) addSlides(listOf(Slide(at, g.jpeg, g.w.toInt(), g.h.toInt()))) }
    }

    class Slide(val t: Double, val jpeg: ByteArray, val w: Int, val h: Int)

    /** Slides as pages in the video's slide group (made after the page in view the first time): the picture and its chip. */
    private fun addSlides(list: List<Slide>) {
        val v = video ?: return
        val p = notesPane() ?: return
        val m = p.model
        val f = uniffi.n0te_ffi.webFormats().firstOrNull { it.id == "tablet" } ?: return
        val spec = uniffi.n0te_ffi.FfiSheetSpec(f.width, f.height, uniffi.n0te_ffi.FfiBackground.BLANK, 24f, null, 0u)
        fun put(group: String) {
            for (s in list) {
                m.addSheetIn(group, spec) { sheet ->
                    N0te.background({ N0te.library.putBlob(s.jpeg) }) { r ->
                        val blob = r.getOrNull() ?: return@background
                        val a = s.w.toFloat() / maxOf(1, s.h)
                        val ih = minOf((f.width - 48f) / a, f.height - 70f)
                        val iw = ih * a
                        val x = (f.width - iw) / 2f
                        val link = v.url.takeIf { it.isNotEmpty() }?.let { uniffi.n0te_ffi.videoLinkAt(it, s.t) }
                        m.editSheet(sheet, { h -> h.addVideoPicture(blob, x, 16f, iw, ih, v.id, s.t, false); h.addVideoChip(x, 16f + ih + 10f, v.id, s.t, link); 2 })
                    }
                }
            }
            slideCount += list.size
            host.flash(if (list.size == 1) "Neue Folie eingefügt" else "${list.size} Folien eingefügt")
        }
        val g = slideGroup
        if (g != null) put(g) else m.addGroupAfter(p.view.currentSheet()?.node, "Folien · ${v.name}") { group -> slideGroup = group; put(group) }
    }

    /** "Alle Folien holen" (a local file): the whole video sampled, offline. */
    fun slidesAll() {
        val w = web ?: return
        if (localFile == null || scan != null) return
        val dur = maxOf(state?.duration ?: 0.0, video?.duration ?: 0.0)
        if (dur <= 0) { host.flash("Die Länge des Videos ist nicht bekannt"); return }
        command(FfiPlayerCmd.Pause)
        scanStop = false
        scan = 0
        val back = now()
        val watch = uniffi.n0te_ffi.VideoSlideWatch()
        val found = ArrayList<Slide>()
        val step = maxOf(1.0, dur / 1500.0)
        var t = 0.0
        fun finish() {
            js(FfiPlayerCmd.Seek(back))
            scan = null
            if (found.isEmpty()) host.flash("Keine Folien gefunden") else addSlides(found)
        }
        fun next() {
            if (scanStop || t >= dur || web !== w) { finish(); return }
            val at = t
            js(FfiPlayerCmd.Seek(at)) {
                var tries = 0
                fun look() {
                    js(FfiPlayerCmd.Thumb) { j ->
                        val th = uniffi.n0te_ffi.videoParseThumb(j)
                        if (th == null || kotlin.math.abs(th.t - at) > 0.6) {
                            if (++tries < 20) { handler.postDelayed({ look() }, 40); return@js }
                        } else {
                            val slide = watch.feed(at, th.cells)
                            if (slide != null) {
                                js(FfiPlayerCmd.Grab(1920u)) { r ->
                                    val g = uniffi.n0te_ffi.videoParseGrab(r)
                                    if (g.ok) found += Slide(slide, g.jpeg, g.w.toInt(), g.h.toInt())
                                    scan = ((at / dur) * 100).toInt(); t += step; next()
                                }
                                return@js
                            }
                        }
                        scan = ((at / dur) * 100).toInt(); t += step; next()
                    }
                }
                handler.postDelayed({ look() }, 40)
            }
        }
        next()
    }

    fun stopScan() { scanStop = true }

    // --- watching together ----------------------------------------------------------------------------

    fun togetherOn(on: Boolean) { together = on; told = null; tell(on) }
    fun guestsSteerOn(on: Boolean) { guestsSteer = on; if (together) tell(true) }

    private fun tell(on: Boolean) {
        val v = video ?: return
        val e = SyncHub.engine ?: return
        val s = state
        seq++
        told = (s?.playing == true) to (s?.rate ?: 1.0)
        toldAt = SystemClock.uptimeMillis()
        val w = uniffi.n0te_ffi.FfiWatch(nbId, v.id, v.url, v.title, on, s?.playing == true, now(), s?.rate ?: 1.0, guestsSteer, seq)
        N0te.io.execute { runCatching { e.sendWatch(w) } }
    }

    /** Someone steers a video of notebook [w].notebook: follow it when that notebook is on screen (a guest only while whoever leads lets guests steer). */
    fun heard(guest: Boolean, w: uniffi.n0te_ffi.FfiWatch) {
        val pane = host.pane(w.notebook) ?: return
        if (guest && heardWatch?.takeIf { !it.second }?.third != true && !(together && guestsSteer)) return
        heardWatch?.let { if (w.seq != 0uL && w.seq <= it.first && !guest == !it.second) return }
        heardWatch = Triple(w.seq, guest, w.guestsSteer)
        if (!w.on) { together = false; return }
        if (video?.id != w.video || nbId != w.notebook) {
            if (runCatching { pane.model.nb.video(w.video) }.getOrNull() == null) { host.flash("„${w.title}“ wird gemeinsam geschaut – das Video ist hier noch nicht da"); return }
            open(w.notebook, w.video, w.t)
        }
        together = true
        followingAt = SystemClock.uptimeMillis()
        guestsSteer = w.guestsSteer
        startAt = null
        uniffi.n0te_ffi.videoDriftSeek(now(), w.t, w.playing, w.rate, 0.0)?.let { command(FfiPlayerCmd.Seek(it)) }
        if (kotlin.math.abs((state?.rate ?: 1.0) - w.rate) > 0.01) command(FfiPlayerCmd.Rate(w.rate))
        if (w.playing != (state?.playing == true)) command(if (w.playing) FfiPlayerCmd.Play else FfiPlayerCmd.Pause)
    }

    // --- new videos -----------------------------------------------------------------------------------

    /** The video of web page [url] into notebook [pane] ([title], at [t]) and the player; with [page] a video page too. */
    fun addFromWeb(pane: VideoPane, url: String, title: String, t: Double?, page: Boolean, format: String = uniffi.n0te_ffi.videoPageFormats().first()) {
        if (pane.readOnly) { host.flash("Nur lesen: hier kommt nichts dazu"); return }
        val clean = title.removeSuffix(" - YouTube")
        N0te.background({ pane.model.nb.addVideo(url, clean, 0.0).also { pane.model.nb.save() } }) { r ->
            val id = r.getOrNull() ?: run { host.flash("Kein Video an dieser Adresse"); return@background }
            val at = t ?: uniffi.n0te_ffi.videoTimeInUrl(url)
            if (page) videoPage(pane, id, format) { open(pane.nbId, id, at) } else open(pane.nbId, id, at)
        }
    }

    /** A video file (picked) into notebook [pane]: stored in the library, a video (page), played. */
    fun addFile(pane: VideoPane, uri: android.net.Uri, page: Boolean, format: String) {
        if (pane.readOnly) { host.flash("Nur lesen: hier kommt nichts dazu"); return }
        val cr = ctx.contentResolver
        var name = "Video"
        runCatching { cr.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) name = c.getString(0) ?: name } }
        host.flash("Videodatei wird übernommen …")
        N0te.background({
            val tmp = File(ctx.cacheDir, "video-in-${System.nanoTime()}")
            try {
                cr.openInputStream(uri)?.use { input -> tmp.outputStream().use { input.copyTo(it, 1 shl 20) } } ?: error("unreadable")
                val bytes = tmp.length()
                val blob = N0te.library.putBlobFile(tmp.absolutePath)
                val title = name.substringBeforeLast('.')
                pane.model.nb.addVideoFile(uniffi.n0te_ffi.FfiVideoFile(blob, name, bytes.toULong(), uniffi.n0te_ffi.videoMimeOf(name)), title, 0.0).also { pane.model.nb.save() }
            } finally { tmp.delete() }
        }) { r ->
            val id = r.getOrNull() ?: run { host.flash("Videodatei nicht übernommen"); return@background }
            if (page) videoPage(pane, id, format) { open(pane.nbId, id, 0.0) } else open(pane.nbId, id, 0.0)
        }
    }

    /** A video page for [videoId] after the page in view: the video on top ([format]: a web page format id), notes below on that page's paper; shown, then [then]. */
    fun videoPage(pane: VideoPane, videoId: String, format: String, then: () -> Unit = {}) {
        val f = uniffi.n0te_ffi.webFormats().firstOrNull { it.id == format } ?: uniffi.n0te_ffi.webFormats().first()
        val cur = pane.view.currentSheet()
        val paper = cur?.spec?.takeIf { !cur.isBoard && it.pdfBlob == null && it.webUrl == null && it.background != uniffi.n0te_ffi.FfiBackground.TEXT }
        val bg = paper?.background ?: uniffi.n0te_ffi.FfiBackground.LINES
        val spec = uniffi.n0te_ffi.FfiSheetSpec(f.width, f.height, bg, paper?.spacing ?: Settings.spacingFor(bg), null, 0u)
        val poster = runCatching { pane.model.nb.video(videoId)?.poster }.getOrNull().orEmpty()
        pane.model.addSheetAfter(cur?.node, spec) { sheet ->
            N0te.background({ poster.ifEmpty { N0te.library.putBlob(VideoNotes.placeholder()) } }) { r ->
                val blob = r.getOrNull() ?: return@background
                val fr = uniffi.n0te_ffi.videoFrameRect(f.width, f.height, 16f / 9f)
                var frame = ""
                pane.model.editSheet(sheet, { h -> frame = h.addVideoPicture(blob, fr[0], fr[1], fr[2], fr[3], videoId, 0.0, true); 1 }) {
                    pane.view.showPage(sheet)
                    if (frame.isNotEmpty()) pendingDock = Triple(videoId, sheet, frame)
                    host.flash("Video-Seite eingefügt")
                    then()
                }
            }
        }
    }

    companion object {
        /** n0te's own player page's address (".invalid" never resolves: nothing of it leaves the tablet). */
        const val HOST = "n0te.invalid"
        const val BAR_H_DP = 64f
        const val EDGE_DP = 16f
        const val MIN_W_DP = 260f
        const val MAX_W_DP = 900f
    }
}
