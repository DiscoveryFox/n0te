package dev.n0bridge.n0te

import android.app.Application
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import uniffi.n0te_ffi.NoteLibrary
import uniffi.n0te_ffi.PdfService
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/** Process-wide state: the notebook library and the thread that does core I/O. */
class N0teApp : Application() {
    override fun onCreate() {
        super.onCreate()
        CrashLog.install(this)
        // Test mode's record (before anything else, so it sees the start).
        Diag.init(this)
        // Before the start: a look while n0te is closed has something to tell at once.
        FriendsWake.show = { ctx, news -> FriendsNotify.show(ctx, news) }
        N0te.init(this)
    }
}

/** A copied picture (a screenshot of part of a page, or a copied image): its blob and size in points. */
class ClipImage(val blob: String, val w: Float, val h: Float)

/** Copied strokes (also between notebooks): data in sheet coordinates and their bounds; or a picture. */
class Clip(val data: List<uniffi.n0te_ffi.FfiStrokeData>, val bounds: android.graphics.RectF, val image: ClipImage? = null)

/**
 * Whether something copied is waiting to be pasted: then a finger held on ink or a picture opens
 * the paste menu (with "Auswählen") instead of picking it up. Just copied and not pasted yet
 * (for a few minutes), or a cut-out still being taken. Pasting it once, or waiting, makes a hold
 * pick things up again.
 */
object PasteWaiting {
    const val FRESH_MS = 180_000L
    fun now(clip: Boolean, snipping: Boolean, copiedAt: Long, pasted: Boolean, nowMs: Long): Boolean =
        snipping || (clip && !pasted && nowMs - copiedAt in 0 until FRESH_MS)
}

object N0te {
    /** The ink clipboard (copy / cut / paste). */
    var clip: Clip? = null
        set(v) { field = v; clipAt = System.nanoTime() / 1_000_000; clipPasted = false }
    /** When [clip] was set (ms, monotonic). */
    private var clipAt = 0L
    /** [clip] was pasted at least once since it was copied. */
    var clipPasted = false
    /**
     * A cut-out being taken (rendered, stored): it goes on [clip] when done (main thread). At
     * most half a minute: a cut-out that never finishes doesn't keep "Einfügen" waiting.
     */
    var snipping: Boolean
        get() = snipAt != 0L && System.nanoTime() / 1_000_000 - snipAt < 30_000
        set(v) { snipAt = if (v) System.nanoTime() / 1_000_000 else 0L }
    private var snipAt = 0L
    /** See [PasteWaiting]. */
    fun pasteWaiting(): Boolean = PasteWaiting.now(clip != null, snipping, clipAt, clipPasted, System.nanoTime() / 1_000_000)
    const val TAG = "N0TE"

    lateinit var library: NoteLibrary
        private set
    lateinit var root: File
        private set
    /** PDF rendering, import and export (pdfium on its own worker thread); null if it failed to load. */
    var pdf: PdfService? = null
        private set

    /** One thread for everything that touches disk (saves, loads), so the UI never waits on it. */
    val io: ExecutorService = Executors.newSingleThreadExecutor { r -> Thread(r, "n0te-io").apply { priority = Thread.NORM_PRIORITY - 1 } }
    val main = Handler(Looper.getMainLooper())

    fun init(app: Application) {
        AppConfig.deviceInPlace(app)
        Settings.load(app)
        Images.init(app)
        Themes.load(app)
        Ui.theme = Themes.byId(Settings.theme)
        Ui.plainFirst = Settings.plainFirst
        Tools.load(app)
        Pencil.refresh()
        SyncHub.start(app)
        TexMath.init(app)
        root = File(app.filesDir, "library")
        library = NoteLibrary.open(root.absolutePath)
        Log.i(TAG, "library at $root")
        // pkg2 Q: the PDF export prints the lines under things from the web when they show.
        uniffi.n0te_ffi.webSourcesShown(Settings.webSources)
        pdf = runCatching {
            PdfService.start(library, "${app.applicationInfo.nativeLibraryDir}/libpdfium.so", listOf("/system/fonts"), PdfTiles)
        }.onFailure { Log.e(TAG, "pdfium unavailable", it) }.getOrNull()
        Updater.start(app)
        Friends.init(app)
        AppConfig.init(app)
    }

