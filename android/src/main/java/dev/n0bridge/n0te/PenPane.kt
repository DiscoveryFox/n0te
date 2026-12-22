package dev.n0bridge.n0te

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.view.MotionEvent
import android.view.View
import androidx.compose.foundation.Canvas as ComposeCanvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.roundToInt

/**
 * Einstellungen › Stift's right side (1.0, r7/Stift7): ONE display that says what the real pen is
 * doing — the pen drawn as the design's pen picture (dots, pixels, a plain drawing, a pencil, a
 * brush; core pen_picture.rs), two words ("taste 1 / radiert", "schreibt / füller blau", "halte
 * ihn / hierher"), the pressure as its last row — and ONE real page to write on, where the
 * buttons do what they are set to (erase erases, mark marks, select draws a lasso, the laser
 * points). "Alle Messwerte" shows everything the pen reports (the pen test of before, nothing
 * of it lost). The rows on the left light up with the button in use.
 */
object PenNow {
    /** A pen (or a finger) came at all since the settings opened. */
    var seen by mutableStateOf(false)
    /** "waiting", "hovering", "writing", "input" (a button or the eraser end), "finger", "finger_draws". */
    var doing by mutableStateOf("waiting")
    /** The input in use: 0 the tip, 1 and 2 the buttons, 3 the eraser end. */
    var input by mutableIntStateOf(0)
    /** What it does ("erase", "mark", "select", "laser", "none"). */
    var action by mutableStateOf("none")
    var pressure by mutableFloatStateOf(0f)
    /** The readings of "Alle Messwerte". */
    var readings by mutableStateOf<List<Pair<String, String>>>(emptyList())
    /** The pen's input device (its descriptor: the same pen, the same id) and the name the system gives it. */
    var device by mutableStateOf<String?>(null)
    var deviceName by mutableStateOf("")
    /** When the last event came (uptime ms): a button lights its row only while it is used. */
    var at by mutableLongStateOf(0L)

    /** The pen the settings speak of: the name given to it, else "Mein Stift". */
    fun name(): String = device?.let { names()[it] } ?: "Mein Stift"

    /** Names given to pens ("pen_names": descriptor TAB name, one a line). */
    fun names(): Map<String, String> = Settings.str("pen_names", "").lines().mapNotNull { l -> l.split('\t').takeIf { it.size == 2 && it[0].isNotEmpty() }?.let { it[0] to it[1] } }.toMap()

    /** Names the pen in use (an empty name: "Mein Stift" again). */
    fun rename(name: String) {
        val d = device ?: return
        val all = names().toMutableMap()
        if (name.isBlank()) all.remove(d) else all[d] = name.trim().replace('\t', ' ').replace('\n', ' ')
        Settings.set("pen_names", all.entries.joinToString("\n") { "${it.key}\t${it.value}" })
    }

    /** Button [n] (1, 2; 3 the eraser end) is in use right now. */
    fun using(n: Int): Boolean = doing == "input" && input == n

    fun reset() { seen = false; doing = "waiting"; input = 0; action = "none"; pressure = 0f; readings = emptyList() }
}

/** The ink of the test page: the blue fountain pen the display speaks of ("füller blau"). */
private const val INK = 0xFF1E5BD8.toInt()

/**
 * The pane: display, page (or the readings), the foot row. [fill]: as tall as it is given (the
 * right column); else a fixed height (inside the scrolling list on narrow screens).
 */
