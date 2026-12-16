@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Rect
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import java.net.HttpURLConnection
import java.net.URL
import java.util.Locale
import uniffi.n0te_ffi.FfiFound
import uniffi.n0te_ffi.FfiPaper
import uniffi.n0te_ffi.FfiReaderLook
import uniffi.n0te_ffi.FfiSelection
import uniffi.n0te_ffi.FfiSentence

/*
 * pkg2 R: reading in the web pane — "Leseansicht" (Mozilla Readability through the core: the
 * article on n0te's own clean page), "Vorlesen" (Android's TextToSpeech, on the tablet; the
 * sentence marked in the page), "Nachschlagen" (Wikipedia and Wiktionary, asked directly from
 * the tablet only when tapped) and "Übersetzen" (ML Kit on the tablet, language packs from Google
 * once; the text never leaves the tablet). The scripts, the reader page, the sentences, the
 * answers' reading and the language lists are the core's (FFI), the same as n0te Laptop's.
 */

/** A tab's page as it said after it loaded: an article (the book is offered), n0te's reader page, its language. */
class TabReading {
    var readable by mutableStateOf(false)
    var reader by mutableStateOf(false)
    var lang by mutableStateOf("")
    /** The article's address (where its reader page came from). */
    var article = ""
    /** Where the page was in the history and scrolled when its reader page came; it goes back there. */
    var indexBefore = -1
    var scroll = 0
    var restore = false
}

/**
 * The items n0te adds to a web page's text selection menu (holding a word or dragging over text
 * shows it): pkg2 R's Nachschlagen, Übersetzen, Vorlesen; others add theirs to [items].
 */
object WebSelectionMenu {
    const val LOOKUP = 0x6E3001
    const val TRANSLATE = 0x6E3002
    const val SAY = 0x6E3003

    data class Item(val id: Int, val title: String)

    val items = mutableListOf(Item(LOOKUP, "Nachschlagen"), Item(TRANSLATE, "Übersetzen"), Item(SAY, "Vorlesen"))

    fun isOurs(id: Int) = items.any { it.id == id }

    /** An item of ours named like one of the system's (Google Translate's "Übersetzen") says it's n0te's. */
    fun titled(title: String, others: List<String>): String = if (others.any { it.equals(title, ignoreCase = true) }) "n0te: $title" else title

    private fun distinct(menu: Menu) {
        val others = (0 until menu.size()).map { menu.getItem(it) }.filter { !isOurs(it.itemId) }.map { it.title?.toString().orEmpty() }
        items.forEach { i -> menu.findItem(i.id)?.title = titled(i.title, others) }
    }

    /** The page's own selection menu with ours in it; [onItem] gets our item's id (and the menu to close when done). */
    fun wrap(cb: ActionMode.Callback, onItem: (Int, ActionMode) -> Unit): ActionMode.Callback = object : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
            val ok = cb.onCreateActionMode(mode, menu)
            items.forEachIndexed { i, it -> if (menu.findItem(it.id) == null) menu.add(Menu.NONE, it.id, 60 + i, it.title) }
            distinct(menu)
            return ok
        }
        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            val r = cb.onPrepareActionMode(mode, menu)
            distinct(menu)
            return r
        }
        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            if (isOurs(item.itemId)) { onItem(item.itemId, mode); return true }
            return cb.onActionItemClicked(mode, item)
        }
        override fun onDestroyActionMode(mode: ActionMode) = cb.onDestroyActionMode(mode)
        override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
            if (cb is ActionMode.Callback2) cb.onGetContentRect(mode, view, outRect) else super.onGetContentRect(mode, view, outRect)
        }
    }
}

/** The tablet's own HTTPS for lookups: short timeouts, at most 2 MB, nothing but the address asked. */
object LookupFetcher : uniffi.n0te_ffi.WebFetcher {
    /** Says who asks (Wikimedia asks apps to name themselves): set with the app's version. */
    @Volatile var agent = "n0te (+https://github.com/DiscoveryFox/n0te)"

    override fun get(url: String): String? = bytes(url, 2 * 1024 * 1024)?.toString(Charsets.UTF_8)

    fun bytes(url: String, max: Int): ByteArray? = runCatching {
        if (!url.startsWith("https://")) return null
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = 5000
        c.readTimeout = 8000
        c.instanceFollowRedirects = true
        c.setRequestProperty("User-Agent", agent)
        try {
            if (c.responseCode !in 200..299) return null
            c.inputStream.use { s ->
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(16 * 1024)
                while (true) {
                    val n = s.read(buf)
                    if (n < 0) break
                    out.write(buf, 0, n)
                    if (out.size() > max) return null
                }
                out.toByteArray()
            }
        } finally { c.disconnect() }
    }.getOrNull()