    /** Runs [work] on the I/O thread and [done] with its result on the main thread. */
    fun <T> background(work: () -> T, done: (Result<T>) -> Unit) {
        io.execute {
            val r = runCatching(work)
            r.exceptionOrNull()?.let { Log.e(TAG, "background work failed", it) }
            main.post { done(r) }
        }
    }

    /**
     * Reading done in the background that may take long but must never hold up [io] (where the
     * pages being opened are loaded): the outline's headings, read from every page.
     */
    private val slow: ExecutorService = Executors.newSingleThreadExecutor { r -> Thread(r, "n0te-slow").apply { priority = Thread.MIN_PRIORITY + 1 } }

    /** Like [background] on the [slow] thread. */
    fun <T> slowly(work: () -> T, done: (Result<T>) -> Unit) {
        slow.execute {
            val r = runCatching(work)
            r.exceptionOrNull()?.let { Log.e(TAG, "slow work failed", it) }
            main.post { done(r) }
        }
    }

    /** Like [background] on a thread of its own: for long waits that must not hold up [io]. */
    fun <T> aside(name: String, work: () -> T, done: (Result<T>) -> Unit) {
        Thread({
            val r = runCatching(work)
            r.exceptionOrNull()?.let { Log.e(TAG, "$name failed", it) }
            main.post { done(r) }
        }, name).start()
    }
}

/** Pen types: how width follows pressure, how opaque the ink is, and how it is drawn (kind). */
enum class PenType(val label: String, val hint: String, val widthMul: Float, val thinning: Float, val alpha: Int, val kind: UByte) {
    FOUNTAIN("Füller", "Strich folgt dem Druck", 1f, 0.65f, 0xFF, 0u),
    BALLPOINT("Kugelschreiber", "Gleichmäßiger Strich", 0.8f, 0.12f, 0xFF, 0u),
    PENCIL("Bleistift", "Graphit: weich am Rand, dunkler bei Druck", 1.25f, 0.2f, 0xF0, 1u),
    BRUSH("Pinsel", "Stark druckabhängig", 1.8f, 0.95f, 0xFF, 0u),
}

/** The user's pen presets (palettes, widths, pen type, recent colours), remembered across launches. */
object Tools {
    private const val PREFS = "tools"

    /**
     * One tool's inks (the pen's, the marker's: core pens::InkSet): its palettes (each colour can
     * be changed), its four widths, and the colour and width slot it was left at while the other
     * tool's show in the bar. [key] prefixes its settings ("" for the pen: as before 0.49).
     */
    class InkSet(val marker: Boolean, val names: List<String>, val defaults: List<IntArray>, defaultWidths: FloatArray) {
        val key = if (marker) "m_" else ""
        val palettes: List<IntArray> = defaults.map { it.copyOf() }
        /** Compose state: the bar's colours follow a switch at once (a swipe across them). */
        val paletteState = androidx.compose.runtime.mutableIntStateOf(0)
        val widths: FloatArray = defaultWidths.copyOf()
        var color = 0
        var width = 1
        var free: Int? = null
        var freeWidth: Float? = null
        /** The colour it writes with (its slot, or a favourite's own). */
        fun ink(): Int = free ?: palettes[paletteState.intValue % palettes.size][color.coerceIn(0, 5)]
        fun widthNow(): Float = freeWidth ?: widths[width.coerceIn(0, widths.size - 1)]
    }

    val penSet = InkSet(false, Palettes.names, Palettes.defaults, Ui.widths.toFloatArray())
    val markerSet = InkSet(true, Palettes.markerNames, Palettes.markerDefaults, Palettes.markerWidths)
    private val markerState = androidx.compose.runtime.mutableStateOf(false)
    /** The bar shows the marker's inks (it is the tool, or was the last of pen and marker). */
    var markerShown: Boolean
        get() = markerState.value
        set(v) { markerState.value = v; prefs?.edit()?.putBoolean("marker_shown", v)?.apply() }
    /** The inks the bar shows. */
    val shown: InkSet get() = if (markerShown) markerSet else penSet

