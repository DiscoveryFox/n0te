package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import uniffi.n0te_ffi.FfiBar

/**
 * "Leiste anpassen": the editor's tool bar as the user arranges it (core toolbar.rs): every
 * button with a handle to drag it to another place and a switch, how many colours and widths,
 * "Immer eine Leiste", which buttons go into the lower bar when there are two, a preview,
 * "Zurücksetzen". Changes apply at once (Settings.toolbar); the notebook's bar follows live.
 */
object BarItems {
    /** The items this app has: n0te Tablet's board button is a chip at the bottom here. */
    val has: List<String> by lazy { uniffi.n0te_ffi.toolbarIds().filter { it != "board" } }
    /** The outline's part (a guest who may only read sees these and a note). */
    val nav = listOf("back", "outline", "title", "settings", "split", "present")

    /** An item's name in the editor. */
    fun label(id: String): String = when (id) {
        "back" -> "Zurück"
        "outline" -> "Gliederung"
        "title" -> "Titel"
        "settings" -> "Einstellungen"
        "split" -> "Daneben öffnen"
        "present" -> "Präsentieren"
        "pen" -> "Stift"
        "marker" -> "Textmarker"
        "tape" -> "Abdeckband"
        "eraser" -> "Radierer"
        "select" -> "Auswahl"
        "laser" -> "Laserpointer"
        "text" -> "Text"
        "colors" -> "Farben"
        "widths" -> "Breiten"
        "favourites" -> "Favoriten-Stifte"
        "undo" -> "Rückgängig"
        "redo" -> "Wiederholen"
        "hand" -> "Mit dem Finger schreiben"
        "instrument" -> "Lineal & Instrumente"
        "loupe" -> "Schreiblupe"
        "board" -> "Board"
        "add" -> "Neu (+)"
        "share" -> "Teilen"
        else -> id
    }

    /** An item's icon (colours and widths draw their dots, the title its letters). */
    fun glyph(id: String): Glyph? = when (id) {
        "back" -> Glyph.BACK
        "outline" -> Glyph.MENU
        "settings" -> Glyph.SETTINGS
        "split" -> Glyph.SPLIT
        "present" -> Glyph.PLAY
        "pen" -> Glyph.PEN
        "marker" -> Glyph.MARKER
        "tape" -> Glyph.TAPE
        "eraser" -> Glyph.ERASER
        "select" -> Glyph.LASSO
        "laser" -> Glyph.LASER
        "text" -> Glyph.TEXT
        "favourites" -> Glyph.FAVORITE
        "undo" -> Glyph.UNDO
        "redo" -> Glyph.REDO
        "hand" -> Glyph.HAND
        "instrument" -> Glyph.RULER
        "loupe" -> Glyph.LOUPE
        "board" -> Glyph.BOARD
        "add" -> Glyph.PLUS
        "share" -> Glyph.SHARE
        else -> null
    }

    /** Where a row dragged from [from] by [dy] px lands among [count] rows [rowH] px high. */
    fun dragTarget(from: Int, dy: Float, rowH: Float, count: Int): Int =
        (from + kotlin.math.round(dy / rowH).toInt()).coerceIn(0, (count - 1).coerceAtLeast(0))

    /** How far row [i] steps aside (in rows) while the row from [from] is held over [target]. */
    fun shift(i: Int, from: Int, target: Int): Int = when {
        i == from -> 0
        from < target && i in (from + 1)..target -> -1
        target < from && i in target until from -> 1
        else -> 0
    }
}

/** The editor as a dialog over the notebook (its bar changes live behind it). */
@Composable
fun BarEditorDialog(onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        Column(Modifier.width(600.dp).panel().padding(vertical = 14.dp)) {
            Row(Modifier.padding(horizontal = 18.dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Caption("Leiste anpassen", Modifier.weight(1f))
                Btn("Fertig", BtnKind.PRIMARY) { onClose() }
            }
            BarEditor(listMax = 380.dp)
        }
    }
}

