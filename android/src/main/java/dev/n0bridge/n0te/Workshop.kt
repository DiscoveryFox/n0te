package dev.n0bridge.n0te

import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiControl
import uniffi.n0te_ffi.FfiDesign

/**
 * Die Werkstatt (Einstellungen › Design › Werkstatt, boards r4/Werkstatt4 and r3/Designs2): an
 * editor working on a COPY of the design in use, the same as the laptop's (workshop.rs; what each
 * control does is core workshop's). Left the parts of the app, in the middle the app in the
 * copy's look (tap a thing to edit exactly that), right the controls ("Einfach" the important
 * ones, "Genau" all). Hard-to-read colours are reported as on import and never shown: the last
 * readable state stays. [onClose] gets the saved design, or null.
 */
class WorkshopState(start: Theme, val dir: String) {
    var draft by mutableStateOf<FfiDesign?>(null)
    var part by mutableStateOf("everywhere")
    var exact by mutableStateOf(false)
    var open by mutableStateOf<String?>(null)
    var focus by mutableStateOf<String?>(null)
    var wordsEn by mutableStateOf(false)
    val original = start

    init {
        draft = runCatching { uniffi.n0te_ffi.workshopCopy(start.json, dir, false) }.getOrNull()
        show()
    }

    /** Shows the copy (only when readable: else the last readable state stays). */
    fun show() {
        val d = draft ?: return
        if (uniffi.n0te_ffi.workshopProblems(d.json, false).errors.isEmpty()) Ui.theme = Themes.fromCore(d)
    }

    fun take(r: Result<FfiDesign>) {
        r.onSuccess { draft = it; show() }
    }

    fun set(key: String, value: String) {
        val d = draft ?: return
        take(runCatching { uniffi.n0te_ffi.workshopSet(d.json, key, value) })
        Sounds.play("toggle")
    }

    fun tap(part: String, key: String) {
        this.part = part
        focus = key
        val c = uniffi.n0te_ffi.workshopControls(part, true, false).firstOrNull { it.key == key }
        if (c != null && (c.kind == "list" || c.kind == "words")) open = key
        if (uniffi.n0te_ffi.workshopControls(part, false, false).none { it.key == key }) exact = true
    }
}

