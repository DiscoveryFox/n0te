package dev.n0bridge.n0te

import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/*
 * pkg2 T on the tablet: the tab strip in groups (general tabs, then the notebook's own under its
 * name), the tab count and the tab overview with "Zuletzt geschlossen", Schnellzugriff tiles and
 * their dialog, ⋮ › Downloads, the file field's "Aus n0te" sheet, the arrow of a swipe from an
 * edge and the pull to refresh — as the desktop's web/tabbing.rs and web/files.rs.
 */

/** A private tab's look: violet over the design's own (light and dark designs keep their glyphs readable). */
val PrivateTint = Color(0x4D7A52D0)
val PrivateLine = Color(0xCC7A52D0)

/** The tabs under the bar (two or more, or one of the notebook's): general first, then the notebook's after its name. */
@Composable
fun WebTabStrip(w: WebPane, notebookTitle: String, onShow: (WebTab) -> Unit, onClose: (WebTab) -> Unit) {
    if (w.tabs.size < 2 && w.tabs.none { it.nb }) return
    Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 5.dp).fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        var labelled = false
        w.tabs.forEachIndexed { i, t ->
            if (t.nb && !labelled) {
                labelled = true
                Row(Modifier.padding(start = if (i == 0) 0.dp else 8.dp, end = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.PAGE, Ui.Red, 12.dp)
                    Text(notebookTitle.ifBlank { "Notizbuch" }, color = Ui.Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 4.dp).widthIn(max = 160.dp))
                }
            }
            val on = t === w.current
            val shape = RoundedCornerShape(12.dp)
            Row(Modifier.widthIn(max = 220.dp).clip(shape).background(if (on) Ui.Elevated else Ui.Bar.copy(alpha = 0.6f))
                .then(if (t.nb) Modifier.border(1.dp, Ui.Red.copy(alpha = if (on) 0.7f else 0.4f), shape) else Modifier)
                .clickable(onClickLabel = "Tab zeigen") { onShow(t) }
                .padding(start = 10.dp, end = 2.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                if (t.private) { GlyphIcon(Glyph.PRIVATE, Ui.Muted, 13.dp); Spacer(Modifier.width(4.dp)) }
                Text(t.title.ifBlank { WebLinks.shown(t.url) }, color = if (on) Ui.Chalk else Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Box(Modifier.size(24.dp).clip(CircleShape).clickable(onClickLabel = "Tab schließen") { onClose(t) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp) }
            }
        }
    }
}

/** The bar's tab button: how many tabs in a rounded square (a tap: the overview). */
@Composable
fun WebTabCount(n: Int, on: Boolean, onClick: () -> Unit) {
    Box(Modifier.size(38.dp).clip(CircleShape).background(if (on) Ui.Chalk.copy(alpha = 0.14f) else Color.Transparent).clickable(onClickLabel = "Alle Tabs", onClick = onClick), contentAlignment = Alignment.Center) {
        Box(Modifier.size(20.dp).border(1.6.dp, Ui.Chalk, RoundedCornerShape(5.dp)), contentAlignment = Alignment.Center) {
            Text("$n", color = Ui.Chalk, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1)
        }
    }
}

/**
 * The tab overview over the page: each tab as a card with its picture, title and ✕ (the general
 * ones, then the notebook's), a new tab, a private one, and the tabs closed lately.
 */