    /** A small picture (Wikipedia's), decoded at most 256 px. */
    fun picture(url: String): Bitmap? {
        val b = bytes(url, 2 * 1024 * 1024) ?: return null
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(b, 0, b.size, o)
        if (o.outWidth <= 0 || o.outHeight <= 0 || o.outWidth > 8192 || o.outHeight > 8192) return null
        var s = 1
        while (o.outWidth / (s * 2) >= 256 && o.outHeight / (s * 2) >= 256) s *= 2
        return BitmapFactory.decodeByteArray(b, 0, b.size, BitmapFactory.Options().apply { inSampleSize = s })
    }
}

/** Pure helpers (tested on the JVM). */
object Reading {
    /** The selection's box in the page view's px, from its CSS px in a view [viewW] wide. */
    fun inView(x: Float, y: Float, w: Float, h: Float, viewW: Float, webW: Int): FloatArray {
        val k = if (viewW > 0f && webW > 0) webW / viewW else 1f
        return floatArrayOf(x * k, y * k, w * k, h * k)
    }

    /** Where a card [cardH] px high goes by a selection at [top]..[bottom] in a view [viewH] high: below if it fits (or has more room), else above. */
    fun cardTop(top: Float, bottom: Float, cardH: Float, viewH: Float, gap: Float): Float {
        val below = viewH - bottom - gap
        val above = top - gap
        val y = if (below >= cardH || below >= above) bottom + gap else top - gap - cardH
        return y.coerceIn(gap, (viewH - minOf(cardH, viewH * 0.6f)).coerceAtLeast(gap))
    }

    /** "Englisch → Deutsch". */
    fun pair(from: String, to: String) = "${uniffi.n0te_ffi.webLangName(from)} → ${uniffi.n0te_ffi.webLangName(to)}"

    /** The ML Kit language packs a translation needs that aren't there yet (English is always there). */
    fun missingPacks(from: String, to: String, downloaded: Set<String>): List<String> = listOf(from, to).distinct().filter { it != "en" && it !in downloaded }
}

/** Reading aloud: the sentences, where it is, how. */
class Speaking(val tab: WebTab, val sentences: List<FfiSentence>, val selection: Boolean, val lang: String) {
    var at by mutableIntStateOf(0)
    var playing by mutableStateOf(true)
    var rate by mutableStateOf(uniffi.n0te_ffi.webSaySpeeds().minByOrNull { kotlin.math.abs(it - Settings.webSaySpeed) } ?: 1f)
    var voice by mutableStateOf(Settings.webSayVoice)
    /** Counts what was said (an answer for an older one is let go). */
    var gen = 0
}

/** The lookup's card: what was asked, where it was, what was found (null: asking). */
data class LookupCard(val query: String, val sel: FfiSelection, val found: FfiFound? = null, val thumb: Bitmap? = null, val translation: String? = null, val translating: Boolean = false)

/** A page being translated (or translated): from, to, how many pieces done, all done. */
class Translating(val tab: WebTab, val from: String, val to: String) {
    var done by mutableIntStateOf(0)
    var finished by mutableStateOf(false)
    @Volatile var stop = false
}

/** Language packs to download before translating: which, then what. */
data class PackAsk(val from: String, val to: String, val missing: List<String>, val then: () -> Unit)

/** The pane's reading: reader view, reading aloud, lookup's card, translating. */
class WebReading(private val context: Context, private val pane: WebPane) {
    var flash: (String) -> Unit = {}
    /** The reader page is being made. */
    var making by mutableStateOf(false)
    /** "Aa" is open. */
    var lookOpen by mutableStateOf(false)
    var look by mutableStateOf<FfiReaderLook>(uniffi.n0te_ffi.webReaderLook(Settings.webReaderLook))
        private set
    var speaking by mutableStateOf<Speaking?>(null)
        private set
    var voicesOpen by mutableStateOf(false)
    var card by mutableStateOf<LookupCard?>(null)
    var translating by mutableStateOf<Translating?>(null)
        private set
    var packAsk by mutableStateOf<PackAsk?>(null)

    init { LookupFetcher.agent = "n0te/${Updater.current(context)} (+https://github.com/DiscoveryFox/n0te)" }

    private val headFont: ByteArray? by lazy { runCatching { context.resources.openRawResource(R.font.space_grotesk_medium).use { it.readBytes() } }.getOrNull() }

    // --- Leseansicht ------------------------------------------------------------------------------

    /** A tab's page loaded: does it have an article (the book), is it the reader page, its language. */
    fun loaded(t: WebTab) {
        t.web.evaluateJavascript(uniffi.n0te_ffi.webReaderCheckScript()) { a ->
            val c = uniffi.n0te_ffi.webReaderCheck(a ?: "")
            t.read.readable = c?.readable == true
            t.read.reader = c?.reader == true
            if (c != null && (c.lang.isNotEmpty() || !c.reader)) t.read.lang = c.lang
            // Back from the reader page: where the page was scrolled (loaded again, it forgot).
            if (t.read.restore && c?.reader == false) { t.read.restore = false; val y = t.read.scroll; if (y > 0) t.web.postDelayed({ t.web.scrollTo(0, y) }, 150) }
        }
    }

