package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiSheetSpec

/**
 * "Neues Notizbuch" (1.0, board r4/Neu4 A + B): first a real notebook lying on a desk (A,
 * "Schreibtisch"): the title is written straight onto its label, the tabs under the desk change
 * its cover, paper, format, folder and extras, each with real pictures. A tap on the notebook
 * opens it (B, "Aufgeschlagen"): the inside cover with title, folder and cover on the left, the
 * first page on the right, where the squares' size is dragged on the paper and the format by its
 * corner. Every format and size of its own (25 mm to 5 m) stays reachable ("Genau"). Phone-narrow:
 * the desk alone, the open notebook on the whole screen. n0te Laptop/Tablet: new_notebook.rs.
 */

/** What the new notebook becomes. */
data class NewNotebook(val title: String, val folder: String, val spec: FfiSheetSpec, val cover: String, val pinned: Boolean, val tags: List<String>)

/** The choices while the dialog is open, pre-filled with what is kept for new notebooks. */
class NewNotebookState(folder: String) {
    var title by mutableStateOf("")
    var folder by mutableStateOf(folder)
    var bg by mutableStateOf(Settings.defaultPaper.takeIf { it != FfiBackground.TEXT } ?: FfiBackground.GRID)
    var spacing by mutableStateOf(Settings.spacingFor(bg))
    var size by mutableStateOf(Settings.newSize)
    var cover by mutableStateOf(Settings.str("new_cover", "page"))
    var open by mutableStateOf(false)
    var tab by mutableStateOf("paper")
    var exact by mutableStateOf(false)
    var exactFormat by mutableStateOf(false)
    var pinned by mutableStateOf(false)
    val tags = mutableStateListOf<String>()
    var keep by mutableStateOf(false)
    /** A new folder's name being typed. */
    var newFolder by mutableStateOf<String?>(null)
    /** The folder it goes into: the column it is typed in ("" = the top level). */
    var newFolderAt by mutableStateOf("")
    /** The search over the folders. */
    var folderQuery by mutableStateOf("")
    /** How many squares the page's handle spans while it is held. */
    var span by mutableStateOf<Int?>(null)

    fun result() = NewNotebook(title.trim(), folder.trim(), FfiSheetSpec(size.first, size.second, bg, spacing, null, 0u), cover, pinned, tags.toList())

    /** "Für neue Notizbücher merken": paper, its spacing, the size and the cover. */
    fun remember() {
        Settings.set("paper", bg.name)
        when (bg) { FfiBackground.GRID -> Settings.set("grid_size", spacing); FfiBackground.DOTS -> Settings.set("dot_spacing", spacing); FfiBackground.BLANK -> {}; else -> Settings.set("line_spacing", spacing) }
        Settings.setNewSize(size.first, size.second)
        Settings.set("new_cover", cover)
    }
}

/** How words name a paper, a format, a folder. */
object NewWords {
    fun paper(bg: FfiBackground, spacing: Float): String {
        val mm = uniffi.n0te_ffi.paperSpacingLabel(spacing)
        return when (bg) {
            FfiBackground.BLANK -> "Leer"
            FfiBackground.GRID -> "Kästchen $mm"
            FfiBackground.LINES -> "Linien $mm"
            FfiBackground.DOTS -> "Punkte $mm"
            FfiBackground.CORNELL -> "Cornell $mm"
            FfiBackground.TEXT -> "Textseite"
        }
    }
    fun folder(f: String) = if (f.isEmpty()) "Ohne Ordner" else f.split('/').joinToString(" › ")
    fun extras(s: NewNotebookState): String {
        val parts = ArrayList<String>()
        if (s.pinned) parts += "Angeheftet"
        when (s.tags.size) { 0 -> {}; 1 -> parts += "Tag „${s.tags[0]}“"; else -> parts += "${s.tags.size} Tags" }
        if (s.keep) parts += "Gemerkt"
        return if (parts.isEmpty()) "Keine" else parts.joinToString(" · ")
    }
}

/** How many dp a millimetre of the open notebook's first page is (5 mm squares: 19 dp, as on the board). */
private const val PAGE_MM_DP = 3.8f

/** The squares the page's handle spans: whole ones, about 240 dp. */
fun handleSpan(spacing: Float): Int = (240f / (Formats.mm(spacing) * PAGE_MM_DP)).let { kotlin.math.round(it).toInt() }.coerceIn(1, 24)

/**
 * The new notebook over the library. [folders]: the folder tree; [usedFolders]: the
 * notebooks' folders, the one changed last first; [knownTags]: the library's tags;
 * [onMakeFolder]: a folder made here (kept while it is empty); [onCreate]: "Anlegen".
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NewNotebookDialog(folder: String, folders: List<LibraryOrg.Node>, usedFolders: List<String>, knownTags: List<String>, onMakeFolder: (String) -> Unit, onDismiss: () -> Unit, onCreate: (NewNotebook) -> Unit) {
    val s = remember { NewNotebookState(folder) }
    val create = { if (s.keep) s.remember(); onCreate(s.result()) }
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        N0teType {
            // (Room for the on-screen keyboard: the notebook gets smaller, tabs and strip stay in sight.)
            // A tap beside the notebook closes it (the dialog fills the screen to centre it).
            BoxWithConstraints(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { onDismiss() } }.systemBarsPadding().imePadding(), contentAlignment = Alignment.Center) {
                val narrow = maxWidth < 640.dp
                val w = if (narrow) maxWidth else minOf(1000.dp, maxWidth - 32.dp)
                val h = if (narrow) maxHeight else minOf(700.dp, maxHeight - 32.dp).coerceAtLeast(minOf(420.dp, maxHeight))
                val shape = RoundedCornerShape(if (narrow) 0.dp else Ui.theme.style.panel.dp)
                Box(Modifier.size(w, h).then(if (narrow) Modifier.background(Ui.Surface) else Modifier.panel()).clip(shape).pointerInput(Unit) { detectTapGestures { } }) {
                    if (s.open) OpenNotebook(s, folders, w, h, narrow, onMakeFolder, onDismiss, create)
                    else Desk(s, folders, usedFolders, knownTags, w, h, onMakeFolder, onDismiss, create)
                }
            }
        }
    }
}

/** The title is ready to type with real keys attached; without them the keyboard comes up only when it is tapped. */
@Composable
private fun FocusForKeys(focus: FocusRequester) {
    val c = androidx.compose.ui.platform.LocalConfiguration.current
    val keys = c.keyboard == android.content.res.Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden == android.content.res.Configuration.HARDKEYBOARDHIDDEN_NO
    androidx.compose.runtime.LaunchedEffect(Unit) { if (keys) runCatching { focus.requestFocus() } }
}

