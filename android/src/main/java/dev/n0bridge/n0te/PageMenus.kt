package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec

/**
 * 0.53.0: one menu for a page wherever it is asked for (the page chip, a page held in the
 * outline's list or pictures, the hold menu's "Seite") and one for a group (its title on the page,
 * held in the outline). The most used things as icons on top, the rest behind "›" in smaller
 * menus in the same place: Papier & Format, Drehen, Verschieben. What shows is decided here,
 * without a screen ([PageMenuRules], JVM-tested).
 */
object PageMenuRules {
    /** What a page's menu offers; null for a guest who may only read (the menu only says so). */
    data class Offer(
        val rename: Boolean, val beside: Boolean, val laptop: Boolean, val delete: Boolean,
        val paper: Boolean, val turn: Boolean, val move: Boolean, val toPages: Boolean,
    )

    /**
     * [side]: 0 a page of the column (a board too), < 0 / > 0 a side page left / right; [mains]:
     * the notebook's pages (its last one stays); [laptop]: a laptop is online and the notebook is ours.
     */
    fun offer(board: Boolean, side: Int, readOnly: Boolean, mains: Int, laptop: Boolean): Offer? =
        if (readOnly) null else Offer(
            rename = side == 0,
            beside = side == 0,
            laptop = laptop,
            delete = side != 0 || mains > 1,
            paper = !board,
            turn = !board,
            move = side == 0,
            toPages = board,
        )

    /** The paper's name for the heading ("Kästchen"); a PDF page's or a web page's kind instead. */
    fun paperName(bg: FfiBackground, pdf: Boolean, web: Boolean): String = when {
        pdf -> "PDF"
        web -> "Webseite"
        else -> when (bg) {
            FfiBackground.BLANK -> "Leer"
            FfiBackground.LINES -> "Linien"
            FfiBackground.GRID -> "Kästchen"
            FfiBackground.DOTS -> "Punkte"
            FfiBackground.CORNELL -> "Cornell"
            FfiBackground.TEXT -> "Textseite"
        }
    }

    /** The page chip's heading: "Seite 3 · A4 hoch · Kästchen", "Seite 3 · links", "Board". */
    fun heading(board: Boolean, side: Int, number: Int, label: String, format: String, paper: String): String = when {
        board -> "Board"
        side < 0 -> "Seite $label · links"
        side > 0 -> "Seite $label · rechts"
        else -> "Seite $number · $format · $paper"
    }

    /** In the outline: the number and the page's name ("Seite 3 · Einleitung"), the number alone without one. */
    fun outlineHeading(number: Int, name: String): String = if (name.isBlank() || name == "Seite") "Seite $number" else "Seite $number · $name"

    /** "Gruppe · Kapitel 2". */
    fun groupHeading(title: String): String = "Gruppe · ${title.ifBlank { "Ohne Titel" }}"

    /** Where "Verschieben" can take a page or a group (NotebookModel.move's ways). */
    enum class Move(val how: String) { UP("up"), DOWN("down"), INTO("into"), OUT("out") }

    /**
     * The ways [node] can move in the outline [rows] (as shown: a folded group's pages aren't
     * there, they aren't its neighbours either): up or down among the rows of its group, into the
     * group right above it, out of its group.
     */
    fun moves(rows: List<FfiOutlineRow>, node: String): List<Move> {
        val i = rows.indexOfFirst { OutlineDrop.nodeOf(it) == node }
        if (i < 0) return emptyList()
        val depth = OutlineDrop.depthOf(rows[i])
        // Its group: the nearest group above that is less deep.
        val parent = (i - 1 downTo 0).firstOrNull { OutlineDrop.depthOf(rows[it]) < depth }
        val from = (parent ?: -1) + 1
        val siblings = (from until rows.size).takeWhile { k -> k == from || OutlineDrop.depthOf(rows[k]) >= depth }.filter { OutlineDrop.depthOf(rows[it]) == depth }
        val at = siblings.indexOf(i)
        return buildList {
            if (at > 0) add(Move.UP)
            if (at < siblings.size - 1) add(Move.DOWN)
            if (at > 0 && rows[siblings[at - 1]] is FfiOutlineRow.Group) add(Move.INTO)
            if (parent != null) add(Move.OUT)
        }
    }

    /** The papers a page can have, in the menu's order. */
    val PAPERS = listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte", FfiBackground.CORNELL to "Cornell")

    /** A line distance as the slider shows it ("5,0 mm" in German). */
    fun mm(pt: Float): String = "%.1f mm".format(pt * 0.3528f)
}

