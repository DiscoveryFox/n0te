package dev.n0bridge.n0te

import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Fill as DrawFill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiArea
import uniffi.n0te_ffi.FfiBarDef
import uniffi.n0te_ffi.FfiBarGeo
import uniffi.n0te_ffi.FfiBarSet
import uniffi.n0te_ffi.FfiBarView
import uniffi.n0te_ffi.FfiButton
import uniffi.n0te_ffi.FfiDragged
import uniffi.n0te_ffi.FfiLand
import uniffi.n0te_ffi.FfiPen
import uniffi.n0te_ffi.FfiBarTile
import uniffi.n0te_ffi.barsList

/**
 * The bar editor (1.0, pkg L; the desktop's twin is bar_editor.rs): the real bar where it sits,
 * big, over the dimmed page, and under it the drawer "knöpfe". A tile is dragged into a gap, a
 * button along the bar or out of it, the bar by its grips to another edge or into the middle. A
 * button tapped opens its settings at it. On top: undo, ⋯, the bars as tabs, "Fertig". Every
 * change is the core's (bars.rs, bar_layout.rs), applies and is kept at once.
 */
class BarEdit(bar: String?) {
    init { if (bar != null && bar != Settings.bars.active) Settings.setBars(uniffi.n0te_ffi.barsSetActive(Settings.barsJson, bar)) }

    private val undo = ArrayDeque<String>()
    var undoable by mutableStateOf(false)
        private set
    private var last: Pair<String, Long>? = null

    /** The button whose settings show, and their page: "" the first, "event:<e>", "step", "step:<k>". */
    var picked by mutableStateOf<String?>(null)
    var sub by mutableStateOf("")
    /** The open small menu: "more", "new". */
    var pop by mutableStateOf<String?>(null)
    var tab by mutableStateOf<String?>(null)
    var query by mutableStateOf("")
    var rules by mutableStateOf(false)
    /** What is dragged (a button's id, a tile, [BAR]) and where the pointer is (dp in the window). */
    var drag by mutableStateOf<FfiDragged?>(null)
    var at by mutableStateOf(Offset.Zero)
    var dragName = ""

    val json get() = Settings.barsJson
    val bar get() = Settings.bars.active
    val def: FfiBarDef get() = Settings.bars.bars.first { it.id == bar }

    /** Changes the bars to [new]: one step to undo ([what]: changes of one kind right after each other are one). */
    fun set(new: String, what: String = "") {
        val old = json
        if (new == old) return
        val now = System.currentTimeMillis()
        val same = what.isNotEmpty() && last?.let { it.first == what && now - it.second < 1500 } == true
        if (!same) { undo.addLast(old); while (undo.size > 60) undo.removeFirst(); undoable = true }
        last = what to now
        Settings.setBars(new)
    }

    fun undo() {
        Settings.setBars(undo.removeLastOrNull() ?: return)
        undoable = undo.isNotEmpty(); last = null; sub = ""
        if (picked != null && def.buttons.none { it.id == picked }) picked = null
    }

    /** The bars came from another device: what hung from the ones before closes, undo starts anew. */
    fun reloaded() { undo.clear(); undoable = false; last = null; picked = null; sub = ""; pop = null; drag = null }

    fun show(id: String) { picked = null; sub = ""; pop = null; Settings.setBars(uniffi.n0te_ffi.barsSetActive(json, id)) }
    fun pick(id: String?) { picked = if (picked == id) null else id; sub = ""; pop = null }
    fun bar(set: FfiBarSet, what: String = "") = set(uniffi.n0te_ffi.barsSetBar(json, bar, set), what)

    /** The picked button's own: size, name under it, name, pen, minutes, row. */
    fun button(size: String? = null, label: Boolean? = null, name: String? = null, pen: FfiPen? = null, arg: String? = null, lower: Boolean? = null, what: String = "") {
        val id = picked ?: return
        set(uniffi.n0te_ffi.barsSetButton(json, bar, id, size, label, name, pen, arg, lower), what)
    }

    fun openFach() = picked?.takeIf { p -> def.buttons.any { it.id == p && it.kind == "fach" } }

    /** A tapped tile: its button at the bar's end or in the open Fach; one there already or with settings of its own opens. */
    fun tap(t: FfiBarTile) {
        val n = def.buttons.size
        val r = uniffi.n0te_ffi.barsTapTile(json, bar, FfiDragged("", t.kind, t.pen), openFach())
        set(r.json)
        if (r.id.isNotEmpty() && (def.buttons.size == n || t.own || t.kind == "fach" || t.kind == "flow")) { picked = r.id; sub = "" }
    }

    fun start(what: FfiDragged, name: String, p: Offset) {
        pop = null
        if (what.id.isNotEmpty() || openFach() == null) { picked = null; sub = "" }
        dragName = name; drag = what; at = p
    }

    /** Where what is dragged lands now. */
    fun land(v: FfiBarView): FfiLand? = drag?.takeIf { it.id != BAR }?.let { uniffi.n0te_ffi.barsLand(json, bar, v, it, openFach(), at.x, at.y) }

    fun drop(v: FfiBarView) {
        val what = drag ?: return
        drag = null
        if (what.id == BAR) {
            val d = uniffi.n0te_ffi.barsDockAt(v.w, v.h, at.x, at.y, EDGE)
            place(d.place, if (d.place == "float") d.atX to d.atY else null)
            return
        }
        val to = uniffi.n0te_ffi.barsLand(json, bar, v, what, openFach(), at.x, at.y)
        val r = uniffi.n0te_ffi.barsDrop(json, bar, v, what, to)
        set(r.json)
        if (what.id.isEmpty() && r.id.isNotEmpty()) { sub = ""; picked = r.id.takeIf { what.kind == "fach" || what.kind == "flow" || what.pen != null && dragName == "Eigener Stift" } }
    }

    /** Docks the bar at [pl] as it shows (for left-handed people left is kept as right). */
    fun place(pl: String, at: Pair<Float, Float>? = null) {
        val kept = if (Settings.leftHanded && pl == "left") "right" else if (Settings.leftHanded && pl == "right") "left" else pl
        bar(barSet(place = kept, atX = at?.first, atY = at?.second))
    }

    companion object {
        /** Dragged by its grip: the bar itself. */
        const val BAR = "|bar"
        private const val EDGE = 120f
    }
}

private fun barSet(name: String? = null, place: String? = null, atX: Float? = null, atY: Float? = null, rows: String? = null, fit: String? = null, folded: Boolean? = null,
    hide: Boolean? = null, colors: Int? = null, widths: Int? = null) = FfiBarSet(name, place, atX, atY, rows, fit, folded, hide, colors?.toUByte(), widths?.toUByte())

/** The editor in a window of its own (Einstellungen › Leiste): over a page that stands for one. */
@Composable
fun BarEditorDialog(bar: String?, onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onClose, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        N0teType { BarEditor(bar, sheet = true, onClose = onClose) }
    }
}