    /** A tab's page starts to go: what was offered for it goes; reading it aloud stops. */
    fun started(t: WebTab) {
        t.read.readable = false
        if (speaking?.tab === t) hush()
        if (translating?.tab === t) translating = null
        if (t === pane.current) card = null
    }

    /** The book: the reader page for the tab shown, or back to the page as it was. */
    fun toggle() {
        val t = pane.current
        lookOpen = false
        if (t.read.reader) {
            // With back where the reader page has its own history entry, else the page again.
            t.read.restore = true
            val now = runCatching { t.web.copyBackForwardList().currentIndex }.getOrDefault(-1)
            if (t.read.indexBefore >= 0 && now > t.read.indexBefore && t.web.canGoBack()) t.web.goBack()
            else if (t.read.article.isNotEmpty()) t.web.loadUrl(t.read.article)
            return
        }
        if (!t.read.readable || making) return
        reloadLook()
        making = true
        t.read.indexBefore = runCatching { t.web.copyBackForwardList().currentIndex }.getOrDefault(-1)
        t.read.scroll = t.web.scrollY
        t.web.evaluateJavascript(uniffi.n0te_ffi.webReaderExtractScript()) { a ->
            val answer = a ?: ""
            N0te.background({ uniffi.n0te_ffi.webReaderPage(answer, look.key, paper(), false, headFont) }) { r ->
                making = false
                val p = r.getOrNull()
                if (p == null) { flash("Auf dieser Seite findet die Leseansicht keinen Artikel"); return@background }
                val base = p.url.ifEmpty { t.url }
                t.read.article = base
                t.web.loadDataWithBaseURL(base, p.html, "text/html", "utf-8", base)
            }
        }
    }

    /** The design's colours for the reader page's "Wie das Design". */
    private fun paper(): FfiPaper {
        val th = Ui.theme
        fun rgb(c: Long) = (c and 0xFFFFFF).toUInt()
        return FfiPaper(th.dark, rgb(th.bg), rgb(th.fg), rgb(th.muted), rgb(th.accent), rgb(th.border), rgb(th.paper))
    }

    /** "Aa": [change] ("bigger", "smaller", a font, width or colours name), kept; the reader page follows in place. */
    fun changeLook(change: String) {
        look = uniffi.n0te_ffi.webReaderLookWith(look.key, change)
        Settings.set("web_reader_look", look.key)
        pane.current.web.evaluateJavascript(uniffi.n0te_ffi.webReaderLookScript(look.key), null)
    }

    /** The settings changed the look. */
    fun reloadLook() { look = uniffi.n0te_ffi.webReaderLook(Settings.webReaderLook) }

    // --- Vorlesen ---------------------------------------------------------------------------------

    private var tts: TextToSpeech? = null
    private var ttsReady = false
    private var ttsWaiting: (() -> Unit)? = null