/** The editor's body: preview, "Immer eine Leiste", the items, "Zurücksetzen". */
@Composable
fun BarEditor(listMax: Dp) {
    val bar = Settings.toolbar
    fun set(b: FfiBar) = Settings.setToolbar(b)
    Column(Modifier.fillMaxWidth()) {
        // The bar as it will look: one bar; with two where one doesn't fit, both.
        Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            BarPreview(uniffi.n0te_ffi.toolbarRows(bar, BarItems.has, false, false).firstOrNull().orEmpty(), bar)
            if (!bar.oneRow) {
                Text("Wenn eine Leiste nicht passt:", color = Ui.Muted, fontSize = 11.sp)
                uniffi.n0te_ffi.toolbarRows(bar, BarItems.has, true, false).forEach { BarPreview(it, bar) }
            }
        }
        Row(Modifier.fillMaxWidth().clickable { set(bar.copy(oneRow = !bar.oneRow)) }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Immer eine Leiste", color = Ui.Chalk, fontSize = 15.sp)
                Text(if (bar.oneRow) "Passt sie nicht, lässt sie sich seitlich schieben" else "Passt sie nicht, werden es zwei: wähle unten, was in die untere kommt", color = Ui.Muted, fontSize = 12.sp)
            }
            Switch(bar.oneRow)
        }
        // Too many buttons for the screen: a row slides sideways (as it comes here) or flows onto another.
        if (!bar.oneRow) {
            val slides = bar.scroll != false
            Row(Modifier.fillMaxWidth().clickable { set(bar.copy(scroll = !slides)) }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Zu breite Reihen seitlich schieben", color = Ui.Chalk, fontSize = 15.sp)
                    Text("Sonst rutschen Knöpfe, die nicht mehr passen, in eine weitere Reihe", color = Ui.Muted, fontSize = 12.sp)
                }
                Switch(slides)
            }
        }
        Box(Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
        BarItemList(bar, listMax, ::set)
        Box(Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
        Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Ziehen am ≡ ordnet um", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.weight(1f))
            Btn("Zurücksetzen", BtnKind.QUIET) { set(uniffi.n0te_ffi.toolbarDefault()) }
        }
    }
}

/** The items in order, each with its handle (drag to move), its switch and its options. */
@Composable
private fun BarItemList(bar: FfiBar, listMax: Dp, set: (FfiBar) -> Unit) {
    val items = bar.items.filter { it.id in BarItems.has }
    // The drag below outlives a change made meanwhile (a switch): it reads the bar as it is now.
    val barNow by rememberUpdatedState(bar)
    val itemsNow by rememberUpdatedState(items)
    val density = LocalDensity.current
    val rowH = with(density) { ROW_H.dp.toPx() }
    val scroll = rememberScrollState()
    var from by remember { mutableStateOf(-1) }
    var dy by remember { mutableFloatStateOf(0f) }
    val target = if (from >= 0) BarItems.dragTarget(from, dy, rowH, items.size) else -1
    // Near the list's top or bottom edge while dragging: it scrolls along.
    androidx.compose.runtime.LaunchedEffect(from) {
        if (from < 0) return@LaunchedEffect
        val edge = with(density) { 40.dp.toPx() }
        while (from >= 0) {
            val top = from * rowH + dy - scroll.value
            val step = when {
                top < edge -> -(edge - top) / 4f
                top + rowH > scroll.viewportSize - edge -> (top + rowH - (scroll.viewportSize - edge)) / 4f
                else -> 0f
            }
            if (step != 0f) dy += scroll.scrollBy(step)
            kotlinx.coroutines.delay(16)
        }
    }
    Column(Modifier.fillMaxWidth().heightIn(max = listMax).verticalScroll(scroll)) {
        items.forEachIndexed { i, it ->
            val dragging = i == from
            val offset = if (dragging) dy else BarItems.shift(i, from, target) * rowH
            androidx.compose.runtime.key(it.id) {
                Row(
                    Modifier.fillMaxWidth().height(ROW_H.dp).zIndex(if (dragging) 1f else 0f).graphicsLayer { translationY = offset }
                        .background(if (dragging) Ui.Elevated else Color.Transparent).padding(end = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // The handle: drag up or down.
                    val id = it.id
                    Box(Modifier.size(width = 44.dp, height = ROW_H.dp).pointerInput(id) {
                        detectDragGestures(
                            onDragStart = { from = itemsNow.indexOfFirst { x -> x.id == id }; dy = 0f },
                            onDragEnd = {
                                val f = from
                                val list = itemsNow
                                val t = BarItems.dragTarget(f, dy, rowH, list.size)
                                from = -1; dy = 0f
                                if (f >= 0 && t != f) {
                                    // Places among this app's items → among all (n0te Tablet's board keeps its place).
                                    val b = barNow
                                    val all = b.items.indexOfFirst { x -> x.id == list[f].id }
                                    val to = b.items.indexOfFirst { x -> x.id == list[t].id }
                                    set(uniffi.n0te_ffi.toolbarMoved(b, all.toUInt(), to.toUInt()))
                                }
                            },
                            onDragCancel = { from = -1; dy = 0f },
                        ) { change, d -> change.consume(); dy += d.y }
                    }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MENU, Ui.Muted, 18.dp) }
                    val shown = uniffi.n0te_ffi.toolbarShown(bar, it.id)
                    Box(Modifier.size(32.dp), contentAlignment = Alignment.Center) { ItemMark(it.id, bar, if (shown) Ui.Chalk else Ui.Muted.copy(alpha = 0.6f)) }
                    Column(Modifier.weight(1f).padding(start = 8.dp)) {
                        Text(BarItems.label(it.id), color = if (shown) Ui.Chalk else Ui.Muted, fontSize = 14.sp, maxLines = 1)
                        val note = when {
                            !uniffi.n0te_ffi.toolbarCanHide(it.id) -> "Immer da"
                            it.id == "settings" && !it.shown && shown -> "Bleibt, solange die Gliederung ausgeblendet ist"
                            it.id == "settings" && !it.shown -> "Oben in der Gliederung"
                            else -> null
                        }
                        if (note != null) Text(note, color = Ui.Muted, fontSize = 11.sp, maxLines = 1)
                    }
                    // How many colours or widths.
                    if (shown && (it.id == "colors" || it.id == "widths")) {
                        val max = if (it.id == "colors") 6 else 4
                        val n = (if (it.id == "colors") bar.colors else bar.widths).toInt()
                        fun with(k: Int) = if (it.id == "colors") bar.copy(colors = k.toUByte()) else bar.copy(widths = k.toUByte())
                        Stepper(n, 1, max) { k -> set(with(k)) }
                    }
                    // Which bar it goes in when there are two.
                    if (!bar.oneRow && shown) Row(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                        SmallChoice("Oben", !it.lower) { set(uniffi.n0te_ffi.toolbarWithLower(bar, it.id, false)) }
                        SmallChoice("Unten", it.lower) { set(uniffi.n0te_ffi.toolbarWithLower(bar, it.id, true)) }
                    }
                    Box(Modifier.clickable(enabled = uniffi.n0te_ffi.toolbarCanHide(it.id)) { set(uniffi.n0te_ffi.toolbarWithShown(bar, it.id, !it.shown)) }.padding(4.dp)) {
                        Switch(it.shown)
                    }
                }
            }
        }
    }
}