@Composable
fun PenPane(modifier: Modifier = Modifier, fill: Boolean = true) {
    var readingsOpen by remember { mutableStateOf(false) }
    var page by remember { mutableStateOf<PenPageView?>(null) }
    val shape = RoundedCornerShape(minOf(Ui.theme.style.card + 4f, 24f).dp)
    BoxWithConstraints(modifier.clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape)) {
        val w = maxWidth
        val total = if (fill && maxHeight != Dp.Infinity) maxHeight else w * 2.2f
        // The display keeps its board shape (374 × 400) as far as there is room; the page gets the rest.
        val displayH = minOf(w * (400f / 374f), (total - Rows.ROW) * 0.52f)
        Column(Modifier.fillMaxWidth().height(total)) {
            PenDisplay(Modifier.fillMaxWidth().height(displayH))
            Box(Modifier.fillMaxWidth().weight(1f)) {
                // The page stays under the readings: back from them, what was written is still there.
                AndroidView(factory = { PenPageView(it).also { v -> page = v } }, modifier = Modifier.fillMaxSize().clipToBounds())
                if (readingsOpen) Readings()
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Rows.hairline))
            if (readingsOpen) SettingRow("Zurück zum Schreibfeld", onPick = { readingsOpen = false }) { GlyphIcon(Glyph.RELOAD, Ui.Muted, 18.dp) }
            else Row(Modifier.fillMaxWidth().height(Rows.ROW), verticalAlignment = Alignment.CenterVertically) {
                Text("Leeren", color = Ui.Chalk, fontSize = 15.5.sp, modifier = Modifier.clickable { page?.clear() }.padding(horizontal = Rows.SIDE, vertical = 14.dp))
                Box(Modifier.weight(1f))
                Row(Modifier.clickable { readingsOpen = true }.padding(horizontal = Rows.SIDE, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                    Text("Alle Messwerte", color = Ui.Muted, fontSize = 14.sp)
                    GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp)
                }
            }
        }
    }
}

/** The eight readings, as the old pen test showed them. */
@Composable
private fun Readings() {
    val rows = PenNow.readings.ifEmpty { listOf("Werkzeug" to "—", "Tasten" to "—", "Druck" to "—", "Neigung" to "—", "Abstand" to "—", "Fläche" to "—", "Messungen" to "—", "n0te macht daraus" to "—") }
    // Over the page: it takes the touches, the page under it keeps what was written.
    Column(Modifier.fillMaxSize().background(Ui.Surface).pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } }) {
        rows.forEachIndexed { i, (k, v) ->
            if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(Rows.hairline))
            Row(Modifier.fillMaxWidth().height(47.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(k, color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.5.sp, modifier = Modifier.weight(1f))
                Text(v, color = Ui.Chalk, fontSize = 14.5.sp, maxLines = 1)
            }
        }
    }
}