/** A page as its menu sees it: [side] 0 for a page of the column (and a board). */
data class MenuPage(val node: String, val sheetId: String, val spec: FfiSheetSpec, val number: Int, val label: String, val side: Int, val name: String) {
    val board: Boolean get() = spec.width <= 0f || spec.height <= 0f
    val pdf: Boolean get() = spec.pdfBlob != null
    val text: Boolean get() = spec.background == FfiBackground.TEXT
    /** "Board", "Seitenblatt" or "Seite" (what the undo toast says went). */
    val what: String get() = when { board -> "Board"; side != 0 -> "Seitenblatt"; else -> "Seite" }
}

/** A group as its menu sees it. */
data class MenuGroup(val node: String, val title: String, val count: Int, val collapsed: Boolean)

/** What a page's or a group's menu does; the notebook's pane does it (NotebookActivity). */
interface PageMenuHost {
    /** The outline as shown (the moves are among its rows). */
    val outlineRows: List<FfiOutlineRow>
    /** How many pages the notebook has (its last one stays). */
    val mainPages: Int
    /** The laptop a page can be shown on (online, the notebook ours); null: none. */
    val laptopName: String?
    fun isMarked(node: String): Boolean
    fun mark(node: String, on: Boolean)
    fun beside(sheetId: String)
    fun onLaptop(sheetId: String)
    fun delete(node: String, what: String)
    fun turn(nodes: List<String>, quarters: Int)
    fun move(node: String, how: String)
    fun setPaper(node: String, bg: FfiBackground, spacing: Float)
    fun resize(node: String, w: Float, h: Float, done: () -> Unit)
    /** Paper ([bg]; null: a text page passes on its format only) and format for every plain page. */
    fun toAll(bg: FfiBackground?, spacing: Float, w: Float, h: Float)
    fun toPages(node: String, sheetId: String)
    fun fold(group: String, fold: Boolean)
    fun newPageIn(group: String)
    fun newGroupIn(group: String)
}

/** Which smaller menu a page's menu shows in its place. */
enum class PageSub { PAPER, TURN, MOVE }

/**
 * A page's menu: a heading, the most used things as icons, Papier & Format / Drehen / Verschieben
 * behind "›". [outline]: asked for in the outline (Merken instead of Am Laptop, the moves first);
 * [readOnly]: only says so. [rename] asks for the new title (a dialog or the row's field),
 * [close] closes the menu.
 */
@Composable
fun PageMenuBody(p: MenuPage, outline: Boolean, readOnly: Boolean, host: PageMenuHost, rename: (String, String) -> Unit, close: () -> Unit) {
    var sub by remember(p.node) { mutableStateOf<PageSub?>(null) }
    when (sub) {
        PageSub.PAPER -> return PaperSub(p, host, close) { sub = null }
        PageSub.TURN -> return TurnSub(p, host) { sub = null }
        PageSub.MOVE -> return MoveSub(p.node, host) { sub = null }
        null -> {}
    }
    MenuSection(
        if (outline) PageMenuRules.outlineHeading(p.number, p.name)
        else PageMenuRules.heading(p.board, p.side, p.number, p.label, Formats.describe(p.spec.width, p.spec.height), PageMenuRules.paperName(p.spec.background, p.pdf, p.spec.webUrl != null))
    )
    val offer = PageMenuRules.offer(p.board, p.side, readOnly, host.mainPages, !outline && host.laptopName != null)
    if (offer == null) { MenuMuted("Nur lesen"); return }
    var sure by remember(p.node) { mutableStateOf(false) }
    val marked = host.isMarked(p.node)
    MenuIconRow(buildList {
        if (offer.rename) add(MenuIcon(Glyph.PEN, Ui.word("rename", "Umbenennen")) { close(); rename(p.node, outlineTitle(host, p.node)) })
        if (outline) add(MenuIcon(Glyph.MARK, if (marked) "Gemerkt" else Ui.word("bookmark", "Merken"), selected = marked) { host.mark(p.node, !marked) })
        if (offer.beside) add(MenuIcon(Glyph.SPLIT, "Daneben") { close(); host.beside(p.sheetId) })
        if (offer.laptop) add(MenuIcon(Glyph.LAPTOP, "Am Laptop") { close(); host.onLaptop(p.sheetId) })
        add(MenuIcon(Glyph.TRASH, if (sure) "Wirklich löschen?" else Ui.word("delete", "Löschen"), selected = sure, danger = true, enabled = offer.delete) {
            if (!sure) sure = true else { close(); host.delete(p.node, p.what) }
        })
    })
    MenuLine()
    val rows = if (outline) listOf(PageSub.MOVE, PageSub.TURN, PageSub.PAPER) else listOf(PageSub.PAPER, PageSub.TURN, PageSub.MOVE)
    rows.forEach { s ->
        when (s) {
            PageSub.PAPER -> if (offer.paper) MenuSub(Glyph.PAGE, "Papier & Format") { sub = s }
            PageSub.TURN -> if (offer.turn) MenuSub(Glyph.RELOAD, Ui.word("rotate", "Drehen")) { sub = s }
            PageSub.MOVE -> if (offer.move) MenuSub(Glyph.SWAP, Ui.word("move", "Verschieben")) { sub = s }
        }
    }
    // A board becomes ordinary pages (BoardPages.kt).
    if (offer.toPages) MenuRow(Glyph.GRID, "In Seiten umwandeln …") { close(); host.toPages(p.node, p.sheetId) }
}