    private fun withVoice(then: () -> Unit) {
        if (tts != null) { if (ttsReady) then() else ttsWaiting = then; return }
        ttsWaiting = then
        tts = TextToSpeech(context.applicationContext) { status ->
            N0te.main.post {
                ttsReady = status == TextToSpeech.SUCCESS
                if (!ttsReady) { flash("Dieses Tablet hat keine Sprachausgabe"); tts = null; ttsWaiting = null; return@post }
                tts?.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                    override fun onStart(id: String?) {}
                    override fun onDone(id: String?) { N0te.main.post { said(id) } }
                    @Deprecated("Deprecated in Java")
                    override fun onError(id: String?) { N0te.main.post { said(id) } }
                })
                ttsWaiting?.invoke()
                ttsWaiting = null
            }
        }
    }

    /** "Vorlesen": the reader page's article (else the page's main part), or what is selected. */
    fun say(selection: Boolean, mode: ActionMode? = null) {
        val t = pane.current
        hush()
        t.web.evaluateJavascript(uniffi.n0te_ffi.webSayBlocksScript(selection)) { a ->
            mode?.finish()
            val plan = uniffi.n0te_ffi.webSayPlan(a ?: "")
            if (plan.isEmpty()) { flash("Hier ist nichts zum Vorlesen"); return@evaluateJavascript }
            val text = plan.take(20).joinToString(" ") { it.text }
            val lang = uniffi.n0te_ffi.webSayLang(t.read.lang, text, "de")
            val s = Speaking(t, plan, selection, lang)
            speaking = s
            withVoice { if (speaking === s) sayNow(s) }
        }
    }

    private fun sayNow(s: Speaking) {
        val e = tts ?: return
        val sentence = s.sentences.getOrNull(s.at) ?: return
        s.tab.web.evaluateJavascript(uniffi.n0te_ffi.webSayMarkScript(sentence, s.selection), null)
        val r = e.setLanguage(Locale.forLanguageTag(s.lang))
        if (r == TextToSpeech.LANG_MISSING_DATA || r == TextToSpeech.LANG_NOT_SUPPORTED) {
            if (s.at == 0) flash("Keine Stimme für ${uniffi.n0te_ffi.webLangName(s.lang)}: es liest die Stimme des Tablets")
        }
        voicesOf(s.lang).firstOrNull { it.name == s.voice }?.let { runCatching { e.voice = it } }
        e.setSpeechRate(s.rate)
        s.gen++
        e.speak(sentence.text, TextToSpeech.QUEUE_FLUSH, null, "n0te-${s.gen}")
    }

    /** The tablet's voices for [lang] (on the tablet first). */
    fun voicesOf(lang: String): List<android.speech.tts.Voice> =
        runCatching { tts?.voices.orEmpty().filter { it.locale.language == lang }.sortedBy { it.isNetworkConnectionRequired } }.getOrDefault(emptyList())

    private fun said(id: String?) {
        val s = speaking ?: return
        if (id != "n0te-${s.gen}" || !s.playing) return
        if (s.at + 1 < s.sentences.size) { s.at++; sayNow(s) }
        else {
            s.playing = false
            s.at = s.sentences.size
            s.tab.web.evaluateJavascript(uniffi.n0te_ffi.webSayMarkScript(null, false), null)
        }
    }

    fun play() {
        val s = speaking ?: return
        if (s.at >= s.sentences.size) s.at = 0
        s.playing = true
        withVoice { sayNow(s) }
    }

    fun pause() {
        val s = speaking ?: return
        s.playing = false
        s.gen++
        tts?.stop()
    }

    fun step(forward: Boolean) {
        val s = speaking ?: return
        s.at = if (forward) minOf(s.at + 1, s.sentences.size - 1) else maxOf(s.at - 1, 0)
        if (s.playing) sayNow(s) else s.tab.web.evaluateJavascript(uniffi.n0te_ffi.webSayMarkScript(s.sentences.getOrNull(s.at), s.selection), null)
    }

    fun nextSpeed() {
        val s = speaking ?: return
        s.rate = uniffi.n0te_ffi.webSayNextSpeed(s.rate)
        Settings.set("web_say_speed", s.rate)
        if (s.playing) sayNow(s)
    }

    fun pickVoice(name: String) {
        val s = speaking ?: return
        voicesOpen = false
        s.voice = name
        Settings.set("web_say_voice", name)
        if (s.playing) sayNow(s)
    }

    /** Reading aloud ends: the voice stops, the mark goes. */
    fun hush() {
        val s = speaking ?: return
        speaking = null
        voicesOpen = false
        tts?.stop()
        s.tab.web.evaluateJavascript(uniffi.n0te_ffi.webSayClearScript(), null)
    }

    /** Another tab shows: reading aloud stops, the card goes. */
    fun tabChanged() {
        hush()
        card = null
        lookOpen = false
    }

    // --- the selection's menu ---------------------------------------------------------------------

    /** One of our items in the page's selection menu. */
    fun selectionItem(t: WebTab, id: Int, mode: ActionMode) {
        if (id == WebSelectionMenu.SAY) { say(true, mode); return }
        t.web.evaluateJavascript(uniffi.n0te_ffi.webSelectionScript()) { a ->
            val sel = uniffi.n0te_ffi.webSelection(a ?: "")
            mode.finish()
            if (sel == null) return@evaluateJavascript
            when (id) {
                WebSelectionMenu.LOOKUP -> lookup(t, sel)
                WebSelectionMenu.TRANSLATE -> translateSelection(t, sel)
            }
        }
    }

    // --- Nachschlagen -----------------------------------------------------------------------------

    fun lookup(t: WebTab, sel: FfiSelection) {
        val q = uniffi.n0te_ffi.webLookupQuery(sel.text) ?: return flash("Nichts zum Nachschlagen")
        if (!Settings.webLookup) return flash("Nachschlagen ist in Einstellungen › Browser aus")
        val lang = sel.lang.ifEmpty { t.read.lang }
        card = LookupCard(q, sel)
        Thread({
            val f = runCatching { uniffi.n0te_ffi.webLookup(q, lang, LookupFetcher) }.getOrElse { FfiFound(q, "", emptyList(), null) }
            val thumb = f.summary?.thumb?.takeIf { it.isNotEmpty() }?.let { LookupFetcher.picture(it) }
            N0te.main.post { card?.takeIf { it.query == q && it.found == null }?.let { card = it.copy(found = f, thumb = thumb) } }
        }, "n0te-lookup").start()
    }

    // --- Übersetzen -------------------------------------------------------------------------------

    private val target get() = Settings.webTranslateTo

    /** The packs downloaded on the tablet (language codes), asked of ML Kit (blocking: not on the main thread). */
    fun downloadedPacks(): Set<String> = runCatching {
        com.google.android.gms.tasks.Tasks.await(com.google.mlkit.common.model.RemoteModelManager.getInstance().getDownloadedModels(com.google.mlkit.nl.translate.TranslateRemoteModel::class.java)).map { it.language }.toSet()
    }.getOrDefault(emptySet())

    /** Before translating [from] → [to]: the packs it needs are there, or asked about (with their size) and downloaded; then [then]. */
    private fun withPacks(from: String, to: String, then: () -> Unit) {
        Thread({
            val missing = Reading.missingPacks(from, to, downloadedPacks())
            N0te.main.post { if (missing.isEmpty()) then() else packAsk = PackAsk(from, to, missing, then) }
        }, "n0te-packs").start()
    }

    /** "Laden" in the question: the packs come (Wi-Fi or not), then the translation. */
    fun downloadPacks(a: PackAsk) {
        packAsk = null
        flash("Sprachpakete laden …")
        Thread({
            val ok = runCatching { com.google.android.gms.tasks.Tasks.await(translator(a.from, a.to).downloadModelIfNeeded()) }.isSuccess
            N0te.main.post { if (ok) a.then() else flash("Sprachpakete nicht geladen (keine Verbindung?)") }
        }, "n0te-packs").start()
    }

    private fun translator(from: String, to: String) = com.google.mlkit.nl.translate.Translation.getClient(
        com.google.mlkit.nl.translate.TranslatorOptions.Builder().setSourceLanguage(from).setTargetLanguage(to).build())

    fun translateSelection(t: WebTab, sel: FfiSelection) {
        val from = uniffi.n0te_ffi.webTranslateSource(sel.lang.ifEmpty { t.read.lang }, sel.text) ?: return flash("Die Sprache dieses Textes kennt n0te nicht")
        val to = target
        if (from == to) return flash("Das ist schon ${uniffi.n0te_ffi.webLangName(to)}")
        card = LookupCard(sel.text.take(200), sel, translating = true)
        withPacks(from, to) {
            Thread({
                val tr = translator(from, to)
                val out = runCatching { com.google.android.gms.tasks.Tasks.await(tr.translate(sel.text)) }.getOrNull()
                tr.close()
                N0te.main.post { card?.takeIf { it.translating }?.let { card = it.copy(translating = false, translation = out ?: "") } }
            }, "n0te-translate").start()
        }
    }

    /** "Seite übersetzen": the tab shown's text, piece by piece, in place ("Original" puts it back). */
    fun translatePage() {
        val t = pane.current
        t.web.evaluateJavascript("(function(){var b=document.body;return b?String(b.innerText||'').slice(0,4000):'';})()") { a ->
            val sample = runCatching { org.json.JSONTokener(a ?: "\"\"").nextValue() as? String }.getOrNull() ?: ""
            val from = uniffi.n0te_ffi.webTranslateSource(t.read.lang, sample) ?: return@evaluateJavascript flash("Die Sprache dieser Seite kennt n0te nicht")
            val to = target
            if (from == to) return@evaluateJavascript flash("Die Seite ist schon ${uniffi.n0te_ffi.webLangName(to)}")
            withPacks(from, to) { runPage(t, from, to) }
        }
    }

    private fun runPage(t: WebTab, from: String, to: String) {
        translating?.stop = true
        val job = Translating(t, from, to)
        translating = job
        val tr = translator(from, to)
        fun batch(next: UInt) {
            if (job.stop) { tr.close(); return }
            t.web.evaluateJavascript(uniffi.n0te_ffi.webTranslateTakeScript(next)) { a ->
                val pieces = uniffi.n0te_ffi.webTranslatePieces(a ?: "")
                if (pieces.isEmpty() || job.stop) { job.finished = true; tr.close(); return@evaluateJavascript }
                Thread({
                    val out = pieces.mapNotNull { p -> if (job.stop) null else runCatching { uniffi.n0te_ffi.FfiPiece(p.index, com.google.android.gms.tasks.Tasks.await(tr.translate(p.text))) }.getOrNull() }
                    N0te.main.post {
                        if (job.stop) return@post
                        t.web.evaluateJavascript(uniffi.n0te_ffi.webTranslatePutScript(out), null)
                        job.done += pieces.size
                        batch(pieces.last().index + 1u)
                    }
                }, "n0te-translate").start()
            }
        }
        batch(0u)
    }

    /** "Original": the page's own text back. */
    fun original() {
        val j = translating ?: return
        j.stop = true
        translating = null
        j.tab.web.evaluateJavascript(uniffi.n0te_ffi.webTranslateUndoScript(), null)
    }

    fun destroy() {
        translating?.stop = true
        tts?.stop()
        tts?.shutdown()
        tts = null
    }
}

