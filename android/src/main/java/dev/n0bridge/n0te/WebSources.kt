package dev.n0bridge.n0te

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import uniffi.n0te_ffi.FfiCard
import uniffi.n0te_ffi.FfiCardInfo
import uniffi.n0te_ffi.FfiCardLayout
import uniffi.n0te_ffi.FfiSource
import uniffi.n0te_ffi.FfiTextBox

/**
 * From the web into the notebook, with its source (pkg2 Q; as n0te Laptop/Tablet's
 * web/fromweb.rs and webcards.rs; the rules in core `websource` / `linkcard`):
 *
 * - Link cards: a text box with a card (the site, the title, a line or two of the page's
 *   description, its picture) drawn as a card — under the ink, like a picture — a tap opens it.
 *   [WebCards] knows the cards read last, so [TextBoxes] gives them their card's size and
 *   leaves their plain link undrawn.
 * - The line under a picture or a quote from the web ("Titel · host · 15.12.2026"; a tap opens
 *   the page), with Einstellungen › Browser › "Quelle unter Eingefügtem zeigen".
 * - Fetching from the web for it, directly from the device (no n0te server): a picture at full
 *   size with the page's cookies, a page's HTML for a card, a card's picture.
 * - The notebook's "Quellen" ([QuellenDialog]).
 */
object WebCards {
    /** Text box id → its card as last read (cards are text boxes; ids are unique everywhere). */
    private val known = HashMap<String, FfiCard>()
    private val layouts = HashMap<String, FfiCardLayout>()

    /** The cards of a sheet as just read. */
    fun note(cards: List<FfiCard>) { for (c in cards) known[c.id] = c }

    /** The card text box [id] is, or null. */
    fun of(id: String): FfiCard? = known[id]

    fun isCard(id: String): Boolean = id in known

    /** Where a card's parts go at width [w] and size [size] (core `linkcard::layout`, kept per size). */
    fun layout(c: FfiCard, w: Float = c.w, size: Float = c.size): FfiCardLayout {
        if (w == c.w && size == c.size) return c.layout
        val key = "$w|$size|${c.info.picW}|${c.info.picH}|${c.info.blob.isNotEmpty()}"
        return layouts.getOrPut(key) { uniffi.n0te_ffi.linkCardLayout(w, size, if (c.info.blob.isEmpty()) 0u else c.info.picW, if (c.info.blob.isEmpty()) 0u else c.info.picH) }
    }

