package dev.n0bridge.n0te

import android.content.Context
import android.view.View
import android.view.ViewGroup

/**
 * Where two notebooks go side by side (one above the other when the screen stands upright),
 * without any screen: the panes' rectangles, where the divider snaps to, when dragging it to
 * an edge closes a pane.
 */
/** A pane's rectangle (px), testable without Android. */
data class Area(val left: Int, val top: Int, val right: Int, val bottom: Int) {
    val isEmpty get() = right <= left || bottom <= top
    fun width() = right - left
    fun height() = bottom - top
    fun contains(x: Int, y: Int) = !isEmpty && x >= left && x < right && y >= top && y < bottom

    companion object { val NONE = Area(0, 0, 0, 0) }
}

object SplitGeometry {
    /** Dragged closer to an edge than this (share of the room): the pane there closes. */
    const val CLOSE_AT = 0.14f

    /** Side by side on a landscape screen, above each other on an upright one. */
    fun sideBySide(w: Int, h: Int) = w >= h

    /**
     * The panes' rectangles in a [w]×[h] room: [n] panes (1 or 2), the first taking [fraction]
     * of it, [gap] px between them; [maxed] (an index, or -1) takes the whole room and the
     * others get an empty rectangle.
     */
    fun rects(w: Int, h: Int, n: Int, fraction: Float, gap: Int, maxed: Int = -1): List<Area> {
        if (n <= 0) return emptyList()
        if (n == 1) return listOf(Area(0, 0, w, h))
        if (maxed in 0 until n) return List(n) { if (it == maxed) Area(0, 0, w, h) else Area.NONE }
        val f = fraction.coerceIn(0.1f, 0.9f)
        return if (sideBySide(w, h)) {
            val cut = (w * f).toInt()
            listOf(Area(0, 0, cut - gap / 2, h), Area(cut + (gap - gap / 2), 0, w, h))
        } else {
            val cut = (h * f).toInt()
            listOf(Area(0, 0, w, cut - gap / 2), Area(0, cut + (gap - gap / 2), w, h))
        }
    }

    /** What letting go of the divider at [fraction] does. */
    sealed class Release {
        /** Rests at this share (where it was let go: any size, it no longer snaps to thirds). */
        data class Snap(val fraction: Float) : Release()
        /** The pane with this index closes (dragged to its edge). */
        data class Close(val pane: Int) : Release()
    }

    fun release(fraction: Float): Release = when {
        fraction < CLOSE_AT -> Release.Close(0)
        fraction > 1f - CLOSE_AT -> Release.Close(1)
        else -> Release.Snap(fraction)
    }

    /** While dragging: the pane that would close if let go now (or -1). */
    fun closing(fraction: Float): Int = when {
        fraction < CLOSE_AT -> 0
        fraction > 1f - CLOSE_AT -> 1
        else -> -1
    }

    /**
     * Where the divider's menu ([w]×[h] px) goes when the divider is tapped at ([x], [y]) in a
     * [roomW]×[roomH] window: right of the tap, its middle at the tap's height; left of it
     * when there is no room on the right; always [gap] px inside the window.
     */
    fun menuAt(x: Int, y: Int, w: Int, h: Int, roomW: Int, roomH: Int, gap: Int): Pair<Int, Int> {
        val right = x + gap
        val left = if (right + w > roomW - gap) x - gap - w else right
        return left.coerceAtLeast(gap) to (y - h / 2).coerceIn(gap, (roomH - h - gap).coerceAtLeast(gap))
    }

    /** What is kept when the activity is rebuilt: notebook ids, then "main|active|fraction". */
    fun saveState(ids: List<String>, main: Int, active: Int, fraction: Float): String =
        (ids + "$main|$active|$fraction").joinToString("\n")

