package dev.n0bridge.n0te

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.view.Window
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiWholePlan

/** "Ganze Seite als Seiten": the format (core word), the paper, where the pages go ("start", "end", "after:<node>"). */
data class WholeChoice(val format: String, val paper: FfiBackground, val place: String)

/** Work in the background: the whole page photographed ([taking]) or a PDF downloaded ([name]); [stop] ends it. */
data class IntoBusy(val taking: Boolean, val name: String, val stop: AtomicBoolean = AtomicBoolean(false))

/** A PDF the page offers (onDownloadStart): its address, the WebView's user agent, the server's file name header, its type. */
data class PdfAsk(val url: String, val userAgent: String, val disposition: String, val mime: String)

/** The photographed page, cut and stored: its plan and the tiles' blobs in order; pkg2 Q: its text with where it stood (`webTextScript`'s answer) and picture px per CSS px. */
class WholePictures(val plan: FfiWholePlan, val blobs: List<String>, val text: String = "", val pxPerCss: Float = 1f)

/** What the activity keeps for this (Compose state). */
class WebIntoState {
    /** The dialog is open with these choices; the notebook's main pages for "after …". */
    var dialog by mutableStateOf<WholeChoice?>(null)
    var pages by mutableStateOf<List<PdfPlaces.PageRef>>(emptyList())
    var busy by mutableStateOf<IntoBusy?>(null)
    var progress by mutableFloatStateOf(0f)
    /** A PDF waiting for the owner's word, and one downloaded waiting for where its pages go. */
    var pdf by mutableStateOf<PdfAsk?>(null)
    var pdfFile by mutableStateOf<File?>(null)
    var pdfPlace by mutableStateOf("end")
    /** The format and paper chosen last. */
    var last = WholeChoice("a4", FfiBackground.BLANK, "end")
    /** After "Abbrechen": no new PDF question until then (a page offering again and again). */
    var quietUntil = 0L

    /** The page offers a PDF: asked about (one at a time; not while one downloads, nor right after a "no"). */
    fun ask(a: PdfAsk, now: Long = android.os.SystemClock.uptimeMillis()) {
        if (pdf == null && pdfFile == null && busy == null && now >= quietUntil) pdf = a
    }
}

/**
 * Into the notebook from the web pane (as n0te Laptop/Tablet's web/into.rs):
 *
 * - "Ganze Seite als Seiten": the WHOLE page — not only what shows — photographed step by step
 *   (core `webnotes`: the page scrolls through once and back, fixed headers only once), cut into
 *   pages of the format chosen at gaps between lines and put into the notebook as picture pages,
 *   its title and address as a small text on the first. Static: they never change.
 * - PDFs: a download that is a PDF asks "Ins Notizbuch einfügen" | "Herunterladen" | "Abbrechen";
 *   inserting, n0te downloads it itself (the page's cookies from CookieManager, web addresses
 *   only, at most 200 MB) and asks where the pages go, as "PDF einfügen" does.
 */
object WebInto {
    /** The paper choices: blank (the default), lines, squares, dots. */
    val PAPERS = listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte")

    /** After each scroll: a moment for the page to draw what came into view (ms). */
    const val SETTLE_MS = 180L

    /** Whether a download the page offers is a PDF (core `is_pdf`: its type, else its file name or address). */
    fun isPdf(url: String, mime: String, disposition: String): Boolean {
        val name = uniffi.n0te_ffi.webPdfName(url, disposition)
        val file = if (Regex("filename", RegexOption.IGNORE_CASE).containsMatchIn(disposition) && disposition.contains(".pdf", ignoreCase = true)) "$name.pdf" else ""
        return uniffi.n0te_ffi.webIsPdf(url, mime, file)
    }

    /** The chip's words while it runs. */
    fun chipText(b: IntoBusy, progress: Float): String {
        val pct = (progress * 100).toInt().coerceIn(0, 100)
        return if (b.taking) "Ganze Seite wird aufgenommen … $pct %" else "${b.name.take(40)}.pdf wird geladen … $pct %"
    }

    /** What is said when the pages are in. */
    fun insertedText(n: Int, cut: Boolean): String = when {
        cut -> "$n Seiten eingefügt · die Seite war länger, der Rest fehlt"
        n == 1 -> "1 Seite eingefügt"
        else -> "$n Seiten eingefügt"
    }