/** The editor over the whole window; [sheet]: with a page drawn behind it (no notebook is open there). */
@Composable
fun BarEditor(bar: String?, sheet: Boolean = false, onClose: () -> Unit) {
    val st = remember { BarEdit(bar) }
    val from = remember { Settings.barsFrom.intValue }
    LaunchedEffect(Settings.barsFrom.intValue) { if (Settings.barsFrom.intValue != from) st.reloaded() }
    androidx.activity.compose.BackHandler {
        when {
            st.pop != null -> st.pop = null
            st.sub.isNotEmpty() -> st.sub = ""
            st.picked != null -> st.picked = null
            st.rules -> st.rules = false
            else -> onClose()
        }
    }
    val root = remember { arrayOfNulls<LayoutCoordinates>(1) }
    Box(Modifier.fillMaxSize()) {
    // The page behind, dimmed; a tap on it lets go of the button picked.
    if (sheet) BoxWithConstraints(Modifier.fillMaxSize().background(Ui.Black)) { SquaredPaper(Modifier.align(Alignment.TopCenter).fillMaxHeight().width(minOf(maxWidth * 0.48f, 620.dp)), 24.dp) }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.62f)).pointerInput(Unit) { detectTapGestures { st.pick(null) } })
    // Laid out in what the status bar, a notch and the keyboard leave (it is up for the drawer's
    // search and for a button's name, not while something is dragged or a menu lies on top).
    val keys = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val typing = keys && st.drag == null && st.pop == null
    val room = WindowInsets.statusBars.union(WindowInsets.displayCutout)
    val focus = LocalFocusManager.current
    LaunchedEffect(st.drag != null) { if (st.drag != null) focus.clearFocus() }
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(if (typing) room.union(WindowInsets.ime) else room).onGloballyPositioned { root[0] = it }) {
        val v = FfiBarView(maxWidth.value, maxHeight.value, Settings.leftHanded)
        val json = st.json
        val d = st.def
        val moving = st.drag?.id == BarEdit.BAR
        val to = if (st.drag != null && !moving) st.land(v) else null
        val skip = st.drag?.id?.takeIf { it.isNotEmpty() && !moving }
        val geo = uniffi.n0te_ffi.barsGeo(json, d.id, v, skip, to, if (st.drag == null || st.openFach() != null) st.picked else null) ?: return@BoxWithConstraints
        // The keyboard leaves no room for both: the drawer being searched takes it all.
        val search = geo.searching?.takeIf { typing && st.picked == null && !st.rules }
        when {
            moving -> Docks(st, v)
            st.rules -> RulesPanel(st, geo, v)
            else -> Drawer(st, search ?: geo.drawer, v, root)
        }
        // (While the bar moves there is only it, and where it can go.)
        if (!moving) Head(st, v, onClose)
        if (search == null) BigBar(st, geo, v, to, root)
        if (!moving && skip == null) geo.popover?.let { r -> PopOver(st, geo, r) }
        to?.let { Hint(st, geo, it, v) }
        st.drag?.takeIf { it.id.isEmpty() }?.let { t -> Lifted(st, st.at) { BarIcon(Bars.plain(t.kind).copy(pen = t.pen), Ui.Black, 26.dp) } }
    }
    }
}

/** What scrolls on ends softly in [ground] instead of in the middle of a row. */
private fun Modifier.fadeEnd(at: ScrollState, ground: Color) = drawWithContent {
    drawContent()
    val h = 28.dp.toPx().coerceAtMost((at.maxValue - at.value).toFloat())
    if (at.canScrollForward && h > 0f) drawRect(Brush.verticalGradient(listOf(ground.copy(alpha = 0f), ground), size.height - h, size.height), Offset(0f, size.height - h), Size(size.width, h))
}

private fun Modifier.at(a: FfiArea) = offset(a.x.dp, a.y.dp).size(a.w.dp, a.h.dp)

/**
 * Taps and drags with a finger, the pen or the mouse, at once; in a list that scrolls a finger
 * rests a moment first (else it scrolls). Points are dp in the editor's window.
 */
private fun Modifier.grab(id: Any, root: Array<LayoutCoordinates?>, scrolls: Boolean, onTap: () -> Unit, onStart: (Offset) -> Unit, onMove: (Offset) -> Unit, onEnd: () -> Unit): Modifier = composed {
    val me = remember { arrayOfNulls<LayoutCoordinates>(1) }
    val tap by rememberUpdatedState(onTap); val start by rememberUpdatedState(onStart); val move by rememberUpdatedState(onMove); val end by rememberUpdatedState(onEnd)
    onGloballyPositioned { me[0] = it }.pointerInput(id, scrolls) {
        awaitEachGesture {
            val down = awaitFirstDown()
            fun here(p: Offset): Offset? = me[0]?.takeIf { it.isAttached }?.let { m -> root[0]?.takeIf { it.isAttached }?.localPositionOf(m, p) }?.let { Offset(it.x / density, it.y / density) }
            var dragging = false
            while (true) {
                val c = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                if (!c.pressed) {
                    if (dragging) { c.consume(); end(); dragging = false } else if (!c.isConsumed) { c.consume(); tap() }
                    break
                }
                if (!dragging && (c.position - down.position).getDistance() > viewConfiguration.touchSlop) {
                    if (c.isConsumed || (scrolls && c.uptimeMillis - down.uptimeMillis < 160)) break
                    dragging = true
                    here(c.position)?.let { start(it) }
                }
                if (dragging) { c.consume(); here(c.position)?.let { move(it) } }
            }
            if (dragging) end()
        }
    }
}

// --- on top ---------------------------------------------------------------------------------------

@Composable
private fun RoundBtn(g: Glyph, enabled: Boolean = true, onClick: () -> Unit) {
    val shape = Rows.shape(23f)
    Box(Modifier.size(46.dp).clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).clickable(enabled = enabled, onClick = onClick), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
    }
}

/** Undo and ⋯, the bars as tabs, "Fertig". */
@Composable
private fun Head(st: BarEdit, v: FfiBarView, onClose: () -> Unit) {
    val ctx = LocalContext.current
    val load = barLoader { st.set(it) }
    Box(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 22.dp).height(46.dp)) {
        Row(Modifier.align(Alignment.CenterStart), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            RoundBtn(Glyph.UNDO, st.undoable) { st.undo() }
            Box {
                RoundBtn(Glyph.MORE) { st.pop = "more" }
                if (st.pop == "more") SmallMenu(st) { MoreMenu(st, load) { shareBar(ctx, st.bar) } }
            }
        }
        val outer = Rows.shape(23f)
        Row(Modifier.align(Alignment.Center).widthIn(max = (v.w - 330f).coerceAtLeast(140f).dp).height(46.dp).clip(outer).background(Ui.Surface).border(1.dp, Ui.Border, outer).horizontalScroll(rememberScrollState()).padding(5.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
            for (b in Settings.bars.bars) {
                val on = b.id == st.bar
                Box(Modifier.height(36.dp).clip(Rows.shape(18f)).background(if (on) Ui.Chalk else Color.Transparent).clickable { st.show(b.id) }.padding(horizontal = 16.dp), contentAlignment = Alignment.Center) {
                    Text(b.name, color = if (on) Ui.Black else Ui.Chalk, fontSize = 14.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium, maxLines = 1)
                }
            }
            if (Settings.bars.bars.size < 8) Box {
                Box(Modifier.size(36.dp).clip(CircleShape).clickable { st.pop = "new" }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.PLUS, Ui.Chalk, 18.dp) }
                if (st.pop == "new") SmallMenu(st) {
                    barsList("starts", false).forEach { s -> MenuRow(if (s.key == "copy") Glyph.COPY else Glyph.TOOLBAR, s.name) { st.pop = null; st.picked = null; st.set(uniffi.n0te_ffi.barsAdd(st.json, s.key, st.bar, false)) } }
                }
            }
        }
        Box(Modifier.align(Alignment.CenterEnd).height(46.dp).clip(outer).background(Ui.Red).clickable(onClick = onClose).padding(horizontal = 24.dp), contentAlignment = Alignment.Center) {
            Text(Voice.cased("Fertig"), color = Ui.OnAccent, fontSize = 14.5.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold)
        }
    }
}

/** A small menu under its button. */
@Composable
private fun SmallMenu(st: BarEdit, content: @Composable () -> Unit) {
    val gap = with(androidx.compose.ui.platform.LocalDensity.current) { 8.dp.roundToPx() }
    val under = remember(gap) {
        object : androidx.compose.ui.window.PopupPositionProvider {
            override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize, layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize) =
                androidx.compose.ui.unit.IntOffset(anchorBounds.left.coerceAtMost(maxOf(gap, windowSize.width - popupContentSize.width - gap)), anchorBounds.bottom + gap)
        }
    }
    androidx.compose.ui.window.Popup(under, onDismissRequest = { st.pop = null }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) { MenuPanel(share = 0.75f) { content() } }
}