/** The desk's wood (the design's backdrop when it is wood) or its background; the words on it. */
private data class DeskLook(val wood: Pair<Color, Color>?, val ink: Color, val quiet: Color)

private fun deskLook(): DeskLook {
    val l = Ui.look
    return if (l.backdrop == "wood") {
        val c = l.backdropColors
        DeskLook(Color(c.getOrElse(0) { 0xFF3A2A20 }) to Color(c.getOrElse(1) { 0xFF211813 }), Color(0xFFF3E9DC), Color(0xFFDCCFBF))
    } else DeskLook(null, Ui.Chalk, Ui.Muted)
}

/** The label's paper (the design's paper, a touch warmer) and the ink on it. */
private val labelPaper: Color get() = Ui.Paper.let { Color(it.red * 0.985f, it.green * 0.965f, it.blue * 0.92f) }
private val ink = Color(0xFF111114)
private val paperMuted = Color(0xFF8A8A92)

/** A paper's ruling from [origin], [size] big, [mmPx] px a millimetre. */
private fun DrawScope.ruling(bg: FfiBackground, spacing: Float, mmPx: Float, origin: Offset, size: Size) {
    val step = (Formats.mm(spacing) * mmPx).coerceAtLeast(2.5f)
    val x0 = origin.x; val y0 = origin.y; val x1 = origin.x + size.width; val y1 = origin.y + size.height
    val line = Color(0xFFDDE2EA)
    when (bg) {
        FfiBackground.GRID -> {
            var x = x0 + step; while (x < x1) { drawLine(line, Offset(x, y0), Offset(x, y1), 1f); x += step }
            var y = y0 + step; while (y < y1) { drawLine(line, Offset(x0, y), Offset(x1, y), 1f); y += step }
        }
        FfiBackground.LINES, FfiBackground.CORNELL -> {
            var y = y0 + step; while (y < y1) { drawLine(Color(0xFFC9CED8), Offset(x0, y), Offset(x1, y), 1f); y += step }
            if (bg == FfiBackground.CORNELL) drawLine(Color(0xFFD71921), Offset(x0 + size.width * 0.28f, y0), Offset(x0 + size.width * 0.28f, y1), 1f)
        }
        FfiBackground.DOTS -> {
            var y = y0 + step
            while (y < y1) { var x = x0 + step; while (x < x1) { drawCircle(Color(0xFFA0A8B6), 1.2f, Offset(x, y)); x += step }; y += step }
        }
        else -> {}
    }
}

/** A small sheet of a paper (the strips' pictures). */
@Composable
private fun Sheet(bg: FfiBackground, spacing: Float, mmDp: Float, w: Dp, h: Dp, radius: Dp) {
    val shape = RoundedCornerShape(radius)
    Canvas(Modifier.size(w, h).shadow(4.dp, shape).clip(shape).background(Ui.Paper)) {
        ruling(bg, spacing, mmDp.dp.toPx(), Offset.Zero, size)
    }
}

/** A picture to pick: framed in the accent when chosen (3 dp, 3 off it), its name under it. */
@Composable
private fun Pick(label: String, on: Boolean, onClick: () -> Unit, picture: @Composable () -> Unit) {
    Column(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = label, onClick = onClick), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.border(3.dp, if (on) Ui.Red else Color.Transparent, RoundedCornerShape(12.dp)).padding(3.dp)) { picture() }
        Text(label, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.72f), fontSize = 12.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1,
            modifier = Modifier.padding(top = 5.dp))
    }
}

/** "Genau": a dashed box with a ruler. */
@Composable
private fun ExactBox(on: Boolean, h: Dp) {
    Box(Modifier.size(60.dp, h).clip(RoundedCornerShape(9.dp)).border(2.dp, if (on) Ui.Red else Ui.Muted.copy(alpha = 0.7f), RoundedCornerShape(9.dp)), contentAlignment = Alignment.Center) {
        GlyphIcon(Glyph.RULER, if (on) Ui.Red else Ui.Muted, 22.dp)
    }
}

// --- A: the desk --------------------------------------------------------------------------------------

