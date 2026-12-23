package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.isCtrlPressed
import androidx.compose.ui.input.pointer.isShiftPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiMapColumn
import uniffi.n0te_ffi.FfiMapFrame
import uniffi.n0te_ffi.FfiMapTile
import uniffi.n0te_ffi.FfiPageMap
import uniffi.n0te_ffi.NotebookHandle
import uniffi.n0te_ffi.PageMapHandle
import kotlin.math.roundToInt

/**
 * "Seiten teilen" as a map (1.0, board r3/Seiten2): every page of the notebook as it lies — rows
 * of pages with their side pages in columns, groups framed, boards wide — to pick pages by page,
 * row number, column name, group name, a frame or a preset; at the right (on a phone: under the
 * map) the PDF as it will be, its order to drag by hand; then shared, to the laptop, or given to
 * a web page's file field ("An die Seite geben"). Layout, picking and order: core page_map (the
 * same as n0te Laptop's share_map.rs).
 *
 * The map moves with a finger (two: zoom) and the wheel (Ctrl: zoom), − and +. A tap picks a page;
 * the pen, the mouse or a finger resting first draws a frame that picks all in it.
 */
class SharePick(val map: PageMapHandle, val layout: FfiPageMap, val first: List<String>, val focusRow: Int?) {
    val tiles: Map<String, FfiMapTile> = layout.tiles.associateBy { it.sheetId }
    val marked: List<String> = map.markedIds()

    companion object {
        /** The map of [nb] (a worker thread) with the row of [node] (the page in view, or one of its side pages) picked. */
        fun of(nb: NotebookHandle, node: String?): SharePick {
            val map = nb.pageMap()
            val layout = map.layout()
            val row = node?.let { n -> layout.tiles.firstOrNull { it.node == n }?.row?.toInt() }
            val first = row?.let { layout.rows.getOrNull(it)?.ids }.orEmpty()
            return SharePick(map, layout, first, row)
        }
    }
}

/** What the picker writes and decides, apart from drawing (unit-tested). */
object SharePicks {
    /**
     * "Laptop" is there whenever the PDF is for sharing, n0te Laptop connected or not: it goes
     * through n0bridge, which finds the laptop by itself (without n0bridge: Android's share sheet).
     */
    fun toLaptop(upload: Boolean): Boolean = !upload

    /** A page in the PDF's list: "Seite 3", "2 · links", "2 · rechts 1", "5 · Board". */
    fun label(t: FfiMapTile): String = when {
        t.side == 0 && t.spec.width <= 0f -> "${t.number} · Board"
        t.side == 0 -> "Seite ${t.number}"
        t.side < 0 && t.of > 1u -> "${t.number} · links ${-t.side}"
        t.side < 0 -> "${t.number} · links"
        t.of > 1u -> "${t.number} · rechts ${t.side}"
        else -> "${t.number} · rechts"
    }

    /** The small mark on a page of the map: its number, "L1" / "R2" beside it, "5 · Board". */
    fun mark(t: FfiMapTile): String = when {
        t.side == 0 && t.spec.width <= 0f -> "${t.number} · Board"
        t.side == 0 -> "${t.number}"
        t.side < 0 -> "L${-t.side}"
        else -> "R${t.side}"
    }

    /** "Links", "Links 2" (with more than one), "Seiten", "Rechts 1". */
    fun columnTitle(c: FfiMapColumn): String = when {
        c.side == 0 -> "Seiten"
        c.side < 0 && c.of > 1u -> "Links ${-c.side}"
        c.side < 0 -> "Links"
        c.of > 1u -> "Rechts ${c.side}"
        else -> "Rechts"
    }

    fun groupTitle(f: FfiMapFrame): String = f.title.ifBlank { "Gruppe" }

    /** What kind of page: "Board", "PDF-Seite 3", "Textseite"; a plain page "". */
    fun kind(t: FfiMapTile): String = when {
        t.spec.width <= 0f -> "Board"
        t.spec.pdfBlob != null -> "PDF-Seite ${t.spec.pdfPage + 1u}"
        t.spec.background == FfiBackground.TEXT -> "Textseite"
        else -> ""
    }

    /** A main page's name in the list: its title, else what it is. */
    fun title(t: FfiMapTile): String = t.title.ifBlank { kind(t).ifEmpty { "Seite" } }

    /** "A4 hoch", "Folie 16:9", "Board". */
    fun format(t: FfiMapTile): String = if (t.spec.width <= 0f) "Board" else Formats.describe(t.spec.width, t.spec.height)

    /** Formats are only named in the PDF's list when they differ. */
    fun showFormats(order: List<String>, tiles: Map<String, FfiMapTile>): Boolean = order.mapNotNull { tiles[it] }.map { format(it) }.distinct().size > 1

    /** The picture size drawn for a page [px] wide on screen: a few steps, so zooming doesn't draw it anew each time. */
    fun pictureSize(px: Int): Int = listOf(64, 128, 256, 512).firstOrNull { px <= it } ?: 512

    /** The row of the PDF's list a row dragged from [from] by [dy] (rows [rowPx] tall) is over, of [size]. */
    fun dragTarget(from: Int, dy: Float, rowPx: Float, size: Int): Int = (from + (dy / rowPx).roundToInt()).coerceIn(0, (size - 1).coerceAtLeast(0))

