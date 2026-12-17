package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiLaserLook
import uniffi.n0te_ffi.laserChoices
import uniffi.n0te_ffi.laserPreview

/**
 * The laser pointer's look: colour, size (times the standard) and trail ("dot", "short", "long",
 * "keep"), the same choices on every device (core laser). This tablet's look is in the settings
 * and goes out with the pointer (SyncHub.laser); others' looks arrive as LaserLook events and are
 * kept here by who points. A pointer whose app tells none (older than 0.48) is red (a guest's
 * colour) at the standard size with this tablet's trail, as before.
 */
object Laser {
    data class Look(val colour: Int, val size: Float, val trail: String)

    private val choices by lazy { laserChoices() }
    val colours: List<Int> get() = choices.colours.map { it.toInt() }
    val sizes: List<Float> get() = choices.sizes
    val trails: List<String> get() = choices.trails
    /** Red, the default. */
    val red: Int get() = choices.colour.toInt()

    fun sizeName(i: Int) = listOf("Klein", "Mittel", "Groß").getOrElse(i) { "Groß" }
    fun trailName(t: String) = when (t) { "dot" -> "Nur Punkt"; "short" -> "Kurz"; "long" -> "Lang"; "keep" -> "Ganzer Weg"; "hover" -> "Solange der Stift da ist"; "hold" -> "Bis Taste"; else -> t }
    /** What a trail that stays does (core laser Trail::stays), said under the choices. */
    fun trailNote(t: String) = when (t) {
        "hover" -> "Alles Gezeigte bleibt, solange der Stift am Bildschirm ist, und verblasst, wenn er geht."
        "hold" -> "Alles Gezeigte bleibt, bis du die Stifttaste oder den Laser-Knopf drückst."
        else -> null
    }
    /** Whether [trail] keeps what was pointed after the pen lifts, until let go. */
    fun stays(trail: String) = trail == "hover" || trail == "hold"

    /** Made safe: an opaque colour, the size within 0.25 … 4, a trail there is (else the short one). */
    fun look(colour: Int, size: Float, trail: String) =
        Look(colour or 0xFF000000.toInt(), if (size.isFinite()) size.coerceIn(0.25f, 4f) else 1f, trail.takeIf { it in trails } ?: "short")

    /** This tablet's look (the settings). */
    val own: Look get() = look(Settings.laserColour ?: red, Settings.laserSize, Settings.laserTrail)

    fun set(l: Look) {
        Settings.set("laser_colour", "%08X".format(l.colour))
        Settings.set("laser_size", l.size)
        Settings.set("laser_trail", l.trail)
    }

    /** Others' looks by who points (main thread). Colour 0: automatic (red, or the guest's colour). */
    private val heard = HashMap<String, Look>()

    fun heard(who: String, colour: Int, size: Float, trail: String) {
        if (heard.size >= 256) heard.clear()
        heard[who] = Look(colour, size, trail)
    }

    /** How [who]'s pointer is drawn: its look, else [auto] (red or its guest colour) at the standard size with this tablet's trail. */
    fun shown(who: String, auto: Int): Look {
        val l = heard[who] ?: return Look(auto, 1f, own.trail)
        return if (l.colour == 0) l.copy(colour = auto) else l
    }