@Composable
private fun Desk(s: NewNotebookState, folders: List<LibraryOrg.Node>, usedFolders: List<String>, knownTags: List<String>, w: Dp, h: Dp, onMakeFolder: (String) -> Unit, onDismiss: () -> Unit, create: () -> Unit) {
    val look = deskLook()
    // (Low, as over the on-screen keyboard: the strip keeps room for its pictures and their names,
    // the notebook goes on under the tabs, its title stays big enough to read while typing.)
    // (The folders' columns need more of it: below the search only a row would be left.)
    val stripH = minOf(236.dp, maxOf(h * 0.36f, minOf(130.dp, h * 0.4f), if (s.tab == "folder") h - 179.dp else 0.dp))
    val pic = ((stripH - 32.dp) / 126.dp).coerceIn(0.5f, 1f)
    val deskH = (h - stripH - 59.dp).coerceAtLeast(120.dp)
    val bh = minOf(328.dp, deskH - 70.dp).coerceAtLeast(240.dp)
    val bw = bh * 0.72f
    val bx = (w - bw) / 2 - bw * 0.1f
    val by = ((deskH - bh) / 2).coerceIn(22.dp, 36.dp)
    val k = bw / 236.dp
    val focus = remember { FocusRequester() }
    FocusForKeys(focus)
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxWidth().height(deskH).clipToBounds()) {
            val shape = RoundedCornerShape(topStart = Ui.theme.style.panel.dp, topEnd = Ui.theme.style.panel.dp)
            Canvas(Modifier.fillMaxSize().clip(shape)) {
                val wood = look.wood
                if (wood != null) {
                    drawRect(Brush.verticalGradient(listOf(wood.first, wood.second)))
                    var x = 6f; var i = 0
                    while (x < size.width) {
                        val wave = (3 + i % 5).toFloat()
                        val path = androidx.compose.ui.graphics.Path().apply { moveTo(x, 0f); cubicTo(x + wave, size.height * 0.33f, x - wave, size.height * 0.66f, x + 1f, size.height) }
                        drawPath(path, Color.Black.copy(alpha = 0.16f), style = Stroke(2.dp.toPx()))
                        x += (26 + (i * 7) % 11).dp.toPx(); i++
                    }
                } else drawRect(Brush.verticalGradient(listOf(Ui.Surface, Ui.Black)))
                // The first page behind the notebook, turned 7°.
                val bxp = bx.toPx(); val byp = by.toPx(); val bwp = bw.toPx(); val bhp = bh.toPx()
                val pw = bwp; val ph = bhp * 0.975f
                val c = Offset(bxp + bwp * 0.33f + pw / 2, byp + bhp * 0.04f + ph / 2)
                rotate(7f, c) {
                    drawRoundRect(Color.Black.copy(alpha = if (Ui.theme.dark) 0.35f else 0.14f), Offset(c.x - pw / 2 + 4.dp.toPx(), c.y - ph / 2 + 14.dp.toPx()), Size(pw, ph), androidx.compose.ui.geometry.CornerRadius(12.dp.toPx()))
                    drawRoundRect(Ui.Paper, Offset(c.x - pw / 2, c.y - ph / 2), Size(pw, ph), androidx.compose.ui.geometry.CornerRadius(8.dp.toPx()))
                    clipRect(c.x - pw / 2, c.y - ph / 2, c.x + pw / 2 - 6.dp.toPx(), c.y + ph / 2 - 6.dp.toPx()) {
                        ruling(s.bg, s.spacing, 2.6.dp.toPx(), Offset(c.x - pw / 2, c.y - ph / 2), Size(pw, ph))
                    }
                }
                // The notebook's shadow on the desk (softer on a light one).
                drawRoundRect(Color.Black.copy(alpha = if (Ui.theme.dark || look.wood != null) 0.4f else 0.16f), Offset(bxp + 6.dp.toPx(), byp + 20.dp.toPx()), Size(bwp, bhp), androidx.compose.ui.geometry.CornerRadius(14.dp.toPx()))
            }
            // The notebook: its cover, the spine's shade, the band, the label with the title.
            Box(Modifier.offset(bx, by).size(bw, bh).clip(RoundedCornerShape(topStart = 6.dp, bottomStart = 6.dp, topEnd = 14.dp, bottomEnd = 14.dp))
                .clickable(onClickLabel = "Aufklappen") { s.open = true }) {
                CoverArt(s.cover, s.title.ifBlank { "N" }, "", Modifier.fillMaxSize())
                Box(Modifier.fillMaxHeight().width(14.dp * k).background(Color.Black.copy(alpha = 0.22f)))
                Box(Modifier.align(Alignment.TopEnd).padding(end = 28.dp * k).fillMaxHeight().width(9.dp * k).background(Color.Black.copy(alpha = 0.35f)))
                Column(Modifier.offset(40.dp * k, 58.dp * k).width(bw - 64.dp * k).clip(RoundedCornerShape(6.dp)).background(labelPaper).padding(14.dp * k)) {
                    Box {
                        if (s.title.isEmpty()) Text("Titel", color = ink.copy(alpha = 0.35f), fontSize = (25 * k).sp, fontWeight = FontWeight.Bold, maxLines = 1)
                        BasicTextField(s.title, { s.title = it }, singleLine = true, textStyle = TextStyle(color = ink, fontSize = (25 * k).sp, fontWeight = FontWeight.Bold), cursorBrush = SolidColor(Ui.Red),
                            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { create() }), modifier = Modifier.fillMaxWidth().focusRequester(focus))
                    }
                    Box(Modifier.padding(vertical = 7.dp * k).fillMaxWidth().height(1.dp).background(ink.copy(alpha = 0.22f)))
                    Text(NewWords.folder(s.folder), color = paperMuted, fontSize = (13 * k.coerceAtLeast(0.8f)).sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Box(Modifier.offset(22.dp, 18.dp).size(42.dp).clip(CircleShape).background(if (look.wood != null) Color.Black.copy(alpha = 0.45f) else Ui.Elevated)
                .clickable(onClickLabel = "Schließen", onClick = onDismiss), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, if (look.wood != null) Color.White else Ui.Chalk, 18.dp) }
            Btn("Anlegen", BtnKind.PRIMARY, Modifier.align(Alignment.TopEnd).padding(top = 18.dp, end = 22.dp), onClick = create)
            if (bx > 300.dp) {
                Text("Tippe auf das Heft: Titel schreiben, Cover tauschen, aufklappen.", color = look.ink, fontSize = 15.sp, lineHeight = 22.sp, modifier = Modifier.offset(64.dp, by + 120.dp * k).width(220.dp))
                Text("${Formats.describe(s.size.first, s.size.second)}\n${NewWords.paper(s.bg, s.spacing)}", color = look.quiet, fontSize = 14.sp, lineHeight = 20.sp,
                    modifier = Modifier.offset(w - 250.dp, by + 214.dp * k).width(190.dp))
            }
        }
        NewTabs(s, narrow = w < 640.dp)
        Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
        Box(Modifier.fillMaxWidth().height(stripH).padding(horizontal = if (w < 640.dp) 16.dp else 34.dp), contentAlignment = Alignment.CenterStart) {
            when (s.tab) {
                "cover" -> CoverStrip(s)
                "format" -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { FormatStrip(s, pic); ExactSize(s) }
                "folder" -> FolderColumns(s, folders, usedFolders, onMakeFolder, big = true, height = stripH - 24.dp)
                "extras" -> ExtrasStrip(s, knownTags)
                else -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { PaperStrip(s, pic); ExactPaper(s) }
            }
        }
    }
}

/** "Cover · Papier · Format · Ordner · Extras", each with what is chosen under it. */
@Composable
private fun NewTabs(s: NewNotebookState, narrow: Boolean) {
    val tabs = listOf("cover" to "Cover", "paper" to "Papier", "format" to "Format", "folder" to "Ordner", "extras" to "Extras")
    // (Phone-narrow: the tabs take the whole width.)
    Row(Modifier.fillMaxWidth().height(58.dp).padding(horizontal = if (narrow) 8.dp else 60.dp)) {
        tabs.forEach { (key, label) ->
            val on = s.tab == key
            val value = when (key) {
                "cover" -> CoverKinds.name(s.cover)
                "paper" -> NewWords.paper(s.bg, s.spacing)
                "format" -> Formats.describe(s.size.first, s.size.second)
                "folder" -> if (s.folder.isEmpty()) "Ohne" else LibraryOrg.name(s.folder)
                else -> NewWords.extras(s)
            }
            Column(Modifier.weight(1f).fillMaxHeight().clickable(onClickLabel = label) { s.tab = key; s.exact = false }, horizontalAlignment = Alignment.CenterHorizontally) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(label, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.72f), fontSize = 15.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium)
                    Text(value, color = Ui.Muted, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Box(Modifier.fillMaxWidth().height(3.dp).background(if (on) Ui.Red else Color.Transparent))
            }
        }
    }
}

