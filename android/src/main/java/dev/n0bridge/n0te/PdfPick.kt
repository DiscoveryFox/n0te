package dev.n0bridge.n0te

import android.content.Context
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * PDFs in, like pictures: "PDF einfügen" offers "Datei wählen …" and the PDFs taken in lately
 * (their permission kept) and the newest ones n0te may see in Downloads, each with its first
 * page, pages and age (core `recent_files`); and where the pages go — at the start, after a
 * page (picked in a strip of the notebook's pages) or at the end (core `import::Place`).
 */
object PdfPlaces {
    /** A main page of the notebook the pages go into: its node, number, title. */
    data class PageRef(val node: String, val number: Int, val title: String)

    /** The main pages of an outline (all groups open), numbered. */
    fun pages(rows: List<uniffi.n0te_ffi.FfiOutlineRow>): List<PageRef> =
        rows.filterIsInstance<uniffi.n0te_ffi.FfiOutlineRow.Sheet>().mapIndexed { i, r -> PageRef(r.node, i + 1, r.title) }

    /** The place word for "after this page". */
    fun after(node: String) = "after:$node"

    /** The chip's word for a place: "Am Anfang", "Nach Seite 3", "Am Ende" (null: "where it was open last"). */
    fun label(place: String, pages: List<PageRef>): String = when {
        place == "start" -> "Am Anfang"
        place == "end" -> "Am Ende"
        place.startsWith("after:") -> pages.firstOrNull { it.node == place.removePrefix("after:") }?.let { "Nach Seite ${it.number}" } ?: "Nach einer Seite …"
        else -> "Wo zuletzt offen"
    }

    /** The PDFs taken in lately as kept in the settings ("ms<US>uri<RS>…"), newest first. */
    fun parseUsed(s: String): List<uniffi.n0te_ffi.FfiFileAt> =
        s.split('\u001e').mapNotNull { e -> e.split('\u001f', limit = 2).takeIf { it.size == 2 }?.let { (t, u) -> t.toLongOrNull()?.takeIf { u.isNotEmpty() }?.let { uniffi.n0te_ffi.FfiFileAt(u, it.toULong()) } } }

    fun formatUsed(list: List<uniffi.n0te_ffi.FfiFileAt>): String = list.joinToString("\u001e") { "${it.at}\u001f${it.path.replace("\u001e", "")}" }
}

/** The PDFs to offer (Android side: kept permissions, Downloads, first pages). */
object RecentPdfs {
    private const val KEY = "pdf_used"
    private const val KEPT = 12u

    fun used(): List<uniffi.n0te_ffi.FfiFileAt> = PdfPlaces.parseUsed(Settings.str(KEY, ""))

    /** [uri] was taken in now: its read permission is kept (when the system allows) and it leads the list. */
    fun note(ctx: Context, uri: Uri) {
        runCatching { ctx.contentResolver.takePersistableUriPermission(uri, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        val list = uniffi.n0te_ffi.noteUsedFile(used(), uri.toString(), System.currentTimeMillis().toULong(), KEPT)
        Settings.set(KEY, PdfPlaces.formatUsed(list))
    }

    /** The newest PDFs in Downloads that n0te may read (own files; on older Androids all of them). */
    private fun found(ctx: Context): List<uniffi.n0te_ffi.FfiFileAt> {
        if (android.os.Build.VERSION.SDK_INT < 29) return emptyList()
        return runCatching {
            val col = android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI
            val proj = arrayOf(android.provider.MediaStore.MediaColumns._ID, android.provider.MediaStore.MediaColumns.DATE_MODIFIED)
            ctx.contentResolver.query(col, proj, "${android.provider.MediaStore.MediaColumns.MIME_TYPE} = ?", arrayOf("application/pdf"),
                "${android.provider.MediaStore.MediaColumns.DATE_MODIFIED} DESC")?.use { c ->
                val out = ArrayList<uniffi.n0te_ffi.FfiFileAt>()
                while (c.moveToNext() && out.size < 20) {
                    val uri = android.content.ContentUris.withAppendedId(col, c.getLong(0))
                    out += uniffi.n0te_ffi.FfiFileAt(uri.toString(), (c.getLong(1) * 1000).toULong())
                }
                out
            } ?: emptyList()
        }.getOrDefault(emptyList())
    }

    /** Whether [uri] can still be read (a kept permission may be gone, the file deleted). */
    private fun readable(ctx: Context, uri: String) = runCatching { ctx.contentResolver.openFileDescriptor(Uri.parse(uri), "r")?.use { true } ?: false }.getOrDefault(false)

    /** The list to offer (in the background: it asks the system). */
    fun list(ctx: Context): List<uniffi.n0te_ffi.FfiRecentFile> {
        val used = used()
        val gone = used.map { it.path }.filterNot { readable(ctx, it) }
        return uniffi.n0te_ffi.recentFiles(used, found(ctx), gone, 14u)
    }

    fun name(ctx: Context, uri: Uri): String = runCatching {
        ctx.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
    }.getOrNull()?.takeIf { it.isNotBlank() } ?: uri.lastPathSegment?.substringAfterLast('/') ?: "PDF"

    /** The first page as a small picture and how many pages (PdfRenderer; null when it can't). */
    fun thumb(ctx: Context, uri: Uri): Pair<android.graphics.Bitmap, Int>? = runCatching {
        ctx.contentResolver.openFileDescriptor(uri, "r")?.use { fd ->
            android.graphics.pdf.PdfRenderer(fd).use { r ->
                val n = r.pageCount
                r.openPage(0).use { p ->
                    val w = 120
                    val h = (w * p.height / p.width.coerceAtLeast(1)).coerceIn(40, 240)
                    val bmp = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888)
                    bmp.eraseColor(android.graphics.Color.WHITE)
                    p.render(bmp, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    bmp to n
                }
            }
        }
    }.getOrNull()
}

/** "Am Anfang", "Nach Seite N", "Am Ende" (and [last]: "Wo zuletzt offen"), and the notebook's pages in a strip (a tap: after that one). */
@Composable
fun PdfPlaceChooser(place: String, pages: List<PdfPlaces.PageRef>, last: Boolean = false, onPlace: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Caption("Wohin im Notizbuch")
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (last) SmallChoice("Wo zuletzt offen", place.isEmpty()) { onPlace("") }
            SmallChoice("Am Anfang", place == "start") { onPlace("start") }
            val after = place.startsWith("after:")
            SmallChoice(if (after) PdfPlaces.label(place, pages) else "Nach einer Seite …", after) { pages.lastOrNull()?.let { if (!after) onPlace(PdfPlaces.after(it.node)) } }
            SmallChoice("Am Ende", place == "end") { onPlace("end") }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
            pages.take(200).forEach { p ->
                val on = place == PdfPlaces.after(p.node)
                Column(Modifier.clip(RoundedCornerShape(8.dp)).clickable { onPlace(PdfPlaces.after(p.node)) }.padding(3.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.size(42.dp, 56.dp).clip(RoundedCornerShape(4.dp)).background(Color.White).border(if (on) 2.dp else 1.dp, if (on) Ui.Red else Ui.Border, RoundedCornerShape(4.dp)),
                        contentAlignment = Alignment.Center) {
                        Text("${p.number}", color = if (on) Ui.Red else Color(0xFF777777), fontSize = 13.sp)
                    }
                    Text("nach ${p.number}", color = if (on) Ui.Red else Ui.Muted, fontSize = 10.sp, maxLines = 1)
                }
            }
        }
    }
}

/**
 * "PDF einfügen" in a notebook: where the pages go, "Datei wählen …" (the system's picker), the
 * PDFs taken in lately and the newest in Downloads with their first pages; a tap takes one.
 * Without [pages] (the library's "Importieren"): no place, the [title] given.
 */
@Composable
fun PdfPickDialog(pages: List<PdfPlaces.PageRef>?, place: String, onPlace: (String) -> Unit, onPick: () -> Unit, onTake: (Uri) -> Unit, onClose: () -> Unit, title: String = "PDF einfügen") {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    var list by remember { mutableStateOf<List<uniffi.n0te_ffi.FfiRecentFile>?>(null) }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        list = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { RecentPdfs.list(ctx) }.getOrDefault(emptyList()) }
    }
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(560.dp).panel().padding(22.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading(title, 22.sp, Modifier.weight(1f))
                    Btn("Schließen", BtnKind.QUIET) { onClose() }
                }
                if (pages != null) PdfPlaceChooser(place, pages, onPlace = onPlace)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Btn("Datei wählen …", BtnKind.PRIMARY) { onPick() }
                    Spacer(Modifier.width(12.dp))
                    Text(if (pages != null) "PDF" else "PDF oder .n0te-Notizbuch", color = Ui.Muted, fontSize = 12.sp)
                }
                Caption("Zuletzt")
                val l = list
                Column(Modifier.heightIn(max = 340.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    when {
                        l == null -> Text("Lade …", color = Ui.Muted, fontSize = 13.sp)
                        l.isEmpty() -> Text("Noch keine PDFs: „Datei wählen …“ – danach stehen sie hier.", color = Ui.Muted, fontSize = 13.sp)
                        else -> l.forEach { f -> PdfRow(f) { onTake(Uri.parse(f.path)) } }
                    }
                }
            }
        }
    }
}