@Composable
fun Workshop(onClose: (Theme?) -> Unit) {
    val ctx = LocalContext.current
    val st = remember { WorkshopState(Ui.theme, Themes.folder) }
    var ai by remember { mutableStateOf(false) }
    val cancel = { Ui.theme = st.original; onClose(null) }
    BackHandler { cancel() }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri: Uri? ->
        val d = st.draft
        if (uri == null || d == null) return@rememberLauncherForActivityResult
        N0te.background({
            val o = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
            ctx.contentResolver.openInputStream(uri)!!.use { android.graphics.BitmapFactory.decodeStream(it, null, o) }
            var sample = 1
            while (maxOf(o.outWidth, o.outHeight) / sample > 128) sample *= 2
            val bmp = ctx.contentResolver.openInputStream(uri)!!.use { android.graphics.BitmapFactory.decodeStream(it, null, android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }) }!!
            val px = IntArray(bmp.width * bmp.height)
            bmp.getPixels(px, 0, bmp.width, 0, 0, bmp.width, bmp.height)
            val rgba = ByteArray(px.size * 4)
            px.forEachIndexed { i, c -> rgba[4 * i] = (c shr 16).toByte(); rgba[4 * i + 1] = (c shr 8).toByte(); rgba[4 * i + 2] = c.toByte(); rgba[4 * i + 3] = (c ushr 24).toByte() }
            uniffi.n0te_ffi.workshopFromPhoto(d.json, rgba, bmp.width.toUInt(), bmp.height.toUInt())
        }) { r -> st.take(r); r.onFailure { Toast.makeText(ctx, "Das Bild ließ sich nicht lesen", Toast.LENGTH_SHORT).show() } }
    }

    fun save() {
        val d = st.draft ?: return
        val errors = uniffi.n0te_ffi.workshopProblems(d.json, false).errors
        if (errors.isNotEmpty()) { Toast.makeText(ctx, "Noch schwer lesbar: ${errors.first()}", Toast.LENGTH_LONG).show(); return }
        runCatching { uniffi.n0te_ffi.workshopSave(st.dir, d.json) }.onSuccess { saved ->
            Themes.reloadImported()
            Sounds.play("saved")
            Toast.makeText(ctx, "„${saved.name}“ gesichert", Toast.LENGTH_SHORT).show()
            Ui.theme = st.original
            onClose(Themes.byId(saved.id))
        }.onFailure { Toast.makeText(ctx, "Speichern ging nicht: ${it.message}", Toast.LENGTH_LONG).show() }
    }

    val tools: @Composable () -> Unit = {
        SideRow(Glyph.WAND, "Überrasch mich") {
            st.draft?.let { d ->
                st.take(runCatching { uniffi.n0te_ffi.workshopRename(uniffi.n0te_ffi.workshopSurprise(d.json, System.nanoTime().toULong()).json, d.name) })
                Sounds.play("saved")
            }
        }
        SideRow(Glyph.PICTURE, "Farben aus einem Foto") { photo.launch("image/*") }
        SideRow(Glyph.TEXT, "Mit KI beschreiben") { ai = true }
        SideRow(Glyph.SHARE, Ui.word("share", "Teilen")) { st.draft?.let { DesignFiles.share(ctx, Themes.fromCore(it)) } }
    }

    N0teType {
        Backdrop()
        Column(Modifier.fillMaxSize().ground().statusBarsPadding().navigationBarsPadding().padding(horizontal = 20.dp, vertical = 14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(Modifier.weight(1f)) {
                    Text("Einstellungen › Design › Werkstatt", color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("Dein Original bleibt erhalten. Unleserliche Farben meldet n0te wie heute beim Import.", color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                var name by remember { mutableStateOf(st.draft?.name.orEmpty()) }
                Field(name, "Name", modifier = Modifier.width(200.dp)) { n ->
                    name = n
                    st.draft?.let { d -> st.take(runCatching { uniffi.n0te_ffi.workshopRename(d.json, n) }) }
                }
                Btn("Abbrechen", BtnKind.QUIET) { cancel() }
                Btn("Sichern", BtnKind.PRIMARY) { save() }
            }
            Spacer(Modifier.height(14.dp))
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().group(91u)) {
                if (maxWidth >= 900.dp) Row {
                    Column(Modifier.width(236.dp).fillMaxHeight().verticalScroll(rememberScrollState()).padding(horizontal = 10.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Heading("Werkstatt", 22.sp, Modifier.padding(start = 12.dp, bottom = 10.dp))
                        uniffi.n0te_ffi.workshopParts(false).forEach { p -> SideRow(glyphNamed(p.glyph), p.name, st.part == p.id) { st.part = p.id; st.open = null; st.focus = null } }
                        Spacer(Modifier.height(16.dp))
                        tools()
                    }
                    Line()
                    Preview(st, Modifier.weight(1f).fillMaxHeight())
                    Line()
                    Controls(st, Modifier.width(326.dp).fillMaxHeight())
                } else Column {
                    // Upright: the parts in a row on top, the preview, the controls under it.
                    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(8.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        uniffi.n0te_ffi.workshopParts(false).forEach { p -> SmallChoice(p.name, st.part == p.id, keepCase = true) { st.part = p.id; st.open = null; st.focus = null } }
                    }
                    Preview(st, Modifier.weight(1f).fillMaxWidth())
                    Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                    Row(Modifier.weight(1f)) {
                        Column(Modifier.width(200.dp).verticalScroll(rememberScrollState()).padding(8.dp)) { tools() }
                        Controls(st, Modifier.weight(1f).fillMaxHeight())
                    }
                }
            }
        }
        if (ai) AiDialog(onClose = { ai = false }, onPaste = {
            ai = false
            val text = DesignFiles.clipboard(ctx)
            val r = uniffi.n0te_ffi.designRead(text, false)
            val d = r.design
            if (d == null) Toast.makeText(ctx, r.errors.firstOrNull() ?: "Nichts zum Importieren gefunden", Toast.LENGTH_LONG).show()
            else st.take(runCatching { uniffi.n0te_ffi.workshopCopy(d.json, st.dir, false) })
        })
    }
}

private fun glyphNamed(name: String): Glyph = runCatching { Glyph.valueOf(name) }.getOrDefault(Glyph.STAR)

@Composable
private fun Line() = Box(Modifier.width(1.dp).fillMaxHeight().background(Ui.Border))

@Composable
private fun SideRow(g: Glyph, name: String, on: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(40.dp).clip(Chrome.shape(minOf(Ui.theme.style.button, 12f), Chrome.seed(name)))
            .background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = onClick).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        GlyphIcon(g, if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.8f), 18.dp)
        Text(name, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.8f), fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, modifier = Modifier.padding(start = 11.dp))
    }
}