// --- how it looks -----------------------------------------------------------------------------------

/** The book (and "Aa" on the reader page) at the address' end, before ★; nothing without an article. */
@Composable
fun ReaderButtons(w: WebPane) {
    val t = w.current
    val r = w.reading
    if (!t.read.readable && !t.read.reader) return
    if (t.read.reader) Box {
        Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Aussehen der Leseansicht") { r.lookOpen = !r.lookOpen }, contentAlignment = Alignment.Center) {
            Text("Aa", color = if (r.lookOpen) Ui.Red else Ui.Muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
        }
        if (r.lookOpen) Popup(alignment = Alignment.TopEnd, offset = IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 40.dp.roundToPx() }),
            onDismissRequest = { r.lookOpen = false }, properties = PopupProperties(focusable = true)) {
            N0teType { LookMenu(r) }
        }
    }
    Box(Modifier.size(30.dp).clip(CircleShape).clickable(enabled = !r.making, onClickLabel = if (t.read.reader) "Leseansicht beenden" else "Leseansicht") { r.toggle() }, contentAlignment = Alignment.Center) {
        GlyphIcon(Glyph.BOOK, if (t.read.reader) Ui.Red else Ui.Muted, 17.dp)
    }
}

/** "Aa": size, font, line width, colours. */
@Composable
private fun LookMenu(r: WebReading) {
    val l = r.look
    Column(Modifier.width(320.dp).panel().padding(vertical = 8.dp)) {
        @Composable
        fun Section(t: String) = Text(Voice.cased(t), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 4.dp))
        Section("Leseansicht")
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Größe", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
            Box(Modifier.size(44.dp, 34.dp).clip(RoundedCornerShape(10.dp)).clickable(enabled = l.size > 0u, onClickLabel = "Kleiner") { r.changeLook("smaller") }, contentAlignment = Alignment.Center) { Text("A−", color = Ui.Chalk, fontSize = 15.sp) }
            Text("${l.px} px", color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 6.dp))
            Box(Modifier.size(44.dp, 34.dp).clip(RoundedCornerShape(10.dp)).clickable(enabled = l.size + 1u < l.steps, onClickLabel = "Größer") { r.changeLook("bigger") }, contentAlignment = Alignment.Center) { Text("A+", color = Ui.Chalk, fontSize = 17.sp) }
        }
        @Composable
        fun Choices(items: List<Pair<String, String>>, now: String) =
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items.forEach { (k, label) -> Choice(label, now == k) { r.changeLook(k) } }
            }
        Section("Schrift")
        Choices(ReaderLabels.fonts, l.font)
        Section("Zeilenbreite")
        Choices(ReaderLabels.widths, l.width)
        Section("Farben")
        Choices(ReaderLabels.themes, l.theme)
    }
}

