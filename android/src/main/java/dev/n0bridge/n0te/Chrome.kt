package dev.n0bridge.n0te

import androidx.compose.ui.graphics.graphicsLayer
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import java.io.File

/**
 * 1.0: a design's shapes and backdrops (core `look` and `chrome`, the same as the laptop's
 * looks.rs): corners (round, square, cut, hand), lines (solid, double, dashed, hand), shadows
 * (soft, hard), see-through surfaces and what lies behind the library and the settings.
 */
object Chrome {
    private val l get() = Ui.look

    /** A stable seed for an element's name: the same name is drawn the same way every time. */
    fun seed(name: String): UInt = runCatching { uniffi.n0te_ffi.lookSeed(name) }.getOrDefault(0u)

    /** The shape of a box of [radius] dp in the design. */
    fun shape(radius: Float, seed: UInt = 0u, inset: Float = 0f): Shape = when (l.corner) {
        "cut", "hand" -> LookShape(radius, l.corner, l.line == "hand", seed, inset)
        else -> if (l.line == "hand") LookShape(radius, l.corner, true, seed, inset) else RoundedCornerShape(maxOf(0f, radius - inset).dp)
    }

    /** See-through surfaces (the glass design). */
    fun glass(c: Color): Color = if (l.glass > 0f) c.copy(alpha = c.alpha * (1f - l.glass)) else c

    /** A surface colour that stays readable over a backdrop. */
    val borderWidth: Dp get() = l.border.dp

    /** The design's line around a box of [radius] dp, in [color] (nothing when transparent or 0). */
    fun DrawScope.frameLine(color: Color, radius: Float, seed: UInt, width: Float = l.border) {
        if (color.alpha <= 0f || width <= 0f) return
        val w = width.dp.toPx()
        fun outline(inset: Float): Outline {
            val s = shape(radius, seed, inset)
            val off = inset.dp.toPx()
            val inner = Size(maxOf(0f, size.width - 2 * off), maxOf(0f, size.height - 2 * off))
            return if (s is LookShape) s.createOutline(size, layoutDirection, this) else s.createOutline(inner, layoutDirection, this)
        }
        fun stroke(inset: Float, st: Stroke) {
            val s = shape(radius, seed, inset)
            if (s is LookShape) drawOutline(outline(inset), color, style = st)
            else translate(inset.dp.toPx(), inset.dp.toPx()) { drawOutline(outline(inset), color, style = st) }
        }
        when (l.line) {
            "double" -> {
                val dw = maxOf(1f, width)
                stroke(dw / 2f, Stroke(dw.dp.toPx()))
                stroke(dw * 1.5f + 2f + maxOf(1f, dw), Stroke(dw.dp.toPx()))
            }
            "dashed" -> {
                val b = maxOf(1f, width)
                stroke(width / 2f, Stroke(w, pathEffect = PathEffect.dashPathEffect(floatArrayOf((3f * b + 3f).dp.toPx(), (2f * b + 2f).dp.toPx()))))
            }
            else -> stroke(width / 2f, Stroke(w))
        }
    }
}

/** A cut or hand-drawn outline (the core's polygon), [inset] dp from the edge. */
class LookShape(val radius: Float, val corner: String, val hand: Boolean, val seed: UInt, val inset: Float = 0f) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val d = density.density
        val pts = runCatching { uniffi.n0te_ffi.lookOutline(size.width / d, size.height / d, inset, radius, corner, hand, seed) }.getOrDefault(emptyList())
        if (pts.size < 6) return Outline.Rectangle(androidx.compose.ui.geometry.Rect(Offset.Zero, size))
        val path = Path()
        path.moveTo(pts[0] * d, pts[1] * d)
        var i = 2
        while (i + 1 < pts.size) { path.lineTo(pts[i] * d, pts[i + 1] * d); i += 2 }
        path.close()
        return Outline.Generic(path)
    }
    override fun equals(other: Any?) = other is LookShape && other.radius == radius && other.corner == corner && other.hand == hand && other.seed == seed && other.inset == inset
    override fun hashCode() = (radius.hashCode() * 31 + seed.hashCode()) * 31 + corner.hashCode() + inset.hashCode()
}

/**
 * A box in the design: its shadow (the design's hard one, else [elevation] softly), [fill], and
 * the design's line in [line]. [seed] keeps a hand-drawn box the same every time.
 */
fun Modifier.lookBox(fill: Color, line: Color, radius: Float, seed: UInt = 0u, elevation: Dp = 0.dp, width: Float? = null): Modifier {
    val l = Ui.look
    val shape = Chrome.shape(radius, seed)
    var m = this
    if (l.shadow == "hard") {
        // (Only what is filled casts one: it would show black through an outlined button.)
        if (fill.alpha > 0.5f) m = m.drawBehind {
            translate(l.shadowDx.dp.toPx(), l.shadowDy.dp.toPx()) { drawOutline(shape.createOutline(size, layoutDirection, this), Color(l.shadowColor)) }
        }
    } else if (elevation.value > 0f && l.glass == 0f) {
        // (Behind something see-through its shadow would show as a grey rim inside.)
        m = m.shadow(elevation, shape)
    }
    m = m.clip(shape)
    if (fill.alpha > 0f) m = m.background(Chrome.glass(fill))
    val w = width ?: l.border
    if (line.alpha > 0f && w > 0f) m = m.drawWithContent {
        drawContent()
        with(Chrome) { frameLine(line, radius, seed, w) }
    }
    return m
}