/** Something in the preview that edits exactly itself when tapped. */
@Composable
private fun Tap(st: WorkshopState, part: String, key: String, content: @Composable () -> Unit) {
    val marked = st.focus == key
    Box(Modifier.border(if (marked) 2.dp else 0.dp, if (marked) Ui.Red else Color.Transparent, RoundedCornerShape(6.dp)).padding(3.dp)) {
        content()
        // Over the content: the tap edits, it doesn't press the sample.
        Box(Modifier.matchParentSize().clickable { st.tap(part, key) })
    }
}

/** The app in the copy's look: the bar, the title, notebooks, a menu, settings rows, buttons, the toast (Welten5's five things). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Preview(st: WorkshopState, modifier: Modifier) {
    Column(modifier.padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Tippe in der Vorschau auf etwas, um genau das zu ändern.", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.weight(1f))
            Choice("Einfach", !st.exact) { st.exact = false }
            Spacer(Modifier.width(6.dp))
            Choice("Genau", st.exact) { st.exact = true }
        }
        Spacer(Modifier.height(12.dp))
        val frame = RoundedCornerShape(minOf(Ui.theme.style.panel, 22f).dp)
        Box(Modifier.fillMaxSize().clip(frame).background(Ui.Black).border(1.dp, Ui.Chalk.copy(alpha = 0.18f), frame)) {
            Box(Modifier.matchParentSize().clickable { st.tap("backdrops", "backdrop") })
            Backdrop(Modifier.matchParentSize().clickable { st.tap("backdrops", "backdrop") })
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 22.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Tap(st, "bar", "bar_form") {
                    Row(Modifier.bar(26f).padding(horizontal = 10.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        listOf(Glyph.BACK, Glyph.SPLIT, Glyph.PEN, Glyph.MARKER, Glyph.LASSO, Glyph.TEXT, Glyph.PLUS).forEachIndexed { i, g ->
                            val on = i == 2
                            Box(Modifier.size(36.dp).clip(Chrome.shape(minOf(Ui.theme.style.button, 18f), 5u)).background(if (on) Ui.Red else Color.Transparent), contentAlignment = Alignment.Center) {
                                GlyphIcon(g, if (on) Ui.OnAccent else Ui.Chalk, 19.dp)
                            }
                        }
                    }
                }
                Tap(st, "fonts", "heading_font") { Heading(Ui.libraryTitle(3), 36.sp, deco = true) }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    Tap(st, "library", "corners") {
                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            listOf("Analysis", "Physik").forEach { n ->
                                Column(Modifier.width(112.dp).cardBox(Chrome.seed(n)).padding(9.dp)) {
                                    Box(Modifier.fillMaxWidth().height(104.dp).clip(Chrome.shape(minOf(Ui.theme.style.card, 10f), 11u)).background(Ui.Paper))
                                    Text(n, color = Ui.Chalk, fontSize = 14.sp, fontFamily = Voice.titleFont, modifier = Modifier.padding(top = 8.dp))
                                }
                            }
                        }
                    }
                    Tap(st, "menus", "corners") {
                        MenuPanel(220.dp) {
                            MenuRow(Glyph.PEN, Ui.word("rename", "Umbenennen")) {}
                            MenuRow(Glyph.PIN, Ui.word("pin", "Anheften")) {}
                            MenuRow(Glyph.TRASH, Ui.word("delete", "Löschen"), danger = true) {}
                        }
                    }
                    Tap(st, "menus", "choices") {
                        Column(Modifier.width(250.dp).group(95u).padding(horizontal = 16.dp, vertical = 6.dp)) {
                            Row(Modifier.fillMaxWidth().height(44.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text("Seitenzahlen", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f)); Switch(true)
                            }
                            Row(Modifier.fillMaxWidth().height(44.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text("Papier", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                                if (Ui.look.choices == "text") Text("Kästchen  ›", color = Ui.Muted, fontSize = 14.sp)
                                else Row(Modifier.lookBox(Ui.Black, Ui.Border, minOf(Ui.theme.style.button, 12f), 97u).padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                                    Text("Kästchen", color = Ui.Chalk, fontSize = 14.sp); Spacer(Modifier.width(10.dp)); GlyphIcon(Glyph.CHEVRON_DOWN, Ui.Muted, 14.dp)
                                }
                            }
                        }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Tap(st, "everywhere", "accent") { Btn(Ui.word("new_notebook", "Neues Notizbuch"), BtnKind.PRIMARY) {} }
                    Tap(st, "everywhere", "border") { Btn("Importieren") {} }
                }
                Tap(st, "fonts", "words") {
                    Row(Modifier.bar(20f).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        GlyphIcon(Glyph.MARK, Ui.Chalk, 16.dp)
                        Text(Ui.word("saved", "Gemerkt"), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 8.dp))
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Controls(st: WorkshopState, modifier: Modifier) {
    val d = st.draft ?: return
    Column(modifier.verticalScroll(rememberScrollState()).padding(horizontal = 18.dp, vertical = 20.dp), verticalArrangement = Arrangement.spacedBy(11.dp)) {
        val problems = remember(d.json) { uniffi.n0te_ffi.workshopProblems(d.json, false) }
        if (problems.errors.isNotEmpty()) Column(Modifier.fillMaxWidth().group(99u).padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Schwer lesbar: ${problems.errors.first()}", color = Ui.Red, fontSize = 13.sp)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("n0te zeigt die letzte lesbare Fassung.", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.weight(1f))
                Btn("Lesbar machen") { st.take(runCatching { uniffi.n0te_ffi.workshopFix(d.json) }) }
            }
        } else problems.warnings.firstOrNull()?.let { Text(it, color = Ui.Muted, fontSize = 12.sp) }
        for (c in uniffi.n0te_ffi.workshopControls(st.part, st.exact, false)) Control(st, d, c)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Control(st: WorkshopState, d: FfiDesign, c: FfiControl) {
    val marked = st.focus == c.key
    val value = uniffi.n0te_ffi.workshopGet(d.json, c.key)
    val caption: @Composable () -> Unit = { Text(c.name, color = if (marked) Ui.Red else Ui.Chalk.copy(alpha = 0.85f), fontSize = 13.5.sp, fontWeight = FontWeight.Bold) }
    when (c.kind) {
        "segments" -> {
            caption()
            val opts = uniffi.n0te_ffi.workshopOptions(c.key, false)
            // Long names ("Federmäppchen") take two to a row.
            val per = if (c.key == "heading_font" || opts.any { it.name.length > 10 }) 2 else opts.size.coerceIn(2, 3)
            opts.chunked(per).forEach { chunk ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    chunk.forEach { o ->
                        val on = o.value == value
                        val shape = Chrome.shape(minOf(Ui.theme.style.button, 13f), 41u)
                        Box(Modifier.weight(1f).height(44.dp).clip(shape).background(Ui.Surface).border(2.dp, if (on) Ui.Red else Ui.Border, shape).clickable { st.set(c.key, o.value) }.padding(horizontal = 6.dp), contentAlignment = Alignment.Center) {
                            Text(o.name, color = Ui.Chalk, fontSize = (if (o.name.length > 12) 11.5f else 13.5f).sp, fontFamily = if (o.face.isEmpty()) Type.of(Ui.look.fontBody) else Type.of(o.face), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    repeat(per - chunk.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
        "swatches" -> {
            caption()
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                uniffi.n0te_ffi.workshopOptions(c.key, false).forEach { o ->
                    val on = o.value == value
                    Box(Modifier.size(40.dp).border(3.dp, if (on) Ui.Chalk else Color.Transparent, CircleShape).padding(5.dp).clip(CircleShape).background(hexColor(o.value)).border(1.dp, Ui.Chalk.copy(alpha = 0.25f), CircleShape).clickable(onClickLabel = o.name) { st.set(c.key, o.value) })
                }
            }
        }
        "list", "words" -> {
            val open = st.open == c.key
            Column(Modifier.fillMaxWidth().group(101u).padding(vertical = 3.dp)) {
                Row(Modifier.fillMaxWidth().height(40.dp).clickable { st.open = if (open) null else c.key }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(c.name, color = if (marked) Ui.Red else Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.weight(1f))
                    Text(Voice.cased(uniffi.n0te_ffi.workshopShown(d.json, c.key, false)), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1)
                    Spacer(Modifier.width(10.dp))
                    GlyphIcon(if (open) Glyph.CHEVRON_DOWN else Glyph.FORWARD, Ui.Muted, 14.dp)
                }
                if (open && c.kind == "list") {
                    uniffi.n0te_ffi.workshopOptions(c.key, false).forEach { o ->
                        MenuRow(if (o.value == value) Glyph.CHECK else null, o.name) { st.set(c.key, o.value); st.open = null }
                    }
                    if (c.key == "sounds") MenuRow(Glyph.SPEAKER, "Anhören") { Sounds.hear(Themes.fromCore(d).look.sounds, "saved") }
                }
                if (open && c.kind == "words") Words(st, d)
            }
        }
        "slider" -> {
            var v by remember(d.json, c.key) { mutableStateOf(value.toFloatOrNull() ?: c.lo) }
            Row { caption(); Spacer(Modifier.weight(1f)); Text(uniffi.n0te_ffi.workshopShown(d.json, c.key, false), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont) }
            N0Slider(v, { v = it }, c.lo..c.hi, onDone = {
                val s = c.lo + Math.round((v - c.lo) / c.step) * c.step
                st.set(c.key, SettingsModel.num(Math.round(s * 100f) / 100f))
            })
        }
        "switch" -> Row(Modifier.fillMaxWidth().height(40.dp).clickable { st.set(c.key, if (value == "1") "0" else "1") }, verticalAlignment = Alignment.CenterVertically) {
            Text(c.name, color = if (marked) Ui.Red else Ui.Chalk, fontSize = 14.sp, modifier = Modifier.weight(1f)); Switch(value == "1")
        }
        "color" -> {
            var typed by remember(d.json, c.key) { mutableStateOf(value) }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(Modifier.size(22.dp).clip(CircleShape).background(hexColor(value)).border(1.dp, Ui.Chalk.copy(alpha = 0.3f), CircleShape))
                Text(c.name, color = if (marked) Ui.Red else Ui.Chalk, fontSize = 14.sp, modifier = Modifier.weight(1f))
                Field(typed, "#rrggbb", mono = true, modifier = Modifier.width(120.dp)) { t ->
                    typed = t
                    if (t.trim().removePrefix("#").length == 6 && t.trim().removePrefix("#").toLongOrNull(16) != null) st.set(c.key, "#" + t.trim().removePrefix("#"))
                }
            }
        }
    }
}

private fun hexColor(v: String): Color = v.removePrefix("#").toLongOrNull(16)?.let { Color(0xFF000000L or it) } ?: Color.Black

/** The words a design renames: n0te's word, the field with the design's. */
@Composable
private fun Words(st: WorkshopState, d: FfiDesign) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            SmallChoice("Deutsch", !st.wordsEn, keepCase = true) { st.wordsEn = false }
            SmallChoice("English", st.wordsEn, keepCase = true) { st.wordsEn = true }
        }
        val own = Themes.fromCore(d).look.let { if (st.wordsEn) it.wordsEn else it.wordsDe }
        uniffi.n0te_ffi.designWordKeys().forEach { k ->
            val key = k[0]
            val plain = if (st.wordsEn) k[2] else k[1]
            var text by remember(st.wordsEn, key) { mutableStateOf(own[key].orEmpty()) }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(plain, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, modifier = Modifier.width(110.dp))
                Field(text, plain, modifier = Modifier.weight(1f)) { w ->
                    text = w
                    st.draft?.let { now -> st.take(runCatching { uniffi.n0te_ffi.workshopSetWord(now.json, key, st.wordsEn, w) }) }
                }
            }
        }
    }
}