    private val palettes: List<IntArray> get() = shown.palettes
    var palette: Int
        get() = shown.paletteState.intValue
        private set(v) { shown.paletteState.intValue = v }
    /** The colours of the current palette (6). */
    val inks: IntArray get() = palettes[palette]
    /** The colours of palette [i]. */
    fun inksOf(i: Int): IntArray = palettes[((i % palettes.size) + palettes.size) % palettes.size]
    /** The palettes' names (the pen's or the marker's). */
    val names: List<String> get() = shown.names
    val widths: FloatArray get() = shown.widths
    var pen: PenType = PenType.FOUNTAIN
        private set
    val recent = ArrayList<Int>()
    private var prefs: android.content.SharedPreferences? = null

    fun load(ctx: android.content.Context) {
        val p = ctx.getSharedPreferences(PREFS, android.content.Context.MODE_PRIVATE).also { prefs = it }
        for (set in listOf(penSet, markerSet)) {
            val k = set.key
            for ((pi, pal) in set.palettes.withIndex()) for (i in pal.indices) pal[i] = p.getInt("${k}p${pi}ink$i", p.getInt(if (pi == 0 && !set.marker) "ink$i" else "-", pal[i]))
            for (i in set.widths.indices) set.widths[i] = p.getFloat("${k}width$i", set.widths[i])
            set.paletteState.intValue = p.getInt("${k}palette", 0).coerceIn(0, set.palettes.size - 1)
        }
        markerState.value = p.getBoolean("marker_shown", false)
        // The slots in use: the one shown as it was saved (color_idx), the other one's as left.
        penSet.color = p.getInt("pen_color", if (!markerShown) p.getInt("color_idx", 0) else 0).coerceIn(0, 5)
        penSet.width = p.getInt("pen_width", if (!markerShown) p.getInt("width_idx", 1) else 1).coerceIn(0, 3)
        markerSet.color = p.getInt("m_color", 0).coerceIn(0, 5)
        markerSet.width = p.getInt("m_width", 1).coerceIn(0, 3)
        pen = runCatching { PenType.valueOf(p.getString("pen", pen.name)!!) }.getOrDefault(PenType.FOUNTAIN)
        recent.clear()
        p.getString("recent", "")!!.split(',').mapNotNullTo(recent) { it.toLongOrNull()?.toInt() }
        dash = p.getInt("dash", 0).coerceIn(0, 3)
        loadFavourites()
    }

    fun setInk(i: Int, color: Int) {
        val c = color or 0xFF000000.toInt()
        palettes[palette][i] = c
        recent.remove(c); recent.add(0, c)
        while (recent.size > 10) recent.removeAt(recent.size - 1)
        prefs?.edit()?.putInt("${shown.key}p${palette}ink$i", c)?.putString("recent", recent.joinToString(",") { (it.toLong() and 0xFFFFFFFFL).toString() })?.apply()
    }
    fun setWidth(i: Int, w: Float) { widths[i] = w.coerceIn(MIN_W, MAX_W); prefs?.edit()?.putFloat("${shown.key}width$i", widths[i])?.apply() }
    fun choosePen(t: PenType) { pen = t; prefs?.edit()?.putString("pen", t.name)?.apply() }
    /** The pen's line: 0 solid, 1 dashed, 2 dotted, 3 dash-dot (core ink DASH_*; pencils stay solid). */
    var dash = 0
        private set
    fun chooseDash(d: Int) { dash = d.coerceIn(0, 3); prefs?.edit()?.putInt("dash", dash)?.apply() }

    // The fountain pen's options (Fountain.kt; the pen menu).
    val fountainSensitivity get() = prefs?.getFloat("fp_sensitivity", 0.65f) ?: 0.65f
    val fountainSpeed get() = prefs?.getFloat("fp_speed", 0.5f) ?: 0.5f
    val fountainNib get() = prefs?.getString("fp_nib", "round") ?: "round"
    val fountainTaper get() = prefs?.getBoolean("fp_taper", true) ?: true
    fun setFountain(sensitivity: Float? = null, speed: Float? = null, nib: String? = null, taper: Boolean? = null) {
        prefs?.edit()?.apply {
            sensitivity?.let { putFloat("fp_sensitivity", it) }
            speed?.let { putFloat("fp_speed", it) }
            nib?.let { putString("fp_nib", it) }
            taper?.let { putBoolean("fp_taper", it) }
        }?.apply()
    }

