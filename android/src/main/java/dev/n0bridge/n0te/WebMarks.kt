package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.n0te_ffi.FfiWebMark
import uniffi.n0te_ffi.webMarkColours
import uniffi.n0te_ffi.webMarkLook
import uniffi.n0te_ffi.webMarkPieces

/**
 * Marking a web page with the pen ("Markieren", 0.50; core `webmark`), pure parts (tested on
 * the JVM): which touch marks and which one scrolls, a finger that must not click.
 */
object WebMarks {
    enum class Route { MARK, PAGE }

    /** The pen marks; a finger marks when it draws ("Nur Stift" off), else it goes to the page (scrolling only). */
    fun route(stylus: Boolean, penOnly: Boolean): Route = if (stylus || !penOnly) Route.MARK else Route.PAGE

    /** A finger that went to the page and lifts having moved at most [slop]: a tap, which mustn't click while marking. */
    fun tap(dx: Float, dy: Float, slop: Float): Boolean = dx * dx + dy * dy <= slop * slop

    /** The kinds in the strip's order: core names, labels, glyphs. */
    val KINDS = listOf(Triple("marker", "Marker", Glyph.MARKER), Triple("pen", "Stift", Glyph.PEN), Triple("laser", "Laser", Glyph.LASER))

    /** The colours to mark with (ARGB; the first is chosen at first). */
    val colours: List<Int> by lazy { webMarkColours().map { it.toInt() } }

    /** How long the stroke shows over the page as n0te draws it (ms): the page has it by then (a guest's picture a moment later). */
    const val TAIL_MS = 250L
    const val GUEST_TAIL_MS = 900L

    // pkg2 K
    /** Where this tablet keeps the marks of web pages ("Markierungen merken"), per notebook. */
    fun dir(ctx: Context): String = java.io.File(ctx.filesDir, "webmarks").path
    /** A page is looked at for its kept marks this long after it loaded (ms): its text is there by then. */
    const val RESTORE_MS = 600L
}

/**
 * Marking as it goes on this tablet (the owner's page or a guest's view of a shared one): the
 * stroke being drawn and what of it goes out (core `webmark::pieces`), its points with when
 * each came (shown over the page at once). Points in page px of the view.
 */
class Marking(var kind: String, var colour: Int) {
    private var next = 1
    /** The stroke being drawn (0: none). */
    var stroke = 0
        private set
    private val pts = ArrayList<Float>()
    private var sent = 0
    /** The newest stroke's points (x, y, …) and when each came (ms, uptime): the preview. */
    val tail = ArrayList<Float>()
    val tailAt = ArrayList<Long>()
    var tailKind = kind
        private set
    var tailColour = colour
        private set

    val drawing: Boolean get() = stroke != 0

    /** The pen went down: a stroke still on ends first; what goes out now. */
    fun down(x: Float, y: Float, now: Long = SystemClock.uptimeMillis()): List<FfiWebMark> {
        val out = end()
        stroke = next
        next = if (next == Int.MAX_VALUE) 1 else next + 1
        pts.clear(); sent = 0; tail.clear(); tailAt.clear()
        tailKind = kind; tailColour = colour
        add(x, y, now)
        return out + flush()
    }

    /** A point of the stroke (nothing goes yet: [flush]); one too close to the last is left out. */
    fun add(x: Float, y: Float, now: Long = SystemClock.uptimeMillis()) {
        if (!drawing || !x.isFinite() || !y.isFinite()) return
        val n = pts.size
        if (n >= 2 && (pts[n - 2] - x) * (pts[n - 2] - x) + (pts[n - 1] - y) * (pts[n - 1] - y) < 1f) return
        pts.add(x); pts.add(y)
        tail.add(x); tail.add(y); tailAt.add(now)
    }

    /** What of the stroke is new since the last time. */
    fun flush(): List<FfiWebMark> = if (drawing) pieces(false) else emptyList()

    /** The pen lifted at (x, y): the rest of the stroke, ended. */
    fun up(x: Float, y: Float, now: Long = SystemClock.uptimeMillis()): List<FfiWebMark> {
        add(x, y, now)
        return end()
    }

    private fun end(): List<FfiWebMark> {
        if (!drawing) return emptyList()
        val out = pieces(true)
        stroke = 0
        return out
    }