    /** One pointer's look on [c]: glow, trail, dot. Page points → screen: x · [k] + [ox]; the dot [dotPx] screen px. */
    fun draw(c: android.graphics.Canvas, l: FfiLaserLook, k: Float, ox: Float, oy: Float, colour: Int, dotPx: Float, paint: android.graphics.Paint, path: android.graphics.Path) {
        paint.color = colour
        fun quads(q: List<Float>, a: Float) {
            var i = 0
            while (i + 8 < q.size) {
                path.rewind()
                path.moveTo(q[i] * k + ox, q[i + 1] * k + oy)
                path.lineTo(q[i + 2] * k + ox, q[i + 3] * k + oy)
                path.lineTo(q[i + 4] * k + ox, q[i + 5] * k + oy)
                path.lineTo(q[i + 6] * k + ox, q[i + 7] * k + oy)
                path.close()
                paint.alpha = (255 * a * q[i + 8]).toInt().coerceIn(0, 255)
                c.drawPath(path, paint)
                i += 9
            }
        }
        quads(l.glow, 0.22f)
        quads(l.core, 1f)
        if (l.dot.size == 3) {
            val x = l.dot[0] * k + ox; val y = l.dot[1] * k + oy; val a = l.dot[2]
            paint.alpha = (255 * 0.16f * a).toInt(); c.drawCircle(x, y, dotPx * 3f, paint)
            paint.alpha = (255 * 0.32f * a).toInt(); c.drawCircle(x, y, dotPx * 1.8f, paint)
            paint.alpha = (255 * a).toInt(); c.drawCircle(x, y, dotPx, paint)
            paint.color = 0xFFFFFFFF.toInt(); paint.alpha = (230 * a).toInt(); c.drawCircle(x, y, dotPx * 0.4f, paint)
        }
    }
}

/**
 * The laser's look to choose: a preview, the colours, the sizes, the trails. In the laser menu
 * (hold the laser, or tap it again), the settings and the presenting cluster; [onChange] after
 * every choice (already kept). [compact]: as a small menu (0.53.0: 264 dp, the labels as the
 * menus' section names, the sizes segmented, no notes).
 */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun LaserLookPicker(modifier: Modifier = Modifier, compact: Boolean = false, onChange: () -> Unit = {}) {
    var look by remember { mutableStateOf(Laser.own) }
    fun pick(l: Laser.Look) { Laser.set(l); look = l; onChange() }
    @Composable fun Label(text: String) = if (compact) MenuSection(text) else Text(text, color = Ui.Muted, fontSize = 12.sp)
    val inset = if (compact) Modifier.padding(horizontal = 14.dp) else Modifier
    Column(modifier, verticalArrangement = Arrangement.spacedBy(if (compact) 2.dp else 6.dp)) {
        LaserPreview(look, inset.fillMaxWidth().height(56.dp))
        Label("Farbe")
        Row(if (compact) Modifier.padding(horizontal = 10.dp) else Modifier, horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Laser.colours.forEach { c ->
                val on = look.colour == c
                Box(Modifier.size(32.dp).clip(CircleShape).clickable { pick(look.copy(colour = c)) }, contentAlignment = Alignment.Center) {
                    // A thin ring on each: white shows on a light menu too.
                    Box(Modifier.size(if (on) 24.dp else 20.dp).clip(CircleShape).background(Color(c)).border(if (on) 2.dp else 1.dp, if (on) Ui.Chalk else Ui.Border, CircleShape))
                }
            }
        }
        Label("Größe")
        if (compact) MenuSeg(Laser.sizes.indices.map { Laser.sizeName(it) }, Laser.sizes.indexOfFirst { kotlin.math.abs(look.size - it) < 0.01f }) { i -> pick(look.copy(size = Laser.sizes[i])) }
        else Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Laser.sizes.forEachIndexed { i, s -> SmallChoice(Laser.sizeName(i), kotlin.math.abs(look.size - s) < 0.01f) { pick(look.copy(size = s)) } }
        }
        Label("Spur")
        androidx.compose.foundation.layout.FlowRow(inset, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Laser.trails.forEach { t -> SmallChoice(Laser.trailName(t), look.trail == t) { pick(look.copy(trail = t)) } }
        }
        if (!compact) Laser.trailNote(look.trail)?.let { Text(it, color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp) }
    }
}

/** The look on a dark strip (as on a slide): a wave with the pen down at its end. */
@Composable
fun LaserPreview(look: Laser.Look, modifier: Modifier) {
    val paint = remember { android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { style = android.graphics.Paint.Style.FILL } }
    val path = remember { android.graphics.Path() }
    Canvas(modifier.clip(RoundedCornerShape(10.dp)).background(Color(0xFF1C1C1E))) {
        val l = laserPreview(look.size, look.trail, size.width / density, size.height / density)
        Laser.draw(drawContext.canvas.nativeCanvas, l, density, 0f, 0f, look.colour, NotebookView.LASER_DOT * density * look.size, paint, path)
    }
}