    /** The tool, colour slot and width slot in use, kept for the next time a notebook opens. */
    val savedTool get() = prefs?.getString("tool", null)
    val savedColor get() = shown.color
    val savedWidth get() = shown.width
    private var lastSaved = ""
    /** The slots in use of the inks shown ([color], [width]); the other tool's as they were left. */
    fun saveSelection(tool: String, color: Int, width: Int) {
        shown.color = color; shown.width = width
        val key = "$tool/$color/$width/$markerShown"
        if (key == lastSaved) return
        lastSaved = key
        prefs?.edit()?.putString("tool", tool)?.putInt("color_idx", color)?.putInt("width_idx", width)
            ?.putInt("pen_color", penSet.color)?.putInt("pen_width", penSet.width)?.putInt("m_color", markerSet.color)?.putInt("m_width", markerSet.width)?.apply()
    }
    fun choosePalette(i: Int) { palette = ((i % palettes.size) + palettes.size) % palettes.size; prefs?.edit()?.putInt("${shown.key}palette", palette)?.apply() }
    fun resetPalette() { shown.defaults[palette].copyInto(palettes[palette]); prefs?.edit()?.apply { for (i in 0 until 6) remove("${shown.key}p${palette}ink$i") }?.apply() }

    /**
     * A favourite: a tool as it was set, picked again with one tap. [tool]: "P" pen, "M" marker
     * (pen type, colour, width, line), "E" eraser ([mode] "stroke"/"area", [width] its size, 0
     * automatic), "S" a way to select ([mode] free/rect/snip/space), "T" tape (colour, width),
     * "F" filling (colour, [mode] "tint"/"hatch"), "L" the laser. Kept per device ("fav":
     * entries separated by ';'): pens as before ("P|FOUNTAIN|ARGB|width|dash"), the other tools
     * in forms an older app drops ("E|area|12.0", "S|rect", "T|ARGB|20.0", "F|ARGB|hatch", "L").
     */
    data class Favourite(val tool: String, val pen: PenType = PenType.FOUNTAIN, val color: Int = 0, val width: Float = 0f, val dash: Int = 0, val mode: String = "") {
        constructor(marker: Boolean, pen: PenType, color: Int, width: Float, dash: Int = 0) : this(if (marker) "M" else "P", pen, color, width, dash)
        val marker get() = tool == "M"
        val isPen get() = tool == "P" || tool == "M"
        fun encode() = when (tool) {
            "E" -> "E|$mode|$width"
            "S" -> "S|$mode"
            "T" -> "T|${color.toLong() and 0xFFFFFFFFL}|$width"
            "F" -> "F|${color.toLong() and 0xFFFFFFFFL}|$mode"
            "L" -> "L"
            else -> "$tool|${pen.name}|${color.toLong() and 0xFFFFFFFFL}|$width|$dash"
        }
        companion object {
            val SELECT_MODES = setOf("free", "rect", "snip", "space")
            fun decode(s: String): Favourite? {
                val f = s.split('|')
                fun argb(v: String) = v.toLongOrNull()?.toInt()?.let { it or 0xFF000000.toInt() }
                when (f[0]) {
                    "E" -> if (f.size == 3) return Favourite("E", mode = if (f[1] == "area") "area" else "stroke", width = f[2].toFloatOrNull()?.takeIf { it.isFinite() }?.coerceIn(0f, 60f) ?: return null)
                    "S" -> return if (f.size == 2 && f[1] in SELECT_MODES) Favourite("S", mode = f[1]) else null
                    "T" -> if (f.size == 3) return Favourite("T", color = argb(f[1]) ?: return null, width = f[2].toFloatOrNull()?.takeIf { it.isFinite() }?.coerceIn(MIN_W, 80f) ?: return null)
                    "F" -> if (f.size == 3) return Favourite("F", color = argb(f[1]) ?: return null, mode = if (f[2] == "hatch") "hatch" else "tint")
                    "L" -> return if (f.size == 1) Favourite("L") else null
                }
                if (f.size != 4 && f.size != 5) return null
                val pen = runCatching { PenType.valueOf(f[1]) }.getOrNull() ?: return null
                val color = argb(f[2]) ?: return null
                val width = f[3].toFloatOrNull()?.takeIf { it.isFinite() }?.coerceIn(MIN_W, MAX_W) ?: return null
                return Favourite(f[0] == "M", pen, color, width, f.getOrNull(4)?.toIntOrNull()?.coerceIn(0, 3) ?: 0)
            }
        }
    }