    /** A text box's height when it is a card (as it is now: moved or scaled), else null. */
    fun height(b: FfiTextBox): Float? = known[b.id]?.let { layout(it, b.w, b.size).h }

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.WHITE }
    private val shade = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x14000000 }
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; color = 0xFFCDD0D6.toInt() }
    private val tint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF5F5F7.toInt() }
    private val picPaint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private const val INK = 0xFF111114.toInt()
    private const val MUTED = 0xFF8A8A92.toInt()
    private val texts = object : android.util.LruCache<String, StaticLayout>(128) {}

    private fun text(s: String, size: Float, width: Float, lines: Int, bold: Boolean, color: Int): StaticLayout {
        val key = "$s|$size|$width|$lines|$bold|$color"
        texts.get(key)?.let { return it }
        val p = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply { this.color = color; textSize = size; typeface = if (bold) Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD) else Typeface.SANS_SERIF }
        val l = StaticLayout.Builder.obtain(s, 0, s.length, p, width.toInt().coerceAtLeast(10))
            .setAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setLineSpacing(0f, 1.12f)
            .setIncludePad(false)
            .setMaxLines(lines)
            .setEllipsize(TextUtils.TruncateAt.END)
            .build()
        texts.put(key, l)
        return l
    }

    /** The cards of a page (sheet coordinates), but those in [skip] (being moved). */
    fun draw(c: Canvas, cards: List<FfiCard>, skip: Set<String> = emptySet()) {
        for (k in cards) if (k.id !in skip) drawOne(c, k)
    }

    fun drawOne(c: Canvas, k: FfiCard) {
        val l = k.layout
        c.save()
        c.translate(k.x, k.y)
        if (k.angle != 0f) c.rotate(Math.toDegrees(k.angle.toDouble()).toFloat())
        val r = RectF(0f, 0f, l.w, l.h)
        val z = k.size / uniffi.n0te_ffi.linkCardSize()
        // A faint shadow, the white card, its picture (clipped to the card's round corners).
        c.drawRoundRect(RectF(r).apply { offset(0f, 1.2f * z) }, l.radius, l.radius, shade)
        c.drawRoundRect(r, l.radius, l.radius, fill)
        if (l.pic.size == 4) {
            val p = RectF(l.pic[0], l.pic[1], l.pic[2], l.pic[3])
            c.save()
            c.clipPath(Path().apply { addRoundRect(r, l.radius, l.radius, Path.Direction.CW) })
            c.clipRect(p)
            val bmp = Images.get(k.info.blob)
            if (bmp != null) c.drawBitmap(bmp, cover(bmp, p), p, picPaint) else c.drawRect(p, tint)
            c.restore()
        }
        val t = RectF(l.text[0], l.text[1], l.text[2], l.text[3])
        var y = t.top
        fun put(s: String, size: Float, lines: Int, bold: Boolean, color: Int) {
            if (s.isBlank()) return
            val tl = text(s, size, t.width(), lines, bold, color)
            c.save(); c.translate(t.left, y); tl.draw(c); c.restore()
            y += tl.height + 3f * z
        }
        put(k.info.site, l.siteSize, 1, false, MUTED)
        put(k.title, l.titleSize, l.titleLines.toInt(), true, INK)
        put(k.info.description, l.descSize, l.descLines.toInt(), false, MUTED)
        edge.strokeWidth = 0.8f * z
        c.drawRoundRect(r, l.radius, l.radius, edge)
        c.restore()
    }

    /** The part of [b] that fills [dst] cut to its shape (as CSS `object-fit: cover`). */
    private fun cover(b: Bitmap, dst: RectF): android.graphics.Rect {
        val k = maxOf(dst.width() / b.width, dst.height() / b.height)
        val w = (dst.width() / k).toInt().coerceIn(1, b.width)
        val h = (dst.height() / k).toInt().coerceIn(1, b.height)
        val x = (b.width - w) / 2
        val y = (b.height - h) / 2
        return android.graphics.Rect(x, y, x + w, y + h)
    }
}

/** The line under a picture or a quote from the web. */
object SourceLines {
    private const val MUTED = 0xFF8A8A92.toInt()
    private val paint = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply { color = MUTED; typeface = Typeface.SANS_SERIF }

    /** Where the line of [l] goes on its sheet (left, top, width) — under its picture or quote as it lies — or null. */
    fun place(l: uniffi.n0te_ffi.FfiSourceLine, images: List<uniffi.n0te_ffi.FfiImage>, texts: List<FfiTextBox>): RectF? {
        val b = if (l.image) {
            val im = images.firstOrNull { it.id == l.id } ?: return null
            if (im.angle == 0f) RectF(im.x, im.y, im.x + im.w, im.y + im.h) else {
                val q = uniffi.n0te_ffi.turnedCorners(im.x, im.y, im.w, im.h, im.angle, true)
                RectF(minOf(q[0], q[2], q[4], q[6]), minOf(q[1], q[3], q[5], q[7]), maxOf(q[0], q[2], q[4], q[6]), maxOf(q[1], q[3], q[5], q[7]))
            }
        } else {
            TextBoxes.bounds(texts.firstOrNull { it.id == l.id } ?: return null)
        }
        val size = SIZE
        val top = b.bottom + GAP
        return RectF(b.left, top, b.left + maxOf(b.width(), 160f), top + size * 1.4f)
    }

    /** The lines of a sheet (sheet coordinates), but those of things in [skip] (being moved). */
    fun draw(c: Canvas, st: SheetState, skip: Set<String> = emptySet()) {
        if (!Settings.webSources) return
        paint.textSize = SIZE
        for (l in st.sourceLines()) {
            if (l.id in skip) continue
            val r = place(l, st.images, st.texts) ?: continue
            val shown = TextUtils.ellipsize(l.line, paint, r.width(), TextUtils.TruncateAt.END).toString()
            c.drawText(shown, r.left, r.top + SIZE, paint)
        }
    }

    /** The page's address under sheet point (x, y) when a line is there (shown). */
    fun at(st: SheetState, x: Float, y: Float): String? {
        if (!Settings.webSources) return null
        return st.sourceLines().firstOrNull { l -> place(l, st.images, st.texts)?.let { RectF(it).apply { inset(-2f, -3f) }.contains(x, y) } == true }?.url
    }