/** A PDF as a row: its first page, name, pages, when. */
@Composable
private fun PdfRow(f: uniffi.n0te_ffi.FfiRecentFile, onClick: () -> Unit) {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val uri = remember(f.path) { Uri.parse(f.path) }
    val info by androidx.compose.runtime.produceState<Triple<String, androidx.compose.ui.graphics.ImageBitmap?, Int>?>(null, f.path) {
        value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            val t = RecentPdfs.thumb(ctx, uri)
            Triple(RecentPdfs.name(ctx, uri), t?.first?.asImageBitmap(), t?.second ?: 0)
        }
    }
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(onClick = onClick).padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp, 52.dp).clip(RoundedCornerShape(4.dp)).background(Color.White).border(1.dp, Ui.Border, RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
            info?.second?.let { androidx.compose.foundation.Image(it, null, Modifier.size(40.dp, 52.dp), contentScale = androidx.compose.ui.layout.ContentScale.Crop, alignment = Alignment.TopCenter) }
                ?: GlyphIcon(Glyph.PAGE, Ui.Muted, 20.dp)
        }
        Column(Modifier.padding(start = 14.dp).weight(1f)) {
            Text(info?.first ?: "…", color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val pages = info?.third ?: 0
            val meta = listOfNotNull(if (pages == 1) "1 Seite" else if (pages > 1) "$pages Seiten" else null, (if (f.used) "eingefügt " else "") + timeAgo(f.at.toLong()))
            Text(Voice.cased(meta.joinToString(" · ")), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1)
        }
    }
}