/** The page's own title (not the name the outline makes up for it): what the rename field starts with. */
private fun outlineTitle(host: PageMenuHost, node: String): String =
    host.outlineRows.firstNotNullOfOrNull { r -> (r as? FfiOutlineRow.Sheet)?.takeIf { it.node == node }?.title } ?: ""

/** A quiet line in a small menu (instead of what can't be done here). */
@Composable
fun MenuMuted(text: String) = Text(text, color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp))

/** Papier & Format: the paper (its line distance), upright or sideways, the format; all pages alike. */
@Composable
private fun PaperSub(p: MenuPage, host: PageMenuHost, close: () -> Unit, back: () -> Unit) {
    MenuBack("Papier & Format", back)
    val spec = p.spec
    if (p.pdf) { MenuMuted("Papier und Format kommen aus der PDF · ${Formats.describe(spec.width, spec.height)}"); return }
    var bg by remember(p.node) { mutableStateOf(spec.background) }
    var spacing by remember(p.node) { mutableStateOf(spec.spacing.takeIf { it >= 4f } ?: Settings.spacingFor(spec.background)) }
    var size by remember(p.node) { mutableStateOf(spec.width to spec.height) }
    if (!p.text) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            PageMenuRules.PAPERS.forEach { (b, label) ->
                PaperPick(b, label, bg == b, Modifier.weight(1f)) {
                    if (b != bg) { bg = b; spacing = Settings.spacingFor(b); host.setPaper(p.node, b, spacing) }
                }
            }
        }
        if (bg != FfiBackground.BLANK) MenuSlider("Abstand", spacing, 8f..40f, PageMenuRules.mm(spacing), onDone = { host.setPaper(p.node, bg, spacing) }) { spacing = it }
    }
    val (w, h) = size
    val landscape = w > h
    MenuSeg(listOf("Hoch", "Quer"), if (landscape) 1 else 0) { i ->
        // A square page is both: nothing to turn.
        if ((i == 1) != landscape && kotlin.math.abs(w - h) >= 1f) {
            val (a, b) = Formats.oriented(w, h, i == 1)
            host.resize(p.node, a, b) { size = a to b }
        }
    }
    FormatPicker(w, h, Modifier.padding(start = 14.dp, end = 14.dp, top = 6.dp, bottom = 4.dp), compact = true) { nw, nh -> host.resize(p.node, nw, nh) { size = nw to nh } }
    MenuLine()
    MenuRow(Glyph.COPY, "Für alle Seiten") { close(); host.toAll(if (p.text) null else bg, spacing, size.first, size.second) }
}

/** Drehen: with everything on it (Hoch/Quer only changes the format). */
@Composable
private fun TurnSub(p: MenuPage, host: PageMenuHost, back: () -> Unit) {
    MenuBack(Ui.word("rotate", "Drehen"), back)
    MenuRow(Glyph.RELOAD, "Nach rechts drehen") { host.turn(listOf(p.node), 1) }
    MenuRow(Glyph.UNDO, "Nach links drehen") { host.turn(listOf(p.node), -1) }
}

/** Verschieben: up, down, into the group above, out of its group (only the ways there are). */
@Composable
private fun MoveSub(node: String, host: PageMenuHost, back: () -> Unit) {
    MenuBack(Ui.word("move", "Verschieben"), back)
    val ways = PageMenuRules.moves(host.outlineRows, node)
    if (ways.isEmpty()) MenuMuted("Keine andere Stelle")
    ways.forEach { m ->
        when (m) {
            PageMenuRules.Move.UP -> MenuRow(Glyph.UP_ARROW, "Nach oben") { host.move(node, m.how) }
            PageMenuRules.Move.DOWN -> MenuRow(Glyph.DOWN_ARROW, "Nach unten") { host.move(node, m.how) }
            PageMenuRules.Move.INTO -> MenuRow(Glyph.GROUP, "In die Gruppe darüber") { host.move(node, m.how) }
            PageMenuRules.Move.OUT -> MenuRow(Glyph.LEFT, "Aus der Gruppe heraus") { host.move(node, m.how) }
        }
    }
}