@Composable
private fun MoreMenu(st: BarEdit, load: () -> Unit, share: () -> Unit) {
    val d = st.def
    val place = Bars.place(d, Settings.leftHanded)
    Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) { Typed(d.name, "Name der Leiste") { st.bar(barSet(name = it), "rename") } }
    MenuIconRow(listOf("top" to Glyph.UP_ARROW, "bottom" to Glyph.DOWN_ARROW, "left" to Glyph.ARROW_LEFT, "right" to Glyph.ARROW_RIGHT, "float" to Glyph.GRIP).map { (key, g) ->
        MenuIcon(g, when (key) { "top" -> "Oben"; "bottom" -> "Unten"; "left" -> "Links"; "right" -> "Rechts"; else -> "Schwebt" }, selected = place == key) { st.pop = null; st.place(key) }
    })
    val rows = listOf("one", "two", "auto")
    MenuSeg(listOf("Eine Reihe", "Zwei", "Wenn nötig"), rows.indexOf(d.rows)) { st.bar(barSet(rows = rows[it])) }
    MenuSeg(listOf("Schieben", "Umbrechen"), if (Bars.flows(d)) 1 else 0) { st.bar(barSet(fit = if (it == 0) "scroll" else "wrap")) }
    MenuSwitch(null, "Eingeklappt", d.folded) { st.bar(barSet(folded = it)) }
    MenuSwitch(null, "Beim Schreiben weg", d.hideWriting) { st.bar(barSet(hide = it)) }
    var all by remember { mutableStateOf(Settings.barsScope == "all") }
    MenuSwitch(null, "Überall gleich", all) { all = it; Together.setTopic("bars", it) }
    MenuSub(Glyph.TOOLBAR, "Regeln und Gesten") { st.pop = null; st.picked = null; st.rules = true }
    MenuLine()
    MenuIconRow(listOfNotNull(
        MenuIcon(Glyph.SHARE, "Teilen") { st.pop = null; share() },
        MenuIcon(Glyph.FOLDER, "Öffnen") { st.pop = null; load() },
        MenuIcon(Glyph.UNDO, "Zurücksetzen") { st.pop = null; st.picked = null; st.set(uniffi.n0te_ffi.barsReset(st.json, st.bar)) },
        if (Settings.bars.bars.size > 1) MenuIcon(Glyph.TRASH, "Löschen", danger = true) { st.pop = null; st.picked = null; st.set(uniffi.n0te_ffi.barsRemoveBar(st.json, st.bar)) } else null,
    ))
}

/** A text field that keeps what is typed as it is typed (the stored value may be trimmed). */
@Composable
private fun Typed(value: String, hint: String, onChange: (String) -> Unit) {
    var text by remember { mutableStateOf(value) }
    Field(text, hint) { text = it; onChange(it) }
}

// --- the bar ------------------------------------------------------------------------------------------