    /** The PDF's button: "7 teilen" (the design's word for sharing); nothing picked: the word. */
    fun shareLabel(n: Int, word: String): String = if (n == 0) word else "$n ${word.replaceFirstChar { it.lowercase() }}"

    /** The groups to list before a row: those of [now] not already open in [before] (depth, node). */
    fun opened(before: List<String>, now: List<String>): List<Pair<Int, String>> {
        var same = 0
        while (same < before.size && same < now.size && before[same] == now[same]) same++
        return now.drop(same).mapIndexed { i, g -> (same + i) to g }
    }
}

/** A corner of at most [max] dp: the design's button radius decides (square designs stay square). */
private fun corner(max: Float) = minOf(Ui.theme.style.button, max)

/** Where the map is on screen: its top left (map units = dp) and zoom; gutters in dp. */
private class MapView(val x: Float, val y: Float, val z: Float, val gl: Float, val gt: Float) {
    fun sx(v: Float) = gl + (v - x) * z
    fun sy(v: Float) = gt + (v - y) * z
    fun toMap(dpX: Float, dpY: Float) = Offset(x + (dpX - gl) / z, y + (dpY - gt) / z)
}

@Composable
fun SharePicker(
    pick: SharePick,
    upload: Boolean,
    /** For a conversation with friends (an [upload] too). */
    friends: Boolean = false,
    picture: @Composable (sheetId: String, px: Int, key: String) -> ImageBitmap?,
    onShare: (order: List<String>, toLaptop: Boolean) -> Unit,
    onClose: () -> Unit,
) {
    var picked by remember(pick) { mutableStateOf(pick.first) }
    var sidesAtEnd by remember { mutableStateOf(Settings.exportSidesAtEnd) }
    var order by remember(pick) { mutableStateOf(pick.map.order(pick.first, Settings.exportSidesAtEnd)) }
    var asList by remember { mutableStateOf(false) }
    val repick: (List<String>) -> Unit = { ids -> order = pick.map.merged(order, ids, sidesAtEnd); picked = ids }
    val toggle: (List<String>) -> Unit = { ids -> repick(uniffi.n0te_ffi.pageMapToggle(picked, ids)) }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        N0teType {
            BoxWithConstraints(Modifier.fillMaxSize().padding(12.dp)) {
                val wide = maxWidth >= 760.dp
                val sheetH = (maxHeight * 0.45f).coerceIn(200.dp, 300.dp)
                Column(Modifier.fillMaxSize().panel()) {
                    TopBar(pick, upload, friends, picked, repick, onClose, wide)
                    Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                    val pane: @Composable (Modifier) -> Unit = { m ->
                        if (asList) PageList(pick, picked, order, toggle, m) else PageMapPane(pick, picked, order, toggle, picture, m)
                        Box(m) {
                            Row(Modifier.align(Alignment.BottomStart).padding(14.dp)) { ViewSwitch(asList) { asList = it } }
                        }
                    }
                    val panel: @Composable (Modifier, Boolean) -> Unit = { m, narrow ->
                        OrderPanel(pick, order, { order = it }, { id, px -> picture(id, px, "pdf:$id") }, sidesAtEnd, { on ->
                            sidesAtEnd = on
                            Settings.set("export_sides_at_end", on)
                            // The order as the notebook has it then (a hand-made one starts over).
                            order = pick.map.order(picked, on)
                        }, upload, friends, narrow, m, onShare)
                    }
                    if (wide) Row(Modifier.weight(1f)) {
                        Box(Modifier.weight(1f).fillMaxHeight()) { pane(Modifier.fillMaxSize()) }
                        Box(Modifier.width(1.dp).fillMaxHeight().background(Ui.Border))
                        panel(Modifier.width(300.dp).fillMaxHeight(), false)
                    } else Column(Modifier.weight(1f)) {
                        Box(Modifier.weight(1f).fillMaxWidth()) { pane(Modifier.fillMaxSize()) }
                        Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                        panel(Modifier.fillMaxWidth().height(sheetH), true)
                    }
                }
            }
        }
    }
}

/** "seiten teilen", the presets as chips (the chosen one filled), ✕; narrow: the chips in a row under the title. */
@Composable
private fun TopBar(pick: SharePick, upload: Boolean, friends: Boolean, picked: List<String>, repick: (List<String>) -> Unit, onClose: () -> Unit, wide: Boolean) {
    val chips = @Composable { m: Modifier ->
        Row(m.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            val now = picked.toSet()
            listOf("Alles" to pick.map.allIds(), "Nur Hauptseiten" to pick.map.mainIds(), "Gemerkte" to pick.marked, "Keine" to emptyList()).forEach { (label, ids) ->
                // Nothing marked: no "Gemerkte".
                if (label == "Gemerkte" && ids.isEmpty()) return@forEach
                MapChip(label, ids.size == now.size && ids.all { it in now }) { repick(ids) }
            }
        }
    }
    val close = @Composable {
        Box(Modifier.padding(start = 6.dp).size(40.dp).clip(RoundedCornerShape(corner(20f).dp)).clickable(onClickLabel = "Schließen") { onClose() }, contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.CLOSE, Ui.Muted, 18.dp)
        }
    }
    val title = if (friends) "Seiten auswählen" else if (upload) "Seiten für die Webseite" else "Seiten teilen"
    if (wide) Row(Modifier.fillMaxWidth().height(62.dp).padding(start = 18.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Heading(title, 21.sp, Modifier.weight(1f).padding(end = 8.dp), oneLine = true)
        chips(Modifier)
        close()
    } else Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 10.dp, bottom = 10.dp)) {
        Row(Modifier.fillMaxWidth().height(54.dp), verticalAlignment = Alignment.CenterVertically) {
            Heading(title, 21.sp, Modifier.weight(1f), oneLine = true)
            close()
        }
        chips(Modifier.fillMaxWidth())
    }
}