    /** Given up (a second finger, the system took the pen): its number, to take it off the page; null: none. */
    fun cancel(): Int? {
        if (!drawing) return null
        val s = stroke
        stroke = 0
        tail.clear(); tailAt.clear()
        return s
    }

    private fun pieces(done: Boolean): List<FfiWebMark> {
        val p = webMarkPieces(stroke.toUInt(), kind, colour.toUInt(), pts, (sent / 2).toUInt(), done)
        sent = pts.size
        return p
    }

    /** The tail's points that came within [within] ms (and the one before, to join them): x, y, …; empty: none. */
    fun newest(within: Long, now: Long = SystemClock.uptimeMillis()): List<Float> {
        val i = tailAt.indexOfFirst { now - it < within }
        if (i < 0) return emptyList()
        return tail.subList(2 * maxOf(0, i - 1), tail.size).toList()
    }
}

/** Draws a stroke's points ([pts]: x, y, … in view px) as the page draws marks: [kind]'s width (dp) and look, [colour]. */
fun drawMark(canvas: Canvas, pts: List<Float>, kind: String, colour: Int, density: Float, paint: Paint) {
    if (pts.size < 2) return
    val path = Path().apply {
        moveTo(pts[0], pts[1])
        lineTo(pts[0] + 0.01f, pts[1])
        var i = 2
        while (i + 1 < pts.size) { lineTo(pts[i], pts[i + 1]); i += 2 }
    }
    val look = webMarkLook(kind)
    paint.style = Paint.Style.STROKE
    paint.strokeCap = Paint.Cap.ROUND
    paint.strokeJoin = Paint.Join.ROUND
    val rgb = colour and 0x00FFFFFF
    if (kind == "laser") {
        paint.strokeWidth = look[0] * 3.2f * density
        paint.color = rgb or (0x40 shl 24)
        canvas.drawPath(path, paint)
    }
    paint.strokeWidth = look[0] * density
    paint.color = rgb or ((look[1] * 255).toInt().coerceIn(0, 255) shl 24)
    canvas.drawPath(path, paint)
}

/**
 * Over the web page while marking (WebPane): the pen draws marks into the page — a finger too
 * when it draws ("Nur Stift" off; two fingers scroll then) — and shows the stroke here at once;
 * other fingers go on to the page: scrolling, never a click. Gone (no touches) when not marking.
 */
class MarkOverlay(context: Context, private val pane: WebPane) : View(context) {
    /** Only the pen draws ("Nur Stift"; the activity sets it). */
    var penOnly = true
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val slop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
    /** The pointer that marks (-1: none), whether the touch goes to the page, where it went down, whether it moved. */
    private var markId = -1
    private var forwarding = false
    private var downX = 0f
    private var downY = 0f
    private var moved = false
    /** Two fingers while a finger draws: they scroll the page (from this middle). */
    private var twoFinger = false
    private var midX = 0f
    private var midY = 0f

    init { visibility = GONE }