/** The editor's rows are this high (dp): the drag counts in them. */
private const val ROW_H = 52

/** − n +. */
@Composable
private fun Stepper(n: Int, min: Int, max: Int, onChange: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        StepBtn("−", n > min) { onChange(n - 1) }
        Text("$n", color = Ui.Chalk, fontSize = 14.sp, fontFamily = Voice.metaFont, modifier = Modifier.width(22.dp), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        StepBtn("+", n < max) { onChange(n + 1) }
    }
}

@Composable
private fun StepBtn(label: String, enabled: Boolean, onClick: () -> Unit) {
    Box(Modifier.size(30.dp).clip(CircleShape).border(1.dp, Ui.Border, CircleShape).clickable(enabled = enabled, onClick = onClick), contentAlignment = Alignment.Center) {
        Text(label, color = if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), fontSize = 16.sp, fontWeight = FontWeight.Medium)
    }
}

/** An item's small picture: its icon, the colour dots, the width dots, the title's letters. */
@Composable
private fun ItemMark(id: String, bar: FfiBar, tint: Color, small: Boolean = false) {
    val g = BarItems.glyph(id)
    when {
        g != null -> GlyphIcon(g, tint, if (small) 16.dp else 20.dp)
        id == "colors" -> Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            Tools.inks.take(if (small) bar.colors.toInt() else 3).forEach { c -> Box(Modifier.size(if (small) 9.dp else 7.dp).clip(CircleShape).background(Color(c))) }
        }
        id == "widths" -> Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
            Tools.widths.take(if (small) bar.widths.toInt() else 3).forEach { w -> Box(Modifier.size((2.5f + w * 1.2f).coerceAtMost(10f).dp).clip(CircleShape).background(tint)) }
        }
        id == "title" -> Text("Aa", color = tint, fontSize = if (small) 10.sp else 13.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** A row of the bar in small, as it will look. */
@Composable
private fun BarPreview(row: List<String>, bar: FfiBar) {
    Row(
        Modifier.horizontalScroll(rememberScrollState()).bar(18f).padding(horizontal = 8.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        for (id in row) when (id) {
            "|" -> Box(Modifier.padding(horizontal = 3.dp).width(1.dp).height(14.dp).background(Ui.Border))
            "title" -> Box(Modifier.width(56.dp), contentAlignment = Alignment.CenterStart) { ItemMark(id, bar, Ui.Chalk, small = true) }
            else -> Box(Modifier.heightIn(min = 22.dp).padding(horizontal = 2.dp), contentAlignment = Alignment.Center) { ItemMark(id, bar, Ui.Chalk, small = true) }
        }
    }
}