    /** `dir/name.pdf`, or `name (2).pdf` … when taken. */
    fun freeFile(dir: File, name: String): File {
        var f = File(dir, "$name.pdf")
        var n = 2
        while (f.exists()) f = File(dir, "$name ($n).pdf").also { n++ }
        return f
    }

    /**
     * Downloads the PDF at [url] into [dir] (a free name: the server's or the address's), with
     * the cookies [cookiesFor] gives for each address on the way (redirects: web addresses only,
     * at most 10), the [userAgent] and the page as [referer]; at most 200 MB. [progress] 0..1
     * when the size is known; [stop] ends it. Errors in German.
     */
    fun download(url: String, cookiesFor: (String) -> String?, userAgent: String?, referer: String?, dir: File, progress: (Float) -> Unit = {}, stop: AtomicBoolean = AtomicBoolean(false)): File {
        if (!WebLinks.isWeb(url)) throw IOException("Keine Webadresse: $url")
        val max = uniffi.n0te_ffi.webMaxPdfBytes().toLong()
        var at = URL(url)
        var hops = 0
        var conn: HttpURLConnection
        while (true) {
            conn = (at.openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = 20_000
                readTimeout = 60_000
                setRequestProperty("Accept", "application/pdf,*/*;q=0.8")
                if (!userAgent.isNullOrBlank()) setRequestProperty("User-Agent", userAgent)
                cookiesFor(at.toString())?.takeIf { it.isNotBlank() }?.let { setRequestProperty("Cookie", it) }
                if (referer != null && WebLinks.isWeb(referer)) setRequestProperty("Referer", referer)
            }
            val code = conn.responseCode
            if (code !in 300..399) break
            val next = conn.getHeaderField("Location")?.let { runCatching { URL(at, it) }.getOrNull() }
            conn.disconnect()
            if (next == null || !WebLinks.isWeb(next.toString()) || ++hops > 10) throw IOException("Umleitung ins Nirgendwo")
            at = next
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) throw IOException("Der Server sagt $code")
            val total = conn.contentLengthLong
            val tooBig = "Das PDF ist zu groß (höchstens ${max / 1024 / 1024} MB)"
            if (total > max) throw IOException(tooBig)
            val name = uniffi.n0te_ffi.webPdfName(at.toString(), conn.getHeaderField("Content-Disposition") ?: "")
            dir.mkdirs()
            val file = freeFile(dir, name)
            val part = File(dir, file.name + ".part")
            try {
                val head = java.io.ByteArrayOutputStream()
                var got = 0L
                conn.inputStream.use { input ->
                    part.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            if (stop.get()) throw IOException("Abgebrochen")
                            val n = input.read(buf)
                            if (n < 0) break
                            got += n
                            if (got > max) throw IOException(tooBig)
                            if (head.size() < 1024) head.write(buf, 0, minOf(n, 1024 - head.size()))
                            out.write(buf, 0, n)
                            if (total > 0) progress((got.toFloat() / total).coerceIn(0f, 1f))
                        }
                    }
                }
                if (!uniffi.n0te_ffi.webLooksLikePdf(head.toByteArray())) throw IOException("Das ist kein PDF")
                if (!part.renameTo(file)) throw IOException("Speichern fehlgeschlagen")
                return file
            } catch (e: Exception) {
                part.delete()
                throw e
            }
        } finally {
            conn.disconnect()
        }
    }

    /** A picture at most [max] px wide (made smaller when it is wider; the original is let go then). */
    private fun narrower(b: Bitmap, max: Int): Bitmap {
        if (b.width <= max) return b
        val s = Bitmap.createScaledBitmap(b, max, maxOf(1, b.height * max / b.width), true)
        if (s !== b) b.recycle()
        return s
    }

    /**
     * Photographs the whole page of [pane] for [format] (on the main thread, step by step:
     * scroll, a moment, a picture of the page view from the [window]), then cuts and stores it in
     * the background. [progress] 0..1; [stop] ends it; [done] on the main thread. The page is
     * scrolled back to where it was, its fixed parts shown again, also after a failure.
     */
    fun captureWhole(pane: WebPane, window: Window, format: String, progress: (Float) -> Unit, stop: AtomicBoolean, done: (Result<WholePictures>) -> Unit) {
        val web = pane.web
        val strips = ArrayList<Bitmap>()
        var width = 0
        var first = true
        // pkg2 Q: the page's text where it stands (read before anything moves) and the scale.
        var text = ""
        var perCss = 1f
        fun finish(walk: uniffi.n0te_ffi.WebWalk?, failure: String?) {
            web.evaluateJavascript(uniffi.n0te_ffi.webRestoreJs(walk?.scrollY() ?: 0f), null)
            if (failure != null || walk == null || strips.isEmpty()) {
                strips.forEach { it.recycle() }
                done(Result.failure(IOException(failure ?: "Die Seite lässt sich nicht aufnehmen")))
                return
            }
            val cut = walk.cut()
            N0te.background({ cutAndStore(strips, width, format, cut).let { WholePictures(it.plan, it.blobs, text, perCss) } }) { r -> strips.forEach { it.recycle() }; done(r) }
        }
        web.evaluateJavascript(uniffi.n0te_ffi.webTextScript(false)) { t -> text = t ?: ""
        web.evaluateJavascript(uniffi.n0te_ffi.webMeasureJs()) { json ->
            val walk = uniffi.n0te_ffi.webWalk(json ?: "") ?: return@evaluateJavascript finish(null, "Die Seite lässt sich nicht aufnehmen")
            fun step() {
                if (stop.get()) return finish(walk, "Abgebrochen")
                val y = walk.next() ?: return finish(walk, null)
                web.evaluateJavascript(uniffi.n0te_ffi.webScrollJs(y)) { answer ->
                    val at = uniffi.n0te_ffi.webAnsweredNumber(answer ?: "") ?: y
                    N0te.main.postDelayed({
                        pane.capture(window) { shot ->
                            if (shot == null) return@capture finish(walk, "Kein Bild von der Seite möglich")
                            val pic = narrower(shot, uniffi.n0te_ffi.webWholeMaxWidth().toInt())
                            if (first) {
                                width = pic.width
                                // As many rows as the format allows (picture px per CSS px: height / visible height).
                                val per = pic.height / walk.viewH().coerceAtLeast(1f)
                                perCss = per
                                walk.limit(uniffi.n0te_ffi.webWholeMaxHeight(format, pic.width.toUInt()).toFloat() / per.coerceAtLeast(0.01f))
                            } else if (pic.width != width) {
                                pic.recycle()
                                return@capture finish(walk, "Die Seite hat ihre Größe geändert")
                            }
                            val rows = walk.take(at, pic.height.toUInt())
                            if (rows.to > rows.from) {
                                val strip = Bitmap.createBitmap(pic, 0, rows.from.toInt(), pic.width, (rows.to - rows.from).toInt())
                                strips += if (strip === pic) pic.copy(Bitmap.Config.ARGB_8888, false).also { pic.recycle() } else strip.also { pic.recycle() }
                            } else pic.recycle()
                            if (first) {
                                first = false
                                // Fixed headers and buttons: only in the first picture.
                                web.evaluateJavascript(uniffi.n0te_ffi.webHideFixedJs(), null)
                            }
                            progress(walk.progress())
                            step()
                        }
                    }, SETTLE_MS)
                }
            }
            step()
        }
        }
    }

    /** The strips (one picture, top to bottom) cut into pages of [format] (core plan), each tile a stored JPEG. */
    private fun cutAndStore(strips: List<Bitmap>, width: Int, format: String, cut: Boolean): WholePictures {
        val keys = ArrayList<ULong>()
        for (s in strips) {
            val buf = java.nio.ByteBuffer.allocate(s.byteCount)
            s.copyPixelsToBuffer(buf)
            keys += uniffi.n0te_ffi.webRowKeys(buf.array(), width.toUInt())
        }
        val plan = uniffi.n0te_ffi.webWholePlan(format, width.toUInt(), keys.size.toUInt(), keys)
        val blobs = ArrayList<String>()
        for (page in plan.pages) for (t in page.tiles) {
            val top = t.srcY.toInt()
            val bottom = top + t.srcH.toInt()
            val tile = Bitmap.createBitmap(width, t.srcH.toInt(), Bitmap.Config.ARGB_8888)
            val c = Canvas(tile)
            c.drawColor(android.graphics.Color.WHITE)
            var y0 = 0
            for (s in strips) {
                val y1 = y0 + s.height
                val a = maxOf(y0, top)
                val b = minOf(y1, bottom)
                if (b > a) c.drawBitmap(s, Rect(0, a - y0, width, b - y0), Rect(0, a - top, width, b - top), null)
                y0 = y1
            }
            val out = java.io.ByteArrayOutputStream()
            tile.compress(Bitmap.CompressFormat.JPEG, 90, out)
            tile.recycle()
            blobs += N0te.library.putBlob(out.toByteArray())
        }
        return WholePictures(plan.copy(cut = plan.cut || cut), blobs)
    }
}