/** The papers at a glance (Kästchen 4 … Leer) and "Genau". */
@Composable
private fun PaperStrip(s: NewNotebookState, k: Float = 1f) {
    val presets = remember { runCatching { uniffi.n0te_ffi.paperPresets() }.getOrDefault(emptyList()) }
    val chosen = uniffi.n0te_ffi.paperPresetOf(s.bg, s.spacing)
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(22.dp), verticalAlignment = Alignment.CenterVertically) {
        presets.forEach { p ->
            val spacing = if (p.mm > 0f) Formats.pt(p.mm) else Settings.spacingFor(p.background)
            Pick(p.name, chosen == p.id && !s.exact, { s.bg = p.background; s.spacing = spacing; s.exact = false }) { Sheet(p.background, spacing, 2.2f, 92.dp * k, 118.dp * k, 9.dp) }
        }
        Pick("Genau", false, { s.exact = !s.exact }) { ExactBox(s.exact || chosen.isEmpty(), 118.dp * k) }
    }
}

/** "Genau" (paper): the five rulings and the size in tenths of a millimetre. */
@Composable
private fun ExactPaper(s: NewNotebookState) {
    // Only when asked for: a size of one's own (the usual 6 mm squares) lights "Genau" and stands
    // on the tab; the same papers a second time under the pictures read as doubled.
    if (!s.exact) return
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte", FfiBackground.CORNELL to "Cornell").forEach { (b, label) ->
            SmallChoice(label, s.bg == b) { if (b != s.bg) { s.bg = b; s.spacing = Settings.spacingFor(b) } }
        }
        if (s.bg != FfiBackground.BLANK) {
            Spacer(Modifier.width(10.dp))
            N0Slider(s.spacing, { s.spacing = it }, 8f..40f, Modifier.width(220.dp))
            Text(uniffi.n0te_ffi.paperSpacingLabel(s.spacing), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont)
        }
    }
}

/** The covers: the colours as notebooks, then the kinds on the colour chosen. */
@Composable
private fun CoverStrip(s: NewNotebookState) {
    val now = CoverKinds.parse(s.cover)
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        CoverKinds.colours.forEach { c ->
            val on = now.kind != "page" && now.colour == c.id
            Pick(c.name, on, { s.cover = CoverKinds.compose(if (now.kind == "page") "plain" else now.kind, c.id) }) { BookSwatch(c.rgb, false, 52.dp, 70.dp) {} }
        }
        Box(Modifier.width(1.dp).height(90.dp).background(Ui.Border))
        CoverKinds.kinds.forEach { k ->
            val stored = CoverKinds.compose(k.id, now.colour)
            Pick(k.name, now.kind == k.id, { s.cover = stored }) { CoverArt(stored, s.title.ifBlank { "N" }, "", Modifier.size(56.dp, 72.dp)) }
        }
    }
}

/** The formats as their shapes (in proportion, the way round chosen), "Hoch"/"Quer", "Genau". */
@Composable
private fun FormatStrip(s: NewNotebookState, pic: Float = 1f) {
    val (w, h) = s.size
    val landscape = w > h
    val id = Formats.idOf(w, h)
    val custom = s.exactFormat || id.isEmpty()
    val k = 100f / 1191f * pic
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(20.dp), verticalAlignment = Alignment.Bottom) {
        Formats.all.forEach { f ->
            val (a, b) = Formats.oriented(f.width, f.height, f.id == "slide" || landscape)
            val on = !custom && id == f.id
            // (The shape itself carries the accent: no frame around the empty space above it.)
            Column(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = f.name) { s.size = a to b; s.exactFormat = false }, horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.height(110.dp * pic), contentAlignment = Alignment.BottomCenter) {
                    Box(Modifier.size((a * k).dp, (b * k).dp).clip(RoundedCornerShape(3.dp)).background(Ui.Paper.copy(alpha = if (on) 1f else 0.85f))
                        .border(if (on) 2.5.dp else 1.dp, if (on) Ui.Red else Ui.Muted.copy(alpha = 0.8f), RoundedCornerShape(3.dp)))
                }
                Text(f.name, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.72f), fontSize = 12.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, modifier = Modifier.padding(top = 5.dp))
            }
        }
        val square = kotlin.math.abs(w - h) < 1f
        Column(Modifier.padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(false to "Hoch", true to "Quer").forEach { (l, label) ->
                SmallChoice(label, l == landscape, enabled = !square && l != landscape) { s.size = Formats.oriented(w, h, l) }
            }
        }
        Pick("Genau", false, { s.exactFormat = !s.exactFormat }) { ExactBox(custom, 104.dp * pic) }
    }
}

/** "Genau" (format): width and height in mm, applied with a button. */
@Composable
private fun ExactSize(s: NewNotebookState) {
    if (!s.exactFormat) return
    var tw by remember(s.size) { mutableStateOf("%.0f".format(Formats.mm(s.size.first))) }
    var th by remember(s.size) { mutableStateOf("%.0f".format(Formats.mm(s.size.second))) }
    val nw = tw.replace(',', '.').toFloatOrNull()
    val nh = th.replace(',', '.').toFloatOrNull()
    val ok = nw != null && nh != null && nw in Formats.sideMm && nh in Formats.sideMm
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("Breite (mm)", color = Ui.Muted, fontSize = 13.sp)
        Field(tw, "mm", number = true, modifier = Modifier.width(90.dp)) { tw = it }
        Text("Höhe (mm)", color = Ui.Muted, fontSize = 13.sp)
        Field(th, "mm", number = true, modifier = Modifier.width(90.dp)) { th = it }
        Btn("Übernehmen", BtnKind.SECONDARY, enabled = ok) { s.size = Formats.pt(nw!!) to Formats.pt(nh!!) }
        if (!ok) Text("Jede Seite zwischen 25 mm und 5 m", color = Ui.Muted, fontSize = 12.sp)
    }
}

/** The folder chooser's columns: the top level (""), then every folder of the chosen one's path. */
fun folderLevels(chosen: String): List<String> =
    listOf("") + LibraryOrg.clean(chosen).split('/').filter { it.isNotEmpty() }.runningFold("") { at, part -> if (at.isEmpty()) part else "$at/$part" }.drop(1)

/** The folder a name typed under [at] makes ("" when nothing is typed); a "/" in it doesn't nest. */
fun folderInside(at: String, typed: String): String = typed.replace("/", " ").trim().let { if (it.isEmpty()) "" else LibraryOrg.clean("$at/$it") }

