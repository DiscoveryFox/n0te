package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * 1.0 (package B): the library's small menus instead of windows (Verschieben, Tags, Cover; board
 * r2/Ordner), the toast with "Rückgängig", and a dragged notebook: its cover lifted under the
 * finger, the hint what letting go does (boards r3/Ziehen, r4/Ziehen4). n0te Laptop/Tablet draws
 * the same (shelf.rs).
 */

/** Covers by kind and colour (core `cover`): the colours and kinds read once, covers parsed once each. */
object CoverKinds {
    val colours: List<uniffi.n0te_ffi.FfiCoverColour> by lazy { runCatching { uniffi.n0te_ffi.coverColours() }.getOrDefault(emptyList()) }
    val kinds: List<uniffi.n0te_ffi.FfiCoverKind> by lazy { runCatching { uniffi.n0te_ffi.coverKinds() }.getOrDefault(emptyList()) }
    private val parsed = HashMap<String, uniffi.n0te_ffi.FfiCover>()

    /** What a stored cover means: its kind ("plain", "initial", "stripes", "dots", "page") and colour. */
    fun parse(stored: String): uniffi.n0te_ffi.FfiCover =
        parsed.getOrPut(stored) { runCatching { uniffi.n0te_ffi.coverParse(stored) }.getOrElse { uniffi.n0te_ffi.FfiCover("page", "blue") } }

    fun compose(kind: String, colour: String): String = runCatching { uniffi.n0te_ffi.coverCompose(kind, colour) }.getOrDefault("page")
    fun colour(id: String) = colours.firstOrNull { it.id == id } ?: colours.firstOrNull()
    /** "Blau", "Streifen · Grün", "Bild". */
    fun name(stored: String): String = runCatching { uniffi.n0te_ffi.coverDescribe(stored) }.getOrDefault("")
    fun argb(rgb: UInt) = Color(0xFF000000L or rgb.toLong())
}

/** A folder's row in "Verschieben": indented by its depth, ✓ where all of them lie. */
@Composable
private fun FolderLine(g: Glyph, name: String, depth: Int, on: Boolean, onNew: (() -> Unit)? = null, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable(onClick = onClick).padding(start = (14 + depth * 16).dp, end = if (onNew == null) 14.dp else 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(g, if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.85f), 18.dp)
        Text(name, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (on) FontWeight.Medium else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 12.dp).weight(1f))
        if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp)
        // A new folder in this one, they go in.
        if (onNew != null) Box(Modifier.size(40.dp).clip(CircleShape).clickable(onClick = onNew).semantics { contentDescription = "Neuer Ordner in $name" }, contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.NEW_FOLDER, Ui.Muted, 17.dp)
        }
    }
}

/**
 * "Verschieben" in a notebook's menu (no window): "Ohne Ordner", the folder [tree], "Neuer
 * Ordner" (in the folder shown; the sign at a folder's row: in that one, [onNew]). A tap moves them at once ([onPick]; the toast offers "Rückgängig").
 */
@Composable
fun ColumnScope.MoveMenu(tree: List<LibraryOrg.Node>, here: List<LibraryActivity.Entry>, onBack: () -> Unit, onPick: (String) -> Unit, onNew: (parent: String?) -> Unit) {
    MenuBack(Ui.word("move", "Verschieben"), onBack)
    fun allIn(p: String) = here.isNotEmpty() && here.all { it.folder == p }
    FolderLine(Glyph.PAGE, "Ohne Ordner", 0, allIn("")) { onPick("") }
    tree.forEach { n -> FolderLine(Glyph.FOLDER, n.name, n.depth, allIn(n.path), onNew = { onNew(n.path) }) { onPick(n.path) } }
    MenuLine()
    MenuRow(Glyph.NEW_FOLDER, Ui.word("new_folder", "Neuer Ordner")) { onNew(null) }
}

/**
 * "Tags": one field to search or make a tag ("Suchen oder neu"), the library's tags [known] with
 * ✓ where all of [here] carry it (a dash: some do). A tap switches it ([onFlip]); Enter takes the
 * tag typed, made when none has that name ([onNew]).
 */