/** The bar, big, each button to grab; the gap a dragged one would take. */
@Composable
private fun BigBar(st: BarEdit, geo: FfiBarGeo, v: FfiBarView, to: FfiLand?, root: Array<LayoutCoordinates?>) {
    val d = st.def
    val sk = barSkin()
    val upright = geo.place == "left" || geo.place == "right"
    val moving = st.drag?.id == BarEdit.BAR
    if (!moving) {
        geo.frames.forEach { f -> Box(Modifier.at(f).then(sk.frame(Modifier, true, upright)).pointerInput(Unit) { detectTapGestures { st.pick(null) } }) }
        geo.gap?.let { g ->
            val side = minOf(g.w, g.h) * 0.86f
            Dashed(Modifier.offset((g.x + (g.w - side) / 2).dp, (g.y + (g.h - side) / 2).dp).size(side.dp), Ui.Red, (side / 2).dp)
        }
    }
    // Every button keeps its grab while it is dragged: it stays where it was taken, unseen.
    val was = remember { HashMap<String, FfiArea>() }
    for (b in d.buttons) {
        if (b.kind !in Bars.has) continue
        val spot = geo.spots.firstOrNull { it.id == b.id }?.area
        if (spot != null && st.drag == null) was[b.id] = spot
        val r = spot ?: was[b.id].takeIf { st.drag?.id == b.id } ?: continue
        key(d.id, b.id) {
            Box(Modifier.at(r).grab(b.id, root, false, { st.pick(b.id) }, { st.start(FfiDragged(b.id, b.kind, null), b.name, it) }, { st.at = it }, { st.drop(v) }), contentAlignment = Alignment.Center) {
                if (spot != null && !moving) Placed(b, d, geo.k, st.picked == b.id, to?.what == "fach" && to.fach == b.id, upright)
            }
        }
    }
    val grips = remember { arrayOfNulls<FfiArea>(2) }
    geo.grips.forEachIndexed { i, g ->
        if (!moving) grips[i] = g
        val r = grips[i] ?: g
        Box(Modifier.at(r).grab("grip$i", root, false, {}, { st.start(FfiDragged(BarEdit.BAR, "", null), "", it) }, { st.at = it }, { st.drop(v) }), contentAlignment = Alignment.Center) {
            if (!moving) Canvas(Modifier.size(14.dp, 20.dp)) {
                for (k in 0 until 6) drawCircle(sk.grip, 1.5.dp.toPx(), Offset(size.width / 2 + (if (k % 2 == 0) -3 else 3).dp.toPx(), size.height / 2 + (k / 2 - 1) * 6.dp.toPx()))
            }
        }
    }
    // (Held by its grip, whole in the window.)
    if (moving) Row(Modifier.offset((st.at.x - 24).coerceIn(8f, (v.w - 290).coerceAtLeast(8f)).dp, (st.at.y - 30).coerceIn(8f, (v.h - 68).coerceAtLeast(8f)).dp).then(sk.frame(Modifier, true)).padding(horizontal = 24.dp, vertical = 18.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        d.buttons.filter { it.kind in Bars.has && it.kind !in Bars.groups }.take(7).forEach { BarIcon(it, Ui.Chalk, 22.dp) }
    }
    d.buttons.firstOrNull { it.id == st.drag?.id }?.let { b -> Lifted(st, st.at) { BarIcon(b, Ui.Black, 26.dp) } }
}

/** What is dragged: a light disc under the finger. */
@Composable
private fun Lifted(@Suppress("UNUSED_PARAMETER") st: BarEdit, at: Offset, icon: @Composable () -> Unit) {
    Box(Modifier.offset((at.x - 33).dp, (at.y - 45).dp).size(66.dp).shadow(12.dp, CircleShape).clip(CircleShape).background(Ui.Chalk), contentAlignment = Alignment.Center) { icon() }
}

/** A button at its place in the big bar. */
@Composable
private fun Placed(b: FfiButton, d: FfiBarDef, k: Float, picked: Boolean, lit: Boolean, upright: Boolean) {
    @Composable fun Dots(content: @Composable () -> Unit) {
        if (upright) Column(horizontalAlignment = Alignment.CenterHorizontally) { content() } else Row(verticalAlignment = Alignment.CenterVertically) { content() }
    }
    when (b.kind) {
        "divider" -> Box((if (upright) Modifier.size((30 * k).dp, 1.dp) else Modifier.size(1.dp, (30 * k).dp)).background(if (picked) Ui.Red else Ui.Border))
        "space" -> GlyphIcon(Glyph.GAP, if (picked) Ui.Red else Ui.Muted.copy(alpha = 0.6f), (18 * k).dp)
        "title" -> barSkin().Tray { Text("Titel", color = if (picked) Ui.Red else Ui.Chalk, fontSize = (14 * maxOf(k, 0.8f)).sp, fontWeight = FontWeight.Bold, maxLines = 1) }
        "colors" -> barSkin().Tray { Dots { Tools.inks.take(d.colors.toInt()).forEachIndexed { i, c ->
            Box(Modifier.size((38 * k).dp), contentAlignment = Alignment.Center) { Box(Modifier.size(((if (i == 0) 28 else 24) * k).dp).clip(CircleShape).background(Color(c)).border(2.dp, if (i == 0) Ui.Chalk else Color.Transparent, CircleShape)) }
        } } }
        "widths" -> barSkin().Tray { Dots { Tools.widths.take(d.widths.toInt()).forEach { w ->
            Box(Modifier.size((32 * k).dp), contentAlignment = Alignment.Center) { Box(Modifier.size(((4 + w * 2.2f).coerceAtMost(24f) * k).dp).clip(CircleShape).background(Ui.Muted)) }
        } } }
        else -> {
            val side = 52f * Bars.scale(b.size) * k
            val fach = b.kind == "fach"
            val sk = barSkin()
            val shape = sk.faceShape(side.dp, fach)
            val own = b.pen != null
            val solid = picked && !own
            val tint = sk.tint(solid, true)
            val ink = if (sk.pencils) b.pen?.let { Color(it.color.toInt() or 0xFF000000.toInt()) } ?: if (b.kind == "pen" || b.kind == "marker") Color(Tools.inks[0]) else null else null
            val index = d.buttons.indexOfFirst { it.id == b.id }.coerceAtLeast(0)
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(side.dp).clip(shape).background(when { solid -> sk.face(true); picked -> sk.bare.copy(alpha = 0.2f); fach -> if (sk.pencils) Ui.Surface.copy(alpha = 0.14f) else Ui.Elevated; else -> Color.Transparent })
                    .border(2.dp, if (lit) Ui.Red else Color.Transparent, shape), contentAlignment = Alignment.Center) {
                    if (own && sk.form == "blots") BarIcon(b, tint, ((if (fach) 28 else 24) * Bars.scale(b.size) * k).dp)
                    else sk.Art(b.id, index, ink, picked, side.dp, side.dp, 0f) { BarIcon(b, tint, ((if (fach) 28 else 24) * Bars.scale(b.size) * k).dp) }
                }
                if (b.label || sk.names) Text(b.name, color = sk.muted, fontSize = maxOf(11 * k, 8f).sp, lineHeight = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** What letting go does, said beside the finger. */
@Composable
private fun Hint(st: BarEdit, geo: FfiBarGeo, to: FfiLand, v: FfiBarView) {
    val what = st.drag ?: return
    val name = st.dragName
    val words = when {
        to.what == "gap" -> "Loslassen setzt „$name“ in die Lücke. Nach unten ziehen nimmt einen Knopf heraus."
        to.what == "fach" -> "Loslassen legt „$name“ in „${st.def.buttons.firstOrNull { it.id == to.fach }?.name ?: ""}“."
        what.id.isNotEmpty() && what.kind == "back" -> "„Zurück“ bleibt in der Leiste."
        what.id.isNotEmpty() && uniffi.n0te_ffi.barsStays(st.json, st.bar, what.id) -> "„Einstellungen“ bleibt, solange die Gliederung nicht in der Leiste ist."
        what.id.isNotEmpty() -> "Loslassen nimmt „$name“ heraus."
        else -> "Zieh „$name“ in die Leiste."
    }
    val w = (words.length * 6.6f + 40f).coerceAtMost(v.w - 48f)
    val (x, y) = uniffi.n0te_ffi.barsHintAt(geo, v, st.at.x, st.at.y, w)
    val shape = Rows.shape(21f)
    Box(Modifier.offset(x.dp, y.dp).widthIn(max = (w + 8).dp).clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).padding(horizontal = 18.dp, vertical = 12.dp)) {
        Text(words, color = Ui.Chalk, fontSize = 13.sp, lineHeight = 18.sp)
    }
}

/** The bar taken by a grip: where it can dock, and that the middle lets it float. */
@Composable
private fun Docks(st: BarEdit, v: FfiBarView) {
    val to = uniffi.n0te_ffi.barsDockAt(v.w, v.h, st.at.x, st.at.y, 120f).place
    val (lw, lh) = v.w * 0.62f to v.h * 0.62f
    for ((pl, name) in listOf("top" to "Oben", "bottom" to "Unten", "left" to "Links", "right" to "Rechts")) {
        val r = when (pl) {
            "top" -> FfiArea((v.w - lw) / 2, 20f, lw, 62f)
            "bottom" -> FfiArea((v.w - lw) / 2, v.h - 82, lw, 62f)
            "left" -> FfiArea(20f, (v.h - lh) / 2, 66f, lh)
            else -> FfiArea(v.w - 86, (v.h - lh) / 2, 66f, lh)
        }
        val on = pl == to
        Box(Modifier.at(r), contentAlignment = Alignment.Center) {
            Dashed(Modifier.fillMaxSize(), if (on) Ui.Red else Ui.Muted, 31.dp, if (on) Ui.Red.copy(alpha = 0.22f) else Ui.Surface.copy(alpha = 0.4f))
            Text(name, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, softWrap = false, modifier = if (r.h > r.w) Modifier.rotate(90f) else Modifier)
        }
    }
    val shape = Rows.shape(22f)
    Box(Modifier.offset(((v.w - 360) / 2).dp, (v.h * 0.62f).dp).width(360.dp).clip(shape).background(Ui.Surface.copy(alpha = 0.96f)).border(1.dp, if (to == "float") Ui.Red else Ui.Border, shape).padding(horizontal = 22.dp, vertical = 18.dp)) {
        Text("Am Griff ziehen. In der Mitte loslassen lässt die Leiste frei schweben, sie wird dann kleiner und weicht dem Stift aus.", color = Ui.Chalk, fontSize = 14.sp, lineHeight = 20.sp)
    }
}

// --- the drawer ------------------------------------------------------------------------------------------

@Composable
private fun Drawer(st: BarEdit, r: FfiArea, v: FfiBarView, root: Array<LayoutCoordinates?>) {
    val wide = r.w > 900
    val tiles = remember(st.tab, st.query) { uniffi.n0te_ffi.barsTiles(st.tab, st.query, false) }
    val specials = remember(st.query) {
        listOf("fach", "flow").mapNotNull { k -> uniffi.n0te_ffi.barsKind(k, false) }.filter { st.query.isBlank() || it.name.contains(st.query.trim(), true) }.map { FfiBarTile(it.id, it.name, it.glyph, null, false, "", true) }
    }
    val low = r.h < 220
    Column(Modifier.at(r).pointerInput(Unit) { detectTapGestures { } }.panel().padding(horizontal = 24.dp, vertical = if (low) 12.dp else 20.dp), verticalArrangement = Arrangement.spacedBy(if (low) 8.dp else 14.dp)) {
        val tabs: @Composable (Modifier) -> Unit = { m ->
            Row(m.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                for ((key, name) in listOf<Pair<String?, String>>(null to "Alle", "pens" to "Stifte", "tools" to "Werkzeuge", "insert" to "Einfügen", "actions" to "Aktionen")) {
                    val on = st.tab == key
                    Box(Modifier.height(38.dp).clip(Rows.shape(19f)).background(if (on) Ui.Elevated else Color.Transparent).clickable { st.tab = key }.padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
                        Text(name, color = if (on) Ui.Chalk else Ui.Muted, fontSize = 13.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1)
                    }
                }
            }
        }
        val search: @Composable (Modifier) -> Unit = { m ->
            Box(m, contentAlignment = Alignment.CenterEnd) {
                Field(st.query, "Suchen") { st.query = it }
                if (st.query.isNotEmpty()) Box(Modifier.size(42.dp).background(Ui.Black, Rows.shape(12f)).clip(CircleShape).clickable(onClickLabel = "Suche leeren") { st.query = "" }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 16.dp) }
            }
        }
        // (As narrow as a phone, or beside a bar at the side: the tabs get a line of their own.)
        if (r.w < 520 && r.h >= 240) {
            search(Modifier.fillMaxWidth())
            tabs(Modifier.fillMaxWidth())
        } else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            if (r.w > 800) Heading("knöpfe", 28.sp)
            tabs(Modifier.weight(1f))
            search(Modifier.width(if (wide) 250.dp else 170.dp))
        }
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            BoxWithConstraints(Modifier.weight(1f)) {
                val cols = ((maxWidth.value + 10) / 118).toInt().coerceIn(2, 12)
                val all = if (wide) tiles else specials + tiles
                val scrolls = (all.size + cols - 1) / cols * 100 > maxHeight.value
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    all.chunked(cols).forEach { line ->
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            line.forEach { t -> key(t.kind, t.name) { TileBox(st, t, v, root, scrolls, Modifier.weight(1f)) } }
                            repeat(cols - line.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                    if (all.isEmpty()) Text("Kein Knopf heißt so", color = Ui.Muted, fontSize = 13.sp)
                }
            }
            // Fach and Ablauf stand beside the tiles; in a narrow drawer among them.
            if (wide) Column(Modifier.width(230.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                specials.forEach { t ->
                    Row(Modifier.weight(1f, fill = false).height(126.dp).fillMaxWidth().clip(Rows.shape(20f)).background(Ui.Elevated).grabTile(st, t, v, root, false).padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        Box(Modifier.size(52.dp).clip(Rows.shape(17f)).background(puck), contentAlignment = Alignment.Center) {
                            if (t.kind == "fach") Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { Bars.INSTRUMENTS.chunked(2).forEach { two -> Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) { two.forEach { BarIcon(Bars.plain(it), Ui.Chalk, 16.dp) } } } }
                            else GlyphIcon(Glyph.PLAY, Ui.Chalk, 26.dp)
                        }
                        Column {
                            Text(t.name, color = Ui.Chalk, fontSize = 14.5.sp, fontWeight = FontWeight.Bold)
                            Text(if (t.kind == "fach") "Mehrere Knöpfe hinter einem" else "Mehrere Schritte mit einem Tipp", color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
                        }
                    }
                }
            }
        }
    }
}

/** The small faces behind an icon or a number (Fach, Ablauf, a step). Never the border colour: some designs draw their lines as dark as their text. */
private val puck: Color get() = androidx.compose.ui.graphics.lerp(Ui.Surface, Ui.Chalk, 0.12f)

private fun Modifier.grabTile(st: BarEdit, t: FfiBarTile, v: FfiBarView, root: Array<LayoutCoordinates?>, scrolls: Boolean) =
    grab(t.kind + t.name, root, scrolls, { st.tap(t) }, { st.start(FfiDragged("", t.kind, t.pen), t.name, it) }, { st.at = it }, { st.drop(v) })

/** A tile: its icon and name; dashed and dim while its button is in the bar. */
@Composable
private fun TileBox(st: BarEdit, t: FfiBarTile, v: FfiBarView, root: Array<LayoutCoordinates?>, scrolls: Boolean, modifier: Modifier) {
    val there = t.pen == null && (!t.many || t.kind == "pen") && st.def.buttons.any { b -> (b.kind == t.kind && b.pen == null) || b.inner.any { it.kind == t.kind } }
    val shape = Rows.shape(20f)
    Box(modifier.height(90.dp).then(if (there) Modifier else Modifier.clip(shape).background(Ui.Elevated)).grabTile(st, t, v, root, scrolls), contentAlignment = Alignment.Center) {
        if (there) Dashed(Modifier.fillMaxSize(), Ui.Border, 20.dp)
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val tint = if (there) Ui.Muted.copy(alpha = 0.6f) else Ui.Chalk
            Box(Modifier.height(34.dp), contentAlignment = Alignment.Center) {
                val pen = t.pen
                if (pen != null && !t.own) PenMark(pen, 30.dp) else GlyphIcon(Bars.glyph(t.glyph), tint, 24.dp)
            }
            Text(t.name, color = if (there) Ui.Muted.copy(alpha = 0.8f) else Ui.Chalk, fontSize = 12.5.sp, lineHeight = 15.sp, maxLines = 2, textAlign = TextAlign.Center, modifier = Modifier.padding(horizontal = 4.dp))
        }
    }
}

// --- a button's settings ------------------------------------------------------------------------------------

/** The settings of the picked button, hanging from it (a notch points at it). */
@Composable
private fun PopOver(st: BarEdit, geo: FfiBarGeo, r: FfiArea) {
    val b = st.def.buttons.firstOrNull { it.id == st.picked } ?: return
    val at = geo.spots.firstOrNull { it.id == b.id }?.area ?: return
    val bottom = geo.place == "bottom"
    if (geo.place != "left" && geo.place != "right") Canvas(Modifier.offset((at.x + at.w / 2 - 10).coerceIn(r.x + 20, r.x + r.w - 40).dp, (if (bottom) r.y + r.h else r.y - 9).dp).size(20.dp, 10.dp)) {
        val (tip, base) = if (bottom) size.height to 0f else 0f to size.height
        drawPath(Path().apply { moveTo(0f, base); lineTo(size.width / 2, tip); lineTo(size.width, base); close() }, Ui.Surface)
    }
    Box(Modifier.at(r), contentAlignment = if (bottom) Alignment.BottomCenter else Alignment.TopCenter) {
        val shape = Rows.shape(26f)
        Column(Modifier.fillMaxWidth().shadow(20.dp, shape).clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).pointerInput(Unit) { detectTapGestures { } }
            .heightIn(max = r.h.dp)) {
            val sub = st.sub
            // (A smaller page is a menu, whose rows bring their own margin.)
            val side = if (sub.isEmpty()) 20.dp else 8.dp
            val at = key(b.id, sub) { rememberScrollState() }
            Column(Modifier.weight(1f, fill = false).fadeEnd(at, Ui.Surface).verticalScroll(at).padding(start = side, end = side, top = if (sub.isEmpty()) 18.dp else 8.dp, bottom = if (sub.isEmpty()) 14.dp else 10.dp)) {
                when {
                    sub.startsWith("event:") -> EventPage(st, b, sub.removePrefix("event:"))
                    sub == "step" -> NewStep(st, b)
                    sub.startsWith("step:") -> StepPage(st, b, sub.removePrefix("step:").toIntOrNull() ?: 0)
                    else -> MainPage(st, b)
                }
            }
            // The foot stays in sight while the rest scrolls (in a low window).
            if (sub.isEmpty()) PopFoot(st, b)
        }
    }
}