@Composable
private fun MapChip(label: String, on: Boolean, onClick: () -> Unit) {
    val st = Ui.theme.style
    Box(Modifier.height(34.dp).clip(RoundedCornerShape(minOf(st.button, 17f).dp))
        .background(if (on) Ui.Chalk else if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
        .clickable(onClickLabel = label, onClick = onClick).padding(horizontal = 13.dp), contentAlignment = Alignment.Center) {
        Text(label, color = if (on) Ui.Black else Ui.Chalk, fontSize = 13.sp, maxLines = 1)
    }
}

/** Map or list, as a small floating switch. */
@Composable
private fun ViewSwitch(asList: Boolean, onPick: (Boolean) -> Unit) {
    val shape = RoundedCornerShape(minOf(Ui.theme.style.button, 18f).dp)
    Row(Modifier.clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).padding(horizontal = 6.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        listOf(false to Glyph.GRID, true to Glyph.LIST).forEach { (list, g) ->
            val on = list == asList
            Box(Modifier.size(26.dp).clip(RoundedCornerShape(corner(13f).dp)).background(if (on) Ui.Chalk else Color.Transparent).clickable(onClickLabel = if (list) "Liste" else "Karte") { onPick(list) },
                contentAlignment = Alignment.Center) { GlyphIcon(g, if (on) Ui.Black else Ui.Chalk, 15.dp) }
        }
    }
}

/** The map: the ground (dots, frames, lines, boards), the pages' pictures, then on top what is picked, the names and numbers. */
@Composable
private fun PageMapPane(
    pick: SharePick, picked: List<String>, order: List<String>, toggle: (List<String>) -> Unit,
    picture: @Composable (sheetId: String, px: Int, key: String) -> ImageBitmap?, modifier: Modifier,
) {
    val limits = remember { uniffi.n0te_ffi.pageMapLimits() }
    val density = LocalDensity.current.density
    val measurer = rememberTextMeasurer(64)
    var cam by remember(pick) { mutableStateOf<FloatArray?>(null) }
    var frame by remember { mutableStateOf<Pair<Offset, Offset>?>(null) }
    BoxWithConstraints(modifier.clipToBounds().background(Ui.Black)) {
        val w = maxWidth.value
        val h = maxHeight.value
        val c = cam ?: run {
            val z = pick.map.fitZoom(w, h)
            val y = pick.focusRow?.let { pick.layout.rows.getOrNull(it)?.y0?.minus(60f) } ?: 0f
            floatArrayOf(0f, y, z)
        }
        val z = c[2].coerceIn(limits.minZoom, limits.maxZoom)
        val xy = pick.map.clampCamera(c[0], c[1], z, w, h)
        val v = MapView(xy[0], xy[1], z, limits.gutterLeft, limits.gutterTop)
        val view by rememberUpdatedState(v)
        val pickedSet = picked.toSet()
        val numbers = remember(order) { order.withIndex().associate { (i, id) -> id to i + 1 } }
        val bold = TextStyle(fontFamily = Voice.titleFont, fontWeight = FontWeight.Bold, fontSize = 12.sp)
        // The groups' names on their frames (dp), also where a tap picks a group.
        val labels = pick.layout.frames.map { f ->
            val tw = measurer.measure(SharePicks.groupTitle(f), bold).size.width / density
            f to Rect(v.sx(f.x0) + 14f, v.sy(f.y0) - 10f, v.sx(f.x0) + 14f + tw + 20f, v.sy(f.y0) + 10f)
        }
        val labelsNow by rememberUpdatedState(labels)
        /** What a tap at [p] (px) means: a column name, a row number, a group's name, a page. */
        fun hit(p: Offset): List<String>? {
            val vv = view
            val (x, y) = p.x / density to p.y / density
            if (y < vv.gt && x >= vv.gl) {
                val pad = 30f * vv.z
                return pick.layout.columns.firstOrNull { x >= vv.sx(it.x0) - pad && x <= vv.sx(it.x1) + pad }?.ids
            }
            if (x < vv.gl && y >= vv.gt) {
                return pick.layout.rows.firstOrNull { r -> val mid = (vv.sy(r.y0) + vv.sy(r.y1)) / 2f; (y >= vv.sy(r.y0) && y <= vv.sy(r.y1)) || kotlin.math.abs(y - mid) <= 16f }?.ids
            }
            labelsNow.lastOrNull { it.second.contains(Offset(x, y)) }?.let { return it.first.ids }
            val m = vv.toMap(x, y)
            return pick.map.tileAt(m.x, m.y)?.let { listOf(it) }
        }
        val gestures = Modifier
            .pointerInput(pick) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val penOrMouse = down.type == PointerType.Stylus || down.type == PointerType.Mouse || down.type == PointerType.Eraser
                    var local = view
                    // 0 not decided, 1 moving the map, 2 drawing a frame, 3 two fingers.
                    var mode = 0
                    while (true) {
                        val ev = awaitPointerEvent()
                        val pressed = ev.changes.filter { it.pressed }
                        if (pressed.isEmpty()) {
                            when (mode) {
                                0 -> hit(down.position)?.let { toggle(it) }
                                2 -> frame?.let { (a, b) ->
                                    val p = local.toMap(a.x / density, a.y / density)
                                    val q = local.toMap(b.x / density, b.y / density)
                                    toggle(pick.map.inFrame(p.x, p.y, q.x, q.y))
                                }
                            }
                            frame = null
                            break
                        }
                        if (pressed.size >= 2 && mode != 2) {
                            // Two fingers: zoom about the point between them, and move.
                            mode = 3
                            val f = ev.calculateZoom()
                            val pan = ev.calculatePan()
                            val at = ev.calculateCentroid(useCurrent = true)
                            val anchor = local.toMap((at.x - pan.x) / density, (at.y - pan.y) / density)
                            val nz = (local.z * f).coerceIn(limits.minZoom, limits.maxZoom)
                            local = MapView(anchor.x - (at.x / density - local.gl) / nz, anchor.y - (at.y / density - local.gt) / nz, nz, local.gl, local.gt)
                            cam = floatArrayOf(local.x, local.y, local.z)
                        } else if (mode != 3) {
                            val ch = pressed[0]
                            val moved = (ch.position - down.position).getDistance() > viewConfiguration.touchSlop
                            if (mode == 0 && moved) mode = if (penOrMouse || ch.uptimeMillis - down.uptimeMillis >= 400) 2 else 1
                            if (mode == 1) {
                                val d = ch.position - ch.previousPosition
                                local = MapView(local.x - d.x / density / local.z, local.y - d.y / density / local.z, local.z, local.gl, local.gt)
                                cam = floatArrayOf(local.x, local.y, local.z)
                            }
                            if (mode == 2) frame = down.position to ch.position
                        }
                        ev.changes.forEach { it.consume() }
                    }
                }
            }
            .pointerInput(pick) {
                // The wheel moves the map (Shift: across), Ctrl + wheel zooms (mouse, ChromeOS, DeX).
                awaitPointerEventScope {
                    while (true) {
                        val ev = awaitPointerEvent()
                        if (ev.type != PointerEventType.Scroll) continue
                        val ch = ev.changes.firstOrNull() ?: continue
                        val d = ch.scrollDelta
                        val vv = view
                        cam = if (ev.keyboardModifiers.isCtrlPressed) {
                            val nz = (vv.z * (1f - d.y * 0.1f)).coerceIn(limits.minZoom, limits.maxZoom)
                            val xy2 = uniffi.n0te_ffi.pageMapZoomAbout(vv.x, vv.y, vv.z, nz, ch.position.x / density, ch.position.y / density)
                            floatArrayOf(xy2[0], xy2[1], nz)
                        } else {
                            val (dx, dy) = if (ev.keyboardModifiers.isShiftPressed) d.y to d.x else d.x to d.y
                            floatArrayOf(vv.x + dx * 40f / vv.z, vv.y + dy * 40f / vv.z, vv.z)
                        }
                        ch.consume()
                    }
                }
            }
        Box(Modifier.fillMaxSize().then(gestures)) {
            Canvas(Modifier.fillMaxSize()) { ground(pick.layout, v, density) }
            // The pages' pictures where they are on screen (boards are drawn on the ground).
            pick.layout.tiles.forEach { t ->
                if (t.spec.width <= 0f) return@forEach
                val sx = v.sx(t.x0); val sy = v.sy(t.y0)
                val tw = (t.x1 - t.x0) * z; val th = (t.y1 - t.y0) * z
                if (sx > w || sy > h || sx + tw < 0f || sy + th < 0f) return@forEach
                key(t.sheetId) {
                    Box(Modifier.offset { IntOffset((sx * density).roundToInt(), (sy * density).roundToInt()) }.size(tw.dp, th.dp).clip(RoundedCornerShape(4.dp)).background(Ui.Paper)) {
                        val img = picture(t.sheetId, SharePicks.pictureSize((tw * density).roundToInt()), "map:${t.sheetId}")
                        if (img != null) Image(img, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = Alignment.TopCenter)
                    }
                }
            }
            Canvas(Modifier.fillMaxSize()) { over(pick, v, density, pickedSet, numbers, labels, frame, measurer, bold) }
        }
        // − 40 % + at the bottom right.
        val shape = RoundedCornerShape(minOf(Ui.theme.style.button, 18f).dp)
        Row(Modifier.align(Alignment.BottomEnd).padding(14.dp).clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            @Composable fun Step(label: String, up: Boolean) = Box(Modifier.size(26.dp).clip(RoundedCornerShape(corner(13f).dp)).clickable(onClickLabel = label) {
                val nz = uniffi.n0te_ffi.pageMapZoomStep(v.z, up)
                val xy2 = uniffi.n0te_ffi.pageMapZoomAbout(v.x, v.y, v.z, nz, w / 2f, h / 2f)
                cam = floatArrayOf(xy2[0], xy2[1], nz)
            }, contentAlignment = Alignment.Center) { Text(label, color = Ui.Chalk, fontSize = 16.sp) }
            Step("−", false)
            Text("${(v.z * 100f).roundToInt()} %", color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1)
            Step("+", true)
        }
    }
}

