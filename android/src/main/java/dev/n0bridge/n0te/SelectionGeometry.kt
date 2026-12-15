package dev.n0bridge.n0te

import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * [v] held between [lo] and [hi]; when there is no room between them ([hi] < [lo]: a strip of a
 * page only a few dp high, a short split pane) it goes to [lo] instead of throwing like
 * coerceIn, which crashed onDraw.
 */
fun clampTo(v: Float, lo: Float, hi: Float): Float = if (hi < lo) lo else v.coerceIn(lo, hi)

/**
 * A selection as a picture for the laptop ("An den Laptop", the LaTeX and graph readers): how
 * big it gets. Three pixels per point where that fits, else as many as fit: the whole selection
 * always goes, however long or wide it is (a lasso over three pages, a wide board).
 */
object SelectionPicture {
    const val MAX_SCALE = 3f
    const val MAX_SIDE = 8192
    /** 64 MB as ARGB: about two A4 pages at full scale. */
    const val MAX_PIXELS = 16L shl 20

    /** [scale] pixels per point; the picture [width] × [height] pixels holds all of it. */
    class Size(val scale: Float, val width: Int, val height: Int)

    /**
     * The white around the ink (points): half the widest brush in the selection (a marker's line
     * keeps some room around it), at least 6 pt.
     */
    fun margin(widestBrush: Float): Float = maxOf(6f, widestBrush * 0.5f)

    /** The picture for [w] × [h] points (margin included). */
    fun size(w: Float, h: Float, maxSide: Int = MAX_SIDE, maxPixels: Long = MAX_PIXELS): Size {
        val ww = w.coerceAtLeast(1f); val hh = h.coerceAtLeast(1f)
        val k = minOf(MAX_SCALE, maxSide / maxOf(ww, hh), sqrt(maxPixels / (ww.toDouble() * hh)).toFloat())
        return Size(k, ceil(ww * k).toInt().coerceIn(16, maxSide), ceil(hh * k).toInt().coerceIn(16, maxSide))
    }
}

/**
 * A straight line's ends as grips (a line held with the finger, or tapped with the lasso):
 * dragging one makes the line longer or shorter and keeps its angle; pulled clearly sideways,
 * the line turns, snapping like a line held while drawing (45° steps within 6°, 15° steps
 * within 3°, core `snap::HeldLine`).
 */
object LineGrip {
    /** Held, a straight line this long (points) or longer is selected alone, not with the writing beside it. */
    const val HOLD_MIN = 24f

    /** A stroke whose ends lie [chord] apart is a straight line when that is at least 92 % of its [length] (more than 4 pt). */
    fun straight(chord: Float, length: Float?): Boolean = chord > 4f && (length == null || chord >= length * 0.92f)

    /** The same from a stroke's ends (FfiStroke.ends: x0, y0, dx0, dy0, x1, y1, dx1, dy1, length), at least [minChord] long. */
    fun straight(ends: FloatArray, minChord: Float = 4f): Boolean {
        if (ends.size < 9) return false
        val chord = hypot(ends[4] - ends[0], ends[5] - ends[1])
        return chord >= minChord && straight(chord, ends[8])
    }

    /** An angle (degrees) snapped like a held line: to 45° steps within 6°, to 15° steps within 3°; null if neither. */
    fun snap(deg: Double): Double? {
        val s45 = Math.round(deg / 45.0) * 45.0
        val s15 = Math.round(deg / 15.0) * 15.0
        return when {
            abs(deg - s45) < 6.0 -> s45
            abs(deg - s15) < 3.0 -> s15
            else -> null
        }
    }

    /** Where the dragged end goes (relative to the fixed end); [turning]: the line turns; [snapDeg]: the step it snapped to. */
    class Drag(val x: Float, val y: Float, val turning: Boolean, val snapDeg: Int?)