@Composable
private fun Label(text: String) = Text(text, color = Ui.Muted, fontSize = 13.sp, fontWeight = FontWeight.Bold)

@Composable
private fun LineRow(label: String, value: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(38.dp).clickable(onClick = onClick), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(label, color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Text(value, color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1)
        GlyphIcon(Glyph.FORWARD, Ui.Muted, 14.dp)
    }
}

@Composable
private fun SwitchLine(label: String, on: Boolean, onToggle: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable { onToggle(!on) }.padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Switch(on)
    }
}

@Composable
private fun CountLine(label: String, n: Int, max: Int, set: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
        RowCounter("$n", onMinus = if (n > 1) ({ set(n - 1) }) else null, onPlus = if (n < max) ({ set(n + 1) }) else null)
    }
}

@Composable
private fun CheckRow(g: Glyph?, title: String, on: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(40.dp).clickable(onClick = onClick).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        if (g != null) GlyphIcon(g, if (on) Ui.Red else Ui.Chalk.copy(alpha = 0.85f), 19.dp)
        Text(title, color = if (on) Ui.Red else Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp)
    }
}

/** The pen in use as a pen of its own. */
private fun penInUse(): FfiPen {
    val s = Tools.penSet
    return FfiPen(Tools.pen.name, (s.ink() and 0xFFFFFF).toUInt(), s.widthNow(), Tools.dash.toUByte())
}

