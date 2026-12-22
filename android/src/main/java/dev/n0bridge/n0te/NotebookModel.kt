package dev.n0bridge.n0te

import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.SystemClock
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec
import uniffi.n0te_ffi.FfiStroke
import uniffi.n0te_ffi.NotebookHandle
import uniffi.n0te_ffi.SheetHandle
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * A stroke as drawn: its filled outline in sheet coordinates (points); pencils also carry their
 * middle band and core ([layers], see [Pencil]).
 */
/**
 * A stroke as drawn on a page. [ends]: where it starts and ends with the way it runs there (see
 * FfiStroke.ends: x0, y0, dx0, dy0, x1, y1, dx1, dy1, length), for attaching arrowheads.
 * [width]: the brush's width (points).
 */
class InkStroke private constructor(
    val id: String, val outline: FloatArray, val color: Int, val bounds: RectF, val kind: Int, val ends: FloatArray, val width: Float,
    val path: Path, val layerPaths: List<Path>,
) {
    constructor(id: String, outline: FloatArray, color: Int, bounds: RectF, kind: Int = 0, layers: List<FloatArray> = emptyList(), ends: FloatArray = FloatArray(0), width: Float = 0f) :
        this(id, outline, color, bounds, kind, ends, width, pathOf(outline), layers.map { pathOf(it) })

    /**
     * Moved by ([dx], [dy]): what the core has after moving it (to its rounding of the points),
     * without asking it: a selection of thousands of strokes put down at once.
     */
    fun moved(dx: Float, dy: Float): InkStroke = InkStroke(
        id, FloatArray(outline.size) { outline[it] + if (it % 2 == 0) dx else dy }, color, RectF(bounds).apply { offset(dx, dy) }, kind,
        FloatArray(ends.size) { ends[it] + when (it) { 0, 4 -> dx; 1, 5 -> dy; else -> 0f } }, width,
        Path(path).apply { offset(dx, dy) }, layerPaths.map { Path(it).apply { offset(dx, dy) } },
    )

    companion object {
        fun of(s: FfiStroke): InkStroke {
            val f = floatsOf(s.outline)
            return InkStroke(s.id, f, s.brush.color.toInt(), RectF(s.bounds[0], s.bounds[1], s.bounds[2], s.bounds[3]), s.brush.kind.toInt(), s.layers.map { floatsOf(it) }, s.ends.toFloatArray(), s.brush.width)
        }

        fun pathOf(f: FloatArray): Path {
            val p = Path()
            val n = f.size / 2
            if (n == 0) return p
            p.moveTo(f[0], f[1])
            for (i in 1 until n) p.lineTo(f[2 * i], f[2 * i + 1])
            p.close()
            return p
        }
    }
}

fun floatsOf(bytes: ByteArray): FloatArray {
    val fb = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asFloatBuffer()
    return FloatArray(fb.remaining()).also { fb.get(it) }
}

/** The box (left, top, right, bottom) around x, y pairs; all 0 for none. */
fun pointBounds(f: FloatArray): FloatArray {
    if (f.size < 2) return FloatArray(4)
    var l = f[0]; var t = f[1]; var r = f[0]; var b = f[1]
    var i = 2
    while (i + 1 < f.size) {
        val x = f[i]; val y = f[i + 1]
        if (x < l) l = x
        if (x > r) r = x
        if (y < t) t = y
        if (y > b) b = y
        i += 2
    }
    return floatArrayOf(l, t, r, b)
}

fun bytesOf(f: FloatArray, n: Int = f.size): ByteArray {
    val bb = ByteBuffer.allocate(n * 4).order(ByteOrder.LITTLE_ENDIAN)
    bb.asFloatBuffer().put(f, 0, n)
    return bb.array()
}

/** A sheet placed in the notebook view (world coordinates = points). */
class Placed(
    val sheetId: String,
    val node: String,
    /** The main sheet's node this one belongs to (itself for a main sheet). */
    val mainNode: String,
    val spec: FfiSheetSpec,
    val rect: RectF,
    /** 0 main sheet, -1, -2 … to the left, 1, 2 … to the right. */
    val side: Int,
    /** Page number (1-based, counting every page, also folded ones); side sheets carry their main page's. */
    val number: Int,
) {
    val isBoard get() = spec.width <= 0f || spec.height <= 0f
    /** "3", or for side sheets "3 L1" / "3 R2". */
    val label: String get() = if (side == 0) "$number" else "$number ${if (side < 0) "L" else "R"}${kotlin.math.abs(side)}"

    fun at(r: RectF) = Placed(sheetId, node, mainNode, spec, r, side, number)
}

/** A group's title row between the sheets. */
class Header(val node: String, val title: String, val depth: Int, val collapsed: Boolean, val count: Int, val rect: RectF)

/** One sheet's content as the UI holds it. UI thread only, except where noted. */
/** The id of a text page's body as a text box (n0te-core `BODY_ID`). */
const val BODY_ID = "__body"

/**
 * A text page's body as a box, as the core lays it out (n0te-core `text_boxes_with_body`): shown
 * while it is typed, before the core has it, so it must not jump when the core's comes back.
 */
fun bodyBox(pageWidth: Float, text: String) = uniffi.n0te_ffi.FfiTextBox(BODY_ID, 56f, 64f, (pageWidth - 112f).coerceAtLeast(100f), 12f, text)

class SheetState(val id: String) {
    @Volatile var handle: SheetHandle? = null
    var strokes: MutableList<InkStroke> = ArrayList()
    var loading = false
    /** The ink recorded per page view (two panes can show this sheet, also at other sizes), in chunks. */
    private val inks = java.util.WeakHashMap<Any, InkChunks>()
    fun inkFor(view: Any): InkChunks = inks.getOrPut(view) { InkChunks("sheet-$id") }
    /** Every page view lets go of its recordings of this sheet's ink. */
    fun dropInk() { for (ink in inks.values) ink.discard() }
    /** When a page view last drew this sheet (see [NotebookModel.trim]). */
    var seenAt = 0L
    /** Its strokes were let go (long out of view); read again from [handle] when it shows. */
    var trimmed = false
    /** Text boxes typed on the laptop (shown, not edited here yet). */
    var texts: List<uniffi.n0te_ffi.FfiTextBox> = emptyList()
    /** Width of the sheet as laid out (a text page's body wraps in it). */
    var pageWidth = NotebookModel.A4_W
    /** Strokes the eraser took in the running gesture (removed in the core at pen-up). */
    val hidden = HashSet<String>()
    /** Strokes being moved by the lasso: drawn separately, transformed. */
    var floating: Set<String> = emptySet()
    /** pkg2 V: "Mit Video abspielen" — strokes written after the video's time now (not drawn yet). */
    var replayHidden: Set<String> = emptySet()
    /** Images on the sheet (drawn under the ink). */
    var images: List<uniffi.n0te_ffi.FfiImage> = emptyList()
    /** Masking tape on the sheet, bottom to top (drawn over everything; see [Tapes]). */
    var tapes: List<uniffi.n0te_ffi.FfiTape> = emptyList()

    /** Counts the sheet's changes (the outline's page pictures are drawn anew when it moves on). */
    var version = 0; private set

    /** A live web page's last picture (core `Sheet::web_snapshot`; read again when the sheet changed). */
    fun webSnap(): uniffi.n0te_ffi.FfiImage? {
        if (webSnapAt != version) { webSnapAt = version; webSnapIs = runCatching { handle?.webSnapshot() }.getOrNull() }
        return webSnapIs
    }
    private var webSnapAt = -1
    private var webSnapIs: uniffi.n0te_ffi.FfiImage? = null

    /** pkg2 Q: the link cards and the things with a source line (core; read again when the sheet changed). */
    fun cards(): List<uniffi.n0te_ffi.FfiCard> { webRead(); return cardsIs }
    fun sourceLines(): List<uniffi.n0te_ffi.FfiSourceLine> { webRead(); return linesIs }
    private fun webRead() {
        if (webAt == version) return
        webAt = version
        val h = handle
        cardsIs = runCatching { h?.cards() }.getOrNull() ?: emptyList()
        WebCards.note(cardsIs)
        linesIs = runCatching { h?.sourceLines() }.getOrNull() ?: emptyList()
    }
    private var webAt = -1
    private var cardsIs: List<uniffi.n0te_ffi.FfiCard> = emptyList()
    private var linesIs: List<uniffi.n0te_ffi.FfiSourceLine> = emptyList()

    /** Something drawn changed: the ink's chunks with changed strokes are recorded anew when they show. */
    fun invalidateNode() {
        version++
    }
}

/**
 * The open notebook: outline, layout of the sheets, their content and edits. Core calls run
 * on [N0te.io]; everything else on the UI thread.
 */
class NotebookModel(val nb: NotebookHandle, private val onChanged: () -> Unit) {

    var rows: List<FfiOutlineRow> = emptyList(); private set
    var placed: List<Placed> = emptyList(); private set
    var headers: List<Header> = emptyList(); private set
    val bounds = RectF()
    val sheets = HashMap<String, SheetState>()

    /**
     * One edit to undo: the sheets it touched (moving strokes between pages touches two) and,
     * for space inserted into a page, the page's height and gaps before and after.
     */
    private class Step(val sheets: List<String>, val reshape: Reshape? = null, val resize: Resize? = null, val pages: Boolean = false, val turn: Pair<List<String>, Int>? = null)
    private class Reshape(val node: String, val before: Pair<Float, List<Float>>, val after: Pair<Float, List<Float>>)
    /** A page made wider by space inserted sideways: its width and height before and after. */
    private class Resize(val node: String, val before: Pair<Float, Float>, val after: Pair<Float, Float>)
    private val undoStack = ArrayDeque<Step>()
    private val redoStack = ArrayDeque<Step>()
    private val dirty = HashSet<String>()
    /** Sheets where only the search index changed: saved without counting as an edit. */
    private val quietDirty = HashSet<String>()
    private var nbDirty = false
    private var saveScheduled = false
    var title: String = nb.title(); private set