/** The reader page's choices as the menus and settings name them. */
object ReaderLabels {
    val fonts = listOf("serif" to "Mit Serifen", "sans" to "Ohne Serifen")
    val widths = listOf("narrow" to "Schmal", "normal" to "Normal", "wide" to "Breit")
    val themes = listOf("auto" to "Wie das Design", "light" to "Hell", "sepia" to "Sepia", "dark" to "Dunkel")
}

/**
 * Over the page: reading aloud's strip (bottom), the lookup's card by the selection, a page's
 * translation chip, the language packs' question. [r] is the pane's place (window px).
 */
@Composable
fun BoxScope.ReadingLayer(w: WebPane, r: Area, marking: Boolean, insertNote: (String) -> Unit, openTab: (String) -> Unit) {
    val rd = w.reading
    val density = androidx.compose.ui.platform.LocalDensity.current
    rd.speaking?.let { s -> SayStrip(rd, s, Modifier.align(Alignment.BottomCenter).padding(bottom = if (marking) 76.dp else 20.dp).widthIn(max = 480.dp)) }
    rd.translating?.let { j ->
        Row(Modifier.align(Alignment.BottomCenter).padding(bottom = if (rd.speaking != null || marking) 132.dp else 20.dp).bar(20f).padding(start = 14.dp, end = 4.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.TRANSLATE, Ui.Chalk, 18.dp)
            Text(if (j.finished) "Übersetzt: ${Reading.pair(j.from, j.to)}" else "Übersetze ${Reading.pair(j.from, j.to)} … ${j.done}", color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 10.dp))
            Text(Voice.cased("Original"), color = Ui.Red, fontSize = 13.sp, fontFamily = Voice.labelFont, modifier = Modifier.clip(RoundedCornerShape(12.dp)).clickable { rd.original() }.padding(horizontal = 10.dp, vertical = 9.dp))
        }
    }
    rd.card?.let { c ->
        val at = IntArray(2).also { w.web.getLocationInWindow(it) }
        val box = Reading.inView(c.sel.x, c.sel.y, c.sel.w, c.sel.h, c.sel.viewW, w.web.width)
        val cardW = with(density) { 380.dp.toPx() }
        val cardH = with(density) { 300.dp.toPx() }
        val x = (at[0] - r.left + box[0] + box[2] / 2f - cardW / 2f).coerceIn(with(density) { 12.dp.toPx() }, (r.width() - cardW - with(density) { 12.dp.toPx() }).coerceAtLeast(0f))
        val y = at[1] - r.top + Reading.cardTop(box[1], box[1] + box[3], cardH, w.web.height.toFloat(), with(density) { 10.dp.toPx() })
        Popup(alignment = Alignment.TopStart, offset = IntOffset(x.toInt(), y.toInt()), onDismissRequest = { rd.card = null }, properties = PopupProperties(focusable = true)) {
            N0teType { LookupCardView(c, { rd.card = null }, { u -> rd.card = null; openTab(u) }, { n -> rd.card = null; insertNote(n) }) }
        }
    }
    rd.packAsk?.let { a ->
        androidx.compose.ui.window.Dialog(onDismissRequest = { rd.packAsk = null }) {
            N0teType {
                Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Heading("Sprachpakete laden?", 22.sp)
                    val names = a.missing.joinToString(" und ") { uniffi.n0te_ffi.webLangName(it) }
                    Text("Zum Übersetzen (${Reading.pair(a.from, a.to)}) braucht das Tablet einmal: $names – je etwa 30 MB, von Google (ML Kit). Danach übersetzt es ohne Internet, der Text verlässt das Tablet nicht.",
                        color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Btn("Abbrechen", BtnKind.QUIET) { rd.packAsk = null; rd.card = rd.card?.takeIf { !it.translating } }
                        Spacer(Modifier.weight(1f))
                        Btn("Laden", BtnKind.PRIMARY) { rd.downloadPacks(a) }
                    }
                }
            }
        }
    }
}