    private fun stylus(e: MotionEvent, i: Int) = e.getToolType(i).let { it == MotionEvent.TOOL_TYPE_STYLUS || it == MotionEvent.TOOL_TYPE_ERASER }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (pane.marking == null) return false
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                twoFinger = false
                if (WebMarks.route(stylus(e, 0), penOnly) == WebMarks.Route.MARK) {
                    markId = e.getPointerId(0); forwarding = false
                    pane.markDown(e.x, e.y)
                } else {
                    markId = -1; forwarding = true; moved = false; downX = e.x; downY = e.y
                    pane.web.dispatchTouchEvent(e)
                }
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                when {
                    // The pen comes while a finger is on the page: the page lets go, the pen marks.
                    forwarding && stylus(e, i) -> {
                        cancelPage(e); forwarding = false
                        markId = e.getPointerId(i); pane.markDown(e.getX(i), e.getY(i))
                    }
                    forwarding -> pane.web.dispatchTouchEvent(e)
                    // A second finger while a finger draws: its stroke is given up, the two scroll.
                    markId >= 0 && !stylus(e, e.findPointerIndex(markId).coerceAtLeast(0)) -> {
                        pane.markCancel(); markId = -1; twoFinger = true
                        midX = (e.getX(0) + e.getX(1)) / 2; midY = (e.getY(0) + e.getY(1)) / 2
                    }
                }
            }
            MotionEvent.ACTION_MOVE -> when {
                markId >= 0 -> {
                    val i = e.findPointerIndex(markId)
                    if (i >= 0) {
                        for (h in 0 until e.historySize) pane.markAdd(e.getHistoricalX(i, h), e.getHistoricalY(i, h))
                        pane.markAdd(e.getX(i), e.getY(i))
                        pane.markFlush()
                    }
                }
                twoFinger && e.pointerCount >= 2 -> {
                    val mx = (e.getX(0) + e.getX(1)) / 2; val my = (e.getY(0) + e.getY(1)) / 2
                    pane.web.scrollBy((midX - mx).toInt(), (midY - my).toInt())
                    midX = mx; midY = my
                }
                forwarding -> {
                    if (!WebMarks.tap(e.x - downX, e.y - downY, slop)) moved = true
                    pane.web.dispatchTouchEvent(e)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val i = e.actionIndex
                if (markId >= 0 && e.getPointerId(i) == markId) { pane.markUp(e.getX(i), e.getY(i)); markId = -1 }
                else if (forwarding) pane.web.dispatchTouchEvent(e)
                if (twoFinger) twoFinger = false
            }
            MotionEvent.ACTION_UP -> {
                if (markId >= 0) pane.markUp(e.x, e.y)
                // A tap would click: the page is told the touch was given up instead.
                else if (forwarding) { if (moved) pane.web.dispatchTouchEvent(e) else cancelPage(e) }
                markId = -1; forwarding = false; twoFinger = false
            }
            MotionEvent.ACTION_CANCEL -> {
                if (markId >= 0) pane.markCancel()
                if (forwarding) pane.web.dispatchTouchEvent(e)
                markId = -1; forwarding = false; twoFinger = false
            }
        }
        return true
    }

    /** The touch the page has is given up (no click). */
    private fun cancelPage(e: MotionEvent) {
        val c = MotionEvent.obtain(e)
        c.action = MotionEvent.ACTION_CANCEL
        pane.web.dispatchTouchEvent(c)
        c.recycle()
    }

    override fun onDraw(canvas: Canvas) {
        val m = pane.marking ?: return
        val pts = m.newest(WebMarks.TAIL_MS)
        if (pts.isEmpty()) return
        drawMark(canvas, pts, m.tailKind, m.tailColour, resources.displayMetrics.density, paint)
        // Gone once the page has it.
        postInvalidateDelayed(WebMarks.TAIL_MS)
    }
}

/**
 * While marking, under the bar (the owner's web page and a guest's shared one): marker, pen or
 * laser, the colours, clear ("Alle löschen" / "Meine löschen"), end.
 */
@Composable
fun MarkStrip(kind: String, colour: Int, clear: String, modifier: Modifier, onKind: (String) -> Unit, onColour: (Int) -> Unit, onClear: () -> Unit, onEnd: () -> Unit) {
    @Composable
    fun Btn(g: Glyph, label: String, selected: Boolean, onClick: () -> Unit) =
        Box(Modifier.size(38.dp).clip(CircleShape).background(if (selected) Ui.Chalk else Color.Transparent).clickable(onClickLabel = label, onClick = onClick).semantics { contentDescription = label },
            contentAlignment = Alignment.Center) { GlyphIcon(g, if (selected) Ui.Bar else Ui.Chalk, 22.dp) }
    Row(modifier.fillMaxWidth().bar(24f).padding(horizontal = 6.dp, vertical = 3.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        WebMarks.KINDS.forEach { (k, label, g) -> Btn(g, label, k == kind) { onKind(k) } }
        Box(Modifier.padding(horizontal = 6.dp).width(1.dp).height(22.dp).background(Ui.Muted.copy(alpha = 0.4f)))
        WebMarks.colours.forEachIndexed { i, c ->
            val on = c == colour
            val d = if (on) 24.dp else 18.dp
            Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Farbe ${i + 1}") { onColour(c) }, contentAlignment = Alignment.Center) {
                Box(Modifier.size(d).clip(CircleShape).background(Color(c)).then(if (on) Modifier.border(2.dp, Ui.Chalk, CircleShape) else Modifier))
            }
        }
        Box(Modifier.padding(horizontal = 6.dp).width(1.dp).height(22.dp).background(Ui.Muted.copy(alpha = 0.4f)))
        Btn(Glyph.TRASH, clear, false, onClear)
        Spacer(Modifier.weight(1f))
        Btn(Glyph.CLOSE, "Markieren beenden", false, onEnd)
    }
}
