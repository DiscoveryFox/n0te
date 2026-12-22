package dev.n0bridge.n0te

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiBarDef
import uniffi.n0te_ffi.FfiButton
import uniffi.n0te_ffi.FfiInner
import uniffi.n0te_ffi.FfiPen

/**
 * The notebook's bars (1.0, pkg L) as core `bars.rs` has them: what the app asks about them. The
 * bar itself is drawn in NotebookActivity (Toolbar), built in BarEditor.kt, painted by BarSkin.kt.
 */
object Bars {
    /** Whether ink [c] is about as light as the bar it lies on (black on a dark one, white on a light one): it gets an edge. */
    fun lost(c: Int): Boolean = kotlin.math.abs(Color(c or 0xFF000000.toInt()).luminance() - Ui.Surface.luminance()) < 0.03f

    val INSTRUMENTS = listOf("ruler", "set_square", "protractor", "compass")

    /** The kinds of buttons this app has. */
    val has: List<String> by lazy { uniffi.n0te_ffi.barsHas() }
    /** The outline's part (a guest who may only read sees these and a note). */
    val nav = listOf("back", "outline", "title", "settings", "split", "present")
    /** Kinds that aren't a round button (no size, no name under them). */
    val groups = setOf("divider", "space", "title", "colors", "widths", "favourites")

    fun glyph(name: String): Glyph = runCatching { Glyph.valueOf(name) }.getOrDefault(Glyph.TOOLBAR)

    fun scale(size: String): Float = when (size) { "s" -> 0.84f; "l" -> 1.21f; else -> 1f }

    /** Where bar [d] sits: left and right swapped for left-handed people. */
    fun place(d: FfiBarDef, left: Boolean): String = when {
        left && d.place == "left" -> "right"
        left && d.place == "right" -> "left"
        else -> d.place
    }

    /** Whether a row too wide flows onto another (else it slides, as it always did here). */
    fun flows(d: FfiBarDef) = d.fit == "wrap"

    /** Button [id] of [d], in a Fach too (as a button). */
    fun find(d: FfiBarDef, id: String): FfiButton? =
        d.buttons.firstOrNull { it.id == id } ?: d.buttons.firstNotNullOfOrNull { f -> f.inner.firstOrNull { it.id == id }?.let(::button) }

    /** A button behind a Fach as a button of its own. */
    fun button(i: FfiInner) = FfiButton(i.id, i.kind, false, "m", false, "", i.name, i.glyph, i.pen, i.arg, i.tap, i.again, i.double, i.hold, i.pull, emptyList(), emptyList(), "")

    /** A plain button of [kind] (a step of an Ablauf uses it). */
    fun plain(kind: String): FfiButton {
        val k = uniffi.n0te_ffi.barsKind(kind, false)
        return FfiButton(kind, kind, false, "m", false, "", k?.name ?: kind, k?.glyph ?: "TOOLBAR", null, "", "use", "use", "none", "none", "none", emptyList(), emptyList(), "")
    }

    /** Whether [d] has a button of [kind], in a Fach too. */
    fun holds(d: FfiBarDef, kind: String) = d.buttons.any { b -> b.kind == kind || b.inner.any { it.kind == kind } }

    fun penType(p: FfiPen): PenType = runCatching { PenType.valueOf(p.kind) }.getOrDefault(PenType.BALLPOINT)

    /** A pen of a button as the tools know one. */
    fun favourite(p: FfiPen) = Tools.Favourite(p.kind == "MARKER", penType(p), p.color.toInt() or 0xFF000000.toInt(), p.width, p.dash.toInt())

    /** Whether the tool in use ([now]) writes as [p] does (a marker has no kind or line). */
    fun writesAs(p: FfiPen, now: Tools.Favourite?): Boolean {
        val f = favourite(p)
        if (now == null || !now.isPen || now.marker != f.marker) return false
        return (now.color and 0xFFFFFF) == (f.color and 0xFFFFFF) && kotlin.math.abs(now.width - f.width) < 0.05f && (f.marker || (now.pen == f.pen && now.dash == f.dash))
    }

    /**
     * Which touch a tap is: the second of two quick ones where the button has something for it
     * ("double"), one on a tool in use ("again"), else "tap".
     */
    fun event(b: FfiButton, on: Boolean, last: Pair<String, Long>?, now: Long): String = when {
        last != null && last.first == b.id && now - last.second < DOUBLE_MS && b.double != "none" -> "double"
        on -> "again"
        else -> "tap"
    }

    fun action(b: FfiButton, event: String) = when (event) { "again" -> b.again; "double" -> b.double; "hold" -> b.hold; "pull" -> b.pull; else -> b.tap }

    /** "Dicker oder dünner": the width [from] after a pull of [dx] dp sideways. */
    fun pulled(from: Float, dx: Float) = (from * kotlin.math.exp(dx / 140f)).coerceIn(0.4f, 24f)

    private const val DOUBLE_MS = 350L
}