@Composable
fun WebOverview(w: WebPane, notebookTitle: String, modifier: Modifier, onShow: (WebTab) -> Unit, onClose: (WebTab) -> Unit, onNew: () -> Unit, onPrivate: (() -> Unit)?, onReopen: (Int) -> Unit, onDismiss: () -> Unit) {
    @Suppress("UNUSED_VARIABLE") val came = Browser.came
    Column(modifier.clip(RoundedCornerShape(16.dp)).background(Ui.Surface).verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Heading("Tabs", 20.sp)
            Text("${w.tabs.size} offen", color = Ui.Muted, fontSize = 12.sp)
            Spacer(Modifier.weight(1f))
            Btn("Neuer Tab", BtnKind.SECONDARY) { onNew() }
            Btn("Privater Tab", BtnKind.QUIET, enabled = onPrivate != null) { onPrivate?.invoke() }
            Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Schließen", onClick = onDismiss), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 16.dp) }
        }
        for (nb in listOf(false, true)) {
            val group = w.tabs.filter { it.nb == nb }
            val name = if (nb) (if (notebookTitle.isBlank()) "Dieses Notizbuch" else "Nur in „$notebookTitle“") else "Allgemein"
            if (group.isEmpty()) {
                if (nb && w.notebook.isNotEmpty()) {
                    Caption(name)
                    Text("Noch keine: ⋮ → „Tab ins Notizbuch“ legt den Tab hierher, er kommt mit dem Notizbuch wieder", color = Ui.Muted, fontSize = 12.sp)
                }
                continue
            }
            Row(verticalAlignment = Alignment.CenterVertically) { GlyphIcon(if (nb) Glyph.PAGE else Glyph.GLOBE, Ui.Muted, 14.dp); Spacer(Modifier.width(6.dp)); Caption(name) }
            group.chunked(4).forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { line.forEach { t -> TabCard(t, t === w.current, { onShow(t) }, { onClose(t) }) } }
            }
        }
        if (Browser.closed.isNotEmpty()) {
            Caption("Zuletzt geschlossen")
            Browser.closed.forEachIndexed { i, c ->
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Wieder öffnen") { onReopen(i) }.padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(if (c.notebook.isEmpty()) Glyph.GLOBE else Glyph.PAGE, Ui.Muted, 14.dp)
                    Text(c.title.ifBlank { uniffi.n0te_ffi.webShownFull(c.url) }, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
                    Text(WebLinks.shown(c.url), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(start = 10.dp))
                }
            }
        }
    }
}

@Composable
private fun TabCard(t: WebTab, on: Boolean, onShow: () -> Unit, onClose: () -> Unit) {
    Column(Modifier.width(212.dp).clip(RoundedCornerShape(14.dp)).background(Ui.Bar.copy(alpha = 0.7f))
        .then(if (on) Modifier.border(2.dp, Ui.Red, RoundedCornerShape(14.dp)) else Modifier)
        .clickable(onClickLabel = "Tab zeigen", onClick = onShow).padding(6.dp)) {
        Box(Modifier.fillMaxWidth().height(132.dp).clip(RoundedCornerShape(10.dp)).background(Color.White), contentAlignment = Alignment.Center) {
            val pic = t.thumb
            if (pic != null) Image(pic, contentDescription = null, contentScale = ContentScale.Crop, alignment = Alignment.TopCenter, modifier = Modifier.fillMaxSize())
            else GlyphIcon(if (t.private) Glyph.PRIVATE else Glyph.GLOBE, Color(0xFF888888), 28.dp)
        }
        Row(Modifier.padding(horizontal = 4.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            if (t.private) { GlyphIcon(Glyph.PRIVATE, Ui.Muted, 13.dp); Spacer(Modifier.width(6.dp)) }
            Text(t.title.ifBlank { WebLinks.shown(t.url) }, color = Ui.Chalk, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Box(Modifier.size(22.dp).clip(CircleShape).clickable(onClickLabel = "Tab schließen", onClick = onClose), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp) }
        }
    }
}

/** Schnellzugriff tiles under the empty address bar: a letter in the site's colour, the name; tap opens, hold edits. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun QuickTiles(tiles: List<uniffi.n0te_ffi.FfiQuick>, onOpen: (String) -> Unit, onEdit: (String) -> Unit) {
    if (tiles.isEmpty()) return
    Column(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) { GlyphIcon(Glyph.PIN, Ui.Muted, 12.dp); Spacer(Modifier.width(6.dp)); Caption("Schnellzugriff") }
        Spacer(Modifier.height(6.dp))
        tiles.take(16).chunked(8).forEach { line ->
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                line.forEach { q ->
                    Column(Modifier.width(64.dp).clip(RoundedCornerShape(10.dp)).combinedClickable(onLongClick = { onEdit(q.key) }) { onOpen(q.url) }.padding(vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(Color(0xFF000000 or q.colour.toLong())), contentAlignment = Alignment.Center) {
                            Text(q.letter, color = Color.White, fontSize = 20.sp, fontFamily = Voice.titleFont)
                        }
                        Text(q.title, color = Ui.Chalk, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
                    }
                }
            }
        }
    }
}

/** The Schnellzugriff dialog: a tile for the page shown (key null) or one being edited. */
class QuickEditState(val key: String?, val url: String, name: String, scope: String) {
    var name by mutableStateOf(name)
    var scope by mutableStateOf(scope)
}

@Composable
fun QuickDialog(q: QuickEditState, scopes: List<Triple<String, String, String>>, onSave: () -> Unit, onRemove: () -> Unit, onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(460.dp).panel().verticalScroll(rememberScrollState()).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Heading(if (q.key == null) "Zum Schnellzugriff" else "Schnellzugriff bearbeiten", 22.sp)
                Text(uniffi.n0te_ffi.webShownFull(q.url), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Box(Modifier.fillMaxWidth().height(40.dp).clip(RoundedCornerShape(10.dp)).background(Ui.Black.copy(alpha = 0.7f)).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
                    if (q.name.isEmpty()) Text("Name", color = Ui.Muted, fontSize = 15.sp)
                    BasicTextField(q.name, { q.name = it.take(60) }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp), cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
                }
                Caption("Zeigen")
                val all = if (scopes.any { it.first == q.scope }) scopes else scopes + Triple(q.scope, "Wie bisher", "Ein anderer Ordner oder ein anderes Notizbuch")
                all.forEach { (key, title, sub) ->
                    Column(Modifier.fillMaxWidth().option(key == q.scope).clickable { q.scope = key }.padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont)
                        Text(sub, color = Ui.Muted, fontSize = 12.sp)
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (q.key != null) Btn("Entfernen", BtnKind.DANGER) { onRemove() }
                    Spacer(Modifier.weight(1f))
                    Btn("Abbrechen", BtnKind.QUIET) { onClose() }
                    Btn("Speichern", BtnKind.PRIMARY) { onSave() }
                }
            }
        }
    }
}