/** "Ganze Seite als Seiten": the format, the paper, where the pages go; Abbrechen / Einfügen. */
@Composable
fun WholePageDialog(title: String, host: String, c: WholeChoice, pages: List<PdfPlaces.PageRef>, onChoice: (WholeChoice) -> Unit, onTake: () -> Unit, onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(560.dp).panel().padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading("Ganze Seite als Seiten", 22.sp, Modifier.weight(1f))
                    Btn("Schließen", BtnKind.QUIET) { onClose() }
                }
                Text("${title.take(70)} · $host", color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Caption("Format")
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    uniffi.n0te_ffi.webWholeFormats().forEach { f -> SmallChoice(f.label, c.format == f.key) { onChoice(c.copy(format = f.key)) } }
                }
                Caption("Papier")
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    WebInto.PAPERS.forEach { (b, label) -> SmallChoice(label, c.paper == b) { onChoice(c.copy(paper = b)) } }
                }
                PdfPlaceChooser(c.place, pages) { onChoice(c.copy(place = it)) }
                Text("Die ganze Seite, nicht nur was zu sehen ist: höchstens 20 Seiten.", color = Ui.Muted, fontSize = 12.sp)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Btn("Abbrechen", BtnKind.QUIET) { onClose() }
                    Spacer(Modifier.weight(1f))
                    Btn("Einfügen", BtnKind.PRIMARY) { onTake() }
                }
            }
        }
    }
}

