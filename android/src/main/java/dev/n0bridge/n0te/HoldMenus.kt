package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiHoldMenu

/**
 * 1.0 (pkg M): a finger held on a page opens one of three menus, as picked in the settings
 * ([HoldSettings]): the card (big tiles at the finger, the default), the bar (one row at the
 * finger, the page's row under it) or the ring (hold, drag towards a tile, let go). What shows
 * comes from the core (`hold_menu` over the FFI): the user's tiles that work there, in their order.
 */
object HoldLook {
    /** A tile's glyph. */
    fun glyph(key: String): Glyph = when (key) {
        "select" -> Glyph.LASSO
        "text" -> Glyph.TEXT
        "picture" -> Glyph.PICTURE
        "graph" -> Glyph.PLOT
        "space" -> Glyph.SPACE
        "loupe" -> Glyph.LOUPE
        "web" -> Glyph.WEB_PAGE
        "video" -> Glyph.VIDEO
        "pdf" -> Glyph.PDF
        "browser" -> Glyph.GLOBE
        "link" -> Glyph.LINK
        "snip" -> Glyph.CROP
        "ruler" -> Glyph.RULER
        "laser" -> Glyph.LASER
        else -> Glyph.MORE
    }

    fun label(key: String, short: Boolean = false): String = uniffi.n0te_ffi.holdTileLabel(key, short)

    /** The width of the card (dp): four tiles of 72 with gaps and padding. */
    const val CARD_W = 336
    const val RING_OUTER = 150f
    const val RING_INNER = 68f
}

/** What is about to be pasted: what it is ("Zeichnung"), a note ("gerade kopiert"), its strokes or picture. */
class HoldPaste(val title: String, val note: String, val clip: Clip?, val picture: androidx.compose.ui.graphics.ImageBitmap? = null)

/** What the hold menus do (the pane does it). */
interface HoldActions {
    fun tile(key: String)
    fun paste()
    /** The page's row: "menu" (the page's menu), "new" (a page below), "mark", "turn". */
    fun page(act: String)
    /** "Mehr": the tiles that aren't shown and the rest, in the menu's place. */
    fun more()
}