    /** The line's letter size and its gap below the thing (page points; core `sheet::SOURCE_SIZE`). */
    const val SIZE = 7f
    const val GAP = 3f
}

/**
 * The web page's text selection menu: "Ins Notizbuch" (a quote with its source) beside the
 * WebView's own items. More items for selected text belong here too.
 */
object WebSelect {
    const val NOTES = 0x4e30

    fun wrap(inner: android.view.ActionMode.Callback, web: android.webkit.WebView, pane: WebPane): android.view.ActionMode.Callback = object : android.view.ActionMode.Callback2() {
        override fun onCreateActionMode(mode: android.view.ActionMode, menu: android.view.Menu): Boolean = inner.onCreateActionMode(mode, menu).also { add(menu) }
        override fun onPrepareActionMode(mode: android.view.ActionMode, menu: android.view.Menu): Boolean = inner.onPrepareActionMode(mode, menu).also { add(menu) }
        override fun onActionItemClicked(mode: android.view.ActionMode, item: android.view.MenuItem): Boolean {
            if (item.itemId != NOTES) return inner.onActionItemClicked(mode, item)
            // The menu goes only once the text is read: finishing it clears the page's selection.
            web.evaluateJavascript(SELECTION_JS) { json ->
                mode.finish()
                decode(json).takeIf { it.isNotBlank() }?.let { pane.onQuote(it) }
            }
            return true
        }
        override fun onDestroyActionMode(mode: android.view.ActionMode) = inner.onDestroyActionMode(mode)
        override fun onGetContentRect(mode: android.view.ActionMode, view: android.view.View, outRect: android.graphics.Rect) {
            if (inner is android.view.ActionMode.Callback2) inner.onGetContentRect(mode, view, outRect) else super.onGetContentRect(mode, view, outRect)
        }
    }

    private fun add(menu: android.view.Menu) {
        if (menu.findItem(NOTES) == null) menu.add(android.view.Menu.NONE, NOTES, 0, "Ins Notizbuch").setShowAsAction(android.view.MenuItem.SHOW_AS_ACTION_ALWAYS)
    }

    /** The page's selected text (at most 20 000 characters). */
    const val SELECTION_JS = "(function(){var s=window.getSelection();return s?s.toString().slice(0,20000):'';})()"

    /** What evaluateJavascript answered (a JSON string) as text ("" for anything else). Pure: JVM-tested. */
    fun decode(json: String?): String {
        val t = json?.trim() ?: return ""
        if (t.length < 2 || t[0] != '"' || t[t.length - 1] != '"') return ""
        val out = StringBuilder(t.length)
        var i = 1
        while (i < t.length - 1) {
            val c = t[i]
            if (c != '\\' || i + 1 >= t.length - 1) { out.append(c); i++; continue }
            when (val e = t[i + 1]) {
                'n' -> out.append('\n')
                't' -> out.append('\t')
                'r' -> out.append('\r')
                'b' -> out.append('\b')
                'f' -> out.append('\u000C')
                'u' -> if (i + 5 < t.length) { t.substring(i + 2, i + 6).toIntOrNull(16)?.let { out.append(it.toChar()) }; i += 4 }
                else -> out.append(e)
            }
            i += 2
        }
        return out.toString()
    }

    /** [s] as a JavaScript string literal (JSON). */
    fun quote(s: String): String {
        val out = StringBuilder(s.length + 2).append('"')
        for (c in s) when {
            c == '"' -> out.append("\\\"")
            c == '\\' -> out.append("\\\\")
            c < ' ' || c == '\u2028' || c == '\u2029' || c == '<' -> out.append(String.format("\\u%04x", c.code))
            else -> out.append(c)
        }
        return out.append('"').toString()
    }
}

/** What a drop onto a page is (pure: tested on the JVM). */
object WebDrop {
    sealed class What {
        data class Card(val url: String) : What()
        data class Quote(val text: String) : What()
        object Nothing : What()
    }

    /** Dropped text: a web address alone becomes a card, other text a quote, nothing else counts. */
    fun of(text: String?): What {
        val t = text?.trim().orEmpty()
        if (t.isEmpty()) return What.Nothing
        if (!t.any { it.isWhitespace() } && WebLinks.isWeb(t)) return What.Card(t)
        return What.Quote(t)
    }
}

