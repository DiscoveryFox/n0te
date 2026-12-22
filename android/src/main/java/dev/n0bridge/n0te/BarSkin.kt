package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * How the notebook's bar looks: its frame, its buttons' size and faces, the lines between them.
 * The one place where a design draws the bar its own way (core `look::BarForm`): a floating pill,
 * a box with the design's edges, a stitched leather pencil case with the pens standing in it, a
 * newspaper's section line with words between rules, blots of paint. The bar (NotebookActivity's
 * Toolbar) and its editor (BarEditor.kt) take everything from [barSkin]. The desktop's twin is
 * crates/desktop/src/bar_skin.rs.
 */
class BarSkin(
    val form: String,
    val labels: String,
    /** The frame's corner (dp; the design's own when smaller). */
    val radius: Float = 24f,
    /** A button of size M. */
    val tool: Dp = 38.dp,
    /** Between two buttons. */
    val gap: Dp = when (form) { "box" -> 3.dp; "pencil_case" -> 4.dp; "paper" -> 8.dp; "blots" -> 9.dp; else -> 2.dp },
    /** Inside the frame, along the bar and across it. */
    val padAlong: Dp = when (form) { "pencil_case" -> 14.dp; "paper" -> 10.dp; "blots" -> 6.dp; else -> 8.dp },
    val padAcross: Dp = when (form) { "pencil_case" -> 9.dp; "paper" -> 7.dp; "blots" -> 4.dp; else -> 6.dp },
) {
    /** The pencil case's leather: the design's text colour warmed with its accent. */
    private val leather: Color get() = lerp(Ui.Chalk, Ui.Red, 0.18f)

    val pencils: Boolean get() = form == "pencil_case"

    /** Whether every button also says its name under the icon. */
    val names: Boolean get() = labels == "both"

    /** The frame around a row of the bar ([floating]: it lies over the page, small; [upright]: a column). */
    fun frame(m: Modifier, floating: Boolean, upright: Boolean = false): Modifier = when (form) {
        // The design's own box: its corners, its line, its hard shadow.
        "box" -> m.lookBox(Ui.Bar, Ui.Border, minOf(Ui.theme.style.panel, 4f), 23u, if (floating) 8.dp else 0.dp, maxOf(Ui.look.border, 1f))
        "pencil_case" -> {
            val stitch = Ui.Surface.copy(alpha = 0.6f)
            m.shadow(4.dp, RoundedCornerShape(16.dp)).clip(RoundedCornerShape(16.dp)).background(leather).drawWithContent {
                drawContent()
                val inset = 4.5.dp.toPx()
                drawRoundRect(stitch, Offset(inset, inset), Size(maxOf(0f, size.width - 2 * inset), maxOf(0f, size.height - 2 * inset)), CornerRadius(11.dp.toPx()),
                    style = Stroke(1.2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 4.dp.toPx()))))
            }
        }
        "paper" -> {
            val rule = Ui.Chalk
            m.background(Ui.Black).drawWithContent {
                drawContent()
                val w = 1.dp.toPx()
                // (A heavy and a fine rule above, one below: a newspaper's head.)
                for (at in listOf(0.5f, 3.5f, -0.5f)) {
                    val p = if (at >= 0f) at.dp.toPx() else (if (upright) size.width else size.height) + at.dp.toPx()
                    if (upright) drawLine(rule, Offset(p, 0f), Offset(p, size.height), w) else drawLine(rule, Offset(0f, p), Offset(size.width, p), w)
                }
            }
        }
        // (Blots lie on the page themselves; lying over it, on a wash that keeps the colours and
        // widths readable.)
        "blots" -> if (floating) m.clip(RoundedCornerShape(radius.dp)).background(Ui.Surface.copy(alpha = 0.92f)) else m
        else -> m.bar(radius)
    }

    /** An icon's colour. */
    fun tint(picked: Boolean, enabled: Boolean): Color {
        val (on, off) = when (form) {
            "box" -> Ui.OnAccent to Ui.Chalk
            "pencil_case" -> leather to Ui.Surface
            // (White on every paint.)
            "blots" -> Color.White to Color.White
            else -> Ui.Black to Ui.Chalk
        }
        return when {
            picked -> on
            enabled -> off
            form == "blots" -> off.copy(alpha = 0.45f)
            form == "pencil_case" -> off.copy(alpha = 0.4f)
            else -> Ui.Muted.copy(alpha = 0.5f)
        }
    }

    /** Behind a button. */
    fun face(picked: Boolean): Color = if (!picked) Color.Transparent else when (form) {
        "box" -> Ui.Red
        "pencil_case" -> Ui.Surface
        // (The blot says it: [Art] paints the picked one bigger.)
        "blots" -> Color.Transparent
        else -> Ui.Chalk
    }

    /** The shape of a button's face, [s] wide; [fach]: a Fach's rounded square. */
    fun faceShape(s: Dp, fach: Boolean): Shape = when {
        fach -> RoundedCornerShape(s * 0.33f)
        form == "box" -> RoundedCornerShape(minOf(Ui.theme.style.button, 8f).dp)
        form == "pencil_case" -> RoundedCornerShape(9.dp)
        form == "paper" -> RoundedCornerShape(0.dp)
        else -> CircleShape
    }

    /** An icon that lies on the bar itself, not on a button's face or paint. */
    val bare: Color get() = if (form == "blots") Ui.Chalk else tint(false, true)

    /** Words beside the buttons (a label under one). */
    val muted: Color get() = if (pencils) Ui.Surface.copy(alpha = 0.85f) else Ui.Muted

    /**
     * The word a button shows instead of its icon (a newspaper's section line): for the tools,
     * lying bars only; [own]: the name the person gave the button, or the kind's.
     */
    fun word(kind: String, own: String, upright: Boolean): String? =
        if (labels != "words" || upright || kind !in WORDY) null else Ui.look.wordsDe[kind] ?: own

    /**
     * What the form draws around a button's [icon] in a [w] x [h] box: the blot of paint behind it
     * (the [index]th paint), or in a pencil case the pencil standing for a pen ([ink]), the picked
     * one further out ([turn]: degrees from pointing down to the way out of the bar).
     */
    @Composable
    fun Art(seed: String, index: Int, ink: Color?, picked: Boolean, w: Dp, h: Dp, turn: Float, icon: @Composable () -> Unit) {
        when {
            form == "blots" -> {
                val s = Chrome.seed(seed)
                val paint = Color(uniffi.n0te_ffi.lookBlotColour(Ui.Red.toArgb().toUInt() and 0xFFFFFFu, index.toUInt()).toInt() or 0xFF000000.toInt())
                val edge = Ui.Chalk
                Box(Modifier.size(w, h), contentAlignment = Alignment.Center) {
                    Canvas(Modifier.size(w, h)) {
                        val k = if (picked) 1f else 0.86f
                        fun blot(bw: Float, bh: Float, seed: UInt) = path(uniffi.n0te_ffi.lookBlot(bw, bh, seed))
                        translate(size.width * (1 - k) / 2, size.height * (1 - k) / 2) {
                            drawPath(blot(size.width * k, size.height * k, s), paint)
                            // (The paint pools lighter where the brush lifted.)
                            drawPath(blot(size.width * k * 0.5f, size.height * k * 0.4f, s xor 0x55u), Color.White.copy(alpha = 0.14f))
                        }
                        if (picked) drawPath(blot(size.width, size.height, s), edge, style = Stroke(1.5.dp.toPx()))
                    }
                    icon()
                }
            }
            pencils && ink != null -> {
                val wood = lerp(Ui.Surface, leather, 0.15f)
                val rim = Ui.Surface.copy(alpha = 0.55f)
                Canvas(Modifier.size(w, h)) {
                    rotate(turn) {
                        val pts = uniffi.n0te_ffi.lookPencil(size.width, if (picked) size.height else size.height * 0.82f)
                        if (pts.size == 20) {
                            val body = path(pts.subList(0, 8))
                            drawPath(body, ink)
                            // (An ink as dark as the leather keeps its edge.)
                            drawPath(body, rim, style = Stroke(1.dp.toPx()))
                            drawPath(path(pts.subList(8, 14)), wood)
                            drawPath(path(pts.subList(14, 20)), ink)
                        }
                    }
                }
            }
            else -> Box(Modifier.size(w, h), contentAlignment = Alignment.Center) { icon() }
        }
    }

    private fun path(pts: List<Float>) = Path().apply {
        var i = 0
        while (i + 1 < pts.size) { if (i == 0) moveTo(pts[0], pts[1]) else lineTo(pts[i], pts[i + 1]); i += 2 }
        close()
    }

    /**
     * Colours, widths, favourites, the title and the text tools: on the leather of a pencil case
     * they lie on a slip of paper, so they read as everywhere.
     */
    @Composable
    fun Tray(content: @Composable () -> Unit) {
        if (!pencils) content()
        else Box(Modifier.clip(RoundedCornerShape(9.dp)).background(Ui.Surface).padding(4.dp), contentAlignment = Alignment.Center) { content() }
    }

    /** The line between two groups. */
    @Composable
    fun Divider(upright: Boolean) {
        val c = when (form) { "pencil_case" -> Ui.Surface.copy(alpha = 0.35f); "paper" -> Ui.Chalk; "blots" -> Color.Transparent; else -> Ui.Border }
        if (upright) Box(Modifier.padding(vertical = 6.dp).width(22.dp).height(1.dp).background(c))
        else Box(Modifier.padding(horizontal = 6.dp).width(1.dp).height(22.dp).background(c))
    }

    /** The dots of the grip the bar is dragged by. */
    val grip: Color get() = if (pencils) Ui.Surface else Ui.Muted

    private companion object {
        val WORDY = setOf("pen", "marker", "tape", "eraser", "select", "text", "add", "laser", "present")
    }
}

/** The bar's look in the design in use. */
fun barSkin(): BarSkin = BarSkin(Ui.look.barForm, Ui.look.barLabels)