    fun canUndo() = undoStack.isNotEmpty()
    /** The step undo would take back next (told apart by itself); undoes down to it, [most] steps at most. */
    fun undoTop(): Any? = undoStack.lastOrNull()
    fun undoTo(step: Any?, most: Int) { var n = 0; while (n < most && undoStack.isNotEmpty() && undoStack.lastOrNull() !== step) { undo(); n++ } }
    fun canRedo() = redoStack.isNotEmpty()

    // --- outline and layout ----------------------------------------------------------------

    /** Page numbers by main sheet node, over all pages (folding a group doesn't renumber). */
    private var numbers: Map<String, Int> = emptyMap()
    var totalPages = 0; private set
    fun numberOf(node: String) = numbers[node] ?: 0

    // The layout before the last change, so the view can animate (fold, unfold, move, add).
    var prevRects: Map<String, RectF> = emptyMap(); private set
    var prevHeaders: Map<String, RectF> = emptyMap(); private set
    /** Sheets gone in the last change (folded away, deleted), drawn while they fade. */
    var vanished: List<Placed> = emptyList(); private set
    var layoutAt = 0L; private set

    /** The pages marked to find again (outline nodes). */
    var marked: Set<String> = emptySet(); private set

    fun refreshOutline(then: (() -> Unit)? = null) {
        N0te.background({ Triple(nb.outline(false), nb.title(), nb.outline(true)) to runCatching { nb.marked().toSet() }.getOrDefault(emptySet()) }) { r ->
            r.getOrNull()?.let { (o, marks) ->
                val (rows, t, all) = o
                marked = marks
                this.rows = rows
                title = t
                var n = 0
                numbers = buildMap { for (row in all) if (row is FfiOutlineRow.Sheet) put(row.node, ++n) }
                totalPages = n
                layout()
                onChanged()
                then?.invoke()
                refreshHeadings()
            }
        }
    }

    /** Lays the pages out again (page gap changed in the settings). */
    fun relayout() { layout(); onChanged() }

    private fun layout() {
        val before = placed
        val beforeHeaders = headers
        val out = ArrayList<Placed>()
        val hs = ArrayList<Header>()
        var y = TOP
        var number = 0
        bounds.setEmpty()
        for (row in rows) {
            when (row) {
                is FfiOutlineRow.Group -> {
                    val left = -A4_W / 2 + row.depth.toInt() * 18f
                    val r = RectF(left, y, A4_W / 2, y + HEADER_H)
                    hs += Header(row.node, row.title, row.depth.toInt(), row.collapsed, row.count.toInt(), r)
                    bounds.union(r)
                    y += HEADER_H + 10f
                }
                is FfiOutlineRow.Sheet -> {
                    number = numbers[row.node] ?: (number + 1)
                    val (w, h) = displaySize(row.spec)
                    val main = RectF(-w / 2, y, w / 2, y + h)
                    out += Placed(row.sheetId, row.node, row.node, row.spec, main, 0, number)
                    var rowH = h
                    var x = main.left
                    row.left.forEachIndexed { i, s ->
                        val (sw, sh) = displaySize(s.spec)
                        x -= SIDE_GAP + sw
                        out += Placed(s.sheetId, s.node, row.node, s.spec, RectF(x, y, x + sw, y + sh), -(i + 1), number)
                        rowH = maxOf(rowH, sh)
                    }
                    x = main.right
                    row.right.forEachIndexed { i, s ->
                        val (sw, sh) = displaySize(s.spec)
                        out += Placed(s.sheetId, s.node, row.node, s.spec, RectF(x + SIDE_GAP, y, x + SIDE_GAP + sw, y + sh), i + 1, number)
                        x += SIDE_GAP + sw
                        rowH = maxOf(rowH, sh)
                    }
                    y += rowH + ROW_GAP
                }
            }
        }
        for (p in out) bounds.union(p.rect)
        placed = out
        headers = hs
        if (before.isNotEmpty()) {
            prevRects = before.associate { it.sheetId to it.rect }
            prevHeaders = beforeHeaders.associate { it.node to it.rect }
            val now = out.mapTo(HashSet()) { it.sheetId }
            vanished = before.filter { it.sheetId !in now }
            layoutAt = SystemClock.uptimeMillis()
        }
    }

    /** Pages at their size; boards get a landscape frame in the column. */
    private fun displaySize(spec: FfiSheetSpec): Pair<Float, Float> =
        if (spec.width <= 0f || spec.height <= 0f) BOARD_W to BOARD_H else spec.width to spec.height

    // --- sheet content ---------------------------------------------------------------------

    fun state(id: String) = sheets.getOrPut(id) { SheetState(id) }

    /**
     * One core handle per sheet, whoever opens it first: the page view or the handwriting reader
     * (any thread). Every page this device loads writes with the device's peer id, so two handles
     * of one page that both write collide when saved: the core refused the page's saves (and the
     * strokes drawn on it were never written) when the reader still held its own handle of a page
     * that had just been opened to draw on.
     */
    private val handles = java.util.concurrent.ConcurrentHashMap<String, SheetHandle>()
    /** Sheets whose handle the page view holds (the reader lets go only of the others). */
    private val viewing = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    /** The sheet's handle for the page view (I/O thread). */
    private fun openForView(id: String): SheetHandle =
        handles.compute(id) { _, h -> viewing.add(id); h ?: nb.openSheet(id) }!!

    /** The sheet's handle for the reader, let go of after [work] unless the page view holds it. */
    private fun <T> withReaderHandle(id: String, work: (SheetHandle) -> T): T {
        val h = handles.computeIfAbsent(id) { nb.openSheet(it) }
        try { return work(h) } finally { handles.computeIfPresent(id) { _, v -> if (id in viewing) v else null } }
    }

    /** Loads a sheet's strokes once (background), then redraws. */
    /** Loads a sheet's strokes and text (boxes, a text page's body for a [pageWidth] page) once. */
    fun ensureLoaded(id: String, pageWidth: Float = A4_W) {
        val st = state(id)
        st.pageWidth = pageWidth
        if (st.loading) return
        if (st.handle != null) { if (st.trimmed) reloadTrimmed(st); return }
        st.loading = true
        N0te.background({
            val t0 = SystemClock.uptimeMillis()
            val h = openForView(id)
            val raw = h.allStrokes()
            val t1 = SystemClock.uptimeMillis()
            val ink = inkStrokes(raw)
            if (PerfBench.on) android.util.Log.i(N0te.TAG, "bench load $id: ${raw.size} strokes, core ${t1 - t0} ms, outlines to paths ${SystemClock.uptimeMillis() - t1} ms")
            Triple(h, ink, h.textBoxesWithBody(pageWidth)) to tapesOf(h)
        }) { r ->
            st.loading = false
            r.getOrNull()?.let { (loaded, tapes) ->
                val (h, strokes, texts) = loaded
                st.handle = h
                st.strokes = strokes.toMutableList()
                st.trimmed = false
                st.texts = texts
                st.images = runCatching { h.images() }.getOrDefault(emptyList())
                st.tapes = tapes
                st.invalidateNode()
                onChanged()
            }
        }
    }

    /**
     * Lets go of the strokes (outlines, paths, recordings) of pages no page view has drawn for a
     * while once more than [KEEP_STROKES] are held, the longest unseen first: memory doesn't grow
     * with every page looked at. The core keeps them ([SheetState.handle]); a page that shows
     * again reads them anew. Never the pages in [keep] (a selection, text being typed) or one with
     * strokes being erased or carried.
     */
    fun trim(keep: Set<String>, now: Long = SystemClock.uptimeMillis()) {
        var held = 0
        for (st in sheets.values) held += st.strokes.size
        if (held <= KEEP_STROKES) return
        val idle = sheets.values.filter {
            it.handle != null && !it.loading && !it.trimmed && it.strokes.isNotEmpty() && it.id !in keep &&
                it.hidden.isEmpty() && it.floating.isEmpty() && now - it.seenAt > TRIM_UNSEEN_MS
        }.sortedBy { it.seenAt }
        for (st in idle) {
            if (held <= KEEP_STROKES * 3 / 4) break
            held -= st.strokes.size
            st.strokes = ArrayList()
            st.trimmed = true
            st.dropInk()
            st.invalidateNode()
        }
    }

    /** A trimmed sheet's strokes from its handle again (I/O thread; changes made meanwhile are in the core, so they come along). */
    private fun reloadTrimmed(st: SheetState) {
        val h = st.handle ?: return
        st.loading = true
        N0te.background({ inkStrokes(h.allStrokes()) }) { r ->
            st.loading = false
            val strokes = r.getOrNull() ?: return@background
            // Loaded otherwise meanwhile (an undo, a change from the laptop): that one stays.
            if (!st.trimmed) return@background
            st.strokes = strokes.toMutableList()
            st.trimmed = false
            st.invalidateNode()
            onChanged()
        }
    }

    /**
     * Stores a finished stroke. [preview] (its outline from the live layer) shows at once; the
     * core's stored stroke replaces it when the save returns.
     */
    fun addStroke(sheetId: String, brush: FfiBrush, samples: ByteArray, preview: FloatArray, previewLayers: List<FloatArray> = emptyList(), at: Pair<String, Double>? = null) {
        val st = state(sheetId)
        val tmpId = "tmp-${SystemClock.uptimeMillis()}-${st.strokes.size}"
        st.strokes += InkStroke(tmpId, preview, brush.color.toInt(), boundsOf(preview), brush.kind.toInt(), previewLayers, width = brush.width)
        st.invalidateNode()
        onChanged()
        withEdit(st) { h ->
            // pkg2 V: written while a video ran: with its time (one step with the stroke).
            N0te.background({ InkStroke.of(if (at != null) h.addStrokeAt(brush, samples, at.first, at.second) else h.addStroke(brush, samples)) }) { r ->
                val i = st.strokes.indexOfFirst { it.id == tmpId }
                r.getOrNull()?.let { real -> if (i >= 0) st.strokes[i] = real else st.strokes += real }
                    ?: run { if (i >= 0) st.strokes.removeAt(i) }
                st.invalidateNode()
                // Not stored: no undo step (undo would take back the edit before it).
                if (r.isSuccess) { pushUndo(sheetId); markDirty(sheetId) }
                onChanged()
            }
        }
    }