/**
 * A group's menu (its title on the page, held in the outline): rename, a page or a group in it,
 * delete; fold; move.
 */
@Composable
fun GroupMenuBody(g: MenuGroup, host: PageMenuHost, rename: (String, String) -> Unit, close: () -> Unit) {
    var moving by remember(g.node) { mutableStateOf(false) }
    if (moving) return MoveSub(g.node, host) { moving = false }
    MenuSection(PageMenuRules.groupHeading(g.title))
    var sure by remember(g.node) { mutableStateOf(false) }
    MenuIconRow(listOf(
        MenuIcon(Glyph.PEN, Ui.word("rename", "Umbenennen")) { close(); rename(g.node, g.title) },
        MenuIcon(Glyph.PAGE, Ui.word("new_page", "Neue Seite")) { close(); host.newPageIn(g.node) },
        MenuIcon(Glyph.GROUP, "Untergruppe") { close(); host.newGroupIn(g.node) },
        MenuIcon(Glyph.TRASH, if (sure) "Wirklich löschen?" else Ui.word("delete", "Löschen"), selected = sure, danger = true) {
            if (!sure) sure = true else { close(); host.delete(g.node, "Gruppe") }
        },
    ))
    MenuLine()
    MenuRow(if (g.collapsed) Glyph.DOWN_ARROW else Glyph.UP_ARROW, if (g.collapsed) "Aufklappen" else "Zuklappen", trailing = { MenuNote("${g.count}") }) {
        close(); host.fold(g.node, !g.collapsed)
    }
    MenuSub(Glyph.SWAP, Ui.word("move", "Verschieben")) { moving = true }
}

/** A paper to pick, as wide as its place in the row: a little sheet with its lines, its name under it. */
@Composable
fun PaperPick(bg: FfiBackground, label: String, selected: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = label, onClick = onClick).padding(3.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        androidx.compose.foundation.Canvas(
            Modifier.fillMaxWidth().aspectRatio(44f / 58f).clip(RoundedCornerShape(5.dp)).background(Ui.Paper)
                .border(2.dp, if (selected) Ui.Red else Color.Transparent, RoundedCornerShape(5.dp))
        ) {
            val line = Color(0xFFCBD2DD)
            val st = 5.dp.toPx()
            when (bg) {
                FfiBackground.LINES -> { var y = st * 1.5f; while (y < size.height) { drawLine(line, Offset(0f, y), Offset(size.width, y), 1f); y += st } }
                FfiBackground.GRID -> {
                    var x = st; while (x < size.width) { drawLine(line, Offset(x, 0f), Offset(x, size.height), 1f); x += st }
                    var y = st; while (y < size.height) { drawLine(line, Offset(0f, y), Offset(size.width, y), 1f); y += st }
                }
                FfiBackground.DOTS -> { var x = st; while (x < size.width) { var y = st; while (y < size.height) { drawCircle(line, 1.1f, Offset(x, y)); y += st }; x += st } }
                FfiBackground.CORNELL -> {
                    val red = Color(0x99D71921)
                    drawLine(red, Offset(size.width * 0.28f, size.height * 0.1f), Offset(size.width * 0.28f, size.height * 0.78f), 1.5f)
                    drawLine(red, Offset(0f, size.height * 0.78f), Offset(size.width, size.height * 0.78f), 1.5f)
                }
                FfiBackground.BLANK, FfiBackground.TEXT -> {}
            }
        }
        Text(label, color = if (selected) Ui.Chalk else Ui.Muted, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp))
    }
}

/**
 * A small menu at a row of a list (the outline): under the row, above it when there is no room
 * below, kept inside the window; a tap beside it closes it ([onDismiss]).
 */
@Composable
fun RowMenu(onDismiss: () -> Unit, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val gap = with(androidx.compose.ui.platform.LocalDensity.current) { 4.dp.roundToPx() }
    val provider = remember {
        object : androidx.compose.ui.window.PopupPositionProvider {
            override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
                layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
                val x = (anchorBounds.left + (anchorBounds.width - popupContentSize.width) / 2).coerceIn(gap, (windowSize.width - popupContentSize.width - gap).coerceAtLeast(gap))
                val below = anchorBounds.bottom + gap
                val y = if (below + popupContentSize.height > windowSize.height && anchorBounds.top - gap - popupContentSize.height >= 0) anchorBounds.top - gap - popupContentSize.height
                else below.coerceAtMost((windowSize.height - popupContentSize.height - gap).coerceAtLeast(0))
                return androidx.compose.ui.unit.IntOffset(x, y)
            }
        }
    }
    androidx.compose.ui.window.Popup(popupPositionProvider = provider, onDismissRequest = onDismiss, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
        MenuPanel(content = content)
    }
}