/** A PDF the page offers: into the notebook, download (the system's browser), no. */
@Composable
fun WebPdfAsk(name: String, host: String, onInto: () -> Unit, onDownload: () -> Unit, onNo: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onNo) {
        N0teType {
            Column(Modifier.width(460.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.PDF, Ui.Chalk, 26.dp)
                    Heading("Ein PDF", 22.sp, Modifier.padding(start = 12.dp))
                }
                Text("$name.pdf", color = Ui.Chalk, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(host, color = Ui.Muted, fontSize = 13.sp)
                Text("Ins Notizbuch: n0te lädt es herunter, dann wählst du, wohin die Seiten kommen.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp)
                Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Abbrechen", BtnKind.QUIET) { onNo() }
                    Spacer(Modifier.weight(1f))
                    // pkg2 T: n0te saves it to Downloads itself (with the page's login).
                    Btn("Speichern") { onDownload() }
                    Btn("Ins Notizbuch einfügen", BtnKind.PRIMARY) { onInto() }
                }
            }
        }
    }
}

/** The PDF downloaded: where its pages go in the notebook (as "PDF einfügen"), then in. */
@Composable
fun WebPdfPlaceDialog(file: File, pages: List<PdfPlaces.PageRef>, place: String, onPlace: (String) -> Unit, onTake: () -> Unit, onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(560.dp).panel().padding(22.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading("PDF einfügen", 22.sp, Modifier.weight(1f))
                    Btn("Schließen", BtnKind.QUIET) { onClose() }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.PDF, Ui.Chalk, 22.dp)
                    Text(file.name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 12.dp))
                }
                PdfPlaceChooser(place, pages, onPlace = onPlace)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Btn("Abbrechen", BtnKind.QUIET) { onClose() }
                    Spacer(Modifier.weight(1f))
                    Btn("Einfügen", BtnKind.PRIMARY) { onTake() }
                }
            }
        }
    }
}

/** How far it is, and ✕ (on the notebook's side: never over the page being photographed). */
@Composable
fun WebIntoChip(text: String, onStop: () -> Unit, modifier: Modifier = Modifier) {
    Row(modifier.clip(RoundedCornerShape(16.dp)).background(Ui.Red).padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, color = Ui.OnAccent, fontSize = 13.sp, maxLines = 1)
        Box(Modifier.padding(start = 6.dp).size(32.dp).clip(CircleShape).clickable(onClickLabel = "Abbrechen") { onStop() }, contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.CLOSE, Ui.OnAccent, 16.dp)
        }
    }
}