/** The web for n0te's own fetches from a page (pictures, cards): web addresses only (also after redirects, at most 5), limited. */
object WebFetch {
    /** GETs [url] with the cookies [cookies] gives, the [referer], at most [max] bytes; its bytes and type. Errors in German. */
    fun get(url: String, accept: String, max: Long, timeoutMs: Int, cookies: (String) -> String? = { null }, referer: String? = null, userAgent: String? = null): Pair<ByteArray, String> {
        if (!WebLinks.isWeb(url)) throw IOException("Keine Webadresse: $url")
        var at = URL(url)
        var hops = 0
        var conn: HttpURLConnection
        while (true) {
            conn = (at.openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = timeoutMs
                readTimeout = timeoutMs
                setRequestProperty("Accept", accept)
                if (!userAgent.isNullOrBlank()) setRequestProperty("User-Agent", userAgent)
                cookies(at.toString())?.takeIf { it.isNotBlank() }?.let { setRequestProperty("Cookie", it) }
                if (referer != null && WebLinks.isWeb(referer)) setRequestProperty("Referer", referer)
            }
            val code = conn.responseCode
            if (code !in 300..399) break
            val next = conn.getHeaderField("Location")?.let { runCatching { URL(at, it) }.getOrNull() }
            conn.disconnect()
            if (next == null || !WebLinks.isWeb(next.toString()) || ++hops > 5) throw IOException("Umleitung ins Nirgendwo")
            at = next
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) throw IOException("Der Server sagt $code")
            if (conn.contentLengthLong > max) throw IOException("Zu groß")
            val out = java.io.ByteArrayOutputStream()
            conn.inputStream.use { input ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    if (out.size() + n > max) throw IOException("Zu groß")
                    out.write(buf, 0, n)
                }
            }
            return out.toByteArray() to (conn.contentType ?: "").lowercase()
        } finally {
            conn.disconnect()
        }
    }

    /** The bytes of a `data:` address (base64 or plain), or null. */
    fun dataBytes(src: String): ByteArray? {
        if (!src.startsWith("data:")) return null
        val comma = src.indexOf(',').takeIf { it > 0 } ?: return null
        val head = src.substring(5, comma)
        val body = src.substring(comma + 1)
        if (body.length > 40_000_000) return null
        return runCatching { if (head.endsWith(";base64")) android.util.Base64.decode(body, android.util.Base64.DEFAULT) else java.net.URLDecoder.decode(body, "UTF-8").toByteArray() }.getOrNull()
    }

    /** A picture at most this big to download (bytes). */
    const val PICTURE_MAX = 30L * 1024 * 1024

    /** Runs [work] on a thread of its own (the web can take seconds: not on the disk's thread), [done] on the main thread. */
    fun <T> offMain(work: () -> T, done: (Result<T>) -> Unit) {
        Thread({ val r = runCatching(work); N0te.main.post { done(r) } }, "n0te-web-fetch").start()
    }

    /** The page's cookies for an address (the WebView's, so logged-in pictures come too). */
    fun cookies(url: String): String? = runCatching { android.webkit.CookieManager.getInstance().getCookie(url) }.getOrNull()

    /**
     * A card for [url] (on a thread of its own): its words from [dom] (the open page's answer to
     * `linkCardJs`, when the link is the page shown) or its HTML fetched directly, its picture
     * fetched, made small and stored. Just the address when the page can't be read.
     */
    fun card(url: String, dom: String?, referer: String?): FfiCardInfo? {
        val meta = dom?.let { uniffi.n0te_ffi.linkCardFromDom(it, url) }
            ?: runCatching {
                val (body, type) = get(url, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5", uniffi.n0te_ffi.linkCardHtmlMax().toLong(), 8000)
                if (type.isNotEmpty() && !type.contains("html")) null else uniffi.n0te_ffi.linkCardParseHtml(String(body, Charsets.UTF_8), url)
            }.getOrNull()
            ?: uniffi.n0te_ffi.linkCardBare(url)
            ?: return null
        val pic = meta.image.takeIf { it.isNotEmpty() }?.let { img ->
            runCatching {
                val (bytes, _) = get(img, "image/*", uniffi.n0te_ffi.linkCardPictureBytes().toLong(), 8000, { u -> cookies(u) }, referer ?: meta.url)
                Images.prepare(bytes, uniffi.n0te_ffi.linkCardPictureSide().toInt())?.let { (jpeg, w, h) -> Triple(N0te.library.putBlob(jpeg), w, h) }
            }.getOrNull()
        }
        return uniffi.n0te_ffi.linkCardInfo(meta, pic?.first ?: "", (pic?.second ?: 0).toUInt(), (pic?.third ?: 0).toUInt())
    }

    /**
     * The picture at [src] as n0te stores it (on a thread of its own): downloaded with the page's
     * cookies, read from a `data:` address; null when it can't be had this way (then the page draws it).
     */
    fun picture(src: String, referer: String?, userAgent: String?): Triple<ByteArray, Int, Int>? {
        val bytes = dataBytes(src) ?: if (WebLinks.isWeb(src)) runCatching { get(src, "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8", PICTURE_MAX, 30_000, { u -> cookies(u) }, referer, userAgent).first }.getOrNull() else null
        return bytes?.let { Images.prepare(it) }
    }

    /** Draws the picture at page point (x, y) (CSS px) into a canvas of the page: a PNG `data:` address, "" when it can't. */
    fun drawScript(x: Float, y: Float, src: String): String {
        val q = WebSelect.quote(src)
        return "(function(x,y,src){var d=document,n=d.elementFromPoint(x,y),img=null;" +
            "while(n&&n.nodeType===1&&!img){if(n.tagName==='IMG'){img=n;}else if(n.tagName==='PICTURE'){img=n.querySelector('img');}n=n.parentElement;}" +
            "if(!img){var a=d.images;for(var i=0;i<a.length;i++){if((a[i].currentSrc||a[i].src)===src){img=a[i];break;}}}" +
            "if(!img||!img.complete||!img.naturalWidth){return '';}var iw=img.naturalWidth,ih=img.naturalHeight,s=Math.min(1,3200/Math.max(iw,ih)),c=d.createElement('canvas');" +
            "c.width=Math.max(1,Math.round(iw*s));c.height=Math.max(1,Math.round(ih*s));try{c.getContext('2d').drawImage(img,0,0,c.width,c.height);return c.toDataURL('image/png');}catch(e){return '';}})($x,$y,$q)"
    }
}