/**
 * The folders in columns, one per level, from left to right: what is chosen, the way to it and
 * what lies in it stay in sight, and every column makes a new folder of its own. [big]: the
 * desk's strip ([height] in all), with a search and the folders used lately ([used]: the
 * notebooks' folders, the one changed last first) above; else the inside cover's. (Chips of every
 * folder side by side didn't show which lies in which.)
 */
@Composable
private fun FolderColumns(s: NewNotebookState, folders: List<LibraryOrg.Node>, used: List<String>, onMakeFolder: (String) -> Unit, big: Boolean, height: Dp) {
    val words = if (big) Ui.Chalk else ink
    val quiet = if (big) Ui.Muted else paperMuted
    val pick = { f: String -> s.folder = f; s.newFolder = null; s.folderQuery = "" }
    @Composable fun Line(g: Glyph, name: String, within: String, on: Boolean, above: Boolean, more: Boolean, click: () -> Unit) {
        val ground = if (on) { if (big) Ui.Red.copy(alpha = 0.2f) else ink } else if (above) words.copy(alpha = 0.1f) else Color.Transparent
        val front = if (on && !big) labelPaper else if (g == Glyph.NEW_FOLDER) quiet else words
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(minOf(Ui.theme.style.button, 9f).dp)).background(ground).clickable(onClick = click).padding(horizontal = 9.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(g, if (on) { if (big) Ui.Red else labelPaper } else quiet, 17.dp)
            Text(name, color = front, fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = 9.dp).weight(1f, fill = within.isEmpty()))
            if (within.isNotEmpty()) Text(within, color = if (on) front else quiet, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f))
            if (more) GlyphIcon(Glyph.FORWARD, if (on) front else quiet, 14.dp)
        }
    }
    val query = if (big) s.folderQuery.trim() else ""
    val choices = remember(folders, used, query) { uniffi.n0te_ffi.folderChoices(folders.map { it.path }, used, query, 4u) }
    val frame = Modifier.fillMaxWidth().clip(RoundedCornerShape(minOf(Ui.theme.style.card, 14f).dp)).border(1.dp, words.copy(alpha = 0.16f), RoundedCornerShape(minOf(Ui.theme.style.card, 14f).dp))
    val list = @Composable { room: Dp ->
        if (query.isNotEmpty()) {
            Column(frame.height(room).verticalScroll(rememberScrollState()).padding(5.dp)) {
                (choices.recent + choices.all).forEach { c -> Line(Glyph.FOLDER, c.name, c.within, s.folder == c.path, false, false) { pick(c.path) } }
                if (choices.recent.isEmpty() && choices.all.isEmpty()) Text("Kein Ordner gefunden.", color = quiet, fontSize = 13.sp, modifier = Modifier.padding(10.dp))
            }
        } else {
            // The column of the chosen folder comes into sight by itself.
            val across = rememberScrollState()
            LaunchedEffect(s.folder, across.maxValue) { if (across.maxValue != Int.MAX_VALUE) across.animateScrollTo(across.maxValue) }
            // (Never wider than half the room: the chosen folder and what lies in it are both in sight.)
            BoxWithConstraints { val wide = minOf(if (big) 232.dp else 186.dp, (maxWidth - 4.dp) / 2); Row(frame.height(room).horizontalScroll(across)) {
                folderLevels(s.folder).forEach { at ->
                    androidx.compose.runtime.key(at) {
                        Column(Modifier.width(wide).fillMaxHeight().verticalScroll(rememberScrollState()).padding(5.dp)) {
                            if (at.isEmpty()) Line(Glyph.PAGE, "Ohne Ordner", "", s.folder.isEmpty(), false, false) { pick("") }
                            folders.filter { LibraryOrg.parent(it.path) == at }.forEach { n ->
                                Line(Glyph.FOLDER, n.name, "", s.folder == n.path, s.folder.startsWith("${n.path}/"), n.hasChildren) { pick(n.path) }
                            }
                            val typing = s.newFolder
                            if (typing == null || s.newFolderAt != at) Line(Glyph.NEW_FOLDER, "Neuer Ordner", "", false, false, false) { s.newFolderAt = at; s.newFolder = "" }
                            else {
                                val make = { val path = folderInside(at, typing); if (path.isNotEmpty()) { onMakeFolder(path); pick(path) } }
                                val focus = remember { FocusRequester() }
                                // (Asked for with a tap: the keyboard may come.)
                                LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
                                Row(Modifier.fillMaxWidth().padding(start = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                                    Box(Modifier.weight(1f)) {
                                        if (typing.isEmpty()) Text("Name des Ordners", color = quiet, fontSize = 14.sp, maxLines = 1)
                                        BasicTextField(typing, { s.newFolder = it }, singleLine = true, textStyle = TextStyle(color = words, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                                            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                                            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { make() }),
                                            // Enter on real keys makes it when let go: made on the way down, the field was gone and
                                            // the key's release pressed what had the focus then, the ✕ (the whole dialog closed).
                                            modifier = Modifier.fillMaxWidth().focusRequester(focus).onPreviewKeyEvent { e ->
                                                if (e.key != Key.Enter && e.key != Key.NumPadEnter) return@onPreviewKeyEvent false
                                                if (e.type == KeyEventType.KeyUp) make()
                                                true
                                            })
                                    }
                                    Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Abbrechen") { s.newFolder = null }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, quiet, 14.dp) }
                                    Box(Modifier.size(34.dp).clip(CircleShape).clickable(enabled = typing.isNotBlank(), onClickLabel = "Anlegen") { make() }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CHECK, if (typing.isNotBlank()) Ui.Red else quiet, 17.dp) }
                                }
                            }
                        }
                        Box(Modifier.width(1.dp).fillMaxHeight().background(words.copy(alpha = 0.12f)))
                    }
                }
            } }
        }
    }
    if (!big) { list(height); return }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.height(44.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Field(s.folderQuery, "Ordner suchen", modifier = Modifier.width(190.dp)) { s.folderQuery = it }
            if (query.isEmpty() && choices.recent.isNotEmpty()) {
                Text("Zuletzt", color = Ui.Muted, fontSize = 13.sp)
                Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    choices.recent.forEach { c ->
                        val above = LibraryOrg.name(LibraryOrg.parent(c.path))
                        val on = s.folder == c.path
                        val st = Ui.theme.style
                        Text(if (above.isEmpty()) c.name else "$above › ${c.name}", color = if (on) Ui.Black else Ui.Chalk, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.widthIn(max = 240.dp).clip(RoundedCornerShape(minOf(st.button, 10f).dp)).background(if (on) Ui.Chalk else if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
                                .clickable { pick(c.path) }.padding(horizontal = 12.dp, vertical = 9.dp))
                    }
                }
            }
        }
        list((height - 52.dp).coerceAtLeast(74.dp))
    }
}