    /** [saveState] read back: ids, main, active, fraction (null when unreadable). */
    fun readState(s: String?): Saved? {
        val parts = s?.split('\n')?.takeIf { it.size >= 2 } ?: return null
        val ids = parts.dropLast(1).filter { it.isNotBlank() }
        val f = parts.last().split('|')
        if (ids.isEmpty() || ids.size > 2 || f.size != 3) return null
        val main = f[0].toIntOrNull()?.takeIf { it in ids.indices } ?: 0
        val active = f[1].toIntOrNull()?.takeIf { it in ids.indices } ?: 0
        val frac = f[2].toFloatOrNull()?.takeIf { it in 0.1f..0.9f } ?: 0.5f
        return Saved(ids, main, active, frac)
    }

    data class Saved(val ids: List<String>, val main: Int, val active: Int, val fraction: Float)
}

/**
 * Lays its children (one container per pane) out as [SplitGeometry] says and tells where they
 * went, so the controls drawn over them (in one Compose layer) line up.
 */
class SplitLayout(context: Context) : ViewGroup(context) {
    var fraction = 0.5f
        set(v) { if (field != v) { field = v; requestLayout() } }
    /** The child taking the whole room (index), or -1. */
    var maxed = -1
        set(v) { if (field != v) { field = v; requestLayout() } }
    /** Room between the panes (px). */
    var gap = 0
    /**
     * Which place (rectangle) a child goes into; its index when not set. Swapping the panes
     * changes this, not the children's order: a container taken out and put back would tear
     * down its SurfaceView (the low-latency ink), which flickered and could drop ink.
     */
    var slotOf: ((View) -> Int)? = null

    private fun slot(c: View, i: Int): Int = slotOf?.invoke(c)?.takeIf { it >= 0 } ?: i
    /** After every layout: the children's rectangles (in this view, which fills the window). */
    var onLaidOut: ((List<Area>) -> Unit)? = null
    private var rects: List<Area> = emptyList()

    /**
     * More than two panes: how the room is cut (core panes as text, "" the usual split), the
     * panes' keys in slot order, and the cuts as laid out (their dividers are drawn over them).
     */
    var cuts = ""
        set(v) { if (field != v) { field = v; requestLayout() } }
    var keys: (() -> List<Long>)? = null
    var onCuts: ((List<uniffi.n0te_ffi.FfiPaneCut>) -> Unit)? = null

    private fun place(w: Int, h: Int): List<Area> {
        val order = keys?.invoke().orEmpty()
        // (A web page beside as well: the usual split, the cuts wait.)
        if (cuts.isEmpty() || order.size != childCount) { if (cuts.isNotEmpty()) onCuts?.invoke(emptyList()); return SplitGeometry.rects(w, h, childCount, fraction, gap, maxed) }
        if (maxed in 0 until childCount) { onCuts?.invoke(emptyList()); return List(childCount) { if (it == maxed) Area(0, 0, w, h) else Area.NONE } }
        val l = uniffi.n0te_ffi.panesLayout(cuts, w.toFloat(), h.toFloat(), gap.toFloat())
        onCuts?.invoke(l.cuts)
        return order.map { k ->
            l.panes.firstOrNull { it.key == k.toULong() }?.let { Area(it.x.toInt(), it.y.toInt(), (it.x + it.w).toInt(), (it.y + it.h).toInt()) } ?: Area.NONE
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        val h = MeasureSpec.getSize(heightMeasureSpec)
        setMeasuredDimension(w, h)
        rects = place(w, h)
        for (i in 0 until childCount) {
            val c = getChildAt(i)
            val r = rects.getOrNull(slot(c, i)) ?: continue
            // A pane hidden while the other is shown alone is GONE (set by the activity).
            if (!r.isEmpty && c.visibility != View.GONE) c.measure(MeasureSpec.makeMeasureSpec(r.width(), MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(r.height(), MeasureSpec.EXACTLY))
        }
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        for (i in 0 until childCount) {
            val c = getChildAt(i)
            val rc = rects.getOrNull(slot(c, i)) ?: continue
            if (!rc.isEmpty && c.visibility != View.GONE) c.layout(rc.left, rc.top, rc.right, rc.bottom)
        }
        onLaidOut?.invoke(rects)
    }
}