/** The ground: dots moving with the map, the groups' frames, dashed lines to side pages, boards as dotted paper. */
private fun DrawScope.ground(map: FfiPageMap, v: MapView, density: Float) {
    val dp = density
    val step = 20f * dp
    val ox = ((-(v.x * v.z) * dp) % step + step) % step
    val oy = ((-(v.y * v.z) * dp) % step + step) % step
    val dot = Ui.Border.copy(alpha = 0.9f)
    var yy = oy
    while (yy < size.height) {
        var xx = ox
        while (xx < size.width) { drawRect(dot, Offset(xx, yy), Size(1.6f * dp, 1.6f * dp)); xx += step }
        yy += step
    }
    val radius = CornerRadius(minOf(Ui.theme.style.card, 16f) * dp)
    for (f in map.frames) {
        val tl = Offset(v.sx(f.x0) * dp, v.sy(f.y0) * dp)
        val sz = Size((f.x1 - f.x0) * v.z * dp, (f.y1 - f.y0) * v.z * dp)
        if (tl.x > size.width || tl.y > size.height || tl.x + sz.width < 0 || tl.y + sz.height < 0) continue
        drawRoundRect(Ui.Chalk.copy(alpha = 0.035f), tl, sz, radius)
        drawRoundRect(Ui.Chalk.copy(alpha = 0.3f), tl, sz, radius, style = Stroke(1.5f * dp))
    }
    val dash = PathEffect.dashPathEffect(floatArrayOf(3f * dp, 4f * dp))
    var i = 0
    while (i + 2 < map.links.size) {
        val y = v.sy(map.links[i + 2]) * dp
        drawLine(Ui.Muted, Offset(v.sx(map.links[i]) * dp, y), Offset(v.sx(map.links[i + 1]) * dp, y), strokeWidth = 2f * dp, pathEffect = dash)
        i += 3
    }
    for (t in map.tiles) {
        if (t.spec.width > 0f) continue
        val tl = Offset(v.sx(t.x0) * dp, v.sy(t.y0) * dp)
        val sz = Size((t.x1 - t.x0) * v.z * dp, (t.y1 - t.y0) * v.z * dp)
        if (tl.x > size.width || tl.y > size.height || tl.x + sz.width < 0 || tl.y + sz.height < 0) continue
        drawRoundRect(Ui.Paper, tl, sz, CornerRadius(6f * dp))
        val s = (8f * v.z / 0.4f).coerceIn(5f, 14f) * dp
        val pattern = Color(0xFFC2C9D4) // the dots of paper (NotebookView's dotPaint): paper is always light
        var by = tl.y + s / 2f
        while (by < tl.y + sz.height) {
            var bx = tl.x + s / 2f
            while (bx < tl.x + sz.width) { drawRect(pattern, Offset(bx, by), Size(1.4f * dp, 1.4f * dp)); bx += s }
            by += s
        }
    }
}