// --- backdrops ----------------------------------------------------------------------------------

/** Whether the design has something behind the library and the settings. */
val hasBackdrop: Boolean get() = Ui.look.backdrop.isNotEmpty() && Ui.look.backdrop != "plain"

/** The ground of a screen: see-through over a backdrop (which [Backdrop] draws), else the design's background. */
fun Modifier.ground(): Modifier = if (hasBackdrop) this else background(Ui.Black)

/** The person's own picture behind the design in use (bumped when it changes). */
object BackdropPicture {
    val version = mutableIntStateOf(0)
    fun file(design: String): File = File(Themes.folder, "$design.backdrop.jpg")
}

/** The design's backdrop, filling [modifier] (nothing for designs without one). */
@Composable
fun Backdrop(modifier: Modifier = Modifier.fillMaxSize()) {
    val l = Ui.look
    if (!hasBackdrop) return
    val theme = Ui.theme
    val v = BackdropPicture.version.intValue
    val picture = remember(theme.id, v, l.backdrop) {
        if (l.backdrop != "picture") null else BackdropPicture.file(theme.id).takeIf { it.isFile }?.let { f ->
            val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(f.path, opts)
            var sample = 1
            while (maxOf(opts.outWidth, opts.outHeight) / sample > 2560) sample *= 2
            BitmapFactory.decodeFile(f.path, BitmapFactory.Options().apply { inSampleSize = sample })?.asImageBitmap()
        }
    }
    Box(modifier.background(Ui.Black)) {
        if (picture != null) Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Canvas(Modifier.fillMaxSize()) { drawBackdrop(theme, l) }
    }
}

private var cached: Pair<String, List<uniffi.n0te_ffi.FfiPrim>>? = null

fun DrawScope.drawBackdrop(theme: Theme, l: Look) {
    val w = size.width / density
    val h = size.height / density
    val key = "${theme.id}/$w/$h/${l.backdrop}/${l.backdropStep}"
    val prims = cached?.takeIf { it.first == key }?.second ?: runCatching {
        uniffi.n0te_ffi.lookBackdrop(l.backdrop, l.backdropColors.map { it.toUInt() and 0xFFFFFFu }, l.backdropStep,
            theme.bg.toUInt() and 0xFFFFFFu, theme.accent.toUInt() and 0xFFFFFFu, theme.fg.toUInt() and 0xFFFFFFu, w, h)
    }.getOrDefault(emptyList()).also { cached = key to it }
    fun col(c: UInt, a: Float) = Color(0xFF000000L or c.toLong()).copy(alpha = a.coerceIn(0f, 1f))
    for (p in prims) {
        when (p.kind) {
            "gradient" -> if (p.colors.size >= 2) drawRect(Brush.verticalGradient(p.colors.map { col(it, 1f) }))
            else if (p.colors.size == 1) drawRect(col(p.colors[0], 1f))
            "line" -> drawLine(col(p.colors[0], p.alpha), Offset(p.v[0] * density, p.v[1] * density), Offset(p.v[2] * density, p.v[3] * density), p.v[4] * density)
            "dot" -> drawCircle(col(p.colors[0], p.alpha), p.v[2] * density, Offset(p.v[0] * density, p.v[1] * density))
            "blot" -> {
                val c = Offset(p.v[0] * density, p.v[1] * density)
                val r = p.v[2] * density
                if (r > 0f) drawCircle(Brush.radialGradient(listOf(col(p.colors[0], p.alpha), col(p.colors[0], 0f)), c, r), r, c)
            }
        }
    }
}

/**
 * The design's "Bewegung" for the app's own movements (not the page): still moves nothing, calm
 * is shorter, playful longer and swings a little past its end on the way in. The system's
 * "remove animations" wins as ever (Compose's duration scale).
 */
object Move {
    private val factor: Float get() = when (Ui.look.motion) { "still" -> 0f; "calm" -> 0.75f; "playful" -> 1.3f; else -> 1f }

    fun <T> spec(ms: Int, delay: Int = 0, easing: androidx.compose.animation.core.Easing = androidx.compose.animation.core.FastOutSlowInEasing, enter: Boolean = false): androidx.compose.animation.core.FiniteAnimationSpec<T> =
        if (factor == 0f) androidx.compose.animation.core.snap()
        else androidx.compose.animation.core.tween((ms * factor).toInt(), (delay * factor).toInt(),
            if (enter && Ui.look.motion == "playful") androidx.compose.animation.core.CubicBezierEasing(0.34f, 1.45f, 0.64f, 1f) else easing)

    /** A small menu appears: n0te's own way is at once; calm fades it in, playful pops it. */
    @Composable
    fun appear(): Modifier {
        val motion = Ui.look.motion
        if (motion != "calm" && motion != "playful") return Modifier
        val a = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
        androidx.compose.runtime.LaunchedEffect(Unit) { a.animateTo(1f, spec(180, enter = true)) }
        return Modifier.graphicsLayer {
            alpha = a.value.coerceIn(0f, 1f)
            if (motion == "playful") { val s = 0.9f + 0.1f * a.value; scaleX = s; scaleY = s }
        }
    }
}