/** What is copied, small: its strokes scaled into the box, or its picture. */
@Composable
fun PastePreview(p: HoldPaste, modifier: Modifier) {
    Box(modifier.clip(RoundedCornerShape(8.dp)).background(Ui.Paper), contentAlignment = Alignment.Center) {
        val pic = p.picture
        val clip = p.clip
        when {
            pic != null -> androidx.compose.foundation.Image(pic, null, Modifier.padding(4.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
            clip != null && clip.data.isNotEmpty() -> Canvas(Modifier.padding(5.dp).fillMaxWidth().height(40.dp)) {
                val b = clip.bounds
                val k = minOf(size.width / b.width().coerceAtLeast(1f), size.height / b.height().coerceAtLeast(1f))
                val ox = (size.width - b.width() * k) / 2f
                val oy = (size.height - b.height() * k) / 2f
                clip.data.forEach { s ->
                    val f = floatsOf(s.samples)
                    val path = Path()
                    for (i in 0 until f.size / 4) {
                        val px = ox + (f[i * 4] - b.left) * k; val py = oy + (f[i * 4 + 1] - b.top) * k
                        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
                    }
                    drawPath(path, Color(s.brush.color.toInt()).copy(alpha = 1f), style = Stroke(width = (s.brush.width * k).coerceIn(1f, 4f), cap = androidx.compose.ui.graphics.StrokeCap.Round))
                }
            }
            else -> GlyphIcon(Glyph.PASTE, Color(0xFF555555), 20.dp)
        }
    }
}

/** "Einfügen" as the card's and the bar's first thing: in the accent, with what is copied. */
@Composable
fun PasteStrip(p: HoldPaste, modifier: Modifier, compact: Boolean, onClick: () -> Unit) {
    Row(modifier.clip(RoundedCornerShape(14.dp)).background(Ui.Red).clickable(onClickLabel = "Einfügen", onClick = onClick).padding(6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        PastePreview(p, Modifier.size(width = if (compact) 48.dp else 58.dp, height = if (compact) 36.dp else 44.dp))
        Column(Modifier.padding(start = 10.dp, end = 6.dp).then(if (compact) Modifier else Modifier.weight(1f))) {
            Text("Einfügen", color = Ui.OnAccent, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1)
            if (!compact) Text("${p.title}, ${p.note}", color = Ui.OnAccent.copy(alpha = 0.85f), fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (!compact) Box(Modifier.padding(end = 6.dp)) { GlyphIcon(Glyph.PASTE, Ui.OnAccent, 20.dp) }
    }
}

/** A tile of the card: its glyph over its name. */
@Composable
fun HoldTile(key: String, modifier: Modifier, onClick: () -> Unit) {
    val st = Ui.theme.style
    Column(
        modifier.height(72.dp).clip(RoundedCornerShape(minOf(st.button, 12f).dp)).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
            .clickable(onClickLabel = HoldLook.label(key), onClick = onClick).padding(horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        GlyphIcon(HoldLook.glyph(key), Ui.Chalk, 24.dp)
        Text(HoldLook.label(key), color = Ui.Chalk, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Clip, modifier = Modifier.padding(top = 6.dp))
    }
}

/** A small icon with its word under it (the page's row). */
@Composable
fun HoldSmall(g: Glyph, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = label, onClick = onClick).padding(vertical = 5.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally) {
        GlyphIcon(g, Ui.Chalk, 18.dp)
        Text(label, color = Ui.Muted, fontSize = 10.sp, maxLines = 1, modifier = Modifier.padding(top = 2.dp))
    }
}

/** The page held on, small. */
@Composable
fun PageMini(modifier: Modifier) {
    Box(modifier.clip(RoundedCornerShape(4.dp)).background(Ui.Paper).border(1.dp, Ui.Border, RoundedCornerShape(4.dp))) {
        Canvas(Modifier.fillMaxWidth().height(44.dp)) {
            val line = Color(0xFFCBD2DD)
            var y = size.height * 0.25f
            while (y < size.height * 0.85f) { drawLine(line, Offset(size.width * 0.18f, y), Offset(size.width * 0.82f, y), 1f); y += size.height * 0.14f }
        }
    }
}

/** The card (the default): "Einfügen" with what is copied, the tiles four to a row, the page's row. */
@Composable
fun HoldCard(m: FfiHoldMenu, paste: HoldPaste?, page: String?, marked: Boolean, act: HoldActions) {
    val st = Ui.theme.style
    val shape = RoundedCornerShape(minOf(st.panel, 22f).dp)
    Column(Modifier.width(HoldLook.CARD_W.dp).then(if (st.lift) Modifier.shadow(14.dp, shape) else Modifier).clip(shape).background(Ui.Bar)
        .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, Ui.Border, shape) else Modifier).padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (paste != null) PasteStrip(paste, Modifier.fillMaxWidth(), compact = false) { act.paste() }
        m.tiles.chunked(4).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { k -> HoldTile(k, Modifier.weight(1f)) { act.tile(k) } }
                repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
        if (m.pageRow && page != null) {
            Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = page) { act.page("menu") }.padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    PageMini(Modifier.size(width = 34.dp, height = 44.dp))
                    Text(page, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1, modifier = Modifier.padding(start = 10.dp))
                }
                Spacer(Modifier.weight(1f))
                HoldSmall(Glyph.PAGE_ADD, "Neue", Modifier.width(52.dp)) { act.page("new") }
                HoldSmall(Glyph.MARK, if (marked) "Gemerkt" else Ui.word("bookmark", "Merken"), Modifier.width(52.dp)) { act.page("mark") }
                HoldSmall(Glyph.RELOAD, Ui.word("rotate", "Drehen"), Modifier.width(52.dp)) { act.page("turn") }
                HoldSmall(Glyph.MORE, "Mehr", Modifier.width(44.dp)) { act.more() }
            }
        } else if (m.more.isNotEmpty()) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { HoldSmall(Glyph.MORE, "Mehr", Modifier.width(52.dp)) { act.more() } }
        }
    }
}