/** On top: picked frames, the PDF's numbers, the pages' marks, the groups' names, a frame being drawn, the edges. */
private fun DrawScope.over(
    pick: SharePick, v: MapView, density: Float, picked: Set<String>, numbers: Map<String, Int>,
    labels: List<Pair<FfiMapFrame, Rect>>, frame: Pair<Offset, Offset>?, measurer: TextMeasurer, bold: TextStyle,
) {
    val dp = density
    fun centred(text: String, style: TextStyle, cx: Float, cy: Float) {
        val l = measurer.measure(text, style)
        drawText(l, topLeft = Offset(cx - l.size.width / 2f, cy - l.size.height / 2f))
    }
    val accent = Ui.Red
    val mono = TextStyle(fontFamily = Voice.metaFont, fontSize = 10.sp, color = Color(Ui.inks[0]))
    for (t in pick.layout.tiles) {
        val tl = Offset(v.sx(t.x0) * dp, v.sy(t.y0) * dp)
        val sz = Size((t.x1 - t.x0) * v.z * dp, (t.y1 - t.y0) * v.z * dp)
        if (tl.x > size.width || tl.y > size.height || tl.x + sz.width < 0 || tl.y + sz.height < 0) continue
        val on = t.sheetId in picked
        if (on) {
            drawRoundRect(accent, tl + Offset(1.5f * dp, 1.5f * dp), Size(sz.width - 3f * dp, sz.height - 3f * dp), CornerRadius(4f * dp), style = Stroke(3f * dp))
        } else {
            // Not picked: a little faded into the ground.
            drawRoundRect(Ui.Black.copy(alpha = 0.28f), tl, sz, CornerRadius(4f * dp))
            drawRoundRect(Ui.Border, tl, sz, CornerRadius(4f * dp), style = Stroke(1f * dp))
        }
        val mark = measurer.measure(SharePicks.mark(t), mono)
        val mw = mark.size.width + 6f * dp
        if (sz.width > mw + 8f * dp && sz.height > 22f * dp) {
            val at = Offset(tl.x + sz.width - 3f * dp - mw, tl.y + sz.height - 3f * dp - 13f * dp)
            drawRoundRect(Color.White.copy(alpha = 0.9f), at, Size(mw, 13f * dp), CornerRadius(3f * dp))
            drawText(mark, topLeft = Offset(at.x + 3f * dp, at.y + (13f * dp - mark.size.height) / 2f))
        }
        numbers[t.sheetId]?.let { n ->
            val s = "$n"
            val bw = maxOf(22f, s.length * 7f + 10f) * dp
            drawRoundRect(accent, Offset(tl.x - 9f * dp, tl.y - 9f * dp), Size(bw, 22f * dp), CornerRadius(corner(11f) * dp))
            centred(s, bold.copy(color = Ui.OnAccent), tl.x - 9f * dp + bw / 2f, tl.y + 2f * dp)
        }
    }
    for ((f, r) in labels) {
        val share = uniffi.n0te_ffi.pageMapShare(f.ids, picked.toList()).toInt()
        val tl = Offset(r.left * dp, r.top * dp)
        val sz = Size(r.width * dp, r.height * dp)
        if (tl.x > size.width || tl.y > size.height || tl.x + sz.width < 0 || tl.y + sz.height < 0) continue
        drawRoundRect(if (share == 2) accent else Ui.Elevated, tl, sz, CornerRadius(corner(10f) * dp))
        if (share == 1) drawRoundRect(accent, tl, sz, CornerRadius(corner(10f) * dp), style = Stroke(1.5f * dp))
        val l = measurer.measure(SharePicks.groupTitle(f), bold.copy(color = if (share == 2) Ui.OnAccent else Ui.Chalk))
        drawText(l, topLeft = Offset(tl.x + 10f * dp, tl.y + (sz.height - l.size.height) / 2f))
    }
    frame?.let { (a, b) ->
        val tl = Offset(minOf(a.x, b.x), minOf(a.y, b.y))
        val sz = Size(kotlin.math.abs(a.x - b.x), kotlin.math.abs(a.y - b.y))
        drawRoundRect(accent.copy(alpha = 0.08f), tl, sz, CornerRadius(corner(10f) * dp))
        drawRoundRect(accent, tl, sz, CornerRadius(corner(10f) * dp), style = Stroke(2f * dp, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f * dp, 5f * dp))))
    }
    // The edges: column names at the top, row numbers at the left (they stay while the map moves).
    val ground = Ui.Black.copy(alpha = 0.94f)
    drawRect(ground, Offset.Zero, Size(size.width, v.gt * dp))
    drawRect(ground, Offset.Zero, Size(v.gl * dp, size.height))
    for (c in pick.layout.columns) {
        val share = uniffi.n0te_ffi.pageMapShare(c.ids, picked.toList()).toInt()
        val color = if (share == 2) accent else if (c.side == 0) Ui.Chalk else Ui.Muted
        val cx = (v.sx(c.x0) + v.sx(c.x1)) / 2f * dp
        if (cx < v.gl * dp - 30f * dp) continue
        centred(SharePicks.columnTitle(c), bold.copy(color = color), cx, v.gt / 2f * dp)
    }
    drawRect(ground, Offset.Zero, Size(v.gl * dp, v.gt * dp))
    for (r in pick.layout.rows) {
        val mid = (v.sy(r.y0) + v.sy(r.y1)) / 2f * dp
        if (mid < v.gt * dp - 20f * dp || mid > size.height + 20f * dp) continue
        val share = uniffi.n0te_ffi.pageMapShare(r.ids, picked.toList()).toInt()
        val s = "${r.number}"
        val bw = maxOf(38f, s.length * 7f + 10f) * dp
        val at = Offset((v.gl * dp - bw) / 2f, mid - 14f * dp)
        drawRoundRect(if (share == 2) accent else Ui.Elevated, at, Size(bw, 28f * dp), CornerRadius(corner(14f) * dp))
        if (share == 1) drawRoundRect(accent, at, Size(bw, 28f * dp), CornerRadius(corner(14f) * dp), style = Stroke(1.5f * dp))
        centred(s, bold.copy(fontSize = 13.sp, color = if (share == 2) Ui.OnAccent else Ui.Chalk), at.x + bw / 2f, mid)
    }
}