@Composable
fun ColumnScope.TagsMenu(known: List<String>, here: List<LibraryActivity.Entry>, onBack: () -> Unit, onFlip: (String) -> Unit, onNew: (String) -> Unit) {
    var query by remember { mutableStateOf("") }
    MenuBack("Tags", onBack)
    fun enter() {
        val typed = query.trim()
        if (typed.isEmpty()) return
        known.firstOrNull { it.equals(typed, ignoreCase = true) }?.let(onFlip) ?: onNew(typed)
        query = ""
    }
    val st = Ui.theme.style
    val shape = RoundedCornerShape(minOf(st.button, 12f).dp)
    Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().clip(shape).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Black)
        .border(1.dp, Ui.Border, shape).padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.TAG, Ui.Muted, 16.dp)
        Box(Modifier.weight(1f).padding(start = 10.dp)) {
            if (query.isEmpty()) Text("Suchen oder neu", color = Ui.Muted, fontSize = 14.sp)
            BasicTextField(query, { query = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { enter() }), modifier = Modifier.fillMaxWidth())
        }
    }
    val q = LibraryOrg.plain(query.trim())
    known.filter { q.isEmpty() || LibraryOrg.plain(it).contains(q) }.forEach { t ->
        val all = here.isNotEmpty() && here.all { e -> e.tags.any { it.equals(t, ignoreCase = true) } }
        val some = here.any { e -> e.tags.any { it.equals(t, ignoreCase = true) } }
        Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable(onClickLabel = t) { onFlip(t) }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(10.dp).clip(CircleShape).background(Color(LibraryOrg.tagColor(t)))) }
            Text(t, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 12.dp).weight(1f))
            if (all) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) else if (some) Text("–", color = Ui.Muted, fontSize = 14.sp)
        }
    }
    val typed = query.trim()
    if (typed.isNotEmpty() && known.none { it.equals(typed, ignoreCase = true) }) MenuRow(Glyph.PLUS, "„$typed“ neu") { onNew(typed); query = "" }
    else if (typed.isEmpty() && known.isEmpty()) Text("Noch keine Tags. Einfach einen eintippen.", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 8.dp))
}

/** "Cover": the colours as little books, then the kinds with their pictures; a tap changes it at once ([onSet]). */
@Composable
fun ColumnScope.CoverMenu(e: LibraryActivity.Entry, onBack: () -> Unit, onSet: (String) -> Unit) {
    val now = CoverKinds.parse(e.cover)
    MenuBack("Cover", onBack)
    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        CoverKinds.colours.forEach { c ->
            BookSwatch(c.rgb, now.kind != "page" && now.colour == c.id, 24.dp, 32.dp) { onSet(CoverKinds.compose(if (now.kind == "page") "plain" else now.kind, c.id)) }
        }
    }
    MenuLine()
    CoverKinds.kinds.forEach { k ->
        val stored = CoverKinds.compose(k.id, now.colour)
        val on = now.kind == k.id
        Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable(onClickLabel = k.name) { onSet(stored) }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            CoverArt(stored, e.title, e.id, Modifier.size(20.dp, 26.dp), radius = 4.dp)
            Text(k.name, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (on) FontWeight.Medium else FontWeight.Normal, maxLines = 1, modifier = Modifier.padding(start = 12.dp).weight(1f))
            if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp)
        }
    }
}

/** A cover colour as a little book (its spine darker), framed in the accent when chosen. */
@Composable
fun BookSwatch(rgb: UInt, on: Boolean, w: Dp, h: Dp, onClick: () -> Unit) {
    val c = CoverKinds.argb(rgb)
    val spine = Color(c.red * 0.78f, c.green * 0.78f, c.blue * 0.78f)
    Box(Modifier.clip(RoundedCornerShape(6.dp)).border(2.dp, if (on) Ui.Red else Color.Transparent, RoundedCornerShape(6.dp)).clickable(onClick = onClick).padding(2.dp)) {
        Row(Modifier.size(w, h)) {
            Box(Modifier.fillMaxHeight().width(w * 0.16f).clip(RoundedCornerShape(topStart = 3.dp, bottomStart = 3.dp)).background(spine))
            Box(Modifier.fillMaxHeight().weight(1f).clip(RoundedCornerShape(topEnd = 6.dp, bottomEnd = 6.dp)).background(c)
                // A hairline: a black book on a dark design (a cream one on a light) still shows.
                .border(1.dp, Ui.Chalk.copy(alpha = 0.16f), RoundedCornerShape(topEnd = 6.dp, bottomEnd = 6.dp)))
        }
    }
}