/** The display (see [PenNow]): drawn by the core's geometry in the design's pen picture and colours. */
@Composable
fun PenDisplay(modifier: Modifier) {
    val density = LocalDensity.current
    val pic = Ui.look.pen
    val dotted = remember(pic) { uniffi.n0te_ffi.penDotted(pic) }
    val t = Ui.theme
    val tones = remember(t.id, pic, Ui.plainFirst) {
        uniffi.n0te_ffi.penTones(t.dark, (t.surface and 0xFFFFFF).toUInt(), (t.bg and 0xFFFFFF).toUInt(), (t.fg and 0xFFFFFF).toUInt(), (t.accent and 0xFFFFFF).toUInt(), (INK and 0xFFFFFF).toUInt(), !dotted)
    }
    fun rgb(v: UInt) = Color(0xFF000000.toInt() or v.toInt())
    val active = if (PenNow.doing == "input") PenNow.input else 0
    val dim = !PenNow.seen || PenNow.doing == "waiting"
    val words = uniffi.n0te_ffi.penWords(if (PenNow.doing == "input") "input" else PenNow.doing, PenNow.input.toUByte(), PenNow.action, false)
    BoxWithConstraints(modifier.background(rgb(tones.ground))) {
        val wPx = with(density) { maxWidth.toPx() }
        val hPx = with(density) { maxHeight.toPx() }
        val k = minOf(wPx / 374f, hPx / 400f).coerceAtLeast(0.2f)
        val dots = if (dotted) remember(wPx, hPx, active, dim) { uniffi.n0te_ffi.penDots(wPx, hPx, active.toUByte(), dim, 0f) } else null
        val shapes = if (!dotted) remember(pic, wPx, hPx, active, dim) { uniffi.n0te_ffi.penShapes(pic, wPx, hPx, active.toUByte(), dim) } else null
        val pressure = PenNow.pressure
        val square = pic == "pixel"
        ComposeCanvas(Modifier.fillMaxSize()) {
            if (dots != null) {
                val step = dots.step
                val cols = (wPx / step).toInt().coerceAtLeast(1)
                val litCols = (cols * pressure.coerceIn(0f, 1f)).roundToInt()
                val r = step * 0.325f
                for (i in dots.xs.indices) {
                    val part = dots.parts[i].toInt()
                    // The pressure rows: as many dots lit as the pen presses (core pen_picture::dots does the same).
                    val lit = if (part == 10) ((dots.xs[i] - 7f * k) / step).roundToInt() < litCols else dots.lit[i].toInt() == 1
                    val c = rgb(if (lit) tones.lit[part] else tones.unlit[part])
                    if (square) drawRect(c, Offset(dots.xs[i] - step * 0.42f, dots.ys[i] - step * 0.42f), Size(step * 0.84f, step * 0.84f))
                    else drawCircle(c, r, Offset(dots.xs[i], dots.ys[i]))
                }
            }
            shapes?.forEach { s ->
                if (s.xs.size < 2) return@forEach
                val path = androidx.compose.ui.graphics.Path().apply {
                    moveTo(s.xs[0], s.ys[0])
                    for (j in 1 until s.xs.size) lineTo(s.xs[j], s.ys[j])
                    if (s.fill || s.xs.size > 2) close()
                }
                val c = rgb(if (s.lit) tones.lit[s.part.toInt()] else tones.unlit[s.part.toInt()])
                if (s.fill) drawPath(path, c, style = androidx.compose.ui.graphics.drawscope.Fill) else drawPath(path, c, style = Stroke(width = 1.6f * k))
            }
            if (!dotted) {
                val bar = uniffi.n0te_ffi.penPressureBar(wPx, hPx, pressure)
                val full = uniffi.n0te_ffi.penPressureBar(wPx, hPx, 1f)
                drawLine(rgb(tones.unlit[10]), Offset(full[0], full[1]), Offset(full[2], full[1]), strokeWidth = 3f * k)
                if (pressure > 0f) drawLine(rgb(tones.lit[10]), Offset(bar[0], bar[1]), Offset(bar[2], bar[1]), strokeWidth = 3f * k)
            }
        }
        // The two words, bottom left, in the design's heading face and case.
        val face = Ui.look.fontHeading
        val sameFace = face in setOf("dot", "pixel", "terminal", "mono")
        val big = with(density) { ((if (face == "dot") 37f else 30f * minOf(Type.optical(face), 1.2f)) * k).toSp() }
        val small = with(density) { (17f * k).toSp() }
        val line = with(density) { (38f * k).toSp() }
        val second = if (words.red) Ui.Red else if (dotted) rgb(tones.unlit[5]) else Ui.Muted
        Column(Modifier.align(Alignment.BottomStart).padding(start = with(density) { (17f * k).toDp() }, bottom = with(density) { (30f * k).toDp() })) {
            Text(Type.cased(words.first, Ui.look.headingCase), color = if (dotted) rgb(tones.lit[2]) else Ui.Chalk, fontSize = big, lineHeight = line,
                fontFamily = Type.of(face), fontWeight = androidx.compose.ui.text.font.FontWeight.Bold, maxLines = 1,
                modifier = Modifier.background(rgb(tones.ground)).padding(horizontal = 5.dp))
            Text(if (sameFace) Type.cased(words.second, Ui.look.headingCase) else words.second, color = second, fontSize = if (sameFace) big else small, lineHeight = if (sameFace) line else small * 1.4f,
                fontFamily = if (sameFace) Type.of(face) else Voice.titleFont, fontWeight = if (sameFace) androidx.compose.ui.text.font.FontWeight.Bold else androidx.compose.ui.text.font.FontWeight.Normal,
                maxLines = 1, modifier = Modifier.background(rgb(tones.ground)).padding(horizontal = 5.dp))
        }
    }
}