/** A line of the list: a group's name, or a row (its page and side pages), [depth] groups deep. */
private sealed interface ListLine {
    val key: String
    data class Group(val depth: Int, val frame: FfiMapFrame) : ListLine { override val key get() = "g:${frame.node}" }
    data class Page(val depth: Int, val row: Int) : ListLine { override val key get() = "r:$row" }
}

/** The list instead of the map: groups, pages with their titles, side pages under them. */
@Composable
private fun PageList(pick: SharePick, picked: List<String>, order: List<String>, toggle: (List<String>) -> Unit, modifier: Modifier) {
    val now = picked.toSet()
    val numbers = remember(order) { order.withIndex().associate { (i, id) -> id to i + 1 } }
    val frames = remember(pick) { pick.layout.frames.associateBy { it.node } }
    // Lines: a group's name when its first row comes, then the row's page and its side pages.
    val lines = remember(pick) {
        val out = ArrayList<ListLine>()
        var open = emptyList<String>()
        for ((i, r) in pick.layout.rows.withIndex()) {
            val main = r.ids.mapNotNull { pick.tiles[it] }.firstOrNull { it.side == 0 } ?: continue
            for ((depth, g) in SharePicks.opened(open, main.groups)) frames[g]?.let { out += ListLine.Group(depth, it) }
            open = main.groups
            out += ListLine.Page(main.groups.size, i)
        }
        out
    }
    @Composable fun Check(share: Int) = Box(Modifier.size(20.dp).clip(RoundedCornerShape(corner(6f).dp))
        .background(if (share == 2) Ui.Red else if (share == 1) Ui.Red.copy(alpha = 0.25f) else Color.Transparent)
        .border(1.5.dp, if (share == 0) Ui.Muted else Ui.Red, RoundedCornerShape(corner(6f).dp)), contentAlignment = Alignment.Center) {
        if (share == 2) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 14.dp)
    }
    @Composable fun Place(id: String) = Box(Modifier.width(26.dp), contentAlignment = Alignment.CenterEnd) {
        numbers[id]?.let { Text("$it", color = Ui.Red, fontSize = 13.sp, fontWeight = FontWeight.Bold) }
    }
    LazyColumn(modifier.padding(vertical = 8.dp)) {
        items(lines, key = { it.key }) { line ->
            if (line is ListLine.Group) {
                val (depth, f) = line
                val share = uniffi.n0te_ffi.pageMapShare(f.ids, picked).toInt()
                Row(Modifier.fillMaxWidth().clickable { toggle(f.ids) }.padding(start = (16 + depth * 14).dp, end = 16.dp, top = 9.dp, bottom = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                    Check(share)
                    Text(SharePicks.groupTitle(f), color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f).padding(start = 10.dp))
                    Text("${f.ids.size}", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                }
            } else if (line is ListLine.Page) {
                val (depth, ri) = line
                val row = pick.layout.rows[ri]
                val tiles = row.ids.mapNotNull { pick.tiles[it] }
                val main = tiles.first { it.side == 0 }
                val indent = (16 + depth * 14).dp
                Column {
                    // The page with its side pages (a tap picks them all, or drops them).
                    Row(Modifier.fillMaxWidth().clickable { toggle(row.ids) }.padding(start = indent, end = 16.dp, top = 7.dp, bottom = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                        val on = main.sheetId in now
                        Check(if (on) 2 else 0)
                        Text("%02d".format(main.number.toInt()), color = if (on) Ui.Red else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 10.dp).width(30.dp))
                        Text(SharePicks.title(main), color = Ui.Chalk, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        Text(SharePicks.format(main), color = Ui.Muted, fontSize = 11.5.sp, fontFamily = Voice.metaFont, maxLines = 1, modifier = Modifier.padding(horizontal = 8.dp))
                        Place(main.sheetId)
                    }
                    for (t in tiles) {
                        if (t.side == 0) continue
                        val on = t.sheetId in now
                        val kind = SharePicks.kind(t)
                        Row(Modifier.fillMaxWidth().clickable { toggle(listOf(t.sheetId)) }.padding(start = indent + 30.dp, end = 16.dp, top = 5.dp, bottom = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                            Check(if (on) 2 else 0)
                            Text("%02d %s".format(t.number.toInt(), SharePicks.mark(t)), color = if (on) Ui.Red else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont,
                                modifier = Modifier.padding(start = 10.dp).width(56.dp))
                            Text((if (t.side < 0) "Seitenblatt links" else "Seitenblatt rechts") + (if (kind.isNotEmpty()) " · $kind" else ""), color = Ui.Chalk.copy(alpha = 0.85f), fontSize = 12.5.sp,
                                maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                            Place(t.sheetId)
                        }
                    }
                }
            }
        }
        // Room at the end for the switch floating over it.
        item { Spacer(Modifier.height(60.dp)) }
    }
}

/**
 * "So wird das PDF · 7 Seiten": the order with a picture each, dragged by its handle; where the
 * side pages go; "Laptop" (see [SharePicks.toLaptop]) and "7 teilen". [narrow]: a sheet under the map.
 */
@Composable
private fun OrderPanel(
    pick: SharePick, order: List<String>, setOrder: (List<String>) -> Unit, picture: @Composable (String, Int) -> ImageBitmap?,
    sidesAtEnd: Boolean, setSides: (Boolean) -> Unit,
    upload: Boolean, friends: Boolean, narrow: Boolean, modifier: Modifier, onShare: (List<String>, Boolean) -> Unit,
) {
    val n = order.size
    val formats = SharePicks.showFormats(order, pick.tiles)
    val rowPx = with(LocalDensity.current) { 47.dp.toPx() }
    val orderNow by rememberUpdatedState(order)
    var held by remember { mutableStateOf<String?>(null) }
    Column(modifier.padding(horizontal = 18.dp, vertical = if (narrow) 12.dp else 18.dp), verticalArrangement = Arrangement.spacedBy(if (narrow) 8.dp else 11.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(if (friends) "In dieser Reihenfolge" else "So wird das PDF", color = Ui.Chalk, fontSize = 17.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            Text(if (n == 1) "1 Seite" else "$n Seiten", color = Ui.Muted, fontSize = 13.sp)
        }
        if (n == 0) Text("Keine Seite gewählt", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.weight(1f))
        else LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            items(order, key = { it }) { id ->
                val t = pick.tiles[id] ?: return@items
                val k = order.indexOf(id)
                Row(Modifier.fillMaxWidth().height(47.dp).clip(RoundedCornerShape(8.dp)).background(if (held == id) Ui.Red.copy(alpha = 0.12f) else Color.Transparent),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
                    Text("${k + 1}", color = Ui.Red, fontSize = 13.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.End, modifier = Modifier.width(22.dp))
                    val board = t.spec.width <= 0f
                    val aspect = if (board) 1.37f else (t.spec.height / t.spec.width).coerceIn(0.3f, 1.8f)
                    Box(Modifier.size(30.dp, (30f * aspect).coerceAtMost(41f).dp).clip(RoundedCornerShape(4.dp)).background(Ui.Paper).border(1.dp, Ui.Border, RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
                        val px = with(LocalDensity.current) { 30.dp.roundToPx() }
                        val img = if (board) null else picture(id, px)
                        if (img != null) Image(img, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = Alignment.TopCenter)
                        else if (board) GlyphIcon(Glyph.BOARD, Ui.Muted, 16.dp)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(SharePicks.label(t), color = Ui.Chalk, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (formats) Text(SharePicks.format(t), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1)
                    }
                    // The handle: drag it up or down.
                    Box(Modifier.size(30.dp).pointerInput(id) {
                        var dy = 0f
                        detectDragGestures(
                            onDragStart = { held = id; dy = 0f },
                            onDragEnd = { held = null },
                            onDragCancel = { held = null },
                        ) { change, amount ->
                            change.consume()
                            dy += amount.y
                            val list = orderNow
                            val from = list.indexOf(id)
                            val to = SharePicks.dragTarget(from, dy, rowPx, list.size)
                            if (from >= 0 && to != from) {
                                setOrder(uniffi.n0te_ffi.pageMapMoved(list, from.toUInt(), to.toUInt()))
                                dy -= (to - from) * rowPx
                            }
                        }
                    }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MENU, Ui.Muted, 15.dp) }
                }
            }
        }
        val seg = @Composable { m: Modifier -> SidesSeg(sidesAtEnd, setSides, m) }
        val buttons = @Composable {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (SharePicks.toLaptop(upload)) IconBtn(Glyph.LAPTOP, "Laptop", primary = false, enabled = n > 0) { onShare(order, true) }
                IconBtn(if (upload) Glyph.SEND else Glyph.SHARE, if (friends) (if (n == 0) "Anhängen" else "$n anhängen") else if (upload) "An die Seite geben" else SharePicks.shareLabel(n, Ui.word("share", "Teilen")), primary = true, enabled = n > 0) { onShare(order, false) }
            }
        }
        if (narrow) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                seg(Modifier.weight(1f))
                buttons()
            }
        } else {
            Text("Seitenblätter", color = Ui.Muted, fontSize = 12.5.sp)
            seg(Modifier.fillMaxWidth())
            // Only worth saying where the screen is dark.
            if (Ui.theme.dark && !upload) Text("Die Seiten bleiben im PDF weiß.", color = Ui.Muted, fontSize = 11.5.sp)
            Row { Spacer(Modifier.weight(1f)); buttons() }
        }
    }
}

/** "Bei ihrer Seite | Am Ende". */
@Composable
private fun SidesSeg(atEnd: Boolean, onPick: (Boolean) -> Unit, modifier: Modifier) {
    val outer = RoundedCornerShape(minOf(Ui.theme.style.button, 16f).dp)
    val inner = RoundedCornerShape(minOf(Ui.theme.style.button, 13f).dp)
    Row(modifier.clip(outer).background(Ui.Black).border(1.dp, Ui.Border, outer).padding(3.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        listOf("Bei ihrer Seite" to false, "Am Ende" to true).forEach { (label, end) ->
            val on = end == atEnd
            Box(Modifier.weight(1f).height(30.dp).clip(inner).background(if (on) Ui.Chalk else Color.Transparent).clickable(onClickLabel = label) { onPick(end) }, contentAlignment = Alignment.Center) {
                Text(Voice.cased(label), color = if (on) Ui.Black else Ui.Chalk, fontSize = 10.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold,
                    letterSpacing = Voice.labelSpacing, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 4.dp))
            }
        }
    }
}

/** A button with an icon before its word, in the design's shape (Btn with a glyph). */
@Composable
private fun IconBtn(g: Glyph, text: String, primary: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val st = Ui.theme.style
    val shape = RoundedCornerShape(st.button.dp)
    val (bg, fg, line) = if (primary) Triple(Ui.Red, Ui.OnAccent, Ui.Red) else when (st.fill) {
        Fill.OUTLINE -> Triple(Color.Transparent, Ui.Chalk, Ui.Border)
        Fill.TONAL -> Triple(Voice.tonal, Ui.Chalk, Color.Transparent)
        Fill.RULE -> Triple(Color.Transparent, Ui.Chalk, Ui.Chalk.copy(alpha = 0.5f))
    }
    val tint = if (enabled) fg else fg.copy(alpha = 0.45f)
    Row(Modifier.clip(shape).background(bg).then(if (line.alpha > 0f) Modifier.border(1.dp, line, shape) else Modifier)
        .clickable(enabled = enabled, onClickLabel = text) { Diag.log("ui", "Knopf „$text“"); onClick() }.padding(horizontal = 14.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
        GlyphIcon(g, tint, 15.dp)
        Text(Voice.cased(text), color = tint, fontSize = Voice.labelSize, fontFamily = Voice.labelFont, fontWeight = Voice.labelWeight, letterSpacing = Voice.labelSpacing, maxLines = 1)
    }
}