/** The extras: pin it at once, give it tags, remember these choices for the next ones. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ExtrasStrip(s: NewNotebookState, knownTags: List<String>) {
    var typed by remember { mutableStateOf("") }
    Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
            Box(Modifier.width(320.dp)) { MenuSwitch(Glyph.PIN, "Gleich anheften", s.pinned) { s.pinned = it } }
            Box(Modifier.width(360.dp)) { MenuSwitch(Glyph.CHECK, "Für neue Notizbücher merken", s.keep) { s.keep = it } }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("Tags", color = Ui.Muted, fontSize = 13.sp)
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                (knownTags + s.tags).distinctBy { it.lowercase() }.forEach { t ->
                    val on = s.tags.any { it.equals(t, ignoreCase = true) }
                    val st = Ui.theme.style
                    Row(Modifier.clip(RoundedCornerShape(minOf(st.button, 10f).dp)).background(if (on) Ui.Chalk else if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
                        .clickable { if (on) s.tags.removeAll { it.equals(t, ignoreCase = true) } else s.tags += t }.padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(9.dp).clip(CircleShape).background(Color(LibraryOrg.tagColor(t))))
                        Text(t, color = if (on) Ui.Black else Ui.Chalk, fontSize = 13.sp, maxLines = 1, modifier = Modifier.padding(start = 8.dp))
                    }
                }
                Field(typed, "Neuer Tag", modifier = Modifier.width(150.dp)) { v ->
                    // Enter isn't there on every keyboard: a comma or the field losing it adds the tag.
                    if (v.endsWith(",") || v.endsWith("\n")) {
                        val t = v.trimEnd(',', '\n').trim()
                        if (t.isNotEmpty() && s.tags.none { it.equals(t, ignoreCase = true) }) s.tags += (knownTags.firstOrNull { it.equals(t, ignoreCase = true) } ?: t)
                        typed = ""
                    } else typed = v
                }
                if (typed.isNotBlank()) SmallChoice("Dazu", false) {
                    val t = typed.trim()
                    if (s.tags.none { it.equals(t, ignoreCase = true) }) s.tags += (knownTags.firstOrNull { it.equals(t, ignoreCase = true) } ?: t)
                    typed = ""
                }
            }
        }
    }
}

// --- B: the notebook opened ----------------------------------------------------------------------

@Composable
private fun OpenNotebook(s: NewNotebookState, folders: List<LibraryOrg.Node>, w: Dp, h: Dp, narrow: Boolean, onMakeFolder: (String) -> Unit, onDismiss: () -> Unit, create: () -> Unit) {
    val now = CoverKinds.parse(s.cover)
    val edge = if (now.kind == "page") Ui.Chalk.copy(alpha = 0.25f) else CoverKinds.colour(now.colour)?.let { CoverKinds.argb(it.rgb) } ?: Ui.Red
    val head = @Composable {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Heading(Ui.word("new_notebook", "Neues Notizbuch"), 30.sp, Modifier.weight(1f), oneLine = true)
            Btn("Abbrechen", BtnKind.SECONDARY, onClick = onDismiss)
            Btn("Anlegen", BtnKind.PRIMARY, onClick = create)
        }
    }
    if (narrow) {
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.padding(horizontal = 16.dp, vertical = 14.dp)) { head() }
            Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                InsideCover(s, folders, onMakeFolder, w - 32.dp, 560.dp)
                FirstPage(s, w - 32.dp, 600.dp)
            }
        }
        return
    }
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.offset(26.dp, 18.dp).width(w - 52.dp)) { head() }
        val bw = w - 80.dp
        val bh = h - 110.dp
        val pw = (bw - 24.dp) / 2
        Row(Modifier.offset(40.dp, 76.dp).size(bw, bh).shadow(24.dp, RoundedCornerShape(16.dp)).clip(RoundedCornerShape(16.dp)).background(edge).padding(horizontal = 12.dp, vertical = 10.dp)) {
            InsideCover(s, folders, onMakeFolder, pw, bh - 20.dp)
            FirstPage(s, pw, bh - 20.dp)
        }
    }
}

/** A chip on the inside cover: paper-coloured, the chosen one in ink. */
@Composable
private fun InsideChip(label: String, on: Boolean, onClick: () -> Unit) {
    val base = labelPaper.let { Color(it.red * 0.93f, it.green * 0.9f, it.blue * 0.85f) }
    Text(label, color = if (on) labelPaper else ink, fontSize = 13.sp, maxLines = 1,
        modifier = Modifier.height(32.dp).clip(RoundedCornerShape(8.dp)).background(if (on) ink else base).clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = 7.dp))
}

/** The inside cover: title, folder (in columns), cover colour and kind, "Für neue Notizbücher merken". */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun InsideCover(s: NewNotebookState, folders: List<LibraryOrg.Node>, onMakeFolder: (String) -> Unit, w: Dp, h: Dp) {
    val paper = labelPaper
    val focus = remember { FocusRequester() }
    FocusForKeys(focus)
    // Tall enough: "merken" at the page's foot; else it all scrolls.
    val tall = h >= 520.dp
    Column(Modifier.size(w, h).clip(RoundedCornerShape(topStart = 10.dp, bottomStart = 10.dp))
        .background(Brush.horizontalGradient(0f to paper, 0.86f to paper, 1f to Color(paper.red * 0.9f, paper.green * 0.86f, paper.blue * 0.78f)))
        .then(if (tall) Modifier else Modifier.verticalScroll(rememberScrollState())).padding(start = 32.dp, end = 40.dp, top = 32.dp, bottom = 26.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
        @Composable fun Line() = Box(Modifier.padding(top = 7.dp).fillMaxWidth().height(1.5.dp).background(ink.copy(alpha = 0.25f)))
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Titel", color = paperMuted, fontSize = 13.5.sp, modifier = Modifier.width(74.dp))
                Box(Modifier.weight(1f)) {
                    if (s.title.isEmpty()) Text("z. B. Analysis I", color = ink.copy(alpha = 0.35f), fontSize = 23.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                    BasicTextField(s.title, { s.title = it }, singleLine = true, textStyle = TextStyle(color = ink, fontSize = 23.sp, fontWeight = FontWeight.Bold), cursorBrush = SolidColor(Ui.Red),
                        modifier = Modifier.fillMaxWidth().focusRequester(focus))
                }
            }
            Line()
        }
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Ordner", color = paperMuted, fontSize = 13.5.sp, modifier = Modifier.width(74.dp))
                Text(NewWords.folder(s.folder), color = ink, fontSize = 18.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Line()
        }
        FolderColumns(s, folders, emptyList(), onMakeFolder, big = false, height = 140.dp)
        Text("Cover", color = paperMuted, fontSize = 13.5.sp)
        val now = CoverKinds.parse(s.cover)
        Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            CoverKinds.colours.forEach { c ->
                BookSwatch(c.rgb, now.kind != "page" && now.colour == c.id, 32.dp, 44.dp) { s.cover = CoverKinds.compose(if (now.kind == "page") "plain" else now.kind, c.id) }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            CoverKinds.kinds.forEach { k -> InsideChip(k.name, now.kind == k.id) { s.cover = CoverKinds.compose(k.id, now.colour) } }
        }
        Spacer(if (tall) Modifier.weight(1f) else Modifier.height(6.dp))
        Row(Modifier.fillMaxWidth().clickable { s.keep = !s.keep }, verticalAlignment = Alignment.CenterVertically) {
            Text("Für neue Notizbücher merken", color = ink, fontSize = 14.sp, modifier = Modifier.weight(1f))
            Switch(s.keep)
        }
    }
}