/** Pure geometry of the test page (JVM-tested). */
object PenPage {
    /** Whether the polyline [xs]/[ys] passes within [r] of ([x], [y]). */
    fun touches(xs: FloatArray, ys: FloatArray, n: Int, x: Float, y: Float, r: Float): Boolean {
        if (n == 1) return (xs[0] - x) * (xs[0] - x) + (ys[0] - y) * (ys[0] - y) <= r * r
        for (i in 1 until n) {
            val ax = xs[i - 1]; val ay = ys[i - 1]; val bx = xs[i]; val by = ys[i]
            val dx = bx - ax; val dy = by - ay
            val len = dx * dx + dy * dy
            val t = if (len <= 0f) 0f else (((x - ax) * dx + (y - ay) * dy) / len).coerceIn(0f, 1f)
            val px = ax + t * dx - x; val py = ay + t * dy - y
            if (px * px + py * py <= r * r) return true
        }
        return false
    }
}

/**
 * The page to write on: grid paper in the paper's colour, the blue fountain pen (as wide as it
 * presses), and the buttons as set: erasing takes strokes away, marking draws a highlighter, a
 * lasso and the laser fade away again. It tells [PenNow] everything the pen reports.
 */
@SuppressLint("ViewConstructor")
class PenPageView(context: Context) : View(context) {
    private val density = resources.displayMetrics.density
    private class Mark(val marker: Boolean) {
        var xs = FloatArray(64); var ys = FloatArray(64); var ps = FloatArray(64); var n = 0
        fun add(x: Float, y: Float, p: Float) {
            if (n == xs.size) { xs = xs.copyOf(n * 2); ys = ys.copyOf(n * 2); ps = ps.copyOf(n * 2) }
            xs[n] = x; ys[n] = y; ps[n] = p; n++
        }
    }
    private val marks = ArrayList<Mark>()
    private var current: Mark? = null
    /** A lasso being drawn or fading: points and when it was let go (0: still drawn). */
    private var lasso = ArrayList<Float>()
    private var lassoGone = 0L
    /** The laser's trail: x, y, time. */
    private val laser = ArrayList<FloatArray>()
    private var hoverX = -1f
    private var hoverY = -1f
    private var eraserAt: FloatArray? = null
    private val times = ArrayDeque<Long>()

    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    private val grid = Paint().apply { strokeWidth = 1f }
    private val dash = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 2f * density; pathEffect = DashPathEffect(floatArrayOf(6f * density, 5f * density), 0f) }
    private val path = Path()

    fun clear() { marks.clear(); current = null; lasso.clear(); laser.clear(); invalidate() }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean { parent?.requestDisallowInterceptTouchEvent(true); handle(ev); return true }
    override fun onHoverEvent(ev: MotionEvent): Boolean { handle(ev); return true }

    private fun handle(ev: MotionEvent) {
        val tool = ev.getToolType(0)
        val finger = tool == MotionEvent.TOOL_TYPE_FINGER
        val pen = tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER
        val input = if (finger) PenButtons.Input.TIP else PenButtons.input(tool, ev.buttonState)
        val act = if (finger) "none" else PenButtons.action(input)
        val m = ev.actionMasked
        val hovering = m == MotionEvent.ACTION_HOVER_MOVE || m == MotionEvent.ACTION_HOVER_ENTER
        val lifted = m == MotionEvent.ACTION_UP || m == MotionEvent.ACTION_CANCEL || m == MotionEvent.ACTION_HOVER_EXIT
        val touching = m == MotionEvent.ACTION_DOWN || m == MotionEvent.ACTION_MOVE
        // A finger only writes when the pen isn't the only one that draws.
        val draws = !finger || !Settings.penOnlyDefault
        if (pen) ev.device?.let { d -> PenNow.device = d.descriptor; PenNow.deviceName = d.name.orEmpty() }
        PenNow.seen = true
        PenNow.at = android.os.SystemClock.uptimeMillis()
        PenNow.input = when (input) { PenButtons.Input.BUTTON1 -> 1; PenButtons.Input.BUTTON2 -> 2; PenButtons.Input.ERASER_END -> 3; else -> 0 }
        PenNow.action = act
        PenNow.doing = when {
            finger -> if (draws) "finger_draws" else "finger"
            m == MotionEvent.ACTION_HOVER_EXIT -> "waiting"
            input != PenButtons.Input.TIP && !lifted -> "input"
            hovering -> "hovering"
            touching -> "writing"
            else -> "hovering"
        }
        // Lifting reports pressure 0: the last one stays to be read (gone when the pen leaves).
        when {
            !lifted -> PenNow.pressure = if (hovering) 0f else ev.getPressure(0)
            m != MotionEvent.ACTION_UP -> PenNow.pressure = 0f
        }
        readings(ev, finger, input, act, hovering, lifted)

        hoverX = if (hovering && pen) ev.x else -1f; hoverY = ev.y
        eraserAt = null
        if (touching && draws) {
            val pts = (0 until ev.historySize).map { Triple(ev.getHistoricalX(it), ev.getHistoricalY(it), ev.getHistoricalPressure(it)) } + Triple(ev.x, ev.y, ev.pressure)
            when (act) {
                "erase" -> {
                    val r = 14f * density
                    for ((x, y, _) in pts) marks.removeAll { PenPage.touches(it.xs, it.ys, it.n, x, y, r) }
                    eraserAt = floatArrayOf(ev.x, ev.y)
                    current = null
                }
                "select" -> { if (m == MotionEvent.ACTION_DOWN) { lasso.clear(); lassoGone = 0L }; pts.forEach { lasso.add(it.first); lasso.add(it.second) } }
                "laser" -> { val now = android.os.SystemClock.uptimeMillis(); pts.forEach { laser.add(floatArrayOf(it.first, it.second, now.toFloat())) } }
                else -> {
                    if (m == MotionEvent.ACTION_DOWN || current == null) current = Mark(act == "mark").also { marks.add(it) }
                    pts.forEach { current?.add(it.first, it.second, it.third) }
                }
            }
        }
        if (lifted) {
            current = null
            if (lasso.isNotEmpty() && lassoGone == 0L) lassoGone = android.os.SystemClock.uptimeMillis()
            if (m == MotionEvent.ACTION_HOVER_EXIT || m == MotionEvent.ACTION_UP) hoverX = -1f
        }
        if (m == MotionEvent.ACTION_UP && pen) PenNow.doing = "hovering"
        invalidate()
    }

    private fun readings(ev: MotionEvent, finger: Boolean, input: PenButtons.Input, act: String, hovering: Boolean, lifted: Boolean) {
        val tool = when (ev.getToolType(0)) {
            MotionEvent.TOOL_TYPE_STYLUS -> "Stift"; MotionEvent.TOOL_TYPE_ERASER -> "Radierer-Ende"
            MotionEvent.TOOL_TYPE_FINGER -> "Finger"; MotionEvent.TOOL_TYPE_MOUSE -> "Maus"; else -> "?"
        }
        val state = when {
            hovering -> "schwebt"; lifted -> "abgehoben"; else -> "schreibt"
        }
        val b = ev.buttonState
        val names = buildList {
            if (b and MotionEvent.BUTTON_STYLUS_PRIMARY != 0) add("Taste 1")
            if (b and MotionEvent.BUTTON_STYLUS_SECONDARY != 0) add("Taste 2")
            if (b and MotionEvent.BUTTON_SECONDARY != 0) add("sekundär")
            if (b and MotionEvent.BUTTON_TERTIARY != 0) add("dritte")
        }
        val now = ev.eventTime
        for (i in 0 until ev.historySize) times.addLast(ev.getHistoricalEventTime(i))
        times.addLast(now)
        while (times.isNotEmpty() && now - times.first() > 1000) times.removeFirst()
        val tilt = Math.toDegrees(ev.getAxisValue(MotionEvent.AXIS_TILT).toDouble()).roundToInt()
        val dir = Math.toDegrees(ev.getOrientation(0).toDouble()).roundToInt()
        val dist = ev.getAxisValue(MotionEvent.AXIS_DISTANCE)
        val size = ev.getTouchMajor(0) / (resources.displayMetrics.xdpi / 25.4f)
        val p = PenNow.pressure
        PenNow.readings = listOf(
            "Werkzeug" to "$tool, $state",
            "Tasten" to if (names.isEmpty()) "Keine" else names.joinToString(", "),
            "Druck" to if (hovering) "Schwebt" else "%.2f".format(java.util.Locale.GERMANY, p),
            "Neigung" to "$tilt°, Richtung $dir°",
            "Abstand" to if (lifted) "Abgehoben" else if (hovering) (if (dist > 0f) "%.1f".format(java.util.Locale.GERMANY, dist) else "Schwebt (kein Wert)") else "Berührt",
            "Fläche" to "%.1f mm".format(java.util.Locale.GERMANY, size),
            "Messungen" to "${times.size} pro Sekunde",
            "n0te macht daraus" to if (finger) (if (Settings.penOnlyDefault) "Verschieben (Nur der Stift zeichnet)" else "Schreiben") else when (act) {
                "erase" -> "Radieren"; "mark" -> "Markieren"; "select" -> "Auswählen"; "laser" -> "Laserpointer"
                else -> if (input == PenButtons.Input.TIP) "Schreiben" else "Schreiben (die Taste tut nichts)"
            },
        )
    }

    override fun onDraw(c: Canvas) {
        val paperColor = Ui.Paper.toArgb()
        c.drawColor(paperColor)
        // Grid paper, 17 dp squares.
        grid.color = if (android.graphics.Color.luminance(paperColor) > 0.5f) 0x1F1B1F3A else 0x26FFFFFF
        val step = 17f * density
        var x = step
        while (x < width) { c.drawLine(x, 0f, x, height.toFloat(), grid); x += step }
        var y = step
        while (y < height) { c.drawLine(0f, y, width.toFloat(), y, grid); y += step }
        for (mk in marks) {
            if (mk.marker) {
                paint.color = 0x66FFE600; paint.strokeWidth = 14f * density; paint.style = Paint.Style.STROKE
                path.rewind(); path.moveTo(mk.xs[0], mk.ys[0]); for (i in 1 until mk.n) path.lineTo(mk.xs[i], mk.ys[i]); c.drawPath(path, paint)
                continue
            }
            paint.color = INK; paint.style = Paint.Style.STROKE
            if (mk.n == 1) { paint.style = Paint.Style.FILL; c.drawCircle(mk.xs[0], mk.ys[0], (0.95f + mk.ps[0] * 1.65f) * density, paint); continue }
            for (i in 1 until mk.n) {
                paint.strokeWidth = (1.9f + mk.ps[i].coerceIn(0f, 1f) * 3.3f) * density
                c.drawLine(mk.xs[i - 1], mk.ys[i - 1], mk.xs[i], mk.ys[i], paint)
            }
        }
        val now = android.os.SystemClock.uptimeMillis()
        var animating = false
        if (lasso.size >= 4) {
            val fade = if (lassoGone == 0L) 1f else (1f - (now - lassoGone) / 1200f)
            if (fade <= 0f) lasso.clear() else {
                dash.color = Ui.Red.toArgb(); dash.alpha = (255 * fade).toInt()
                path.rewind(); path.moveTo(lasso[0], lasso[1]); var i = 2; while (i + 1 < lasso.size) { path.lineTo(lasso[i], lasso[i + 1]); i += 2 }
                if (lassoGone != 0L) path.close()
                c.drawPath(path, dash)
                if (lassoGone != 0L) animating = true
            }
        }
        if (laser.isNotEmpty()) {
            laser.removeAll { now - it[2] > 900f }
            val colour = Laser.own.colour
            paint.style = Paint.Style.STROKE; paint.strokeWidth = 5f * density * Laser.own.size
            for (i in 1 until laser.size) {
                paint.color = colour; paint.alpha = (255 * (1f - (now - laser[i][2]) / 900f)).toInt().coerceIn(0, 255)
                c.drawLine(laser[i - 1][0], laser[i - 1][1], laser[i][0], laser[i][1], paint)
            }
            animating = animating || laser.isNotEmpty()
        }
        eraserAt?.let { e ->
            paint.style = Paint.Style.STROKE; paint.strokeWidth = 2f * density; paint.color = Ui.Red.toArgb()
            c.drawCircle(e[0], e[1], 23f * density, paint)
        }
        if (hoverX >= 0f && Settings.hoverCursor) {
            paint.style = Paint.Style.STROKE; paint.strokeWidth = 1.5f * density; paint.color = Ui.Red.toArgb(); paint.alpha = 200
            c.drawCircle(hoverX, hoverY, 6f * density, paint)
        }
        if (animating) postInvalidateOnAnimation()
    }
}