/** A pen's colours, kinds and width. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PenRows(pen: FfiPen, set: (FfiPen) -> Unit) {
    val marker = pen.kind == "MARKER"
    val inks = (if (marker) Tools.markerSet else Tools.penSet).let { it.palettes[it.paletteState.intValue % it.palettes.size].toList() }
    val colours = (inks + Tools.recent.take(5)).map { (it and 0xFFFFFF).toUInt() }.distinct().let { if (pen.color in it) it else listOf(pen.color) + it }
    FlowRow {
        for (c in colours) {
            val on = c == pen.color
            Box(Modifier.size(34.dp).clip(CircleShape).clickable { set(pen.copy(color = c)) }, contentAlignment = Alignment.Center) {
                Box(Modifier.size(if (on) 26.dp else 20.dp).clip(CircleShape).background(Color(c.toInt() or 0xFF000000.toInt())).border(2.dp, if (on) Ui.Chalk else Color.Transparent, CircleShape))
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        for ((k, name) in listOf("FOUNTAIN" to "Füller", "BALLPOINT" to "Kuli", "PENCIL" to "Bleistift", "BRUSH" to "Pinsel", "MARKER" to "Marker")) {
            val new = uniffi.n0te_ffi.barsPenAs(pen, k)
            Column(Modifier.weight(1f).option(pen.kind == k).clickable { set(new) }.padding(vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                PenMark(new, 26.dp)
                Text(name, color = if (pen.kind == k) Ui.Chalk else Ui.Muted, fontSize = 10.sp, maxLines = 1)
            }
        }
    }
    val max = if (marker) 30f else 14f
    val ln = { x: Float -> kotlin.math.ln(x) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Breite", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.width(64.dp))
        N0Slider(ln(pen.width.coerceIn(0.4f, max)), { set(pen.copy(width = kotlin.math.round(kotlin.math.exp(it) * 20f) / 20f)) }, ln(0.4f)..ln(max), Modifier.weight(1f))
        Text(uniffi.n0te_ffi.barsMm(pen.width, false), color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont, textAlign = TextAlign.End, modifier = Modifier.width(62.dp))
    }
}

/** A pen's line on white squared paper. */
@Composable
private fun PenOnPaper(pen: FfiPen, height: Dp) {
    val type = Bars.penType(pen)
    val argb = pen.color.toInt() or 0xFF000000.toInt()
    Box(Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(16.dp))) {
        // (A marker on white is its colour seen through.)
        if (pen.kind == "MARKER") PenSample(PenType.BALLPOINT, argb, pen.width, Modifier.fillMaxSize(), alpha = 0x66) else PenSample(type, argb, pen.width, Modifier.fillMaxSize(), type.inkAlpha())
        Squares(Modifier.fillMaxSize(), 16.dp)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Minutes(now: Int, set: (Int) -> Unit) = FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
    uniffi.n0te_ffi.barsMinutes().forEach { m -> SmallChoice("$m min", m.toInt() == now) { set(m.toInt()) } }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MainPage(st: BarEdit, b: FfiButton) = Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
    val k = uniffi.n0te_ffi.barsKind(b.kind, false) ?: return@Column
    val d = st.def
    val pen = b.pen
    if (pen != null) PenOnPaper(pen, 84.dp)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        if (pen == null && b.kind != "colors" && b.kind != "widths") Box(Modifier.size(46.dp).clip(Rows.shape(15f)).background(Ui.Elevated), contentAlignment = Alignment.Center) { BarIcon(b, Ui.Chalk, 24.dp) }
        Column(Modifier.weight(1f)) {
            val style = LocalTextStyle.current.merge(TextStyle(color = Ui.Chalk, fontSize = 18.sp, fontWeight = FontWeight.Bold))
            if (k.plain && b.kind != "back") Text(b.name, style = style)
            else key(b.id) {
                // (The name itself is the field: emptied, the button's own name comes back.)
                var name by remember { mutableStateOf(b.ownName) }
                Box {
                    if (name.isEmpty()) Text(b.name, style = style, maxLines = 1)
                    BasicTextField(name, { name = it.take(40); st.button(name = name, what = "name") }, singleLine = true, textStyle = style, cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
                }
            }
            val sub = when {
                pen != null -> uniffi.n0te_ffi.barsMm(pen.width, false)
                b.kind == "flow" -> b.stepsLine
                b.kind == "fach" -> "Mehrere Knöpfe hinter einem"
                b.ownName.isNotEmpty() -> k.name
                else -> null
            }
            if (sub != null) Text(sub, color = Ui.Muted, fontSize = 12.5.sp)
        }
        if (!k.plain) GlyphIcon(Glyph.PEN, Ui.Muted, 15.dp)
    }
    when (b.kind) {
        "pen" -> {
            if (pen != null) PenRows(pen) { st.button(pen = it, what = "pen") }
            // The pen as it is in use, or one of its own.
            if (pen == null || b.id == "pen") SwitchLine("Eigener Stift", pen != null) { on -> if (on) st.button(pen = penInUse()) else st.set(uniffi.n0te_ffi.barsClearPen(st.json, st.bar, b.id)) }
        }
        "colors" -> CountLine("Farben in der Leiste", d.colors.toInt(), 6) { st.bar(barSet(colors = it)) }
        "widths" -> CountLine("Breiten in der Leiste", d.widths.toInt(), 4) { st.bar(barSet(widths = it)) }
        "timer" -> Minutes(b.arg.toIntOrNull() ?: 25) { st.button(arg = "$it") }
        "fach" -> {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                b.inner.forEach { i ->
                    Box(Modifier.size(76.dp, 74.dp).clip(Rows.shape(16f)).background(Ui.Elevated)) {
                        Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            BarIcon(Bars.button(i), Ui.Chalk, 24.dp)
                            Text(i.name, color = Ui.Chalk, fontSize = 10.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 3.dp))
                        }
                        Box(Modifier.align(Alignment.TopEnd).padding(2.dp).size(22.dp).clip(CircleShape).background(puck).clickable { st.set(uniffi.n0te_ffi.barsRemoveInner(st.json, st.bar, b.id, i.id)) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Chalk, 11.dp) }
                    }
                }
            }
            Text(if (b.inner.size >= 8) "Voll: acht Knöpfe passen in ein Fach" else "Noch einen Knopf hineinziehen", color = Ui.Muted, fontSize = 12.5.sp)
        }
        "flow" -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            b.steps.forEachIndexed { i, s ->
                Row(Modifier.fillMaxWidth().height(42.dp).clip(Rows.shape(14f)).background(Ui.Elevated).clickable { st.sub = "step:$i" }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(Modifier.size(24.dp).clip(CircleShape).background(puck), contentAlignment = Alignment.Center) { Text("${i + 1}", color = Ui.Chalk, fontSize = 12.sp, fontWeight = FontWeight.Bold) }
                    Text(s.name, color = Ui.Chalk, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    GlyphIcon(Bars.glyph(s.glyph), Ui.Muted, 17.dp)
                }
            }
            if (b.steps.size < 8) Row(Modifier.height(36.dp).clickable { st.sub = "step" }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GlyphIcon(Glyph.PLUS, Ui.Red, 18.dp); Text("Schritt", color = Ui.Red, fontSize = 14.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
    val events = remember(b.kind) { uniffi.n0te_ffi.barsEvents(b.kind, false) }
    if (events.isNotEmpty()) Column {
        Label("Was passiert beim")
        events.forEachIndexed { i, e ->
            if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
            val now = Bars.action(b, e.key)
            LineRow(e.name, uniffi.n0te_ffi.barsChoices(b.kind, e.key, false).firstOrNull { it.key == now }?.name ?: now) { st.sub = "event:${e.key}" }
        }
    }
    if (b.kind !in Bars.groups) {
        val sizes = listOf("s", "m", "l")
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Größe", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
            RowSegments(listOf("S", "M", "L"), sizes.indexOf(b.size), 170.dp) { st.button(size = sizes[it]) }
        }
        SwitchLine("Name darunter", b.label) { st.button(label = it) }
    }
    // Which row it goes in when there are two.
    if (d.rows != "one") Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Reihe", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
        RowSegments(listOf("Oben", "Unten"), if (b.lower) 1 else 0, 170.dp) { st.button(lower = it == 1) }
    }
}

