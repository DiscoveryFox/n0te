package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.view.MotionEvent
import android.view.View
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FriendPart
import uniffi.n0te_ffi.strokeLayers
import uniffi.n0te_ffi.strokeOutline

/** A stroke ready to draw: its outline, a pencil's layers, its colour. */
private class InkPath(val outer: Path, val layers: List<Path>, val colour: Int) {
    companion object {
        fun of(colour: Int, width: Float, thinning: Float, kind: Int, samples: ByteArray): InkPath {
            val b = FfiBrush(width.coerceIn(0.05f, 200f), thinning.coerceIn(0f, 1f), colour.toUInt(), kind.toUByte())
            return InkPath(InkStroke.pathOf(floatsOf(strokeOutline(b, samples))), if (kind == NotebookView.KIND_PENCIL) strokeLayers(b, samples).map { InkStroke.pathOf(floatsOf(it)) } else emptyList(), colour)
        }
    }
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colour }
    fun draw(c: Canvas, k: Float) { if (layers.isEmpty()) c.drawPath(outer, paint) else Pencil.draw(c, Pencil.paints(Pencil.texelFor(k)), outer, layers, colour) }
}

/** Handwriting from a conversation or on a note, drawn as wide as there is room (at most as large as written). */
@Composable
fun InkView(part: FriendPart.Ink, maxHeight: Dp, modifier: Modifier = Modifier) {
    if (!FriendsLogic.drawable(part)) return Plain("Diese Handschrift lässt sich nicht zeigen.", modifier, muted = true)
    val paths by produceState<List<InkPath>?>(null, part) {
        value = withContext(Dispatchers.Default) { part.strokes.mapNotNull { s -> runCatching { InkPath.of(s.colour.toInt(), s.width, s.thinning, s.kind.toInt(), s.samples) }.getOrNull() } }
    }
    androidx.compose.foundation.layout.BoxWithConstraints(modifier) {
        val k = minOf(1.15f, maxWidth.value / part.w, maxHeight.value / part.h)
        androidx.compose.foundation.Canvas(Modifier.size((part.w * k).dp, (part.h * k).dp)) {
            val list = paths ?: return@Canvas
            val px = k * density
            drawIntoCanvas { val c = it.nativeCanvas; c.save(); c.scale(px, px); list.forEach { p -> p.draw(c, px) }; c.restore() }
        }
    }
}

/**
 * The white sheet to write a message on, with the pen in use (its kind, width and the fountain
 * pen's options). The pen writes; without one a finger does (once a pen was here, fingers rest
 * on it without a trace). The eraser end takes strokes away.
 */
class InkPad(ctx: Context) : View(ctx) {
    val strokes = ArrayList<FriendsLogic.PadStroke>()
    private val drawn = ArrayList<InkPath>()
    var colour = 0xFF111111.toInt()
    /** Something was written, taken back or erased. */
    var changed: () -> Unit = {}
    private val d = resources.displayMetrics.density
    private var buf = FloatArray(4096)
    private var n = 0
    private var id = -1
    private var t0 = 0L
    private var pen = false
    private var penSeen = false
    private var erasing = false
    private var live: InkPath? = null

    init { setBackgroundColor(android.graphics.Color.WHITE); contentDescription = "Von Hand schreiben" }

    private fun brush() = Tools.pen.let { t -> Triple(Tools.penSet.widthNow() * t.widthMul * 1.15f, if (t == PenType.FOUNTAIN) Fountain.thinning() else t.thinning, t) }
    private fun argb() = (colour and 0xFFFFFF) or (brush().third.inkAlpha() shl 24)

    fun undo() { if (strokes.isEmpty()) return; strokes.removeAt(strokes.size - 1); drawn.removeAt(drawn.size - 1); invalidate(); changed() }
    fun clear() { strokes.clear(); drawn.clear(); live = null; invalidate(); changed() }

    override fun onDraw(c: Canvas) {
        c.save(); c.scale(d, d)
        drawn.forEach { it.draw(c, d) }
        live?.draw(c, d)
        c.restore()
    }

    private fun add(x: Float, y: Float, p: Float, t: Long) {
        if (n * 4 + 4 > buf.size) buf = buf.copyOf(buf.size * 2)
        buf[n * 4] = x / d; buf[n * 4 + 1] = y / d; buf[n * 4 + 2] = if (pen) p.coerceIn(0.02f, 1f) else 0.5f; buf[n * 4 + 3] = (t - t0).toFloat(); n++
    }

    private fun erase(x: Float, y: Float) {
        val r = 9f
        var gone = false
        for (i in strokes.indices.reversed()) {
            val s = strokes[i].samples
            if ((0 until s.size / 4).any { k -> val dx = s[k * 4] - x / d; val dy = s[k * 4 + 1] - y / d; dx * dx + dy * dy < r * r }) { strokes.removeAt(i); drawn.removeAt(i); gone = true }
        }
        if (gone) { invalidate(); changed() }
    }