    /** Ends an eraser gesture: the hidden strokes are removed for good (one undo step). */
    fun commitErase(sheetId: String) {
        val st = state(sheetId)
        val ids = st.hidden.toList()
        if (ids.isEmpty()) return
        st.strokes.removeAll { it.id in st.hidden }
        // Masking tape it touched goes with the strokes, in the same step.
        if (st.tapes.any { it.id in st.hidden }) st.tapes = st.tapes.filter { it.id !in st.hidden }
        st.hidden.clear()
        st.invalidateNode()
        onChanged()
        withEdit(st) { h -> N0te.background({ h.remove(ids) }) { if (it.isSuccess) { pushUndo(sheetId); markDirty(sheetId) } } }
    }

    fun deleteStrokes(sheetId: String, ids: Collection<String>) {
        val st = state(sheetId)
        st.strokes.removeAll { it.id in ids }
        st.images = st.images.filter { it.id !in ids }
        st.invalidateNode()
        onChanged()
        withEdit(st) { h -> N0te.background({ h.remove(ids.toList()) }) { if (it.isSuccess) { pushUndo(sheetId); markDirty(sheetId) } } }
    }

    fun setDash(sheetId: String, ids: Collection<String>, dash: Int) {
        val st = state(sheetId)
        withEdit(st) { h -> N0te.background({ h.setDash(ids.toList(), dash.toUByte()); reloadSome(h, ids) }) { r -> if (r.isSuccess) pushUndo(sheetId); applySome(st, r); if (r.isSuccess) markDirty(sheetId) } }
    }

    fun recolor(sheetId: String, ids: Collection<String>, color: Int) {
        val st = state(sheetId)
        withEdit(st) { h -> N0te.background({ h.recolor(ids.toList(), color.toUInt()); reloadSome(h, ids) }) { r -> if (r.isSuccess) pushUndo(sheetId); applySome(st, r); if (r.isSuccess) markDirty(sheetId) } }
    }

    fun transform(sheetId: String, ids: Collection<String>, dx: Float, dy: Float, scale: Float, ox: Float, oy: Float, done: () -> Unit) {
        val st = state(sheetId)
        // Only moved: the strokes here are moved along (the core's outlines would be the same).
        val moved = scale == 1f
        withEdit(st) { h ->
            N0te.background({ h.transform(ids.toList(), dx, dy, scale, ox, oy); if (moved) null else reloadSome(h, ids) }) { r ->
                val some = when {
                    r.isFailure -> Changed(emptySet(), emptyList())
                    moved -> ids.toHashSet().let { set -> Changed(set, st.strokes.filter { it.id in set }.map { it.moved(dx, dy) }) }
                    else -> r.getOrThrow()!!
                }
                if (r.isSuccess) pushUndo(sheetId)
                applySome(st, Result.success(some))
                if (r.isSuccess) markDirty(sheetId)
                done()
            }
        }
    }