    /**
     * The end of a line from its fixed end to ([ox], [oy]) dragged with the pen at ([px], [py])
     * (both relative to the fixed end). Along the line, the end slides to where the pen is along
     * it ([minLen] at least): only the length changes. More than [sideways] across the line, it
     * turns: the end follows the pen, snapping like a held line. Back within half of that (and
     * ahead of the fixed end) it keeps its angle again. [turning]: whether it turned until now.
     */
    fun drag(ox: Float, oy: Float, px: Float, py: Float, turning: Boolean, sideways: Float, minLen: Float = 4f): Drag {
        val l = hypot(ox, oy)
        if (l < 1e-3f) return Drag(px, py, true, null)
        val ux = ox / l; val uy = oy / l
        val along = px * ux + py * uy
        val across = abs(px * uy - py * ux)
        val turn = if (turning) !(across < sideways * 0.5f && along > 0f) else across > sideways
        if (!turn) {
            val t = max(along, minLen)
            return Drag(ux * t, uy * t, false, null)
        }
        val len = hypot(px, py)
        val s = snap(Math.toDegrees(atan2(py, px).toDouble())) ?: return Drag(px, py, true, null)
        return Drag((len * cos(Math.toRadians(s))).toFloat(), (len * sin(Math.toRadians(s))).toFloat(), true, Math.round(s).toInt())
    }
}

/**
 * A selection's frame when it is one turned thing (a picture, graph or text box, no strokes):
 * that thing's box as it lies, so the frame turns with it and its knob stays at the same side of
 * it (core `turn::selection_frame`). Middle ([cx], [cy]), size [w] × [h] in page points, [angle]
 * in radians (clockwise on the page, whose y runs down).
 */
class TurnedFrame(val cx: Float, val cy: Float, val w: Float, val h: Float, val angle: Float) {
    private val c = cos(angle)
    private val s = sin(angle)

    /** Point (lx, ly) of the upright frame (relative to its middle) on the page: x, y. */
    fun at(lx: Float, ly: Float): FloatArray = floatArrayOf(cx + c * lx - s * ly, cy + s * lx + c * ly)

    /** Page point (x, y) in the upright frame (relative to its middle). */
    fun local(x: Float, y: Float): FloatArray {
        val dx = x - cx; val dy = y - cy
        return floatArrayOf(c * dx + s * dy, -s * dx + c * dy)
    }

    /** The same frame [pad] larger on every side. */
    fun grown(pad: Float) = TurnedFrame(cx, cy, (w + 2 * pad).coerceAtLeast(0f), (h + 2 * pad).coerceAtLeast(0f), angle)

    /** Its corners on the page: top-left, top-right, bottom-right, bottom-left of the upright frame (x0, y0, … x3, y3). */
    fun corners(): FloatArray {
        val out = FloatArray(8)
        val pts = arrayOf(floatArrayOf(-w / 2, -h / 2), floatArrayOf(w / 2, -h / 2), floatArrayOf(w / 2, h / 2), floatArrayOf(-w / 2, h / 2))
        for (i in 0..3) { val p = at(pts[i][0], pts[i][1]); out[2 * i] = p[0]; out[2 * i + 1] = p[1] }
        return out
    }

    /** The middle of its top side (the side that was the top before it turned). */
    fun topMiddle(): FloatArray = at(0f, -h / 2)

    /** The turning knob, [gap] beyond the middle of its top side. */
    fun knob(gap: Float): FloatArray = at(0f, -h / 2 - gap)

    /** Whether page point (x, y) lies inside. */
    fun contains(x: Float, y: Float): Boolean {
        val l = local(x, y)
        return abs(l[0]) <= w / 2 && abs(l[1]) <= h / 2
    }

    companion object {
        /** From a turned box's corners on the page (core `turnedCorners`: top-left, top-right, bottom-right, bottom-left); null when it isn't turned. */
        fun of(q: List<Float>, angle: Float): TurnedFrame? {
            if (q.size < 8 || angle == 0f) return null
            val w = hypot(q[2] - q[0], q[3] - q[1]); val h = hypot(q[6] - q[0], q[7] - q[1])
            return TurnedFrame((q[0] + q[4]) / 2, (q[1] + q[5]) / 2, w, h, angle)
        }
    }
}