/** The lookup's (or a translation's) card. */
@Composable
private fun LookupCardView(c: LookupCard, close: () -> Unit, open: (String) -> Unit, note: (String) -> Unit) {
    Column(Modifier.width(380.dp).heightIn(max = 440.dp).panel().padding(start = 16.dp, end = 10.dp, top = 12.dp, bottom = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(c.query, color = Ui.Chalk, fontSize = 17.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Schließen", onClick = close), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 13.dp) }
        }
        Column(Modifier.padding(end = 6.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            when {
                c.translating -> Text("Übersetze …", color = Ui.Muted, fontSize = 13.sp)
                c.translation != null -> {
                    Text(c.translation.ifEmpty { "Nicht übersetzt" }, color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp)
                    if (c.translation.isNotEmpty()) Btn("Ins Notizbuch", BtnKind.PRIMARY) { note("${c.translation}\n(${c.sel.text.take(300)})") }
                    Text("Auf dem Tablet übersetzt (ML Kit)", color = Ui.Muted, fontSize = 11.sp)
                }
                c.found == null -> Text("Schlage nach …", color = Ui.Muted, fontSize = 13.sp)
                c.found.meanings.isEmpty() && c.found.summary == null -> Text("Nichts gefunden (oder keine Verbindung)", color = Ui.Muted, fontSize = 13.sp)
                else -> {
                    c.found.meanings.forEach { m ->
                        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            if (m.kind.isNotEmpty()) Text(m.kind, color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                            m.lines.forEachIndexed { i, l ->
                                Row { Text("${i + 1}.", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.width(18.dp)); Text(l, color = Ui.Chalk, fontSize = 13.sp, lineHeight = 18.sp) }
                            }
                        }
                    }
                    c.found.summary?.let { s ->
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text(s.title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.labelFont)
                                if (s.description.isNotEmpty()) Text(s.description, color = Ui.Muted, fontSize = 12.sp)
                                Text(s.extract, color = Ui.Chalk, fontSize = 13.sp, lineHeight = 18.sp)
                            }
                            c.thumb?.let { b -> androidx.compose.foundation.Image(b.asImageBitmap(), contentDescription = null, modifier = Modifier.width(84.dp).clip(RoundedCornerShape(6.dp))) }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        c.found.summary?.url?.takeIf { it.isNotEmpty() }?.let { u -> Btn("Auf Wikipedia öffnen", BtnKind.SECONDARY) { open(u) } }
                        Btn("Ins Notizbuch", BtnKind.PRIMARY) { note(uniffi.n0te_ffi.webLookupNote(c.found)) }
                    }
                    Text(if (c.found.summary != null) "Aus Wikipedia (CC BY-SA), direkt gefragt" else "Aus Wiktionary (CC BY-SA), direkt gefragt", color = Ui.Muted, fontSize = 11.sp)
                }
            }
        }
    }
}

/** Reading aloud's strip: back, play/pause, next, where it is, speed, voice, end. */
@Composable
private fun SayStrip(rd: WebReading, s: Speaking, modifier: Modifier) {
    @Composable
    fun Btn(g: Glyph, label: String, onClick: () -> Unit) =
        Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) { GlyphIcon(g, Ui.Chalk, 20.dp) }
    Row(modifier.fillMaxWidth().bar(24f).padding(start = 12.dp, end = 6.dp, top = 3.dp, bottom = 3.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        GlyphIcon(Glyph.SPEAKER, Ui.Chalk, 18.dp)
        Btn(Glyph.BACK, "Satz zurück") { rd.step(false) }
        if (s.playing) Btn(Glyph.PAUSE, "Anhalten") { rd.pause() } else Btn(Glyph.PLAY, "Weiter vorlesen") { rd.play() }
        Btn(Glyph.FORWARD, "Nächster Satz") { rd.step(true) }
        Text("${minOf(s.at + 1, s.sentences.size)} / ${s.sentences.size}", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 4.dp))
        Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(22.dp).background(Ui.Muted.copy(alpha = 0.4f)))
        Text(uniffi.n0te_ffi.webSaySpeedLabel(s.rate), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont,
            modifier = Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = "Tempo") { rd.nextSpeed() }.padding(horizontal = 10.dp, vertical = 9.dp))
        val voices = rd.voicesOf(s.lang)
        Box {
            Text(s.voice.ifEmpty { uniffi.n0te_ffi.webLangName(s.lang) }.take(22), color = if (voices.size > 1) Ui.Chalk else Ui.Muted, fontSize = 13.sp, maxLines = 1,
                modifier = Modifier.clip(RoundedCornerShape(12.dp)).clickable(enabled = voices.size > 1, onClickLabel = "Stimme") { rd.voicesOpen = !rd.voicesOpen }.padding(horizontal = 10.dp, vertical = 9.dp))
            if (rd.voicesOpen) Popup(alignment = Alignment.BottomStart, offset = IntOffset(0, -with(androidx.compose.ui.platform.LocalDensity.current) { 44.dp.roundToPx() }),
                onDismissRequest = { rd.voicesOpen = false }, properties = PopupProperties(focusable = true)) {
                N0teType {
                    Column(Modifier.width(300.dp).heightIn(max = 360.dp).panel().padding(vertical = 8.dp).verticalScroll(rememberScrollState())) {
                        @Composable
                        fun Item(label: String, on: Boolean, click: () -> Unit) = Row(Modifier.fillMaxWidth().clickable(onClick = click).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(label, color = if (on) Ui.Red else Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Item("Automatisch", s.voice.isEmpty()) { rd.pickVoice("") }
                        voices.take(30).forEach { v -> Item(if (v.isNetworkConnectionRequired) "${v.name} ☁" else v.name, s.voice == v.name) { rd.pickVoice(v.name) } }
                    }
                }
            }
        }
        Spacer(Modifier.weight(1f))
        Btn(Glyph.CLOSE, "Vorlesen beenden") { rd.hush() }
    }
}