/** The bar: one row at the finger ("Einfügen" first, then the first tiles), the page's row under it. */
@Composable
fun HoldBar(m: FfiHoldMenu, paste: HoldPaste?, page: String?, marked: Boolean, act: HoldActions) {
    val st = Ui.theme.style
    val shape = RoundedCornerShape(minOf(st.panel, 22f).dp)
    val bar = Modifier.then(if (st.lift) Modifier.shadow(12.dp, shape) else Modifier).clip(shape).background(Ui.Bar)
        .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, Ui.Border, shape) else Modifier)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(bar.padding(6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            if (paste != null) PasteStrip(paste, Modifier.padding(end = 4.dp), compact = true) { act.paste() }
            m.tiles.take(BAR_TILES).forEach { k ->
                Column(Modifier.width(58.dp).clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = HoldLook.label(k)) { act.tile(k) }.padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally) {
                    GlyphIcon(HoldLook.glyph(k), Ui.Chalk, 22.dp)
                    Text(HoldLook.label(k, short = true), color = Ui.Chalk, fontSize = 10.sp, maxLines = 1, modifier = Modifier.padding(top = 4.dp))
                }
            }
        }
        if (m.pageRow && page != null) Row(bar.padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            @Composable fun Item(g: Glyph?, label: String, bold: Boolean = false, onClick: () -> Unit) =
                Row(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = label, onClick = onClick).padding(horizontal = 10.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (g != null) GlyphIcon(g, Ui.Chalk, 16.dp)
                    if (label.isNotEmpty()) Text(label, color = Ui.Chalk, fontSize = 13.sp, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, maxLines = 1, modifier = Modifier.padding(start = if (g != null) 6.dp else 0.dp))
                }
            Item(null, page, bold = true) { act.page("menu") }
            Item(Glyph.PAGE_ADD, Ui.word("new_page", "Neue Seite")) { act.page("new") }
            Item(Glyph.MARK, if (marked) "Gemerkt" else Ui.word("bookmark", "Merken")) { act.page("mark") }
            Item(Glyph.RELOAD, Ui.word("rotate", "Drehen")) { act.page("turn") }
            Item(Glyph.MORE, "") { act.more() }
        } else if (m.more.isNotEmpty() || m.tiles.size > BAR_TILES) Row(bar.padding(horizontal = 6.dp)) {
            Box(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = "Mehr") { act.more() }.padding(10.dp)) { GlyphIcon(Glyph.MORE, Ui.Chalk, 16.dp) }
        }
    }
}

/** How many tiles the bar shows before "⋯" (core hold::BAR_TILES). */
const val BAR_TILES = 6

/**
 * The ring around the finger: a tile in each direction ("" = Mehr), "Einfügen" in its middle,
 * the page's row under it. [lit]: the wedge the held finger points at (-1: none; the pane follows
 * the finger, NotebookView.onHoldDrag); a tap on a wedge [pick]s it too.
 */
@Composable
fun HoldRing(m: FfiHoldMenu, paste: HoldPaste?, page: String?, marked: Boolean, lit: Int, act: HoldActions, pick: (Int) -> Unit) {
    val density = LocalDensity.current
    val outer = HoldLook.RING_OUTER
    val inner = HoldLook.RING_INNER
    val n = m.ring.size
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size((outer * 2).dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.size((outer * 2).dp).pointerInput(m.ring) {
                detectTapGestures { o ->
                    val c = size.width / 2f
                    val dead = with(density) { inner.dp.toPx() }
                    val w = uniffi.n0te_ffi.holdRingWedge(o.x - c, o.y - c, n.toUInt(), dead)
                    if (w >= 0) pick(w) else if (paste != null) act.paste()
                }
            }) {
                val c = Offset(size.width / 2f, size.height / 2f)
                val ro = size.width / 2f
                val ri = with(density) { inner.dp.toPx() }
                val step = 360f / n.coerceAtLeast(1)
                for (i in 0 until n) {
                    val mid = i * step
                    val p = Path().apply {
                        arcTo(Rect(c.x - ro, c.y - ro, c.x + ro, c.y + ro), mid - step / 2f, step, true)
                        arcTo(Rect(c.x - ri, c.y - ri, c.x + ri, c.y + ri), mid + step / 2f, -step, false)
                        close()
                    }
                    drawPath(p, if (i == lit) Ui.Red else Ui.Bar)
                    drawPath(p, Ui.Border, style = Stroke(1.dp.toPx()))
                }
            }
            // The tiles' glyphs and words in the middle of their wedges.
            m.ring.forEachIndexed { i, k ->
                val a = Math.toRadians((i * 360.0 / n))
                val r = (outer + inner) / 2f
                val dx = (kotlin.math.cos(a) * r).toFloat()
                val dy = (kotlin.math.sin(a) * r).toFloat()
                val tint = if (i == lit) Ui.OnAccent else Ui.Chalk
                Column(Modifier.offset(dx.dp, dy.dp).width(64.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    GlyphIcon(if (k.isEmpty()) Glyph.MORE else HoldLook.glyph(k), tint, 20.dp)
                    Text(if (k.isEmpty()) "Mehr" else HoldLook.label(k, short = true), color = tint, fontSize = 10.sp, maxLines = 1, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 3.dp))
                }
            }
            if (paste != null) Column(Modifier.size(((inner - 6f) * 2).dp).clip(CircleShape).background(Ui.Elevated).clickable(onClickLabel = "Einfügen") { act.paste() },
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                PastePreview(paste, Modifier.size(width = 56.dp, height = 36.dp))
                Text("Einfügen", color = Ui.Chalk, fontSize = 12.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 4.dp))
            }
        }
        if (m.pageRow && page != null) {
            val st = Ui.theme.style
            val shape = RoundedCornerShape(minOf(st.panel, 22f).dp)
            Row(Modifier.padding(top = 10.dp).clip(shape).background(Ui.Bar).then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, Ui.Border, shape) else Modifier).padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Text(page, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1,
                    modifier = Modifier.clip(RoundedCornerShape(12.dp)).clickable { act.page("menu") }.padding(horizontal = 10.dp, vertical = 10.dp))
                listOf(Triple(Glyph.PAGE_ADD, "new", Ui.word("new_page", "Neue Seite")), Triple(Glyph.MARK, "mark", if (marked) "Gemerkt" else Ui.word("bookmark", "Merken")), Triple(Glyph.RELOAD, "turn", Ui.word("rotate", "Drehen"))).forEach { (g, a, l) ->
                    Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = l) { act.page(a) }, contentAlignment = Alignment.Center) { GlyphIcon(g, Ui.Chalk, 17.dp) }
                }
                Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = "Mehr") { act.more() }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MORE, Ui.Chalk, 17.dp) }
            }
        }
    }
}