    /** Stretches strokes and images about (ax, ay): kx across, ky down (a selection's side dragged; width kept). */
    fun stretch(sheetId: String, ids: Collection<String>, ax: Float, ay: Float, kx: Float, ky: Float, done: () -> Unit) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({ h.stretch(ids.toList(), ax, ay, kx, ky); reloadSome(h, ids) }) { r ->
                if (r.isSuccess) pushUndo(sheetId)
                applySome(st, r)
                if (r.isSuccess) markDirty(sheetId)
                done()
            }
        }
    }

    /** Turns and stretches strokes about (ax, ay) by re + i·im (a line's end dragged; width kept). */
    fun spin(sheetId: String, ids: Collection<String>, ax: Float, ay: Float, re: Float, im: Float, done: () -> Unit) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({ h.spin(ids.toList(), ax, ay, re, im); reloadSome(h, ids) }) { r ->
                if (r.isSuccess) pushUndo(sheetId)
                applySome(st, r)
                if (r.isSuccess) markDirty(sheetId)
                done()
            }
        }
    }

    /** A stroke's first and last sample (page points): x0, y0, x1, y1. */
    fun strokeEnds(sheetId: String, id: String, then: (FloatArray?) -> Unit) {
        withHandle(state(sheetId)) { h ->
            N0te.background({ h.strokeData(listOf(id)).firstOrNull()?.samples }) { r ->
                val b = r.getOrNull()
                if (b == null || b.size < 16) { then(null); return@background }
                val buf = java.nio.ByteBuffer.wrap(b).order(java.nio.ByteOrder.LITTLE_ENDIAN)
                val n = b.size / 16
                then(floatArrayOf(buf.getFloat(0), buf.getFloat(4), buf.getFloat((n - 1) * 16), buf.getFloat((n - 1) * 16 + 4)))
            }
        }
    }

    fun undo() = history(undoStack, redoStack, back = true) { it.undo() }
    fun redo() = history(redoStack, undoStack, back = false) { it.redo() }

    private fun history(from: ArrayDeque<Step>, to: ArrayDeque<Step>, back: Boolean, op: (SheetHandle) -> Boolean) {
        commitPendingTexts()
        val step = from.removeLastOrNull() ?: return
        // Pages turned: turned back (or again), content and all.
        step.turn?.let { (nodes, q) ->
            turnPages(nodes, if (back) -q else q, record = false) { r -> if (r != null) to.addLast(step); onUndoState?.invoke() }
            return
        }
        if (step.pages) {
            // A page edit (delete, add, move, rename, paper, size): the notebook's own history.
            N0te.background({ (if (back) nb.pageUndo() else nb.pageRedo()).also { if (it) nb.save() } }) { r ->
                if (r.getOrDefault(false)) to.addLast(step)
                refreshOutline()
                onUndoState?.invoke()
                onChanged()
            }
            return
        }
        val sts = step.sheets.map { state(it) }
        if (sts.any { it.handle == null }) return
        val shape = step.reshape?.let { if (back) it.node to it.before else it.node to it.after }
        val size = step.resize?.let { if (back) it.node to it.before else it.node to it.after }
        // Changed from now on (see [withEdit]).
        for (st in sts) dirty += st.id
        // Text edits are undo steps too: reload the text boxes with the strokes.
        N0te.background({
            val lists = sts.map { st -> val h = st.handle!!; if (op(h)) reloadStrokes(h) to h.textBoxesWithBody(st.pageWidth) else null }
            // Space inserted: the page's height (and a PDF page's split) goes back too, or its width.
            val reshaped = shape?.let { (node, hg) -> runCatching { nb.reshape(node, hg.first, hg.second); nb.save() }.isSuccess } ?: false
            val resized = size?.let { (node, wh) -> runCatching { nb.setSize(node, wh.first, wh.second); nb.save() }.isSuccess } ?: false
            lists to (reshaped || resized)
        }) { r ->
            r.getOrNull()?.let { (lists, reshaped) ->
                var any = reshaped
                sts.zip(lists).forEach { (st, pair) -> if (pair != null) { st.texts = pair.second; applyReload(st, Result.success(pair.first)); markDirty(st.id); any = true } }
                if (any) to.addLast(step)
                // A heading marked or unmarked is undone too: the outline shows it.
                if (reshaped) refreshOutline() else if (any) refreshHeadings()
            }
            onChanged()
        }
    }

    /**
     * Space inserted (dy > 0) or taken out at [y] on [p] as [plan] says (see the core's
     * plan_space): what lies below moves, the page takes the plan's height and gaps. One undo
     * step for both. [done] gets whether anything changed.
     */
    fun insertSpace(p: Placed, y: Float, plan: uniffi.n0te_ffi.FfiSpacePlan, done: (Boolean) -> Unit) {
        val st = state(p.sheetId)
        val h = st.handle ?: return done(false)
        val before = p.spec.height to p.spec.gaps
        val after = plan.height to plan.gaps
        val reshape = !p.isBoard && before != after
        if (plan.dy == 0f && !reshape) return done(false)
        dirty += p.sheetId
        N0te.background({
            val moved = if (plan.dy != 0f) h.shiftBelow(y, plan.dy).toInt() else 0
            if (reshape) { nb.reshape(p.node, after.first, after.second); nb.save() }
            val reload = if (moved > 0) reloadStrokes(h) to h.textBoxesWithBody(st.pageWidth) else null
            moved to reload
        }) { r ->
            val (moved, reload) = r.getOrNull() ?: return@background done(false)
            reload?.let { (strokes, texts) -> st.texts = texts; applyReload(st, Result.success(strokes)); markDirty(st.id) }
            // Only a sheet that really changed takes part in the undo step (else undo would take back an older edit).
            undoStack.addLast(Step(if (moved > 0) listOf(p.sheetId) else emptyList(), if (reshape) Reshape(p.node, before, after) else null))
            while (undoStack.size > 500) undoStack.removeFirst()
            redoStack.clear()
            if (reshape) refreshOutline { done(true) } else { onChanged(); done(true) }
        }
    }

    /**
     * Space inserted sideways (dx > 0) or taken out at [x] on [p] as [plan] says (see the core's
     * plan_space_x): what lies right of the line moves, the page takes the plan's width. One undo
     * step for both. [done] gets whether anything changed.
     */
    fun insertSpaceX(p: Placed, x: Float, plan: uniffi.n0te_ffi.FfiSpacePlanX, done: (Boolean) -> Unit) {
        val st = state(p.sheetId)
        val h = st.handle ?: return done(false)
        val before = p.spec.width to p.spec.height
        val after = plan.width to p.spec.height
        val resize = !p.isBoard && before != after
        if (plan.dx == 0f && !resize) return done(false)
        dirty += p.sheetId
        N0te.background({
            val moved = if (plan.dx != 0f) h.shiftRightOf(x, plan.dx).toInt() else 0
            if (resize) { nb.setSize(p.node, after.first, after.second); nb.save() }
            val reload = if (moved > 0) reloadStrokes(h) to h.textBoxesWithBody(st.pageWidth) else null
            moved to reload
        }) { r ->
            val (moved, reload) = r.getOrNull() ?: return@background done(false)
            reload?.let { (strokes, texts) -> st.texts = texts; applyReload(st, Result.success(strokes)); markDirty(st.id) }
            undoStack.addLast(Step(if (moved > 0) listOf(p.sheetId) else emptyList(), resize = if (resize) Resize(p.node, before, after) else null))
            while (undoStack.size > 500) undoStack.removeFirst()
            redoStack.clear()
            if (resize) refreshOutline { done(true) } else { onChanged(); done(true) }
        }
    }

    // --- text boxes and text pages --------------------------------------------------------------

    /** Typed text not yet written to the sheet (sheet id to box id → text), written 0.5 s after the last key. */
    private val pendingText = LinkedHashMap<Pair<String, String>, String>()
    private val commitTexts = Runnable { commitPendingTexts() }

    /** A new, empty text box at (x, y) on the sheet; [then] gets its id. */
    fun addTextBox(sheetId: String, x: Float, y: Float, w: Float, size: Float, then: (String) -> Unit) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({ h.addTextBox(x, y, w, size, "") }) { r ->
                r.getOrNull()?.let { id ->
                    st.texts = st.texts + uniffi.n0te_ffi.FfiTextBox(id, x, y, w, size, "")
                    st.invalidateNode()
                    onChanged()
                    pushUndo(sheetId)
                    markDirty(sheetId)
                    then(id)
                }
            }
        }
    }

    /** The text of a box ([BODY_ID]: the text page's body) as typed: shown at once, saved shortly after. */
    fun setText(sheetId: String, id: String, text: String) {
        val st = state(sheetId)
        st.texts = if (id == BODY_ID && st.texts.none { it.id == BODY_ID }) {
            listOf(bodyBox(st.pageWidth, text)) + st.texts
        } else {
            st.texts.map { if (it.id == id) it.copy(text = text) else it }
        }
        // Recorded before anyone hears about the change: listeners compare against it (the
        // other way round, the editor got the previous keystroke back and lost characters).
        pendingText[sheetId to id] = text
        st.invalidateNode()
        onChanged()
        N0te.main.removeCallbacks(commitTexts)
        N0te.main.postDelayed(commitTexts, 500)
    }

    /** Text being typed into this box that isn't written yet (the editor owns it now). */
    fun isTyping(sheetId: String, id: String): Boolean = (sheetId to id) in pendingText

    /** Writes typed text into the sheets now (each write is one undo step and syncs). */
    fun commitPendingTexts() {
        N0te.main.removeCallbacks(commitTexts)
        if (pendingText.isEmpty()) return
        val items = pendingText.toList()
        pendingText.clear()
        for ((key, text) in items) {
            val (sheetId, id) = key
            val st = state(sheetId)
            // Dirty right away: a flush() right after saves it behind this write (one io thread).
            dirty += sheetId
            withHandle(st) { h ->
                N0te.background({ if (id == BODY_ID) h.setPageText(text) else h.setText(id, text) }) { r ->
                    if (r.isSuccess) { pushUndo(sheetId); markDirty(sheetId) }
                }
            }
        }
    }

    /** The current text of a box as shown (including what is still being typed). */
    fun textOf(sheetId: String, id: String): String? = pendingText[sheetId to id] ?: sheets[sheetId]?.texts?.firstOrNull { it.id == id }?.text

    /** Moves / resizes a text box (already moved on screen by the view). */
    fun placeTextBox(sheetId: String, id: String, x: Float, y: Float, w: Float, size: Float) {
        if (id == BODY_ID) return
        val st = state(sheetId)
        st.texts = st.texts.map { if (it.id == id) it.copy(x = x, y = y, w = w, size = size) else it }
        st.invalidateNode()
        onChanged()
        withEdit(st) { h -> N0te.background({ h.placeTextBox(id, x, y, w, size) }) { if (it.isSuccess) { pushUndo(sheetId); markDirty(sheetId) } } }
    }

    /** Deletes a text box (for [BODY_ID]: empties the text page). */
    fun deleteTextBox(sheetId: String, id: String) {
        pendingText.remove(sheetId to id)
        val st = state(sheetId)
        st.texts = st.texts.filter { it.id != id }
        st.invalidateNode()
        onChanged()
        withEdit(st) { h ->
            N0te.background({ if (id == BODY_ID) h.setPageText("") else h.remove(listOf(id)) }) { if (it.isSuccess) { pushUndo(sheetId); markDirty(sheetId) } }
        }
    }

    // --- copy, paste, moving between sheets, area eraser ----------------------------------------

    /** The strokes' data for the clipboard (brush and samples). */
    fun copyStrokes(sheetId: String, ids: Collection<String>, then: (List<uniffi.n0te_ffi.FfiStrokeData>) -> Unit) {
        val st = state(sheetId)
        withHandle(st) { h -> N0te.background({ h.strokeData(ids.toList()) }) { r -> r.getOrNull()?.let(then) } }
    }

    /**
     * pkg G: the words of a copy from a page (what was read or typed there: [ids] the strokes
     * copied, or [region] of a cut-out in sheet points), "" when there are none.
     */
    fun copiedText(sheetId: String, ids: Collection<String>, region: android.graphics.RectF?, then: (String) -> Unit) {
        val st = state(sheetId)
        withHandle(st) { h -> N0te.background({ h.copiedText(ids.toList(), region?.let { listOf(it.left, it.top, it.right, it.bottom) }, st.pageWidth) }) { r -> then(r.getOrDefault("")) } }
    }

    /** Adds clipboard strokes to a sheet (moved by dx, dy; one undo step); [then] gets their ids. */
    /** Places a stored blob as an image (one undo step); [then] gets its id. */
    fun addImage(sheetId: String, blob: String, x: Float, y: Float, w: Float, h: Float, then: (String) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ hd.addImage(blob, x, y, w, h).also { st.images = hd.images() } }) { r ->
                r.getOrNull()?.let { id ->
                    st.invalidateNode()
                    pushUndo(sheetId)
                    markDirty(sheetId)
                    onChanged()
                    then(id)
                }
            }
        }
    }

    /**
     * pkg2 V: an edit of a sheet through its handle in the background ([f] returns how many edits
     * it made: as many undo steps); its texts and pictures are read again. [then] on the main
     * thread with whether it worked.
     */
    fun editSheet(sheetId: String, f: (SheetHandle) -> Int, then: (Boolean) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({ val n = f(h); Triple(n, h.textBoxesWithBody(st.pageWidth), h.images()) }) { r ->
                val (n, texts, images) = r.getOrNull() ?: run { then(false); return@background }
                st.texts = texts
                st.images = images
                st.invalidateNode()
                repeat(n) { pushUndo(sheetId) }
                if (n > 0) markDirty(sheetId)
                onChanged()
                then(true)
            }
        }
    }

    /** Puts a coordinate system on a sheet (one undo step); [then] gets its id. */
    fun addPlot(sheetId: String, plot: uniffi.n0te_ffi.FfiPlot, then: (String) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ hd.addPlot(plot).also { st.images = hd.images() } }) { r ->
                r.getOrNull()?.let { id ->
                    pushUndo(sheetId)
                    markDirty(sheetId)
                    onChanged()
                    then(id)
                }
            }
        }
    }

    /** Changes a coordinate system (its functions, ranges, look; one undo step); [then] once the page has it. */
    fun setPlot(sheetId: String, plot: uniffi.n0te_ffi.FfiPlot, then: () -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ hd.setPlot(plot); st.images = hd.images() }) { r ->
                if (r.isSuccess) { pushUndo(sheetId); markDirty(sheetId); onChanged() }
                then()
            }
        }
    }

    fun pasteStrokes(sheetId: String, data: List<uniffi.n0te_ffi.FfiStrokeData>, dx: Float, dy: Float, then: (List<InkStroke>) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({ inkStrokes(h.addStrokes(data, dx, dy, 1f, 0f, 0f)) }) { r ->
                r.getOrNull()?.let { added ->
                    st.strokes.addAll(added)
                    st.invalidateNode()
                    pushUndo(sheetId)
                    markDirty(sheetId)
                    onChanged()
                    then(added)
                }
            }
        }
    }

    /**
     * Moves strokes to another sheet: scaled by [k] about (ox, oy) and moved by (dx, dy) in the
     * source's coordinates, then shifted by [shiftX]/[shiftY] into the target's. One undo step.
     */
    fun moveStrokes(from: String, to: String, ids: Collection<String>, dx: Float, dy: Float, k: Float, ox: Float, oy: Float, shiftX: Float, shiftY: Float, then: (List<InkStroke>) -> Unit) {
        val src = state(from); val dst = state(to)
        withEdit(src) { hs ->
            withEdit(dst) { hd ->
                N0te.background({
                    val data = hs.strokeData(ids.toList())
                    val added = inkStrokes(hd.addStrokes(data, dx + shiftX, dy + shiftY, k, ox, oy))
                    // Images go along (scaled about the same point, then shifted).
                    for (im in hs.images().filter { it.id in ids }) {
                        val nx = ox + (im.x - ox) * k + dx + shiftX; val ny = oy + (im.y - oy) * k + dy + shiftY
                        val plot = im.plot
                        val id = if (plot != null) hd.addPlot(plot.copy(x = nx, y = ny, w = im.w * k, h = im.h * k)) else hd.addImage(im.blob, nx, ny, im.w * k, im.h * k)
                        // A turned one stays turned (about its new middle).
                        if (plot == null && im.angle != 0f) hd.spin(listOf(id), nx + im.w * k / 2, ny + im.h * k / 2, kotlin.math.cos(im.angle), kotlin.math.sin(im.angle))
                    }
                    hs.remove(ids.toList())
                    dst.images = hd.images()
                    added
                }) { r ->
                    r.getOrNull()?.let { added ->
                        // Gone from the source: the rest of it stays as it is.
                        applySome(src, Result.success(Changed(ids.toHashSet(), emptyList())))
                        dst.strokes.addAll(added)
                        dst.invalidateNode()
                        pushUndo(listOf(to, from))
                        markDirty(from); markDirty(to)
                        onChanged()
                        then(added)
                    }
                }
            }
        }
    }

    /**
     * Area eraser: path as x, y, radius triples (sheet coordinates). One undo step for the cut
     * strokes; masking tape it touched ([tapes]: the ones it hid while erasing, and whatever the
     * core finds on the path) goes whole, in a step of its own before that (the core makes two
     * edits of it).
     */
    fun eraseArea(sheetId: String, path: FloatArray, tapes: Set<String>, then: () -> Unit) {
        val st = state(sheetId)
        withEdit(st) { h ->
            N0te.background({
                val bytes = bytesOf(path)
                val gone = (tapes + h.tapesOn(bytes)).toList()
                val tapeGone = gone.isNotEmpty() && h.tapes().any { it.id in gone }
                if (tapeGone) h.remove(gone)
                val strokes = if (h.eraseArea(bytes) > 0u) reloadStrokes(h) else null
                Triple(tapeGone, strokes, tapesOf(h))
            }) { r ->
                // The bands it hid show again if this failed, else they are gone.
                st.hidden.removeAll(tapes)
                r.getOrNull()?.let { (tapeGone, strokes, now) ->
                    st.tapes = now
                    if (tapeGone) { pushUndo(sheetId); markDirty(sheetId) }
                    strokes?.let { list -> applyReload(st, Result.success(list)); pushUndo(sheetId); markDirty(sheetId) }
                }
                onChanged()
                then()
            }
        }
    }

    // --- masking tape ---------------------------------------------------------------------------

    /** The sheet's tapes as the core has them (any thread); none if it can't say. */
    private fun tapesOf(h: SheetHandle): List<uniffi.n0te_ffi.FfiTape> = runCatching { h.tapes() }.getOrDefault(emptyList())

    /**
     * Lays the band dragged from (x0, y0) to (x1, y1) (sheet points) with width [w] and colour
     * [color]: [preview] (the drag's band) shows at once, the core's replaces it ([then] gets its
     * id). One undo step. Returns the preview's id.
     */
    fun addTape(sheetId: String, preview: uniffi.n0te_ffi.FfiTape, x0: Float, y0: Float, x1: Float, y1: Float, w: Float, color: Int, then: (String) -> Unit = {}): String {
        val st = state(sheetId)
        val tmp = preview.copy(id = "tmp-tape-${SystemClock.uptimeMillis()}")
        st.tapes = st.tapes + tmp
        onChanged()
        withEdit(st) { h ->
            N0te.background({ h.addTape(x0, y0, x1, y1, w, color.toUInt()) to tapesOf(h) }) { r ->
                val (id, now) = r.getOrNull() ?: (null to st.tapes.filter { it.id != tmp.id })
                st.tapes = now
                // Too short for the core (nothing stored): no step (undo would take back the edit before).
                if (id != null) { pushUndo(sheetId); markDirty(sheetId); then(id) }
                onChanged()
            }
        }
        return tmp.id
    }

    /** Takes the bands [ids] off the sheet (one undo step). */
    fun removeTapes(sheetId: String, ids: Collection<String>) {
        if (ids.isEmpty()) return
        val st = state(sheetId)
        val gone = ids.toHashSet()
        st.tapes = st.tapes.filter { it.id !in gone }
        onChanged()
        withEdit(st) { h -> N0te.background({ h.remove(gone.toList()); tapesOf(h) }) { r -> r.getOrNull()?.let { st.tapes = it; pushUndo(sheetId); markDirty(sheetId) }; onChanged() } }
    }

    /**
     * Scribbling out, as the core decided ([v]): what it deletes goes from the page at once, the
     * pieces it cuts out of longer strokes follow from the core; one undo step.
     */
    fun scribbleOut(sheetId: String, v: uniffi.n0te_ffi.FfiScribble) {
        val st = state(sheetId)
        val gone = v.delete.toHashSet()
        st.strokes.removeAll { it.id in gone }
        st.images = st.images.filter { it.id !in gone }
        st.invalidateNode()
        onChanged()
        withEdit(st) { h ->
            N0te.background({ h.scribbleOut(v.delete, v.cut, v.path); if (v.cut.isNotEmpty()) reloadStrokes(h) else null }) { r ->
                if (r.isSuccess) {
                    r.getOrNull()?.let { list -> applyReload(st, Result.success(list)) }
                    pushUndo(sheetId); markDirty(sheetId)
                }
            }
        }
    }

    /** The core's strokes as drawn; many at once (a page, a paste) on several threads. */
    private fun inkStrokes(src: List<FfiStroke>): List<InkStroke> =
        if (src.size < 256) src.map { InkStroke.of(it) }
        else src.parallelStream().map { InkStroke.of(it) }.collect(java.util.stream.Collectors.toList())

    private fun reloadStrokes(h: SheetHandle): List<InkStroke> = inkStrokes(h.allStrokes())

    /** Strokes [ids] as the core has them now (moved, turned, recoloured), with which ones were asked for. */
    private class Changed(val ids: Set<String>, val strokes: List<InkStroke>)

    /** Only [ids] again from the core (I/O thread): the page's other strokes stay as they are. */
    private fun reloadSome(h: SheetHandle, ids: Collection<String>) = Changed(ids.toHashSet(), inkStrokes(h.strokesById(ids.toList())))

    /** [r]'s strokes in the places of the ones asked for (one the core no longer has goes). */
    /** Puts [r] into [st] and tells the screen (push the undo step first: the bar reads it then). */
    private fun applySome(st: SheetState, r: Result<Changed>) {
        val c = r.getOrNull() ?: return
        val byId = c.strokes.associateBy { it.id }
        val out = ArrayList<InkStroke>(st.strokes.size)
        for (s in st.strokes) if (s.id !in c.ids) out += s else byId[s.id]?.let { out += it }
        st.strokes = out
        st.handle?.let { h -> st.images = runCatching { h.images() }.getOrDefault(st.images); st.tapes = tapesOf(h) }
        // Text boxes moved, turned or deleted with a selection come back as they are now.
        if (st.texts.any { it.id in c.ids }) st.handle?.let { h -> st.texts = runCatching { h.textBoxesWithBody(st.pageWidth) }.getOrDefault(st.texts) }
        st.hidden.clear()
        st.floating = emptySet()
        st.invalidateNode()
        onChanged()
    }

    private fun applyReload(st: SheetState, r: Result<List<InkStroke>>) {
        r.getOrNull()?.let {
            st.strokes = it.toMutableList()
            st.trimmed = false
            st.handle?.let { h -> st.images = runCatching { h.images() }.getOrDefault(st.images); st.tapes = tapesOf(h) }
            st.hidden.clear()
            st.floating = emptySet()
            st.invalidateNode()
            onChanged()
        }
    }

    private fun pushUndo(sheetId: String) = pushUndo(listOf(sheetId))

    /** A page edit went into the notebook's page history: one step in the same timeline. */
    private fun pushPageStep() {
        undoStack.addLast(Step(emptyList(), pages = true))
        while (undoStack.size > 500) undoStack.removeFirst()
        redoStack.clear()
        onUndoState?.invoke()
    }

    /** Runs page edit [edit] in the background, then a step for it (if it worked and changed
     *  something: a name confirmed unchanged is none, its undo would take back an older edit)
     *  and [then]. */
    private fun <T> pageEdit(edit: () -> T, then: (Result<T>) -> Unit) {
        var recorded = false
        N0te.background({ edit().also { recorded = nb.lastStepRecorded(); nb.save() } }) { r ->
            if (r.isSuccess && recorded) pushPageStep()
            refreshOutline { then(r) }
        }
    }

    private fun pushUndo(sheets: List<String>) {
        undoStack.addLast(Step(sheets))
        while (undoStack.size > 500) undoStack.removeFirst()
        redoStack.clear()
        // Many edits tell the screen before their step is here (erasing, recolouring, a line's
        // style): the undo button would stay grey until the next change.
        onUndoState?.invoke()
    }

    /** Called when an undo step was added (the bar's undo / redo buttons follow). */
    var onUndoState: (() -> Unit)? = null

    /**
     * The paint bucket on sheet [sheetId] (core fill::region_of): the samples of the fill a tap
     * at ([x], [y]) makes within [area], empty when it isn't closed; [done] on the main thread.
     */
    fun fillRegion(sheetId: String, x: Float, y: Float, area: List<Float>, done: (ByteArray) -> Unit) {
        val st = state(sheetId)
        val skip = st.hidden.toList()
        withHandle(st) { h -> N0te.background({ h.fillRegion(x, y, area, 3f, skip) }) { r -> r.getOrNull()?.let(done) } }
    }

    private fun withHandle(st: SheetState, f: (SheetHandle) -> Unit) {
        st.handle?.let(f) ?: run {
            // Not loaded yet (drawn right after opening): load, then do it. At the width the
            // page was laid out at (a text page's body wraps in it), not A4's.
            ensureLoaded(st.id, st.pageWidth)
            N0te.io.execute { N0te.main.post { st.handle?.let(f) } }
        }
    }

    /**
     * [withHandle] for a change: the sheet counts as changed at once, so a [flush] right after
     * (the app paused) saves it behind the change on the one I/O thread. It used to count only
     * when the change came back, so a stroke still on its way when the app was left was saved
     * only by the next scheduled save — gone if Android ended the app before that.
     */
    private fun withEdit(st: SheetState, f: (SheetHandle) -> Unit) {
        if (st.handle != null) dirty += st.id
        withHandle(st, f)
    }

    // --- pkg2 Q: from the web, with its source (WebSources.kt) ------------------------------------

    /** A picture from the web with its source (one undo step); [then] gets its id. */
    fun addImageFrom(sheetId: String, blob: String, x: Float, y: Float, w: Float, h: Float, src: uniffi.n0te_ffi.FfiSource, then: (String) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ hd.addImageFrom(blob, x, y, w, h, src).also { st.images = hd.images() } }) { r ->
                r.getOrNull()?.let { id -> st.invalidateNode(); pushUndo(sheetId); markDirty(sheetId); onChanged(); then(id) }
            }
        }
    }

    /** A text box from the web (a quote, a card, a plain link: [add] makes it on the handle), one undo step; [then] gets its id. */
    fun addFromWeb(sheetId: String, add: (SheetHandle) -> String, then: (String) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ add(hd).let { id -> id to hd.textBoxesWithBody(st.pageWidth) } }) { r ->
                r.getOrNull()?.let { (id, texts) ->
                    st.texts = texts
                    st.invalidateNode(); pushUndo(sheetId); markDirty(sheetId); onChanged(); then(id)
                }
            }
        }
    }

    /** "Ganze Seite als Seiten" with the web page's source and text (for the "Quellen" and the search). */
    fun addWholePagesFrom(place: String, plan: uniffi.n0te_ffi.FfiWholePlan, blobs: List<String>, paper: FfiBackground, caption: String, src: uniffi.n0te_ffi.FfiSource?, textJson: String, pxPerCss: Float, then: (Result<List<String>>) -> Unit) {
        pageEdit({ nb.addWholePagesFrom(place, plan, blobs, paper, caption, src, textJson, pxPerCss) }) { r -> then(r) }
    }

    /** "Quellen": the notebook's sources (saved first: what was just put in counts). */
    fun sources(then: (List<uniffi.n0te_ffi.FfiCited>) -> Unit) {
        flush()
        N0te.background({ nb.sources() }) { r -> then(r.getOrDefault(emptyList())) }
    }

    /** "Als Seite einfügen": the sources as a text page at the end (one step of the undo timeline); [then] gets its sheet id. */
    fun addSourcesPage(then: (Result<String>) -> Unit) {
        flush()
        pageEdit({ nb.addSourcesPage() }) { r -> then(r) }
    }

    /** A live web page's source and the text it shows (no undo step). */
    fun setWebPage(sheetId: String, src: uniffi.n0te_ffi.FfiSource, textJson: String, viewW: Float, pageW: Float, pageH: Float) {
        val st = state(sheetId)
        withEdit(st) { hd -> N0te.background({ hd.setWebPage(src, textJson, viewW, pageW, pageH) }) { r -> if (r.getOrDefault(false)) markDirty(sheetId) } }
    }

    // --- live web pages (LivePages) -------------------------------------------------------------

    /** Stores [jpeg] as web page [sheetId]'s picture over its [w] × [h] page (no undo step); [then] gets its blob (null: not stored). */
    fun setWebSnapshot(sheetId: String, jpeg: ByteArray, w: Float, h: Float, then: (String?) -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ N0te.library.putBlob(jpeg).also { hd.setWebSnapshot(it, w, h) } }) { r ->
                val blob = r.getOrNull()
                if (blob != null) { st.invalidateNode(); markDirty(sheetId); onChanged() }
                then(blob)
            }
        }
    }

    /** Web page [node] shows [url] now: "Adresse ändern" as a page-history step ([step]), or where it went inside, quietly. */
    fun setWebUrl(node: String, url: String, step: Boolean) {
        if (step) pageEdit({ nb.setWebUrl(node, url, true) }) {}
        else N0te.background({ nb.setWebUrl(node, url, false); nb.save(); SyncHub.notifyChanged(nb.id()) }) { if (it.isSuccess) refreshOutline() }
    }

    /** "Als Bild festhalten": web page [node] becomes an ordinary page, its last picture an ordinary picture on it. */
    fun freezeWeb(node: String, sheetId: String, then: () -> Unit = {}) {
        val st = state(sheetId)
        withEdit(st) { hd ->
            N0te.background({ hd.freezeWebSnapshot() }) { r ->
                if (r.isSuccess) { st.handle?.let { h -> st.images = runCatching { h.images() }.getOrDefault(st.images) }; st.invalidateNode(); markDirty(sheetId) }
                pageEdit({ nb.unweb(node) }) { then() }
            }
        }
    }

    // --- structure ---------------------------------------------------------------------------

    /** Inserts a new main sheet after the main sheet [afterNode] (or at the end). */
    fun addSheetAfter(afterNode: String?, spec: FfiSheetSpec, then: (String) -> Unit = {}) {
        pageEdit({
            val (parent, index) = positionAfter(afterNode)
            nb.addSheet(parent, index, spec)
        }) { r -> r.getOrNull()?.let { then(it[1]) } }
    }

    fun addSideSheet(mainNode: String, right: Boolean, spec: FfiSheetSpec, then: (String) -> Unit = {}) {
        pageEdit({ nb.addSideSheet(mainNode, right, UInt.MAX_VALUE, spec) }) { r -> r.getOrNull()?.let { then(it[1]) } }
    }

    /** A new group after [afterNode]; [then] gets its node (to name it right away). */
    fun addGroupAfter(afterNode: String?, title: String, then: (String) -> Unit = {}) {
        pageEdit({
            val (parent, index) = positionAfter(afterNode)
            nb.addGroup(parent, index, title)
        }) { r -> r.getOrNull()?.let(then) }
    }

    /** A new group or page at the end of [group] (unfolds it). */
    fun addGroupIn(group: String, title: String, then: (String) -> Unit = {}) {
        pageEdit({ nb.setCollapsed(group, false); nb.addGroup(group, UInt.MAX_VALUE, title) }) { r -> r.getOrNull()?.let(then) }
    }

    fun addSheetIn(group: String, spec: FfiSheetSpec, then: (String) -> Unit = {}) {
        pageEdit({ nb.setCollapsed(group, false); nb.addSheet(group, UInt.MAX_VALUE, spec) }) { r -> r.getOrNull()?.let { then(it[1]) } }
    }

    /** Marks a page to find again (or not). */
    fun setMarked(node: String, on: Boolean) {
        marked = if (on) marked + node else marked - node
        onChanged()
        N0te.background({ nb.setMarked(node, on); nb.save() }) { refreshOutline() }
    }

    /** Folds or unfolds several groups at once (one save). */
    fun setCollapsedAll(groups: List<String>, collapsed: Boolean, then: (() -> Unit)? = null) {
        if (groups.isEmpty()) return
        N0te.background({ groups.forEach { nb.setCollapsed(it, collapsed) }; nb.save() }) { refreshOutline(then) }
    }

    fun setCollapsed(group: String, collapsed: Boolean) {
        N0te.background({ nb.setCollapsed(group, collapsed); nb.save() }) { refreshOutline() }
    }

    fun rename(node: String, title: String) {
        pageEdit({ nb.setNodeTitle(node, title) }) {}
    }

    fun deleteNode(node: String, then: () -> Unit = {}) {
        pageEdit({ nb.deleteNode(node) }) { then() }
    }

    /** "In Seiten umwandeln": what board [sheetId] becomes ([w] 0: one page), see BoardPages.describe. */
    fun boardPlan(sheetId: String, w: Float, h: Float, done: (List<Float>) -> Unit) {
        N0te.background({ nb.boardPlan(sheetId, w, h) }) { r -> done(r.getOrDefault(emptyList())) }
    }

    /** Board [node] (sheet [sheetId]) becomes pages, one step of the undo timeline. Then the first new sheet (null: it failed). */
    fun boardToPages(node: String, sheetId: String, w: Float, h: Float, bg: FfiBackground, spacing: Float, then: (Result<String?>) -> Unit) {
        pageEdit({ nb.boardToPages(node, sheetId, w, h, bg, spacing).firstOrNull() }) { r -> then(r) }
    }

    /**
     * The "Rückgängig" of a delete just made (the page returns with its side pages and content):
     * the notebook's last page edit, out of the undo timeline.
     */
    fun undoDelete(done: (Boolean) -> Unit = {}) {
        undoStack.indexOfLast { it.pages }.takeIf { it >= 0 }?.let { undoStack.removeAt(it) }
        onUndoState?.invoke()
        N0te.background({ nb.pageUndo().also { if (it) nb.save() } }) { r -> refreshOutline { done(r.getOrDefault(false)) } }
    }

    fun moveNode(node: String, parent: String?, index: Int) {
        pageEdit({ nb.moveNode(node, parent, index.toUInt()) }) {}
    }

    /** Imports a PDF (one sheet per page) at [place]: "start", "end" or "after:<node>" (core `import::position`). */
    fun importPdfAt(bytes: ByteArray, place: String, then: (Result<Int>) -> Unit) {
        val svc = N0te.pdf ?: return then(Result.failure(IllegalStateException("PDF nicht verfügbar")))
        pageEdit({
            val at = nb.importPlace(place)
            nb.importPdf(svc, bytes, at.parent, at.index, Settings.pdfChapterDepth).size
        }) { r -> then(r) }
    }

    /** The pages of a whole web page (WebInto.kt) at [place], one step of the undo timeline; [then] gets the new sheet ids. */
    fun addWholePages(place: String, plan: uniffi.n0te_ffi.FfiWholePlan, blobs: List<String>, paper: FfiBackground, caption: String, then: (Result<List<String>>) -> Unit) {
        pageEdit({ nb.addWholePages(place, plan, blobs, paper, caption) }) { r -> then(r) }
    }

    /** Imports a PDF (one sheet per page) right after the main sheet [afterNode]. */
    fun importPdfAfter(bytes: ByteArray, afterNode: String?, then: (Result<Int>) -> Unit) {
        val svc = N0te.pdf ?: return then(Result.failure(IllegalStateException("PDF nicht verfügbar")))
        pageEdit({
            val (parent, index) = positionAfter(afterNode)
            nb.importPdf(svc, bytes, parent, index, Settings.pdfChapterDepth).size
        }) { r -> then(r) }
    }

    /**
     * Turns pages ([nodes], main or side sheets) by [quarters] quarter turns clockwise (−1: one
     * back) with everything on them, PDF pages too (core turn_pages; boards and PDF pages with
     * inserted space stay). One step of the undo timeline, which turns them back. [then] gets
     * what turned (null if it failed).
     */
    fun turnPages(nodes: List<String>, quarters: Int, record: Boolean = true, then: (uniffi.n0te_ffi.FfiTurned?) -> Unit = {}) {
        if (nodes.isEmpty()) return then(null)
        commitPendingTexts()
        val loaded = sheets.values.filter { it.handle != null }.associateBy { it.id }
        N0te.background({
            val r = nb.turnPages(nodes, quarters)
            nb.save()
            // Pages on screen read their content again (the core turned it in their handles).
            r to r.sheets.mapNotNull { id -> loaded[id]?.let { st -> val h = st.handle!!; Triple(st, reloadStrokes(h), h.textBoxesWithBody(st.pageWidth)) } }
        }) { res ->
            val (r, reloads) = res.getOrNull() ?: return@background then(null)
            for ((st, strokes, texts) in reloads) { st.texts = texts; applyReload(st, Result.success(strokes)) }
            if (record && r.sheets.isNotEmpty()) {
                // Only the pages that turned: undo must not turn one that refused.
                undoStack.addLast(Step(emptyList(), turn = r.nodes to quarters))
                while (undoStack.size > 500) undoStack.removeFirst()
                redoStack.clear()
                onUndoState?.invoke()
            }
            refreshOutline { then(r) }
        }
    }

    /** Deletes several pages or groups as ONE step of the undo timeline; [then] gets how many went. */
    fun deleteNodes(nodes: List<String>, then: (Int) -> Unit = {}) {
        pageEdit({ nb.deleteNodes(nodes).toInt() }) { r -> then(r.getOrDefault(0)) }
    }

    /** Moves several main pages (in their order) to [index] under [parent] (null: the main column) as ONE step. */
    fun moveNodes(nodes: List<String>, parent: String?, index: Int, then: (Int) -> Unit = {}) {
        pageEdit({ nb.moveNodes(nodes, parent, index.toUInt()).toInt() }) { r -> then(r.getOrDefault(0)) }
    }

    /** Changes the paper of sheets ([nodes], main or side sheets), then relayouts. */
    fun setPaper(nodes: List<String>, bg: FfiBackground, spacing: Float) {
        pageEdit({ nb.setPaperOf(nodes, bg, spacing) }) {}
    }

    /** What would stick out of [nodes] at [width] × [height] (open pages count unsaved strokes). */
    fun outside(nodes: List<String>, width: Float, height: Float, then: (uniffi.n0te_ffi.FfiOutside?) -> Unit) {
        N0te.background({ nb.outside(nodes, width, height) }) { r -> then(r.getOrNull()) }
    }

    /** Changes the size of sheets ([nodes]; PDF pages and boards refuse), then relayouts. */
    fun setSize(nodes: List<String>, width: Float, height: Float, then: (Int) -> Unit = {}) {
        pageEdit({ nb.setSizeOf(nodes, width, height).toInt() }) { r -> then(r.getOrDefault(0)) }
    }

    /** Every plain page of the notebook (main and side sheets; no PDF pages, no boards). */
    fun allPlainSheetNodes(then: (List<String>) -> Unit) {
        N0te.background({
            nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>().flatMap { r ->
                (r.left.map { it.node to it.spec } + (r.node to r.spec) + r.right.map { it.node to it.spec })
            }.filter { (_, spec) -> spec.pdfBlob == null && spec.width > 0f }.map { it.first }
        }) { r -> r.getOrNull()?.let(then) }
    }

    /** The whole outline, also inside folded groups. */
    fun allRows(then: (List<FfiOutlineRow>) -> Unit) {
        N0te.background({ nb.outline(true) }) { r -> r.getOrNull()?.let(then) }
    }

    /** "Seiten teilen" (1.0): exports [sheetIds] exactly in that order to [file], with [videos] as the dialog says. */
    fun exportListed(sheetIds: List<String>, file: java.io.File, videos: uniffi.n0te_ffi.FfiVideoExport?, then: (Result<Int>) -> Unit) {
        val svc = N0te.pdf ?: return then(Result.failure(IllegalStateException("PDF nicht verfügbar")))
        flush()
        N0te.background({ nb.exportListedToFile(svc, sheetIds, file.absolutePath, videos).toInt() }, then)
    }

    /** Exports [sheetIds] (null: all) to [file]; [sidesAtEnd]: side pages after all main pages, else right after theirs. */
    fun exportPdf(sheetIds: List<String>?, file: java.io.File, sidesAtEnd: Boolean, videos: uniffi.n0te_ffi.FfiVideoExport? = null, then: (Result<Int>) -> Unit) {
        val svc = N0te.pdf ?: return then(Result.failure(IllegalStateException("PDF nicht verfügbar")))
        flush()
        // pkg2 V: with videos as the export dialog says (links, attached files, playable).
        N0te.background({ (if (videos != null) nb.exportPdfToFileVideos(svc, sheetIds, sidesAtEnd, file.absolutePath, videos) else nb.exportPdfToFile(svc, sheetIds, sidesAtEnd, file.absolutePath)).toInt() }, then)
    }

    /** Where a node sits: its parent group (null = main column), index and the siblings (I/O thread). */
    private class Position(val parent: String?, val index: Int, val siblings: List<Pair<String, Boolean>>)

    private fun positionOf(node: String): Position? {
        val all = nb.outline(true)
        val stack = ArrayList<String>()
        val children = HashMap<String?, MutableList<Pair<String, Boolean>>>()
        var found: Pair<String?, Int>? = null
        for (row in all) {
            val depth = when (row) { is FfiOutlineRow.Group -> row.depth.toInt(); is FfiOutlineRow.Sheet -> row.depth.toInt() }
            while (stack.size > depth) stack.removeAt(stack.size - 1)
            val parent = stack.lastOrNull()
            val id = when (row) { is FfiOutlineRow.Group -> row.node; is FfiOutlineRow.Sheet -> row.node }
            val list = children.getOrPut(parent) { ArrayList() }
            if (id == node) found = parent to list.size
            list += id to (row is FfiOutlineRow.Group)
            if (row is FfiOutlineRow.Group) stack += row.node
        }
        val (parent, index) = found ?: return null
        return Position(parent, index, children[parent].orEmpty())
    }

    /**
     * Moves a page or group: "up"/"down" among its siblings, "out" of its group (after it), or
     * "into" the group right above it (at its end).
     */
    fun move(node: String, how: String) {
        N0te.background({
            val pos = positionOf(node) ?: return@background
            when (how) {
                "up" -> if (pos.index > 0) nb.moveNode(node, pos.parent, (pos.index - 1).toUInt())
                "down" -> if (pos.index < pos.siblings.size - 1) nb.moveNode(node, pos.parent, (pos.index + 1).toUInt())
                "out" -> pos.parent?.let { g -> positionOf(g)?.let { gp -> nb.moveNode(node, gp.parent, (gp.index + 1).toUInt()) } }
                "into" -> pos.siblings.getOrNull(pos.index - 1)?.takeIf { it.second }?.let { (g, _) -> nb.moveNode(node, g, UInt.MAX_VALUE) }
            }
            nb.save()
        }) { refreshOutline() }
    }

    /** Parent and index for inserting right after [afterNode] (I/O thread). */
    private fun positionAfter(afterNode: String?): Pair<String?, UInt> {
        if (afterNode == null) return null to UInt.MAX_VALUE
        // Walk the full tree to find the node's parent group and position.
        val all = nb.outline(true)
        val stack = ArrayList<Pair<String?, Int>>() // (group node, depth)
        val counters = HashMap<String?, Int>()
        for (row in all) {
            val depth = when (row) { is FfiOutlineRow.Group -> row.depth.toInt(); is FfiOutlineRow.Sheet -> row.depth.toInt() }
            while (stack.size > depth) stack.removeAt(stack.size - 1)
            val parent = stack.lastOrNull()?.first
            val idx = counters.getOrDefault(parent, 0)
            counters[parent] = idx + 1
            val node = when (row) { is FfiOutlineRow.Group -> row.node; is FfiOutlineRow.Sheet -> row.node }
            if (node == afterNode) return parent to (idx + 1).toUInt()
            if (row is FfiOutlineRow.Group) stack += row.node to depth
        }
        return null to UInt.MAX_VALUE
    }

    // --- saving -------------------------------------------------------------------------------

    private fun markDirty(sheetId: String) {
        dirty += sheetId
        scheduleSave()
        indexSoon(sheetId)
    }

    // --- handwriting: read for search, headings ------------------------------------------------

    /** Every page's headings (page order, top to bottom), for the outline. */
    var headings: List<uniffi.n0te_ffi.FfiPageHeading> = emptyList(); private set
    private val indexTimers = HashMap<String, Runnable>()

    /** Reads [sheetId]'s handwriting again once the pen has rested on it for a while. */
    fun indexSoon(sheetId: String) {
        if (!Settings.handwritingSearch || !Handwriting.ready) return
        indexTimers.remove(sheetId)?.let { N0te.main.removeCallbacks(it) }
        val r = Runnable {
            indexTimers.remove(sheetId)
            val h = sheets[sheetId]?.handle ?: return@Runnable
            Handwriting.worker.execute {
                val changed = runCatching { Handwriting.indexSheet(h) }.getOrDefault(false)
                if (changed) N0te.main.post { quietDirty += sheetId; scheduleSave() }
            }
        }
        indexTimers[sheetId] = r
        N0te.main.postDelayed(r, 3000)
    }

    /**
     * Reads every page of the notebook that isn't read yet, one after the other in the
     * background (pages not open here through a handle of their own, saved right after).
     */
    fun indexAll() {
        if (!Settings.handwritingSearch || !Handwriting.ready) return
        Handwriting.worker.execute {
            val ids = runCatching { nb.outline(true).filterIsInstance<FfiOutlineRow.Sheet>().flatMap { r -> r.left.map { it.sheetId } + r.sheetId + r.right.map { it.sheetId } } }.getOrDefault(emptyList())
            for (id in ids) {
                if (!Settings.handwritingSearch) break
                // (From the thread-safe map: [sheets] belongs to the main thread.)
                val open = handles[id]?.takeIf { id in viewing }
                if (open != null) {
                    if (runCatching { Handwriting.indexSheet(open) }.getOrDefault(false)) N0te.main.post { quietDirty += id; scheduleSave() }
                } else {
                    // Through the one handle of the page (see [handles]): the page may be opened to draw on meanwhile.
                    runCatching { withReaderHandle(id) { h -> if (Handwriting.indexSheet(h)) { h.saveQuiet(); SyncHub.notifyChanged(nb.id()) } } }
                }
            }
        }
    }

    /** Where [query]'s words are in this notebook (handwriting, typed text, headings, PDFs). */
    fun search(query: String, then: (List<uniffi.n0te_ffi.FfiSearchHit>) -> Unit) {
        commitPendingTexts()
        N0te.background({ nb.search(query, N0te.pdf) }) { r -> then(r.getOrDefault(emptyList())) }
    }

    /** Re-reads every page's headings (for the outline). */
    /** A reading of the headings is under way / another is due after it (things changed meanwhile). */
    private var headingsBusy = false
    private var headingsAgain = false

    /**
     * Reads every page's headings again, on a thread of its own: it reads every page of the
     * notebook from disk, and on the I/O thread it held up the pages being opened (and every
     * undo) until it was done. One reading at a time; asked again meanwhile, one more after it.
     */
    fun refreshHeadings() {
        if (headingsBusy) { headingsAgain = true; return }
        headingsBusy = true
        N0te.slowly({ nb.headings() }) { r ->
            headingsBusy = false
            r.getOrNull()?.let { headings = it; onChanged() }
            if (headingsAgain) { headingsAgain = false; refreshHeadings() }
        }
    }

    /** What the handwriting recogniser read in [ids] on [sheetId] (to suggest a heading's words). */
    /** What handwriting → text got: the lines read (top to bottom), the strokes that were read, the writing's height. */
    class ReadLines(val lines: List<String>, val read: List<String>, val lineHeight: Float)

    /**
     * Reads the handwriting among [ids] on [sheetId] line by line, fresh (selection → text): the
     * strokes grouped into lines of writing, each line read with the one before as context.
     * Drawings among them aren't writing and stay out. On the main thread [then].
     */
    fun readLines(sheetId: String, ids: Collection<String>, then: (ReadLines) -> Unit) {
        val h = sheets[sheetId]?.handle ?: return then(ReadLines(emptyList(), emptyList(), 0f))
        val set = ids.toSet()
        N0te.background({
            val boxes = h.strokeBoxes().filter { it.id in set && it.kind.toInt() != 2 }.map { InkLines.Box(it.id, it.x0, it.y0, it.x1, it.y1) }
            val lines = InkLines.group(boxes).sortedWith(compareBy({ it.minOf { b -> b.y0 } }, { it.minOf { b -> b.x0 } }))
            val out = ArrayList<String>(); val read = ArrayList<String>(); val heights = ArrayList<Float>()
            var before = ""
            for (line in lines) {
                val lineIds = line.sortedBy { it.x0 }.map { it.id }
                val strokes = runCatching { h.strokeData(lineIds) }.getOrNull()?.map { Handwriting.floatsLE(it.samples) } ?: continue
                val x0 = line.minOf { it.x0 }; val y0 = line.minOf { it.y0 }; val x1 = line.maxOf { it.x1 }; val y1 = line.maxOf { it.y1 }
                val text = Handwriting.read(strokes, before, x1 - x0, y1 - y0).firstOrNull()?.takeIf { it.isNotBlank() } ?: continue
                out += text; read += lineIds; heights += y1 - y0; before = text
            }
            ReadLines(out, read, heights.sorted().getOrElse(heights.size / 2) { 0f })
        }) { r -> then(r.getOrDefault(ReadLines(emptyList(), emptyList(), 0f))) }
    }

    /**
     * Turns the lines of handwriting among [ids] level, each about its middle (slopes under 0.6°
     * or over 30° stay); [then] with how many lines turned.
     */
    fun straighten(sheetId: String, ids: Collection<String>, then: (Int) -> Unit) {
        val h = sheets[sheetId]?.handle ?: return then(0)
        val set = ids.toSet()
        N0te.background({
            val boxes = h.strokeBoxes().filter { it.id in set && it.kind.toInt() != 2 }.map { InkLines.Box(it.id, it.x0, it.y0, it.x1, it.y1) }
            InkLines.group(boxes).mapNotNull { line ->
                val lineIds = line.map { it.id }
                val strokes = runCatching { h.strokeData(lineIds) }.getOrNull()?.map { Handwriting.floatsLE(it.samples) } ?: return@mapNotNull null
                val a = InkLines.slope(strokes) ?: return@mapNotNull null
                if (kotlin.math.abs(a) < Math.toRadians(0.6).toFloat() || kotlin.math.abs(a) > Math.toRadians(30.0).toFloat()) return@mapNotNull null
                val cx = (line.minOf { it.x0 } + line.maxOf { it.x1 }) / 2; val cy = (line.minOf { it.y0 } + line.maxOf { it.y1 }) / 2
                Triple(lineIds, floatArrayOf(cx, cy), a)
            }
        }) { r ->
            val turns = r.getOrDefault(emptyList())
            if (turns.isEmpty()) return@background then(0)
            var left = turns.size
            for ((lineIds, c, a) in turns) spin(sheetId, lineIds, c[0], c[1], kotlin.math.cos(a), -kotlin.math.sin(a)) { if (--left == 0) then(turns.size) }
        }
    }

    fun readText(sheetId: String, ids: Collection<String>, then: (String) -> Unit) {
        val h = sheets[sheetId]?.handle ?: return then("")
        val set = ids.toSet()
        N0te.background({ h.indexLines().filter { l -> l.strokes.any { it in set } }.joinToString(" ") { it.text } }) { r -> then(r.getOrDefault("")) }
    }

    /** Marks [ids] on [sheetId] as a heading reading [text] (one undo step). */
    fun addHeading(sheetId: String, ids: Collection<String>, text: String) {
        val st = state(sheetId)
        withEdit(st) { h -> N0te.background({ h.addHeading(text, ids.toList()) }) { if (it.isSuccess) pushUndo(sheetId); dirty += sheetId; scheduleSave(); refreshHeadings() } }
    }

    /** The heading [ids] on [sheetId] already belong to, if any (to rename or unmark it). */
    fun headingOf(sheetId: String, ids: Collection<String>, then: (uniffi.n0te_ffi.FfiHeading?) -> Unit) {
        val h = sheets[sheetId]?.handle ?: return then(null)
        val set = ids.toSet()
        N0te.background({ h.headings().firstOrNull { hd -> hd.strokes.any { it in set } } }) { r -> then(r.getOrNull()) }
    }

    fun setHeadingText(sheetId: String, id: String, text: String) {
        val st = state(sheetId)
        withEdit(st) { h -> N0te.background({ h.setHeadingText(id, text) }) { if (it.isSuccess) pushUndo(sheetId); dirty += sheetId; scheduleSave(); refreshHeadings() } }
    }

    fun removeHeading(sheetId: String, id: String) {
        val st = state(sheetId)
        withEdit(st) { h -> N0te.background({ h.removeHeading(id) }) { if (it.isSuccess) pushUndo(sheetId); dirty += sheetId; scheduleSave(); refreshHeadings() } }
    }

    private fun scheduleSave() {
        if (saveScheduled) return
        saveScheduled = true
        // Connected (live): soon, so the laptop sees it quickly; otherwise batch more.
        N0te.main.postDelayed({ saveScheduled = false; flush() }, if (SyncHub.online) 350L else 1200L)
    }

    /** Writes every changed sheet now (also on pause). */
    fun flush() {
        commitPendingTexts()
        val ids = dirty.toList()
        val quiet = (quietDirty - dirty).toList()
        dirty.clear()
        quietDirty.clear()
        val handles = ids.mapNotNull { sheets[it]?.handle }
        val quietHandles = quiet.mapNotNull { sheets[it]?.handle }
        val saveNb = nbDirty
        nbDirty = false
        if (handles.isEmpty() && quietHandles.isEmpty() && !saveNb) return
        N0te.io.execute {
            handles.forEach { runCatching { it.save() } }
            quietHandles.forEach { runCatching { it.saveQuiet() } }
            if (saveNb) runCatching { nb.save() }
            SyncHub.notifyChanged(nb.id())
        }
    }

    /**
     * Another device changed this notebook: merge what the sync engine saved into the open
     * documents, re-read the outline (if [index]) and the [changed] sheets (all if empty).
     * [then] gets the reloaded sheet ids.
     */
    fun refreshFromDisk(index: Boolean, changed: List<String>, then: (List<String>) -> Unit = {}) {
        val targets = (if (changed.isEmpty()) sheets.keys.toList() else changed).mapNotNull { id -> sheets[id]?.takeIf { it.handle != null } }
        N0te.background({
            val outline = runCatching { nb.refresh() }.getOrDefault(false)
            val reloaded = targets.mapNotNull { st ->
                val h = st.handle ?: return@mapNotNull null
                if (runCatching { h.refresh() }.getOrDefault(false)) Triple(st, reloadStrokes(h), h.textBoxesWithBody(st.pageWidth)) to
                    (runCatching { h.images() }.getOrNull() to tapesOf(h)) else null
            }
            outline to reloaded
        }) { r ->
            val (outline, loaded) = r.getOrNull() ?: return@background
            val reloaded = loaded.map { it.first }
            for ((one, objects) in loaded) {
                val (st, strokes, texts) = one
                st.strokes = strokes.toMutableList()
                st.trimmed = false
                // Pictures and masking tape laid, moved or taken off elsewhere show too.
                objects.first?.let { st.images = it }
                st.tapes = objects.second
                // What is still being typed here stays on screen (it is written in a moment).
                st.texts = texts.map { b -> pendingText[st.id to b.id]?.let { b.copy(text = it) } ?: b }
                st.hidden.clear()
                st.invalidateNode()
            }
            if (index || outline) refreshOutline() else { onChanged(); if (reloaded.isNotEmpty()) refreshHeadings() }
            // Written elsewhere (the laptop): read here too.
            reloaded.forEach { indexSoon(it.first.id) }
            then(reloaded.map { it.first.id })
        }
    }

    companion object {
        const val A4_W = 595f
        /** Strokes held for drawing before pages long out of view let go of theirs (see [trim]). */
        const val KEEP_STROKES = 60_000
        /** How long a page must have been out of every view before it lets go of its strokes. */
        const val TRIM_UNSEEN_MS = 20_000L
        const val TOP = 40f
        const val HEADER_H = 34f
        /** Gap between page rows and between side sheets (settings). */
        val ROW_GAP: Float get() = Settings.pageGapV
        val SIDE_GAP: Float get() = Settings.pageGapH
        const val BOARD_W = 842f
        const val BOARD_H = 595f

        fun boundsOf(f: FloatArray): RectF = pointBounds(f).let { RectF(it[0], it[1], it[2], it[3]) }

        fun defaultSpec(bg: FfiBackground = Settings.defaultPaper) = FfiSheetSpec(595f, 842f, bg, Settings.spacingFor(bg), null, 0u)
        fun boardSpec() = FfiSheetSpec(0f, 0f, FfiBackground.DOTS, Settings.dotSpacing, null, 0u)

        val inkPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    }
}