    /** At most this many favourites, six to a page of the bar (a swipe pages through them). */
    const val MAX_FAVOURITES = 18
    const val FAVOURITES_PAGE = 6
    val favourites = ArrayList<Favourite>()
    private fun loadFavourites() {
        favourites.clear()
        prefs?.getString("fav", "")?.split(';')?.mapNotNullTo(favourites) { Favourite.decode(it) }
        while (favourites.size > MAX_FAVOURITES) favourites.removeAt(favourites.size - 1)
    }
    private fun saveFavourites() { prefs?.edit()?.putString("fav", favourites.joinToString(";") { it.encode() })?.apply() }
    /** Adds [f] (unless it is there already); false when it is there or the row is full. */
    fun addFavourite(f: Favourite): Boolean {
        if (favourites.contains(f) || favourites.size >= MAX_FAVOURITES) return false
        favourites += f; saveFavourites(); return true
    }
    fun removeFavourite(f: Favourite) { favourites.remove(f); saveFavourites() }
    /** The palette and slot that hold [color], if any (a favourite picks it there). */
    fun findInk(color: Int): Pair<Int, Int>? {
        val c = color or 0xFF000000.toInt()
        for ((pi, pal) in palettes.withIndex()) { val i = pal.indexOf(c); if (i >= 0) return pi to i }
        return null
    }

    /** The thinnest pen: 0.05 mm (tiny writing); the core's pens::MIN_WIDTH. */
    const val MIN_W = 0.15f
    const val MAX_W = 14f
}

/** Nothing look: black chrome, white paper, one red accent. All colours live here. */
object Ui {
    /** The current theme (settings); activities re-create when it changes. */
    var theme: Theme by androidx.compose.runtime.mutableStateOf(Themes.fallback)
    /** "Lesbarkeit zuerst" (Einstellungen › Design): n0te's words and readable faces in every design. */
    var plainFirst = false
    private const val NO_COUNT = 987_654
    /** The current design's look (its plain form with "Lesbarkeit zuerst"). */
    val look: Look get() = if (plainFirst) theme.plainLook else theme.look
    /** What the current design calls [key] (a key of core look::WORDS), else [plain] (n0te's word). */
    fun word(key: String, plain: String): String = look.word(key, false) ?: plain // the tablet app speaks German
    /** The library's title as the design says it ("Meine Hefte", "LEVEL 26", "Guten Morgen"); null: not read yet, a title that counts them leaves the number out (never "LEVEL 0" for a moment). */
    fun libraryTitle(notebooks: Int?): String = if (notebooks == null) look.title(NO_COUNT, 12).let { if (NO_COUNT.toString() in it) it.replace(NO_COUNT.toString(), "").trim() else libraryTitle(0) } else look.title(notebooks, java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY))
    /** Background. */
    val Black: Color get() = Color(theme.bg)
    val Surface: Color get() = Color(theme.surface)
    val Elevated: Color get() = Color(theme.elevated)
    val Border: Color get() = Color(theme.border)
    /** Foreground (text, icons). */
    val Chalk: Color get() = Color(theme.fg)
    val Muted: Color get() = Color(theme.muted)
    /** The accent. */
    val Red: Color get() = Color(theme.accent)
    /** Text/icons on the accent. */
    val OnAccent: Color get() = Color(theme.onAccent)
    val Paper: Color get() = Color(theme.paper)
    /** Floating bars and menus: opaque, so nothing on the page shows through them. */
    val Bar: Color get() = Color(theme.surface)
    /** Small chips on the page (zoom, page number). */
    val Chip: Color get() = Color(theme.surface).copy(alpha = 0.92f)

    /** Pen colours (0xAARRGGBB) offered in the toolbar. */
    val inks = listOf(0xFF111111.toInt(), 0xFF1E5BD8.toInt(), 0xFFD71921.toInt(), 0xFF138A47.toInt(), 0xFFE08A00.toInt(), 0xFF7B3FD0.toInt())
    /** Pen widths in page points. */
    val widths = listOf(1.2f, 2.0f, 3.2f, 5.0f)
    const val HIGHLIGHT_ALPHA = 0x66
}