/**
 * A popup whose middle is at [at] (the ring around the finger), kept inside the window: [at] in
 * window px, or ([inParent]) from the top left of the layout the popup is placed in.
 */
class CenteredAt(private val at: Offset, private val inParent: Boolean = false) : androidx.compose.ui.window.PopupPositionProvider {
    override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
                                   layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): IntOffset {
        val ax = at.x + if (inParent) anchorBounds.left else 0
        val ay = at.y + if (inParent) anchorBounds.top else 0
        // The ring's middle (not the page's row under it) at the finger: the ring is as high as wide.
        val x = (ax - popupContentSize.width / 2f).toInt().coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val y = (ay - minOf(popupContentSize.width, popupContentSize.height) / 2f).toInt().coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height))
        return IntOffset(x, y)
    }
}

/**
 * "Mehr" (a smaller menu in place): the picked tiles the menu had no room for ([shown]: how many
 * it showed), the tiles that work here but aren't picked, the page's menu, "Kacheln anpassen".
 */
@Composable
fun HoldMore(m: FfiHoldMenu, shown: Int, page: String?, act: HoldActions, settings: (() -> Unit)?, note: (() -> Unit)? = null) {
    MenuSection("Mehr")
    (m.tiles.drop(shown) + m.more).distinct().forEach { k -> MenuRow(HoldLook.glyph(k), HoldLook.label(k)) { act.tile(k) } }
    // For a friend (only with one).
    if (note != null) MenuRow(Glyph.NOTE, "Zettel kleben") { note() }
    if (m.pageRow && page != null) {
        MenuLine()
        MenuSub(Glyph.PAGE, page) { act.page("menu") }
    }
    if (settings != null) {
        MenuLine()
        MenuRow(Glyph.SETTINGS, "Kacheln anpassen …") { settings() }
    }
}

/** How many tiles each style shows itself (the rest is in "Mehr"). */
fun holdShown(style: String, m: FfiHoldMenu): Int = when (style) {
    "bar" -> minOf(BAR_TILES, m.tiles.size)
    "ring" -> m.ring.count { it.isNotEmpty() }
    else -> m.tiles.size
}

// --- Einstellungen › Finger halten -----------------------------------------------------------

/**
 * The settings piece (1.0, pkg M; Einstellungen › Finger & Gesten, package E places it): the
 * three menus as pictures to pick (Karte, Leiste, Ring), "Kacheln auswählen und sortieren"
 * (which tiles, in which order), "Auch mit dem Stift halten", and a piece of paper to try the
 * picked menu on (hold a finger on it). Self-contained: reads and writes [Settings] itself.
 */