/** Where the first page's parts lie (px): the squares' handle, the formats' outlines and their scale. */
private class PageGeo(w: Float, h: Float, bg: FfiBackground, density: Float) {
    val down = bg == FfiBackground.LINES || bg == FfiBackground.CORNELL
    val handle = if (down) Offset(40f * density, 70f * density) else Offset(64f * density, 88f * density)
    val ow = minOf(w * 0.56f, 250f * density)
    val oh = minOf(h * 0.47f, 270f * density)
    val outlines = androidx.compose.ui.geometry.Rect(Offset(w - 24f * density - ow, maxOf(h * 0.26f, 110f * density)), Size(ow, oh))
    val scale = minOf(ow / 1191f, oh / 1191f)
    val anchor = Offset(outlines.right, outlines.bottom)
}

/**
 * The first page: its paper at [PAGE_MM_DP], the squares' handle ("5 mm · ziehen": dragged, the
 * squares grow or shrink), the formats as outlines (the chosen one in the accent, its corner
 * dragged to any size; a tap on another takes it), "Genau", the rulings at the bottom.
 */
@Composable
private fun FirstPage(s: NewNotebookState, w: Dp, h: Dp) {
    val density = androidx.compose.ui.platform.LocalDensity.current.density
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val accent = Ui.Red
    val onAccent = Ui.OnAccent
    Box(Modifier.size(w, h).clip(RoundedCornerShape(topEnd = 10.dp, bottomEnd = 10.dp))) {
        Canvas(Modifier.fillMaxSize().pointerInput(s.bg) {
            // What a press holds: the squares' handle or the format's corner.
            var held = 0
            var span = 1
            detectDragGestures(
                onDragStart = { p ->
                    val geo = PageGeo(size.width.toFloat(), size.height.toFloat(), s.bg, density)
                    val step = Formats.mm(s.spacing) * PAGE_MM_DP * density
                    span = handleSpan(s.spacing)
                    val len = span * step
                    val end = if (geo.down) Offset(geo.handle.x, geo.handle.y + len) else Offset(geo.handle.x + len, geo.handle.y)
                    val corner = Offset(geo.anchor.x - s.size.first * geo.scale, geo.anchor.y - s.size.second * geo.scale)
                    held = when {
                        s.bg != FfiBackground.BLANK && (end - p).getDistance() < 24f * density -> 1
                        (corner - p).getDistance() < 24f * density -> 2
                        else -> 0
                    }
                    if (held == 1) s.span = span
                },
                onDragEnd = { held = 0; s.span = null },
                onDragCancel = { held = 0; s.span = null },
            ) { ch, _ ->
                val geo = PageGeo(size.width.toFloat(), size.height.toFloat(), s.bg, density)
                val p = ch.position
                when (held) {
                    1 -> {
                        ch.consume()
                        val len = if (geo.down) p.y - geo.handle.y else p.x - geo.handle.x
                        val step = Formats.mm(s.spacing) * PAGE_MM_DP * density
                        s.spacing = uniffi.n0te_ffi.paperStretched(s.spacing, span * step, maxOf(1f, len))
                    }
                    2 -> {
                        ch.consume()
                        val sz = uniffi.n0te_ffi.pageSizeSnap(maxOf(80f, (geo.anchor.x - p.x) / geo.scale), maxOf(80f, (geo.anchor.y - p.y) / geo.scale), 0.04f)
                        s.size = sz[0] to sz[1]
                    }
                }
            }
        }.pointerInput(s.size) {
            // A tap on another format's outline (its top band) takes it.
            detectTapGestures { p ->
                val geo = PageGeo(size.width.toFloat(), size.height.toFloat(), s.bg, density)
                for ((_, a, b) in outlines(s.size)) {
                    val r = androidx.compose.ui.geometry.Rect(Offset(geo.anchor.x - a * geo.scale, geo.anchor.y - b * geo.scale), Size(a * geo.scale, 22f * density))
                    if (r.contains(p) && (kotlin.math.abs(a - s.size.first) > 1f || kotlin.math.abs(b - s.size.second) > 1f)) { s.size = a to b; break }
                }
            }
        }) {
            val geo = PageGeo(size.width, size.height, s.bg, density)
            drawRect(Ui.Paper)
            val step = (Formats.mm(s.spacing) * PAGE_MM_DP * density).coerceAtLeast(2.5f)
            val shift = Offset(geo.handle.x - kotlin.math.floor(geo.handle.x / step) * step - step, geo.handle.y - kotlin.math.floor(geo.handle.y / step) * step - step)
            ruling(s.bg, s.spacing, PAGE_MM_DP * density, shift, Size(size.width - shift.x, size.height - shift.y))
            drawRect(Brush.horizontalGradient(listOf(Color.Black.copy(alpha = 0.22f), Color.Transparent), 0f, 26f * density), size = Size(26f * density, size.height))
            if (s.bg != FfiBackground.BLANK) {
                val len = (s.span ?: handleSpan(s.spacing)) * step
                val a = geo.handle
                val b = if (geo.down) Offset(a.x, a.y + len) else Offset(a.x + len, a.y)
                val sw = 2f * density
                drawLine(accent, a, b, sw)
                for (e in listOf(a, b)) {
                    if (geo.down) drawLine(accent, Offset(e.x - 11f * density, e.y), Offset(e.x + 11f * density, e.y), sw)
                    else drawLine(accent, Offset(e.x, e.y - 11f * density), Offset(e.x, e.y + 11f * density), sw)
                }
                drawCircle(accent, 6f * density, b)
                val words = "${uniffi.n0te_ffi.paperSpacingLabel(s.spacing)} · ziehen"
                val laid = measurer.measure(words, TextStyle(color = onAccent, fontSize = 13.5.sp, fontWeight = FontWeight.Bold))
                val pw = laid.size.width + 26f * density
                val ph = 26f * density
                val at = if (geo.down) Offset(a.x + 18f * density, a.y + len / 2 - ph / 2) else Offset(a.x + len / 2 - pw / 2, a.y - 30f * density)
                drawRoundRect(accent, at, Size(pw, ph), androidx.compose.ui.geometry.CornerRadius(ph / 2))
                drawText(laid, topLeft = Offset(at.x + 13f * density, at.y + (ph - laid.size.height) / 2))
            }
            // The formats: the usual ones dashed, the one chosen in the accent with its corner.
            val quiet = Color(0xFF9A9AA3)
            val dash = PathEffect.dashPathEffect(floatArrayOf(4f * density, 3f * density))
            for ((name, a, b) in outlines(s.size)) {
                val on = kotlin.math.abs(a - s.size.first) < 1f && kotlin.math.abs(b - s.size.second) < 1f
                if (on) continue
                val o = Offset(geo.anchor.x - a * geo.scale, geo.anchor.y - b * geo.scale)
                drawRoundRect(quiet, o, Size(a * geo.scale, b * geo.scale), androidx.compose.ui.geometry.CornerRadius(4f * density), style = Stroke(1.5f * density, pathEffect = dash))
                drawText(measurer.measure(name, TextStyle(color = Color(0xFF6A6A72), fontSize = 11.sp, fontWeight = FontWeight.Bold)), topLeft = Offset(o.x + 5f * density, o.y + 2f * density))
            }
            val o = Offset(geo.anchor.x - s.size.first * geo.scale, geo.anchor.y - s.size.second * geo.scale)
            drawRoundRect(accent, o, Size(s.size.first * geo.scale, s.size.second * geo.scale), androidx.compose.ui.geometry.CornerRadius(4f * density), style = Stroke(2.5f * density))
            val name = Formats.all.firstOrNull { it.id == Formats.idOf(s.size.first, s.size.second) }?.let { if (it.id == "slide") "16:9" else it.name } ?: "%.0f × %.0f".format(Formats.mm(s.size.first), Formats.mm(s.size.second))
            drawText(measurer.measure(name, TextStyle(color = accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)), topLeft = Offset(o.x + 5f * density, o.y + 2f * density))
            drawCircle(accent, 7f * density, o)
            drawCircle(onAccent, 3f * density, o)
            // How: "Ecke ziehen, um das Format zu ändern", left of the outlines.
            val hx = minOf(40f * density, geo.outlines.left - 140f * density).coerceAtLeast(30f * density)
            val hy = geo.outlines.top + 40f * density
            val hint = measurer.measure("Ecke ziehen, um das Format zu ändern", TextStyle(color = Color(0xFF3B3B42), fontSize = 13.5.sp, lineHeight = 19.sp),
                constraints = androidx.compose.ui.unit.Constraints(maxWidth = (112f * density).toInt()))
            drawRect(Ui.Paper, Offset(hx, hy), Size(124f * density, hint.size.height + 8f * density))
            drawText(hint, topLeft = Offset(hx + 6f * density, hy + 4f * density))
        }
        // The format in words; "Genau" opens every format and a size of its own.
        val geoDp = remember(w, h, s.bg) { PageGeo(w.value, h.value, s.bg, 1f) }
        Row(Modifier.offset(geoDp.outlines.left.dp, (geoDp.outlines.bottom + 8f).dp).clip(RoundedCornerShape(8.dp)).background(Color.White.copy(alpha = 0.9f))
            .clickable(onClickLabel = "Genau") { s.exactFormat = !s.exactFormat }.padding(horizontal = 8.dp, vertical = 5.dp)) {
            Text(Formats.describe(s.size.first, s.size.second), color = Color(0xFF3B3B42), fontSize = 13.sp, fontWeight = FontWeight.Bold)
            Text("  · Genau ›", color = Ui.Red, fontSize = 13.sp)
        }
        // The rulings at the bottom, on a white card.
        Row(Modifier.align(Alignment.BottomStart).padding(start = 28.dp, end = 22.dp, bottom = 22.dp).fillMaxWidth().height(100.dp).shadow(10.dp, RoundedCornerShape(14.dp))
            .clip(RoundedCornerShape(14.dp)).background(Color.White.copy(alpha = 0.96f)), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
            listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte", FfiBackground.CORNELL to "Cornell").forEach { (b, label) ->
                val on = s.bg == b
                Column(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = label) { if (b != s.bg) { s.bg = b; s.spacing = Settings.spacingFor(b) } }, horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.border(if (on) 2.5.dp else 1.dp, if (on) Ui.Red else Color(0xFFB7B7BE), RoundedCornerShape(5.dp))) {
                        Sheet(b, if (on) s.spacing else Settings.spacingFor(b), 1.4f, 46.dp, 56.dp, 5.dp)
                    }
                    Text(label, color = Color(0xFF3B3B42), fontSize = 11.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, modifier = Modifier.padding(top = 4.dp))
                }
            }
        }
        if (s.exactFormat) {
            Column(Modifier.padding(20.dp).offset(y = (geoDp.outlines.top - 40f).coerceAtLeast(0f).dp).panel().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                FormatPicker(s.size.first, s.size.second, compact = false) { a, b -> s.size = a to b }
            }
        }
    }
}

/** The formats shown as outlines (A3, A4, A5, 16:9 the way round the page is, and the size chosen if it is none of them). */
private fun outlines(size: Pair<Float, Float>): List<Triple<String, Float, Float>> {
    val landscape = size.first > size.second
    val out = listOf("a3", "a4", "a5", "slide").mapNotNull { id -> Formats.all.firstOrNull { it.id == id } }.map { f ->
        val (a, b) = Formats.oriented(f.width, f.height, f.id == "slide" || landscape)
        Triple(if (f.id == "slide") "16:9" else f.name, a, b)
    }.toMutableList()
    if (Formats.idOf(size.first, size.second) !in listOf("a3", "a4", "a5", "slide")) out += Triple("", size.first, size.second)
    return out
}