/** "Verdoppeln" and "Herausnehmen". */
@Composable
private fun PopFoot(st: BarEdit, b: FfiButton) {
    val k = uniffi.n0te_ffi.barsKind(b.kind, false) ?: return
    val d = st.def
    Row(Modifier.fillMaxWidth().height(60.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        if (k.many && b.kind != "divider" && b.kind != "space") Btn("Verdoppeln") {
            val ids = d.buttons.map { it.id }.toSet()
            st.set(uniffi.n0te_ffi.barsDuplicate(st.json, st.bar, b.id))
            st.def.buttons.firstOrNull { it.id !in ids }?.let { st.picked = it.id }
        }
        Spacer(Modifier.weight(1f))
        if (b.kind == "back") Text("Bleibt immer in der Leiste", color = Ui.Muted, fontSize = 12.5.sp)
        else if (uniffi.n0te_ffi.barsStays(st.json, st.bar, b.id)) Text("Bleibt, solange die Gliederung fehlt", color = Ui.Muted, fontSize = 12.5.sp)
        else Row(Modifier.clickable { st.picked = null; st.set(uniffi.n0te_ffi.barsRemove(st.json, st.bar, b.id)) }.padding(horizontal = 8.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GlyphIcon(Glyph.TRASH, Ui.Red, 16.dp); Text("Herausnehmen", color = Ui.Red, fontSize = 14.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/** "Was passiert beim Halten": its choices. */
@Composable
private fun EventPage(st: BarEdit, b: FfiButton, event: String) {
    MenuBack(uniffi.n0te_ffi.barsEvents(b.kind, false).firstOrNull { it.key == event }?.name ?: "") { st.sub = "" }
    val now = Bars.action(b, event)
    uniffi.n0te_ffi.barsChoices(b.kind, event, false).forEach { c -> CheckRow(null, c.name, c.key == now) { st.sub = ""; st.set(uniffi.n0te_ffi.barsSetAction(st.json, st.bar, b.id, event, c.key)) } }
}

@Composable
private fun NewStep(st: BarEdit, b: FfiButton) {
    MenuBack("Schritt") { st.sub = "" }
    barsList("steps", false).forEach { s ->
        // (Nothing to switch to with one bar.)
        val others = Settings.bars.bars.filter { it.id != st.bar }
        if (s.key == "bar" && others.isEmpty()) return@forEach
        val arg = when (s.key) { "timer" -> "25"; "tool" -> "eraser"; "bar" -> others.first().id; else -> "" }
        val g = when (s.key) { "page" -> Glyph.PAGE_ADD; "date" -> Glyph.HEADING; "pen" -> Glyph.PEN; "timer" -> Glyph.TIMER; "bar" -> Glyph.TOOLBAR; else -> Glyph.WAND }
        CheckRow(g, s.name, false) {
            st.set(uniffi.n0te_ffi.barsAddStep(st.json, st.bar, b.id, s.key, arg, if (s.key == "pen") penInUse() else null))
            // One with something to choose opens at once.
            st.sub = if (s.key == "date") "" else "step:${b.steps.size}"
        }
    }
}

/** A step's own: its paper, pen, minutes, button or bar; earlier, later, out. */
@Composable
private fun StepPage(st: BarEdit, b: FfiButton, k: Int) {
    val s = b.steps.getOrNull(k) ?: return
    fun put(arg: String, pen: FfiPen? = s.pen) = st.set(uniffi.n0te_ffi.barsSetStep(st.json, st.bar, b.id, k.toUInt(), arg, pen), "pen")
    MenuBack(s.name) { st.sub = "" }
    when (s.kind) {
        "page" -> barsList("papers", false).forEach { c -> CheckRow(null, c.name, s.arg == c.key) { put(c.key) } }
        "timer" -> Box(Modifier.padding(horizontal = 14.dp, vertical = 8.dp)) { Minutes(s.arg.toIntOrNull() ?: 25) { put("$it") } }
        "pen" -> Column(Modifier.padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { val pen = s.pen ?: penInUse(); PenOnPaper(pen, 80.dp); PenRows(pen) { put(s.arg, it) } }
        "bar" -> Settings.bars.bars.forEach { x -> CheckRow(Glyph.TOOLBAR, x.name, s.arg == x.id) { put(x.id) } }
        "tool" -> remember { Bars.has.filter { it !in Bars.groups && it !in listOf("fach", "flow", "back", "timer", "split", "present", "add", "share") }.map { Bars.plain(it) } }
            .forEach { x -> CheckRow(Bars.glyph(x.glyph), x.name, s.arg == x.kind) { put(x.kind) } }
    }
    MenuLine()
    MenuIconRow(listOf(
        MenuIcon(Glyph.UP_ARROW, "Früher", enabled = k > 0) { st.set(uniffi.n0te_ffi.barsMoveStep(st.json, st.bar, b.id, k.toUInt(), (k - 1).toUInt())); st.sub = "" },
        MenuIcon(Glyph.DOWN_ARROW, "Später", enabled = k < b.steps.size - 1) { st.set(uniffi.n0te_ffi.barsMoveStep(st.json, st.bar, b.id, k.toUInt(), (k + 1).toUInt())); st.sub = "" },
        MenuIcon(Glyph.TRASH, "Löschen", danger = true) { st.sub = ""; st.set(uniffi.n0te_ffi.barsRemoveStep(st.json, st.bar, b.id, k.toUInt())) },
    ))
}

// --- rules and gestures ----------------------------------------------------------------------------------------

@Composable
private fun RulesPanel(st: BarEdit, geo: FfiBarGeo, v: FfiBarView) {
    val w = minOf(geo.drawer.w, 640f)
    val top = when (geo.place) { "bottom" -> 92f; "left", "right" -> 100f; else -> geo.frames.maxOf { it.y + it.h } + 24 }
    val h = if (geo.place == "bottom") geo.frames.first().y - 24 - top else v.h - top - 24
    Column(Modifier.offset((geo.drawer.x + (geo.drawer.w - w) / 2).dp, top.dp).width(w.dp).heightIn(max = h.coerceAtLeast(200f).dp).pointerInput(Unit) { detectTapGestures { } }.panel().padding(start = 22.dp, end = 22.dp, top = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Heading("Regeln und Gesten", 22.sp, Modifier.weight(1f), oneLine = true)
            Btn("Knöpfe", BtnKind.QUIET) { st.rules = false }
        }
        val at = rememberScrollState()
        Column(Modifier.fadeEnd(at, Ui.Surface).verticalScroll(at).padding(bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) { RulesCards { st.set(it) } }
    }
}

/** "Wann welche Leiste" and "Gesten" as the settings' cards; the editor shows them too. [set] keeps changed bars. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun RulesCards(set: (String) -> Unit) {
    val bars = Settings.bars
    var open by remember { mutableStateOf<Int?>(null) }
    var adding by remember { mutableStateOf(false) }
    val folders by androidx.compose.runtime.produceState(emptyList<String>()) {
        N0te.background({
            val used = N0te.library.notebookIds().mapNotNull { id -> runCatching { N0te.library.loadNotebook(id) }.getOrNull()?.use { it.folder() } }
            LibraryOrg.allFolders(used, Settings.str("lib_folders", "").split('\u001f').filter { it.isNotEmpty() })
        }) { r -> value = r.getOrDefault(emptyList()) }
    }
    fun rule(k: Int?, w: String, folder: String, bar: String, small: Boolean, remove: Boolean = false) = set(uniffi.n0te_ffi.barsSetRule(Settings.barsJson, k?.toUInt(), w, folder, bar, small, remove))
    val rows = ArrayList<@Composable () -> Unit>()
    bars.rules.forEachIndexed { k, r ->
        rows += { SettingRow(r.name, picked = open == k, lead = { GlyphIcon(Bars.glyph(r.glyph), Ui.Muted, 20.dp) }, onPick = { adding = false; open = if (open == k) null else k }) { RowNext(r.barName) } }
        if (open == k) rows += {
            Column(Modifier.padding(horizontal = 18.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (r.`when` == "folder") {
                    Label("Ordner")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { folders.forEach { f -> SmallChoice(f, f == r.folder, keepCase = true) { rule(k, r.`when`, f, r.bar, r.small) } } }
                }
                Label("Leiste")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (r.`when` == "typing") SmallChoice("Textwerkzeuge", r.bar == "text") { rule(k, r.`when`, r.folder, "text", false) }
                    bars.bars.forEach { x -> SmallChoice(x.name, x.id == r.bar, keepCase = true) { rule(k, r.`when`, r.folder, x.id, r.small) } }
                }
                if (r.bar != "text") SwitchLine("Klein", r.small) { rule(k, r.`when`, r.folder, r.bar, it) }
                Text("Regel löschen", color = Ui.Red, fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.align(Alignment.End).clickable { open = null; rule(k, r.`when`, r.folder, r.bar, r.small, remove = true) }.padding(horizontal = 6.dp, vertical = 8.dp))
            }
        }
    }
    rows += {
        Row(Modifier.fillMaxWidth().heightIn(min = Rows.ROW).clickable { open = null; adding = !adding }.padding(horizontal = Rows.SIDE), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
            GlyphIcon(Glyph.PLUS, Ui.Red, 20.dp); Text("Regel hinzufügen", color = Ui.Red, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }
    }
    if (adding) rows += {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp)) {
            val bar = (bars.bars.firstOrNull { it.id != bars.active } ?: bars.bars.first()).id
            barsList("whens", false).forEach { w ->
                // One rule a situation (as many folders as there are).
                if (w.key != "folder" && bars.rules.any { it.`when` == w.key }) return@forEach
                val folder = if (w.key == "folder") folders.firstOrNull { f -> bars.rules.none { it.`when` == "folder" && it.folder == f } } ?: folders.firstOrNull() ?: return@forEach else ""
                val g = when (w.key) { "folder" -> Glyph.FOLDER; "presenting" -> Glyph.PLAY; "split" -> Glyph.SPLIT; else -> Glyph.TEXT }
                CheckRow(g, if (w.key == "folder") "In einem Ordner" else w.name, false) { adding = false; open = bars.rules.size; rule(null, w.key, folder, if (w.key == "typing") "text" else bar, false) }
            }
        }
    }
    SettingCard("Wann welche Leiste", rows = rows)
    val ctx = LocalContext.current
    var changed by remember { mutableStateOf(0) }
    val actions = barsList("gesture_actions", false).map { it.key to it.name }
    SettingCard("Gesten", rows = barsList("gestures", false).map { g ->
        @Composable {
            @Suppress("UNUSED_VARIABLE") val c = changed
            SettingRow(g.name, lead = { GlyphIcon(if (g.key == "gesture_pen") Glyph.PEN else Glyph.HAND, Ui.Muted, 20.dp) }) { RowSelect(actions, Settings.gesture(g.key)) { Settings.set(g.key, it); changed++ } }
        }
    } + listOf<@Composable () -> Unit>(
        {
            val e = SettingsModel.entry("pen_button")
            SettingRow("Stifttaste 1", lead = { GlyphIcon(Glyph.PEN, Ui.Muted, 20.dp) }, onPick = { ctx.startActivity(Intent(ctx, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "pen_button")) }) { RowNext(if (e != null) SettingsModel.shown(e, Settings.penButton) else "") }
        },
        { SettingRow("Für Linkshänder spiegeln", lead = { GlyphIcon(Glyph.GAP, Ui.Muted, 20.dp) }) { RowSwitch(Settings.leftHanded) { Settings.setLeftHanded(it) } } },
    ))
}

/** The settings' "Deine Leisten": each bar in small, a new one. */
@Composable
fun BarsList(onEdit: (String?) -> Unit) {
    val bars = Settings.bars
    SettingCard("Deine Leisten", rows = bars.bars.map { b ->
        @Composable {
            Column {
                val place = when (Bars.place(b, Settings.leftHanded)) { "bottom" -> "Unten"; "left" -> "Links"; "right" -> "Rechts"; "float" -> "Schwebt"; else -> "Oben" }
                SettingRow(b.name, sub = "${b.buttons.count { it.kind in Bars.has && it.kind != "divider" && it.kind != "space" }} Knöpfe · $place", lead = { GlyphIcon(Glyph.TOOLBAR, Ui.Muted, 20.dp) }, onPick = { onEdit(b.id) }) {
                    RowNext(if (b.id == bars.active && bars.bars.size > 1) "In Gebrauch" else "")
                }
                Box(Modifier.padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 12.dp)) { BarPreview(b) }
            }
        }
    } + listOf<@Composable () -> Unit>({
        if (bars.bars.size < 8) Row(Modifier.fillMaxWidth().heightIn(min = Rows.ROW).clickable { Settings.setBars(uniffi.n0te_ffi.barsAdd(Settings.barsJson, "empty", null, false)); onEdit(null) }.padding(horizontal = Rows.SIDE),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
            GlyphIcon(Glyph.PLUS, Ui.Red, 20.dp); Text("Neue Leiste", color = Ui.Red, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }
    }))
}

/** A bar in small, as it will look. */
@Composable
private fun BarPreview(d: FfiBarDef) {
    val rows = remember(Settings.barsJson, d.id) { uniffi.n0te_ffi.barsRows(Settings.barsJson, d.id, Bars.has, d.rows == "two", false) }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        rows.forEach { r ->
            Row(Modifier.horizontalScroll(rememberScrollState()).then(barSkin().frame(Modifier, false)).padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                r.forEach { id ->
                    val b = d.buttons.firstOrNull { it.id == id } ?: return@forEach
                    when (b.kind) {
                        "divider" -> Box(Modifier.size(1.dp, 14.dp).background(barSkin().muted))
                        "space" -> Spacer(Modifier.width(10.dp))
                        "colors" -> Tools.inks.take(d.colors.toInt()).forEach { c -> Box(Modifier.size(10.dp).clip(CircleShape).background(Color(c))) }
                        "widths" -> Tools.widths.take(d.widths.toInt()).forEach { w -> Box(Modifier.size((2.5f + w * 1.2f).coerceAtMost(9f).dp).clip(CircleShape).background(Ui.Muted)) }
                        else -> BarIcon(b, barSkin().bare, 16.dp)
                    }
                }
            }
        }
    }
}

// --- sharing ----------------------------------------------------------------------------------------------------

/** Bar [bar] as a small file into the share sheet. */
fun shareBar(ctx: Context, bar: String) {
    val text = uniffi.n0te_ffi.barsShare(Settings.barsJson, bar) ?: return
    val name = Settings.bars.bars.firstOrNull { it.id == bar }?.name.orEmpty().replace(Regex("[^\\p{L}\\p{N} _-]"), "_").ifBlank { "Leiste" }
    val f = java.io.File(java.io.File(ctx.cacheDir, "share").apply { mkdirs() }, "n0te Leiste $name.json")
    f.writeText(text)
    val uri = androidx.core.content.FileProvider.getUriForFile(ctx, "${ctx.packageName}.files", f)
    ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("application/json").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), f.name))
}

/** Asks for a shared bar's file and adds it ([set] keeps the bars). */
@Composable
fun barLoader(set: (String) -> Unit): () -> Unit {
    val ctx = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val text = runCatching { ctx.contentResolver.openInputStream(uri)?.use { it.readBytes().decodeToString() } }.getOrNull() ?: ""
        val new = uniffi.n0te_ffi.barsImport(Settings.barsJson, text)
        if (new != null) set(new)
        val said = when { new != null -> "Leiste geladen"; Settings.bars.bars.size >= 8 -> "Mehr als acht Leisten gehen nicht"; else -> "Das ist keine Leiste von n0te" }
        android.widget.Toast.makeText(ctx, said, android.widget.Toast.LENGTH_SHORT).show()
    }
    return { pick.launch(arrayOf("application/json", "text/plain", "application/octet-stream")) }
}

// --- drawn things -------------------------------------------------------------------------------------------------

/** A dashed outline (a gap, a dock, a tile whose button is in the bar). */
@Composable
private fun Dashed(modifier: Modifier, color: Color, radius: Dp, fill: Color? = null) = Canvas(modifier) {
    // (As square as the design's cards.)
    val r = CornerRadius(minOf(radius.toPx(), Ui.theme.style.card.dp.toPx(), size.minDimension / 2))
    if (fill != null) drawRoundRect(fill, cornerRadius = r, style = DrawFill)
    val w = 1.5.dp.toPx()
    drawRoundRect(color, Offset(w / 2, w / 2), Size(size.width - w, size.height - w), r, Stroke(w, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 5.dp.toPx()))))
}

@Composable
private fun Squares(modifier: Modifier, step: Dp) = Canvas(modifier) {
    val line = Color(0x66CBD2DD)
    var x = step.toPx()
    while (x < size.width) { drawLine(line, Offset(x, 0f), Offset(x, size.height)); x += step.toPx() }
    var y = step.toPx()
    while (y < size.height) { drawLine(line, Offset(0f, y), Offset(size.width, y)); y += step.toPx() }
}

/** The page that stands behind the editor when no notebook is open. */
@Composable
private fun SquaredPaper(modifier: Modifier, step: Dp) { Box(modifier.background(Ui.Paper)) { Squares(Modifier.fillMaxSize(), step) } }