@Composable
fun HoldSettings() {
    var tick by remember { mutableIntStateOf(0) }
    @Suppress("UNUSED_VARIABLE") val t = tick
    var sorting by remember { mutableStateOf(false) }
    val style = uniffi.n0te_ffi.holdStyle(Settings.holdMenu)
    val mine = uniffi.n0te_ffi.holdTiles(Settings.holdTiles)
    val all = uniffi.n0te_ffi.holdAllTiles()
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            listOf(Triple("card", "Karte", "Große Kacheln"), Triple("bar", "Leiste", "Eine Reihe am Finger"), Triple("ring", "Ring", "Halten, ziehen, loslassen")).forEach { (key, name, sub) ->
                val on = style == key
                Column(Modifier.weight(1f).option(on).clickable(onClickLabel = name) { Settings.set("hold_menu", key); tick++ }.padding(12.dp)) {
                    HoldPicture(key, Modifier.fillMaxWidth().height(96.dp))
                    Row(Modifier.padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(name, color = Ui.Chalk, fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                        if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp)
                    }
                    Text(sub, color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        Column(Modifier.fillMaxWidth().group()) {
            MenuRow(Glyph.GRID, "Kacheln auswählen und sortieren", trailing = {
                Row(verticalAlignment = Alignment.CenterVertically) { MenuNote("${mine.size} von ${all.size}"); Box(Modifier.padding(start = 6.dp)) { GlyphIcon(if (sorting) Glyph.UP_ARROW else Glyph.FORWARD, Ui.Muted, 14.dp) } }
            }) { sorting = !sorting }
            if (sorting) {
                fun save(list: List<String>) { Settings.set("hold_tiles", uniffi.n0te_ffi.holdTilesText(list)); tick++ }
                // The picked ones in their order (up / down), then the others to pick.
                mine.forEachIndexed { i, k ->
                    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).padding(start = 14.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(22.dp).clip(RoundedCornerShape(6.dp)).background(Ui.Red).clickable { save(mine - k) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CHECK, Ui.OnAccent, 14.dp) }
                        GlyphIcon(HoldLook.glyph(k), Ui.Chalk, 18.dp)
                        Text(HoldLook.label(k), color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(start = 10.dp).weight(1f))
                        Box(Modifier.size(36.dp).clip(CircleShape).clickable(enabled = i > 0, onClickLabel = "Nach oben") { save(mine.toMutableList().apply { add(i - 1, removeAt(i)) }) }, contentAlignment = Alignment.Center) {
                            GlyphIcon(Glyph.UP_ARROW, if (i > 0) Ui.Chalk else Ui.Border, 16.dp)
                        }
                        Box(Modifier.size(36.dp).clip(CircleShape).clickable(enabled = i < mine.size - 1, onClickLabel = "Nach unten") { save(mine.toMutableList().apply { add(i + 1, removeAt(i)) }) }, contentAlignment = Alignment.Center) {
                            GlyphIcon(Glyph.DOWN_ARROW, if (i < mine.size - 1) Ui.Chalk else Ui.Border, 16.dp)
                        }
                    }
                }
                all.filter { it !in mine }.forEach { k ->
                    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable { save(mine + k) }.padding(start = 14.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(22.dp).clip(RoundedCornerShape(6.dp)).border(1.5.dp, Ui.Muted, RoundedCornerShape(6.dp)))
                        GlyphIcon(HoldLook.glyph(k), Ui.Muted, 18.dp)
                        Text(HoldLook.label(k), color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.padding(start = 10.dp).weight(1f))
                    }
                }
                Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 6.dp)) {
                    Spacer(Modifier.weight(1f))
                    Btn("Wie am Anfang", BtnKind.QUIET) { Settings.set("hold_tiles", ""); tick++ }
                }
            }
            MenuSwitch(Glyph.PEN, "Auch mit dem Stift halten", Settings.holdPen) { Settings.set("hold_pen", it); tick++ }
        }
        HoldTry(style, Settings.holdTiles)
    }
}