/** The timer a button or an Ablauf starts: one in the app; it rings once and stays at 0:00 until it is tapped. */
object BarTimer {
    var end by mutableLongStateOf(0L)
        private set
    var minutes = 0
        private set
    var rang by mutableStateOf(false)
        private set
    /** Counts the seconds: what shows the time follows it. */
    private var beat by mutableLongStateOf(0L)
    /** Who says that it rang (the notebook in front; null: a notification). */
    var say: ((String) -> Unit)? = null
    private var app: Context? = null

    val runs get() = end != 0L
    /** Seconds left (rounded up: one just started says 25:00). */
    val left: Long get() { beat; return ((end - System.currentTimeMillis()).coerceAtLeast(0) + 999) / 1000 }
    val text: String get() = uniffi.n0te_ffi.barsTimerText(left.toULong())

    fun start(ctx: Context, m: Int) {
        app = ctx.applicationContext
        minutes = m; rang = false
        end = System.currentTimeMillis() + m * 60_000L
        N0te.main.removeCallbacks(tick); N0te.main.post(tick)
    }

    fun more(m: Int) {
        if (!runs) return
        end = maxOf(end, System.currentTimeMillis()) + m * 60_000L
        rang = false
        N0te.main.removeCallbacks(tick); N0te.main.post(tick)
    }

    fun stop() { end = 0L; rang = false; N0te.main.removeCallbacks(tick) }

    private val tick = object : Runnable {
        override fun run() {
            if (!runs) return
            beat++
            if (left > 0) { N0te.main.postDelayed(this, 1000 - (System.currentTimeMillis() % 1000) + 5); return }
            if (rang) return
            rang = true
            val words = "Timer: $minutes Minuten sind um"
            say?.invoke(words) ?: app?.let { notify(it, words) }
        }
    }

    private fun notify(ctx: Context, words: String) {
        val nm = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel("timer") == null) nm.createNotificationChannel(NotificationChannel("timer", "Timer", NotificationManager.IMPORTANCE_HIGH))
        runCatching {
            nm.notify(7790, android.app.Notification.Builder(ctx, "timer").setSmallIcon(android.R.drawable.ic_lock_idle_alarm).setContentTitle(words).setAutoCancel(true).build())
        }
    }
}

/** A pen as the short line it draws (core pens::favourite_line): its colour, about its width, its kind, its line. */
@Composable
fun PenMark(p: FfiPen, size: Dp) {
    val look = remember(p) { runCatching { uniffi.n0te_ffi.favouriteLine(p.kind == "MARKER", p.kind, p.width, p.dash) }.getOrNull() }
    Canvas(Modifier.size(size)) {
        val k = this.size.width / 24f
        val c = Color(p.color.toInt() or 0xFF000000.toInt()).copy(alpha = look?.alpha ?: 1f)
        val seg = look?.segments ?: listOf(4f, 12f, 20f, 12f, 3f)
        // An ink that would vanish on the bar (black on a dark one, white on a light one) gets an edge.
        if (Bars.lost(c.toArgb())) for (j in 0 until seg.size / 5)
            drawLine(Ui.Chalk.copy(alpha = 0.7f), Offset(seg[j * 5] * k, seg[j * 5 + 1] * k), Offset(seg[j * 5 + 2] * k, seg[j * 5 + 3] * k), strokeWidth = seg[j * 5 + 4] * k + 2.2.dp.toPx(), cap = StrokeCap.Round)
        for (j in 0 until seg.size / 5) drawLine(c, Offset(seg[j * 5] * k, seg[j * 5 + 1] * k), Offset(seg[j * 5 + 2] * k, seg[j * 5 + 3] * k),
            strokeWidth = (seg[j * 5 + 4] * k).coerceAtLeast(1f), cap = if (p.kind == "MARKER") StrokeCap.Butt else StrokeCap.Round)
    }
}

/** A button's icon as the bar, a Fach and the editor draw it: its pen's line, what is in a Fach, the timer's time. */
@Composable
fun BarIcon(b: FfiButton, tint: Color, size: Dp) {
    val pen = b.pen
    when {
        pen != null -> PenMark(pen, size * 26f / 22f)
        b.kind == "fach" -> {
            val four = b.inner.filter { it.kind in Bars.has }.take(4)
            if (four.isEmpty()) GlyphIcon(Glyph.GRID, tint, size)
            else Column(verticalArrangement = Arrangement.spacedBy(size * 0.14f)) {
                four.chunked(2).forEach { pair ->
                    Row(horizontalArrangement = Arrangement.spacedBy(size * 0.14f)) { pair.forEach { BarIcon(Bars.button(it), tint, size * 0.6f) } }
                }
            }
        }
        b.kind == "timer" && BarTimer.runs -> Text(BarTimer.text, color = if (tint == Ui.Black) tint else Ui.Red, fontSize = (size.value * 0.55f).sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
        b.kind == "title" -> Text("Aa", color = tint, fontSize = (size.value * 0.7f).sp, fontWeight = FontWeight.Bold, maxLines = 1)
        else -> Box(Modifier.size(size), contentAlignment = Alignment.Center) { GlyphIcon(Bars.glyph(b.glyph), tint, size) }
    }
}