/** Einstellungen › Browser › Übersetzen: the language packs on the tablet (about 30 MB each), each to delete. */
@Composable
fun TranslatePacks(tick: Int, changed: () -> Unit) {
    var packs by androidx.compose.runtime.remember { mutableStateOf<List<String>?>(null) }
    androidx.compose.runtime.LaunchedEffect(tick) {
        val got = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            runCatching { com.google.android.gms.tasks.Tasks.await(com.google.mlkit.common.model.RemoteModelManager.getInstance().getDownloadedModels(com.google.mlkit.nl.translate.TranslateRemoteModel::class.java)).map { it.language }.filter { it != "en" }.sorted() }.getOrDefault(emptyList())
        }
        packs = got
    }
    val list = packs
    when {
        list == null -> Text("…", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
        list.isEmpty() -> Text("Noch keine Sprachpakete: das erste Übersetzen fragt, bevor es eins lädt", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
        else -> list.forEach { code ->
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(uniffi.n0te_ffi.webLangName(code), color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text("≈ 30 MB", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(end = 8.dp))
                Box(Modifier.size(36.dp).clip(CircleShape).clickable(onClickLabel = "Sprachpaket löschen") {
                    Thread({
                        runCatching { com.google.android.gms.tasks.Tasks.await(com.google.mlkit.common.model.RemoteModelManager.getInstance().deleteDownloadedModel(com.google.mlkit.nl.translate.TranslateRemoteModel.Builder(code).build())) }
                        N0te.main.post { changed() }
                    }, "n0te-packs").start()
                }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.TRASH, Ui.Muted, 18.dp) }
            }
        }
    }
}