/** A small picture of a hold menu (the settings' choice). */
@Composable
fun HoldPicture(style: String, modifier: Modifier) {
    val dark = Color(0xFF17171A)
    val tile = Color(0xFF3A3A40)
    val accent = Ui.Red
    Canvas(modifier.clip(RoundedCornerShape(8.dp)).background(Ui.Paper)) {
        val step = 8.dp.toPx()
        val grid = Color(0xFFDDE2EA)
        var x = step; while (x < size.width) { drawLine(grid, Offset(x, 0f), Offset(x, size.height), 1f); x += step }
        var y = step; while (y < size.height) { drawLine(grid, Offset(0f, y), Offset(size.width, y), 1f); y += step }
        val c = Offset(size.width / 2f, size.height / 2f)
        val u = minOf(size.width, size.height) / 100f
        when (style) {
            "bar" -> {
                drawRoundRect(dark, Offset(c.x - 42 * u, c.y - 9 * u), Size(84 * u, 18 * u), androidx.compose.ui.geometry.CornerRadius(9 * u))
                drawRoundRect(accent, Offset(c.x - 39 * u, c.y - 6 * u), Size(20 * u, 12 * u), androidx.compose.ui.geometry.CornerRadius(6 * u))
                for (i in 0 until 5) drawRoundRect(tile, Offset(c.x - 15 * u + i * 11 * u, c.y - 5 * u), Size(8 * u, 10 * u), androidx.compose.ui.geometry.CornerRadius(2 * u))
            }
            "ring" -> {
                drawCircle(dark, 40 * u, c, style = Stroke(24 * u))
                drawArc(accent, -22f, 44f, false, Offset(c.x - 40 * u, c.y - 40 * u), Size(80 * u, 80 * u), style = Stroke(24 * u))
            }
            else -> {
                drawRoundRect(dark, Offset(c.x - 30 * u, c.y - 38 * u), Size(60 * u, 76 * u), androidx.compose.ui.geometry.CornerRadius(7 * u))
                drawRoundRect(accent, Offset(c.x - 26 * u, c.y - 34 * u), Size(52 * u, 14 * u), androidx.compose.ui.geometry.CornerRadius(4 * u))
                for (r in 0 until 2) for (k in 0 until 3) drawRoundRect(tile, Offset(c.x - 26 * u + k * 18 * u, c.y - 15 * u + r * 18 * u), Size(15 * u, 15 * u), androidx.compose.ui.geometry.CornerRadius(3 * u))
            }
        }
    }
}

/** A piece of paper to try the picked hold menu on: hold a finger there; a tile only says what it would do. */
@Composable
fun HoldTry(style: String, tiles: String) {
    var at by remember { mutableStateOf<Offset?>(null) }
    var said by remember { mutableStateOf<String?>(null) }
    var more by remember { mutableStateOf(false) }
    val m = remember(style, tiles) { uniffi.n0te_ffi.holdMenu(tiles, uniffi.n0te_ffi.FfiHoldSpot(false, false, false, true, false, false, true, true, false)) }
    val paste = remember { HoldPaste("Zeichnung", "gerade kopiert", null) }
    val acts = object : HoldActions {
        override fun tile(key: String) { said = HoldLook.label(key); at = null }
        override fun paste() { said = "Einfügen"; at = null }
        override fun page(act: String) { said = when (act) { "new" -> "Neue Seite"; "mark" -> "Merken"; "turn" -> "Drehen"; else -> "Seite 2" }; at = null }
        override fun more() { more = true }
    }
    Column(Modifier.fillMaxWidth().group().padding(12.dp)) {
        Text("Ausprobieren: halte einen Finger auf das Papier", color = Ui.Muted, fontSize = 12.sp)
        Box(Modifier.padding(top = 8.dp).fillMaxWidth().height(140.dp).clip(RoundedCornerShape(10.dp)).background(Ui.Paper)
            .pointerInput(style) { detectTapGestures(onLongPress = { o -> at = o; said = null; more = false }, onTap = { at = null }) },
            contentAlignment = Alignment.Center) {
            Text(said?.let { "„$it“ – das täte es jetzt" } ?: "Halten …", color = Color(0xFF6B7280), fontSize = 13.sp)
            at?.let { o ->
                androidx.compose.ui.window.Popup(popupPositionProvider = CenteredAt(o, inParent = true), onDismissRequest = { at = null },
                    properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                    N0teType {
                        if (more) MenuPanel { HoldMore(m, holdShown(style, m), "Seite 2", acts, null) }
                        else when (style) {
                            "bar" -> HoldBar(m, paste, "Seite 2", false, acts)
                            "ring" -> HoldRing(m, paste, "Seite 2", false, -1, acts) { i -> m.ring.getOrNull(i)?.let { if (it.isEmpty()) acts.more() else acts.tile(it) } }
                            else -> HoldCard(m, paste, "Seite 2", false, acts)
                        }
                    }
                }
            }
        }
    }
}