/** A page's file field asks: "Aus n0te" (pages as PDF, the page in view as PNG) next to a file of one's own. */
@Composable
fun FileAskSheet(a: FileAsk, notebookTitle: String, onPdf: (() -> Unit)?, onPng: (() -> Unit)?, onFile: () -> Unit, onNo: () -> Unit) {
    val offer = uniffi.n0te_ffi.webUploadOffer(a.params.acceptTypes?.toList() ?: emptyList())
    androidx.compose.ui.window.Dialog(onDismissRequest = onNo) {
        N0teType {
            Column(Modifier.width(380.dp).panel().padding(vertical = 8.dp)) {
                Text(Voice.cased("Die Seite möchte eine Datei"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                @Composable
                fun Item(g: Glyph, title: String, sub: String, enabled: Boolean, onClick: () -> Unit) =
                    Row(Modifier.fillMaxWidth().clickable(enabled = enabled, onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 22.dp)
                        Column(Modifier.padding(start = 14.dp)) {
                            Text(title, color = if (enabled) Ui.Chalk else Ui.Muted, fontSize = 15.sp)
                            if (sub.isNotEmpty()) Text(sub, color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
                        }
                    }
                if (onPdf != null) {
                    Item(Glyph.PDF, "Aus n0te: Seiten als PDF", if (offer.pdf) "Seiten aus „${notebookTitle.ifBlank { "Notizbuch" }}“ wählen" else "Das Feld nimmt keine PDFs", offer.pdf) { onPdf() }
                    if (offer.png || !offer.pdf) Item(Glyph.PICTURE, "Aus n0te: Seite als Bild", if (offer.png) "Die Seite im Blick als PNG" else "Das Feld nimmt keine Bilder", offer.png && onPng != null) { onPng?.invoke() }
                    Box(Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
                }
                Item(Glyph.FOLDER, "Datei auswählen …", "Von diesem Tablet", true) { onFile() }
                Item(Glyph.CLOSE, "Abbrechen", "", true) { onNo() }
            }
        }
    }
}

/** A swipe from an edge: an arrow in a circle coming in with the finger; pulling down: a reload circle. */
@Composable
fun SwipeArrow(w: WebPane, modifier: Modifier) {
    val density = androidx.compose.ui.platform.LocalDensity.current.density
    w.swipe?.let { sw ->
        val k = (sw.dx / (WebGestures.GO_DP * density)).coerceIn(0f, 1f)
        val ready = k >= 1f
        Box(modifier.fillMaxSize()) {
            Box(Modifier.align(if (sw.back) Alignment.TopStart else Alignment.TopEnd)
                .offset(x = ((if (sw.back) 1 else -1) * (k * 36f + 4f)).dp, y = (sw.y / density - 22f).coerceAtLeast(8f).dp)
                .size(44.dp).clip(CircleShape).background(if (ready) Ui.Red else Ui.Surface.copy(alpha = 0.92f)), contentAlignment = Alignment.Center) {
                GlyphIcon(if (sw.back) Glyph.BACK else Glyph.FORWARD, (if (ready) Ui.OnAccent else Ui.Chalk).copy(alpha = 0.4f + 0.6f * k), 20.dp)
            }
        }
    }
    if (w.pull > 0f) {
        val k = (w.pull / (WebGestures.PULL_DP * density)).coerceIn(0f, 1f)
        Box(modifier.fillMaxSize()) {
            Box(Modifier.align(Alignment.TopCenter).offset(y = (k * 60f).dp).size(40.dp).clip(CircleShape).background(if (k >= 1f) Ui.Red else Ui.Surface.copy(alpha = 0.92f)), contentAlignment = Alignment.Center) {
                GlyphIcon(Glyph.RELOAD, (if (k >= 1f) Ui.OnAccent else Ui.Chalk).copy(alpha = 0.4f + 0.6f * k), 20.dp)
            }
        }
    }
}

/**
 * Downloads (pkg2 T): files the browser leads to go into the system's Downloads through Android's
 * DownloadManager (with the page's cookies, a notification), and into the list in ⋮ › Downloads.
 */
object WebDownloads {
    class Running(val id: Long, val name: String, val url: String) {
        var got by mutableStateOf(0L)
        var total by mutableStateOf(0L)
    }
    val running = mutableStateListOf<Running>()

    /** Downloads [a] into Downloads; its name (core `webfiles`, made safe). Null: it couldn't start. */
    fun start(ctx: Context, a: DownloadAsk): String? {
        if (!WebLinks.isWeb(a.url)) return null
        val name = uniffi.n0te_ffi.webDownloadName(a.url, a.disposition, a.mime)
        val dm = ctx.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager ?: return null
        return runCatching {
            val cookies = if (a.private) PrivateWeb.cookies(a.url) else android.webkit.CookieManager.getInstance().getCookie(a.url)
            val req = DownloadManager.Request(Uri.parse(a.url)).setTitle(name)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                .setDestinationInExternalPublicDir(android.os.Environment.DIRECTORY_DOWNLOADS, name)
            if (!cookies.isNullOrBlank()) req.addRequestHeader("Cookie", cookies)
            if (a.userAgent.isNotBlank()) req.addRequestHeader("User-Agent", a.userAgent)
            if (a.mime.isNotBlank()) req.setMimeType(a.mime.substringBefore(';').trim())
            running += Running(dm.enqueue(req), name, a.url)
            name
        }.getOrNull()
    }

    /** How the running ones are (polled while the list shows or a download runs); finished ones go into the list. */
    fun poll(ctx: Context): Boolean {
        val dm = ctx.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager ?: return false
        for (r in running.toList()) {
            runCatching {
                dm.query(DownloadManager.Query().setFilterById(r.id))?.use { c ->
                    if (!c.moveToFirst()) { running.remove(r); return@use }
                    val status = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS))
                    r.got = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
                    r.total = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES)).coerceAtLeast(0)
                    when (status) {
                        DownloadManager.STATUS_SUCCESSFUL -> {
                            running.remove(r)
                            val uri = dm.getUriForDownloadedFile(r.id)?.toString() ?: ""
                            Browser.downloaded(uniffi.n0te_ffi.FfiDownload(r.name, if (uri.isEmpty()) "dm:${r.id}" else uri, r.url, r.got, System.currentTimeMillis()))
                        }
                        DownloadManager.STATUS_FAILED -> running.remove(r)
                    }
                }
            }.onFailure { running.remove(r) }
        }
        return running.isNotEmpty()
    }

    private val watching = android.os.Handler(android.os.Looper.getMainLooper())
    private var watched = false

    /** Polls the running ones about once a second until none runs (so finished ones get into the list). */
    fun watch(ctx: Context) {
        if (watched) return
        watched = true
        val app = ctx.applicationContext
        fun step() { if (poll(app)) watching.postDelayed({ step() }, 1000) else watched = false }
        watching.postDelayed({ step() }, 1000)
    }

    fun cancel(ctx: Context, r: Running) {
        (ctx.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager)?.remove(r.id)
        running.remove(r)
    }

    /** Opens a finished one (never one that could run a program: only its folder then). */
    fun open(ctx: Context, d: uniffi.n0te_ffi.FfiDownload) {
        if (uniffi.n0te_ffi.webRisky(d.name) || !d.path.startsWith("content://")) return showAll(ctx)
        runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(d.path)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .onFailure { showAll(ctx) }
    }

    /** The system's list of downloads (its folder). */
    fun showAll(ctx: Context) {
        runCatching { ctx.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}

/** ⋮ › Downloads over the page: the running ones (how far, ✕), the finished ones (open, the folder, out of the list). */
@Composable
fun DownloadsPanel(modifier: Modifier, onClose: () -> Unit) {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    var tick by androidx.compose.runtime.remember { androidx.compose.runtime.mutableIntStateOf(0) }
    androidx.compose.runtime.LaunchedEffect(Unit) { while (true) { WebDownloads.poll(ctx); tick++; kotlinx.coroutines.delay(500) } }
    @Suppress("UNUSED_VARIABLE") val t = tick
    val done = androidx.compose.runtime.remember(tick, WebDownloads.running.size) { Browser.downloads() }
    Column(modifier.widthIn(max = 520.dp).heightIn(max = 520.dp).panel().padding(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Downloads", color = Ui.Chalk, fontSize = 16.sp, modifier = Modifier.weight(1f).padding(start = 6.dp))
            Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Schließen", onClick = onClose), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp) }
        }
        if (WebDownloads.running.isEmpty() && done.isEmpty()) Text("Noch keine Downloads: Dateien von Webseiten kommen in den Ordner Downloads", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(12.dp))
        Column(Modifier.verticalScroll(rememberScrollState())) {
            WebDownloads.running.forEach { r ->
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.DOWN, Ui.Red, 15.dp)
                    Column(Modifier.weight(1f).padding(start = 10.dp)) {
                        Text(r.name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val f = if (r.total > 0) (r.got.toFloat() / r.total).coerceIn(0f, 1f) else 0.3f
                        Box(Modifier.padding(vertical = 3.dp).fillMaxWidth().height(3.dp).clip(RoundedCornerShape(1.5.dp)).background(Ui.Border)) { Box(Modifier.fillMaxWidth(f).height(3.dp).background(Ui.Red)) }
                        Text(if (r.total > 0) "${uniffi.n0te_ffi.webSizeText(r.got)} / ${uniffi.n0te_ffi.webSizeText(r.total)}" else uniffi.n0te_ffi.webSizeText(r.got), color = Ui.Muted, fontSize = 12.sp)
                    }
                    Box(Modifier.size(28.dp).clip(CircleShape).clickable(onClickLabel = "Abbrechen") { WebDownloads.cancel(ctx, r) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp) }
                }
            }
            done.forEach { d ->
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Öffnen") { WebDownloads.open(ctx, d) }.padding(horizontal = 8.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.PAGE, Ui.Muted, 15.dp)
                    Column(Modifier.weight(1f).padding(start = 10.dp)) {
                        Text(d.name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("${uniffi.n0te_ffi.webSizeText(d.bytes)} · ${WebLinks.shown(d.url)}", color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    Box(Modifier.size(28.dp).clip(CircleShape).clickable(onClickLabel = "Im Ordner zeigen") { WebDownloads.showAll(ctx) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.FOLDER, Ui.Muted, 13.dp) }
                    Box(Modifier.size(28.dp).clip(CircleShape).clickable(onClickLabel = "Aus der Liste nehmen") { Browser.forgetDownload(d.path); tick++ }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp) }
                }
            }
        }
    }
}