/**
 * "Quellen" (in "Exportieren & teilen"): every source of the notebook, newest first — title,
 * address (a tap opens it), when, on which pages — with "Kopieren" and "Als Seite einfügen".
 */
@Composable
fun QuellenDialog(list: List<uniffi.n0te_ffi.FfiCited>, onOpen: (String) -> Unit, onCopy: () -> Unit, onPage: () -> Unit, onClose: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(600.dp).panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading("Quellen", 22.sp, Modifier.weight(1f))
                    Btn("Schließen", BtnKind.QUIET) { onClose() }
                }
                if (list.isEmpty()) {
                    Text("Noch keine Quellen: Bilder, Zitate, Links und Seiten aus dem Browser bringen ihre mit.", color = Ui.Muted, fontSize = 13.sp)
                    return@Column
                }
                Text(if (list.size == 1) "1 Quelle in diesem Notizbuch" else "${list.size} Quellen in diesem Notizbuch", color = Ui.Muted, fontSize = 13.sp)
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
                    items(list) { c ->
                        val s = c.source
                        val title = s.title.ifBlank { WebLinks.shown(s.url) }
                        val sub = listOf(if (c.date.isNotEmpty()) "abgerufen am ${c.date}" else "", c.pagesText).filter { it.isNotEmpty() }.joinToString(" · ")
                        Row(Modifier.fillMaxWidth().clickable { onOpen(s.url) }.padding(horizontal = 8.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            GlyphIcon(Glyph.GLOBE, Ui.Muted, 18.dp)
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(title, color = Ui.Chalk, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(s.url.substringAfter("://").removePrefix("www."), color = Ui.Red, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (sub.isNotEmpty()) Text(sub, color = Ui.Muted, fontSize = 12.sp)
                            }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                    Btn("Kopieren") { onCopy() }
                    Btn("Als Seite einfügen", BtnKind.PRIMARY) { onPage() }
                }
            }
        }
    }
}