    private fun shaped(): FloatArray = buf.copyOf(n * 4).also { if (Tools.pen == PenType.FOUNTAIN) Fountain.apply(it, n) }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                val type = e.getToolType(i)
                val stylus = type == MotionEvent.TOOL_TYPE_STYLUS || type == MotionEvent.TOOL_TYPE_ERASER
                // A resting hand: nothing once the pen was here; the pen takes over from a finger.
                if (!stylus && (penSeen || id >= 0)) return true
                if (stylus) penSeen = true
                id = e.getPointerId(i); pen = stylus; n = 0; t0 = e.eventTime
                erasing = type == MotionEvent.TOOL_TYPE_ERASER || (stylus && e.buttonState and MotionEvent.BUTTON_STYLUS_PRIMARY != 0)
                parent?.requestDisallowInterceptTouchEvent(true)
                requestUnbufferedDispatch(e)
                if (erasing) erase(e.getX(i), e.getY(i)) else add(e.getX(i), e.getY(i), e.getPressure(i), e.eventTime)
            }
            MotionEvent.ACTION_MOVE -> {
                val i = e.findPointerIndex(id)
                if (i < 0) return true
                for (h in 0 until e.historySize) if (erasing) erase(e.getHistoricalX(i, h), e.getHistoricalY(i, h)) else add(e.getHistoricalX(i, h), e.getHistoricalY(i, h), e.getHistoricalPressure(i, h), e.getHistoricalEventTime(h))
                if (erasing) erase(e.getX(i), e.getY(i)) else {
                    add(e.getX(i), e.getY(i), e.getPressure(i), e.eventTime)
                    val (w, th, t) = brush()
                    live = InkPath.of(argb(), w, th, t.kind.toInt(), bytesOf(shaped()))
                    invalidate()
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                if (e.getPointerId(e.actionIndex) != id) return true
                id = -1
                live = null
                if (!erasing && n > 0) {
                    // (A dot: two points, else it has no outline.)
                    if (n == 1) { buf[4] = buf[0] + 0.1f; buf[5] = buf[1]; buf[6] = buf[2]; buf[7] = 8f; n = 2 }
                    val (w, th, t) = brush()
                    val s = shaped()
                    strokes += FriendsLogic.PadStroke(argb(), w, th, t.kind.toInt(), s)
                    drawn += InkPath.of(argb(), w, th, t.kind.toInt(), bytesOf(s))
                    changed()
                }
                invalidate()
            }
            MotionEvent.ACTION_CANCEL -> { id = -1; live = null; invalidate() }
        }
        return true
    }
}

/** The sheet with its colours and buttons; [pad] is the caller's (it sends what is written). */
@Composable
fun InkSheet(pad: InkPad, close: () -> Unit, wrote: () -> Unit) {
    var tick by remember { mutableIntStateOf(0) }
    var colour by remember { mutableIntStateOf(pad.colour) }
    var tall by remember { mutableStateOf(false) }
    pad.changed = { tick++; wrote() }
    @Suppress("UNUSED_VARIABLE") val t = tick
    val shape = Rows.shape(minOf(Ui.theme.style.card, 16f))
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Ui.inks.take(4).forEach { c ->
                val on = (c and 0xFFFFFF) == (colour and 0xFFFFFF)
                Box(Modifier.size(36.dp).clip(CircleShape).clickable(onClickLabel = "Farbe") { colour = c; pad.colour = c }.then(if (on) Modifier.border(2.dp, Ui.Chalk, CircleShape) else Modifier).padding(7.dp)
                    .clip(CircleShape).background(Color(c)).border(1.dp, Ui.Muted.copy(alpha = 0.6f), CircleShape))
            }
            Spacer(Modifier.weight(1f))
            RoundBtn(Glyph.UNDO, "Rückgängig", enabled = pad.strokes.isNotEmpty(), size = 38.dp) { pad.undo() }
            RoundBtn(Glyph.TRASH, "Leeren", enabled = pad.strokes.isNotEmpty(), size = 38.dp) { pad.clear() }
            RoundBtn(if (tall) Glyph.RESTORE else Glyph.MAXIMIZE, if (tall) "Kleiner" else "Größer", size = 38.dp) { tall = !tall }
            RoundBtn(Glyph.CLOSE, "Schließen", size = 38.dp, onClick = close)
        }
        AndroidView({ pad.also { (it.parent as? android.view.ViewGroup)?.removeView(it) } }, Modifier.fillMaxWidth().height(if (tall) 380.dp else 190.dp).clip(shape).border(1.dp, Ui.Border, shape))
    }
}

/** A field for several lines, in the design's shape; it grows up to [maxLines]. */
@Composable
fun LinesField(value: String, hint: String, modifier: Modifier = Modifier, minLines: Int = 1, maxLines: Int = 6, onEnter: (() -> Unit)? = null, onChange: (String) -> Unit) {
    val shape = Rows.shape(minOf(Ui.theme.style.button, 20f))
    Box(modifier.fillMaxWidth().clip(shape).background(Rows.ground).then(if (Ui.theme.style.fill == Fill.TONAL) Modifier else Modifier.border(1.dp, Ui.Border, shape)).heightIn(min = 42.dp).padding(horizontal = 14.dp, vertical = 10.dp), contentAlignment = Alignment.CenterStart) {
        if (value.isEmpty()) Text(hint, color = Ui.Muted, fontSize = 15.sp, maxLines = 1)
        BasicTextField(value, onChange, singleLine = onEnter != null, minLines = if (onEnter != null) 1 else minLines, maxLines = if (onEnter != null) 1 else maxLines,
            // With [onEnter] it is one line, and the key takes what is written.
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = onEnter?.let { e -> { e() } }), textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp, fontFamily = Type.of(Ui.look.fontBody)), cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth(),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(capitalization = androidx.compose.ui.text.input.KeyboardCapitalization.Sentences, imeAction = if (onEnter != null) androidx.compose.ui.text.input.ImeAction.Done else androidx.compose.ui.text.input.ImeAction.Default))
    }
}