/** The library's toast (as the laptop's): what was done, "Rückgängig" when it can be taken back, ✕. */
@Composable
fun LibraryToast(text: String, onUndo: (() -> Unit)?, onClose: () -> Unit, modifier: Modifier = Modifier) {
    Row(modifier.padding(horizontal = 12.dp).bar(20f).padding(start = 16.dp, end = 6.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false).widthIn(max = 520.dp))
        if (onUndo != null) Box(Modifier.padding(start = 8.dp).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Rückgängig", onClick = onUndo).padding(horizontal = 10.dp, vertical = 6.dp)) {
            Text(Voice.cased("Rückgängig"), color = Ui.Red, fontSize = 13.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold, letterSpacing = Voice.labelSpacing, maxLines = 1, softWrap = false)
        }
        Box(Modifier.padding(start = 2.dp).size(30.dp).clip(CircleShape).clickable(onClickLabel = "Schließen", onClick = onClose), contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp)
        }
    }
}

/** The size of a dragged notebook's cover (the card's, lifted). */
val LIFTED_W = 96.dp
val LIFTED_H = 123.dp

/**
 * What is dragged, under the finger: its cover lifted off the card, a little turned, with a
 * shadow; several: their covers stacked, how many on a badge.
 */
@Composable
fun LiftedCovers(es: List<LibraryActivity.Entry>, modifier: Modifier = Modifier) {
    val top = es.firstOrNull() ?: return
    val shape = RoundedCornerShape(maxOf(0f, minOf(Ui.theme.style.card - 8f, 10f)).dp)
    Box(modifier.size(LIFTED_W + 16.dp, LIFTED_H + 16.dp).graphicsLayer { rotationZ = -4f }) {
        for (i in minOf(es.size, 3) - 1 downTo 1) {
            Box(Modifier.offset(x = (i * 7).dp, y = (16 - i * 7).dp).size(LIFTED_W, LIFTED_H).shadow(8.dp, shape).clip(shape).background(Ui.Paper)
                .border(1.dp, Ui.Chalk.copy(alpha = 0.18f), shape))
        }
        CoverArt(top.cover, top.title, top.id, Modifier.offset(y = 16.dp).size(LIFTED_W, LIFTED_H).shadow(14.dp, shape))
        if (es.size > 1) Box(Modifier.offset(x = LIFTED_W - 8.dp, y = 4.dp).size(24.dp).clip(CircleShape).background(Ui.Red), contentAlignment = Alignment.Center) {
            Text("${es.size}", color = Ui.OnAccent, fontSize = 12.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/** "Loslassen: „Analysis“ kommt in „Übungen“", at the bottom while the finger is over a target. */
@Composable
fun DropHint(text: String, modifier: Modifier = Modifier) {
    Text(text, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis,
        modifier = modifier.padding(horizontal = 12.dp).bar(20f).padding(horizontal = 18.dp, vertical = 10.dp))
}

/** A small menu above [r] (a button of the "Auswählen" bar, in the window), below it when there is no room. */
class AboveRect(private val r: androidx.compose.ui.geometry.Rect, private val gap: Int) : androidx.compose.ui.window.PopupPositionProvider {
    override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
        layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
        val x = (anchorBounds.left + r.center.x.toInt() - popupContentSize.width / 2).coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val above = anchorBounds.top + r.top.toInt() - gap - popupContentSize.height
        val y = if (above >= 0) above else anchorBounds.top + r.bottom.toInt() + gap
        return androidx.compose.ui.unit.IntOffset(x, y.coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height)))
    }
}
