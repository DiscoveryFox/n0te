package dev.n0bridge.n0te

import android.content.Context
import android.content.SharedPreferences
import uniffi.n0te_ffi.FfiBackground

/**
 * Everything the user can switch on or off (SETTINGS screen). Read anywhere; written by the
 * settings screen. Defaults are what n0te does out of the box.
 */
object Settings {
    private var p: SharedPreferences? = null

    fun load(ctx: Context) {
        p = ctx.getSharedPreferences("settings", Context.MODE_PRIVATE)
        barsNow.value = runCatching { readBars() }.getOrDefault("")
    }

    /** Tells [then] whenever a setting changes, from wherever (pkg G: the shared ones go to the other devices). */
    fun onChange(then: () -> Unit) {
        val l = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> then() }
        // (Android keeps only a weak reference to it.)
        listener = l
        p?.registerOnSharedPreferenceChangeListener(l)
    }
    private var listener: SharedPreferences.OnSharedPreferenceChangeListener? = null

    private fun b(key: String, def: Boolean) = p?.getBoolean(key, def) ?: def
    private fun f(key: String, def: Float) = p?.getFloat(key, def) ?: def
    fun str(key: String, def: String) = p?.getString(key, def) ?: def
    /** Every setting as `key = value` lines (test mode's record). */
    fun dump(): String = p?.all?.entries?.sortedBy { it.key }?.joinToString("\n") { "${it.key} = ${it.value}" } ?: ""
    /** How long a "+" beside a page must be held before it adds a page (0: a tap is enough). */
    val handleHoldMs get() = f("handle_hold_ms", 500f)
    /** Laser trail: "dot" (none), "short" (fades right behind the pen), "long" (seconds), "keep" (all of it while drawing). */
    val laserTrail get() = str("laser_trail", "short")
    /** The laser's colour (AARRGGBB hex; null: red) and size (times the standard): see [Laser]. */
    val laserColour: Int? get() = str("laser_colour", "").toLongOrNull(16)?.toInt()
    val laserSize get() = f("laser_size", 1f)
    /** With the page lock: a swipe inside a zoomed-in page keeps gliding (bounded by the page). */
    val lockMomentum get() = b("lock_momentum", true)
    /** A soft band behind the main column, so side pages read as beside it. */
    val mainColumn get() = b("main_column", true)
    /** Zoomed in while writing: the page follows the pen and wraps to the next line at its edge. */
    val writeFlow get() = b("write_flow", false)
    /** The selection tool's mode: "free" (lasso), "rect" (box) or "snip" (screenshot of a part of the page). */
    val selectMode get() = str("select_mode", "free")
    /** This tablet's name on the user's other devices (applies at once). */
    val displayName get() = str("display_name", "Tablet").ifBlank { "Tablet" }
    /** The person's name for guests, owners of joined notebooks and invite links (PersonName); "" until given. */
    val personName get() = str("person_name", "").trim()
    /** The name question was asked once (answered, or "Später"). */
    val nameAsked get() = b("name_asked", false)
    /** The first start's question (Welcome) was answered, or this app was used before it came. */
    val welcomed get() = b("welcome_done", false)
    /** Show where guests are looking (their frames, named). */
    val guestFrames get() = b("guest_frames", true)
    /** Guests see where this tablet is looking. */
    val shareView get() = b("share_view", true)
    /** PDF export: side pages all at the end (else right after their page); the export dialog's last choice. */
    val exportSidesAtEnd get() = b("export_sides_at_end", false)
    /** Slide mode: side pages are slides too (left ones, the page, right ones); else only the main pages. */
    val slidesSides get() = b("slides_sides", false)
    /** Presenting: the controls fade after a few seconds ("Knöpfe ausblenden"); a finger tap brings them back. */
    val slidesHide get() = b("slides_hide", false)
    /** The design's decorations behind the library (snow, stars, …). */
    val decorShow get() = b("decor_show", true)
    /** Decorations move (snow falls, stars twinkle); off: they hold still. */
    val decorMotion get() = b("decor_motion", true)
    // 1.0 (pkg M): the hold menu (core `hold`): "card", "bar" or "ring"; the tiles in their order
    // ("": the standard eight); the pen held still opens it too.
    val holdMenu get() = str("hold_menu", "card")
    val holdTiles get() = str("hold_tiles", "")
    val holdPen get() = b("hold_pen", false)
    fun set(key: String, v: Boolean) { p?.edit()?.putBoolean(key, v)?.apply() }
    fun set(key: String, v: Float) { p?.edit()?.putFloat(key, v)?.apply() }
    fun set(key: String, v: String) { p?.edit()?.putString(key, v)?.apply() }

    // 1.0 designs (pkg W): "Töne", a design per folder ("folder\tid" lines), day and night.
    val soundsOn get() = b("sounds_on", false)
    val folderDesigns get() = b("folder_designs", false)
    val folderRules get() = str("folder_rules", "")
    val dayNight get() = b("day_night", false)
    val nightDesign get() = str("night_design", "night")
    val nightWhen get() = str("night_when", "sun")

    // Pages
    val sidePages get() = b("side_pages", true)
    val handles get() = b("handles", true)
    val boards get() = b("boards", true)
    val groups get() = b("groups", true)
    // Input
    val penOnlyDefault get() = b("pen_only", true)
    val palmMm get() = f("palm_mm", 30f)
    val doubleTapFit get() = b("double_tap", true)
    val shapes get() = b("shapes", true)
    /** Handwriting is read (ML Kit, on the tablet) so it can be searched. */
    val handwritingSearch get() = b("handwriting_search", true)
    /** Arrows (a head held at a line's end, or an arrow drawn in one stroke and held), with shapes on. */
    val arrows get() = b("arrows", true)
    /** Where a link in a PDF opens: "beside" (the split's other pane: a page of the notebook, or a web page in n0te) or "here" (the view jumps; web pages in the browser). */
    val linksOpen: String get() = str("links_open", "beside")
    // Browser (Einstellungen › Browser; the lists in core `browser`'s text formats, see Browser.kt)
    /** The address bar's search engine (core `browser::Engine` key: google, duckduckgo, ecosia, bing, startpage). */
    val webEngine get() = str("web_engine", "google")
    /** Where new tabs and "+ → Browser" start ("": the search engine's page). */
    val webHome get() = str("web_home", "")
    /** Pages in their desktop version (a computer's user agent) for new tabs. */
    val webDesktop get() = b("web_desktop", false)
    /** Web pages dark in dark designs (Android 13+: the WebView darkens them). */
    val webDark get() = b("web_dark", false)
    /** "+ → Browser" opens the tabs of last time ([webTabs]). */
    val webRestore get() = b("web_restore", false)
    /** Guests with write rights may type into a shared page (how sharing starts). */
    val webGuestsType get() = b("web_guests_type", true)
    /** The pages seen with titles and when (core `browser::history_text`); before 0.50 only addresses ("web_recent"). */
    val webHistory: String get() = if (has("web_history")) str("web_history", "") else uniffi.n0te_ffi.browserHistoryFromRecent(str("web_recent", "").split(' ').filter { it.isNotBlank() })
    /** The bookmarks (★), the zoom of each host, the tabs open last (core `browser` texts). */
    val webBookmarks get() = str("web_bookmarks", "")
    val webZoom get() = str("web_zoom", "")
    val webTabs get() = str("web_tabs", "")
    // pkg2 T: Schnellzugriff, the notebooks' own tabs, the lists between own devices, downloads (Browser.kt)
    /** Schnellzugriff tiles with their scopes (core `quick` text). */
    val webQuick get() = str("web_quick", "")
    /** Each notebook's own tabs (core `webtabs` text). */
    val webNbTabs get() = str("web_nb_tabs", "")
    /** When bookmarks came, deletions, when the history was cleared (core `websync::Ledger` JSON). */
    val webLedger get() = str("web_ledger", "")
    /** "Lesezeichen abgleichen" (also Schnellzugriff and notebook tabs) / "Verlauf abgleichen" with own devices. */
    val webSyncMarks get() = b("web_sync_marks", true)
    val webSyncHistory get() = b("web_sync_history", true)
    /** Downloads finished (core `webfiles` text). */
    val webDownloads get() = str("web_downloads", "")
    // pkg2 Q
    /** A small line under pictures and quotes from the web (title, address, day); kept either way. */
    val webSources get() = b("web_sources", true)
    /** A link into the notes becomes a card (site, title, description, picture). */
    val webCards get() = b("web_cards", true)
    // pkg2 D: videos for offline use (VideoDownload.kt)
    /** The quality "Video herunterladen" starts with (core ytdlp: "360", "720", "1080", "best", "audio"). */
    val videoQuality get() = str("video_quality", "720")
    /** The notice before the first download was read. */
    val videoNotice get() = b("video_notice", false)
    // pkg2 K: the blocker, marking
    /** "Werbung und Tracker blockieren", "Cookie-Banner ausblenden" (core `blocker`; on: the lists come straight from their authors). */
    val webBlockAds get() = b("web_block_ads", true)
    val webBlockCookies get() = b("web_block_cookies", true)
    /** The hosts with the blocker off ("Blocker auf dieser Seite"; core `blocker::off_text`). */
    val webBlockOff get() = str("web_block_off", "")
    /** "Marker rastet auf Text ein", "Markierungen merken" (per notebook, on this tablet). */
    val webMarkSnap get() = b("web_mark_snap", true)
    val webMarkKeep get() = b("web_mark_keep", true)
    // pkg2 R: the reader view, reading aloud, looking up, translating
    /** How the reader page looks (core `reader::Look::key`: "4 serif normal auto"). */
    val webReaderLook get() = str("web_reader_look", "")
    /** How fast "Vorlesen" reads (1.0: the voice's own pace) and the voice picked ("": the language's own). */
    val webSaySpeed get() = f("web_say_speed", 1f)
    val webSayVoice get() = str("web_say_voice", "")
    /** "Nachschlagen" asks Wikipedia and Wiktionary directly (only when tapped). */
    val webLookup get() = b("web_lookup", true)
    /** The language pages and selections are translated into (ML Kit, on the tablet). */
    val webTranslateTo get() = str("web_translate_to", "de")
    // pkg2 V: videos (Einstellungen › Browser › Videos)
    /** Strokes written while a video runs remember its time ("Schrift läuft mit dem Video"). */
    val videoInkTime get() = b("video_ink_time", true)
    /** The video pauses while the pen writes, and goes on a moment after. */
    val videoPauseWriting get() = b("video_pause_writing", false)
    /** … that many seconds before where it paused (0, 2, 5). */
    val videoBack get() = f("video_back", 2f)
    /**
     * What the pen's button 1 does while held (see [PenButtons]): "erase" (default), "mark" (the
     * marker), "select" (the lasso), "laser" or "none". Before it was only erase yes/no, and
     * every button counted as this one.
     */
    val penButton: String get() = str("pen_button", if (b("side_button_erases", true)) "erase" else "none")
    /** Button 2: as button 1 until it is chosen itself (every button did what button 1 does before). */
    val penButton2: String get() = str("pen_button2", penButton)
    /** The pen's eraser end (pens that have one): it erased, always, before. */
    val penEraserEnd: String get() = str("pen_eraser_end", "erase")
    /** Whether [key] was ever set (else its default applies). */
    fun has(key: String) = p?.contains(key) == true
    /** Back to its default (Einstellungen › Zurücksetzen). */
    fun remove(key: String) { p?.edit()?.remove(key)?.apply() }
    /** 1.0 "Lesbarkeit zuerst" (Einstellungen › Design): n0te's words and readable faces in every design. */
    val plainFirst get() = b("plain_first", false)
    val scribbleErase get() = b("scribble_erase", true)
    /** Importing a PDF: its table of contents becomes groups (a chapter of one page: the page's title). */
    val pdfChapters get() = b("pdf_chapters", true)
    /** The split may have more than two panes (up to four, any of them split again). */
    val manyPanes get() = b("many_panes", false)
    /** The depth for the core's import: chapters and their sections, or none. */
    val pdfChapterDepth get() = if (pdfChapters) 2u else 0u
    /** A line that is only a $$…$$ formula is centred. */
    val formulaCenter get() = b("formula_center", true)
    /** Live: the other device's view as a red frame (its laser shows either way). */
    val remoteFrame get() = b("remote_frame", true)
    // Eraser: "stroke" (whole strokes) or "area" (only what it touches); size (pt across);
    // automatic = as wide as the pen, growing with speed.
    val eraserArea get() = p?.getString("eraser_mode", "stroke") == "area"
    val eraserSize get() = f("eraser_size", 12f)
    val eraserAuto get() = b("eraser_auto", false)
    // View
    val pageNumbers get() = b("page_numbers", true)
    val minimap get() = b("minimap", true)
    val showZoom get() = b("show_zoom", true)
    /** How big a page is shown when opening and for new pages: "width", "page" or a zoom in %. */
    val pageScale get() = p?.getString("page_scale", "width") ?: "width"
    /** A jump from the outline zooms in until the page is this share of the whole page fitting the screen (0: the zoom stays; core `jump_zoom`). */
    val jumpZoom get() = f("jump_zoom", JUMP_ZOOM_DEFAULT)
    const val JUMP_ZOOM_DEFAULT = 0.75f
    /** The page's paper (squares, lines, dots) under a cut-out ("Ausschnitt") / under a selection made a picture ("Als Bild"). */
    val snipPaper get() = b("snip_paper", false)
    val picturePaper get() = b("picture_paper", true)
    val hoverCursor get() = b("hover_cursor", true)
    // 1.0 (pkg L): the bars (core bars.rs) as their JSON; the bar arranged before ("toolbar", and
    // before that the old switches tool_marker, …) becomes the first one. Compose state: the bar
    // redraws when it changes. The bar in use is kept as the old line too (an older n0te reads it).
    private val barsNow = androidx.compose.runtime.mutableStateOf("")
    private var barsRead: Pair<String, uniffi.n0te_ffi.FfiBars>? = null
    val barsJson: String get() = barsNow.value.ifEmpty { uniffi.n0te_ffi.barsLoad(null, null) }
    /** The bars to draw. */
    val bars: uniffi.n0te_ffi.FfiBars get() {
        val json = barsJson
        barsRead?.let { if (it.first == json) return it.second }
        return uniffi.n0te_ffi.barsView(json, false).also { barsRead = json to it }
    }
    fun setBars(json: String) {
        set("bars", json)
        set("toolbar", uniffi.n0te_ffi.barsLegacy(json))
        barsNow.value = json
    }
    /** Counts the bars taken from another device: an editor open here starts its undo anew. */
    val barsFrom = androidx.compose.runtime.mutableIntStateOf(0)
    private fun readBars(): String = uniffi.n0te_ffi.barsLoad(if (has("bars")) str("bars", "") else null, oldBar())
    /** The bar from before 1.0 as its line; null: never arranged. */
    private fun oldBar(): String? = when {
        has("toolbar") -> str("toolbar", "")
        else -> uniffi.n0te_ffi.toolbarOldSwitches().filter { !b(it, true) }.takeIf { it.isNotEmpty() }?.let { uniffi.n0te_ffi.toolbarText(uniffi.n0te_ffi.toolbarMigrated(it)) }
    }
    /** "all": the same bars on every device, "device": only here (the topic "Leisten" of [Together], set by its setTopic). */
    val barsScope get() = str("bars_scope", "device")
    fun setBarsScope(all: Boolean) { if (all) set("bars_scope", "all") else remove("bars_scope") }
    /** Two or three fingers tapped, the pen tapped twice: what it does (core bars::GESTURE_ACTIONS). */
    fun gesture(key: String): String = uniffi.n0te_ffi.barsGesture(key, if (has(key)) str(key, "") else null)
    /** The bar runs from right to left, left and right swap. */
    val leftHanded: Boolean get() { leftTick.intValue; return b("left_handed", false) }
    private val leftTick = androidx.compose.runtime.mutableIntStateOf(0)
    fun setLeftHanded(on: Boolean) { set("left_handed", on); leftTick.intValue++ }
    /** Whether a bar has a button [id] (a tool in none isn't picked by other ways either, as before). */
    fun inBar(id: String) = bars.bars.any { d -> d.buttons.any { x -> x.kind == id || x.inner.any { it.kind == id } || (id == "marker" && x.pen?.kind == "MARKER") } }
    val toolMarker get() = inBar("marker")
    val toolLasso get() = inBar("select")
    val toolRuler get() = inBar("instrument") || Bars.INSTRUMENTS.any { inBar(it) }
    /** The writing magnifier in the toolbar; its frame width as a share of the page width. */
    val toolLoupe get() = inBar("loupe")
    val loupeShare get() = f("loupe_share", 0.34f)
    val loupeHintSeen get() = b("loupe_hint_seen2", false)
    /** The masking tape's whole explanation was flashed once (0.53.0: no paragraph in its menu). */
    val tapeHintSeen get() = b("tape_hint_seen", false)
    /** The magnifier strip's top (share of the screen height; -1: at the bottom) and its height. */
    val loupePadTop get() = f("loupe_pad_top", -1f)
    val loupePadH get() = f("loupe_pad_h", 0.3f)
    // Look
    val theme get() = p?.getString("theme", "nothing") ?: "nothing"
    // Layout
    val pageGapV get() = f("page_gap_v", 36f)
    val pageGapH get() = f("page_gap_h", 28f)
    /** Last lock mode used: "zoom" (zoom fixed, vertical only) or "page" (zoom free, stays on the page). */
    val lockMode get() = p?.getString("lock_mode", "zoom") ?: "zoom"
    val toolLaser get() = inBar("laser")
    /** Masking tape ("Abdeckband") in the tool bar: bands over a page that hide what is under them until tapped. */
    val toolTape get() = inBar("tape")
    /** Favourite pens in the tool bar. */
    val toolFavourites get() = inBar("favourites")
    /** The paint bucket in the tool bar, and whether it hatches (else a tint). */
    val toolFill get() = b("tool_fill", true)
    val fillHatch get() = b("fill_hatch", false)
    /** The instrument the ruler button lays down: 0 ruler, 1 Geodreieck, 2 protractor, 3 compass. */
    val instrument get() = f("instrument", 0f).toInt().coerceIn(0, 3)
    /** How opaque an instrument's body is (core instruments::OPACITY, OPACITY_MIN..MAX). */
    val instrumentOpacity get() = f("instrument_opacity", 0.62f).coerceIn(0.25f, 0.95f)
    /** How large each instrument was made (0 ruler, 1 Geodreieck, 2 protractor; 1 true size; core SCALE_MIN..MAX). */
    fun instrumentScale(kind: Int) = f("instrument_scale_$kind", 1f).coerceIn(0.05f, 6f)
    // Pencil look (see Pencil): grain 0 = smooth … 1 = rough; softness 0 = even … 1 = soft edge,
    // dark core under pressure; opacity of new pencil strokes.
    val pencilGrain get() = f("pencil_grain", 0.7f)
    val pencilSoftness get() = f("pencil_softness", 0.4f)
    val pencilOpacity get() = f("pencil_opacity", 0.85f)
    // Paper
    val defaultPaper: FfiBackground get() = runCatching { FfiBackground.valueOf(p?.getString("paper", "GRID") ?: "GRID") }.getOrDefault(FfiBackground.GRID)
    val lineSpacing get() = f("line_spacing", 22f)
    val gridSize get() = f("grid_size", 17f)
    val dotSpacing get() = f("dot_spacing", 20f)

    /** Page size (points) for new notebooks; older versions stored a format name. */
    val newSize: Pair<Float, Float> get() {
        val w = f("new_w", 0f); val h = f("new_h", 0f)
        if (w > 0f && h > 0f) return w to h
        return when (str("new_format", "a4")) { "a4q" -> 842f to 595f; "a5" -> 420f to 595f; "letter" -> 612f to 792f; else -> 595f to 842f }
    }
    fun setNewSize(w: Float, h: Float) { set("new_w", w); set("new_h", h) }

    fun spacingFor(bg: FfiBackground) = when (bg) {
        FfiBackground.GRID -> gridSize
        FfiBackground.DOTS -> dotSpacing
        else -> lineSpacing
    }
}

/** Named colour palettes (the pen's, the marker's); swipe across the colours in the toolbar to switch. */
object Palettes {
    val names = listOf("Standard", "Pastell", "Neon", "Erde", "Grau", "Textmarker")
    val defaults: List<IntArray> = listOf(
        intArrayOf(0xFF111111.toInt(), 0xFF1E5BD8.toInt(), 0xFFD71921.toInt(), 0xFF138A47.toInt(), 0xFFE08A00.toInt(), 0xFF7B3FD0.toInt()),
        intArrayOf(0xFF6B7FD7.toInt(), 0xFF8FC1E3.toInt(), 0xFFF2A2B1.toInt(), 0xFF9ED9A0.toInt(), 0xFFF6D186.toInt(), 0xFFC3A6E8.toInt()),
        intArrayOf(0xFF00E5FF.toInt(), 0xFFFF2D95.toInt(), 0xFF39FF14.toInt(), 0xFFFFEA00.toInt(), 0xFFFF6B00.toInt(), 0xFFB026FF.toInt()),
        intArrayOf(0xFF5B3A29.toInt(), 0xFF8C6239.toInt(), 0xFFA3B18A.toInt(), 0xFF588157.toInt(), 0xFFBC6C25.toInt(), 0xFF3A5A40.toInt()),
        intArrayOf(0xFF000000.toInt(), 0xFF333333.toInt(), 0xFF555555.toInt(), 0xFF777777.toInt(), 0xFF999999.toInt(), 0xFFBBBBBB.toInt()),
        intArrayOf(0xFFFFE600.toInt(), 0xFF7CFC00.toInt(), 0xFF00E1FF.toInt(), 0xFFFF6EC7.toInt(), 0xFFFFA500.toInt(), 0xFFB388FF.toInt()),
    )
    /** The marker's own palettes and widths (core pens::MARKER_PALETTES, MARKER_WIDTHS): highlighter colours. */
    val markerNames = listOf("Leuchtfarben", "Sanft", "Kräftig")
    val markerDefaults: List<IntArray> = listOf(
        intArrayOf(0xFFFFE600.toInt(), 0xFF7CFC00.toInt(), 0xFF00E1FF.toInt(), 0xFFFF6EC7.toInt(), 0xFFFFA500.toInt(), 0xFFB388FF.toInt()),
        intArrayOf(0xFFFFF176.toInt(), 0xFFC5E1A5.toInt(), 0xFFB3E5FC.toInt(), 0xFFF8BBD0.toInt(), 0xFFFFCC80.toInt(), 0xFFD1C4E9.toInt()),
        intArrayOf(0xFFFFC400.toInt(), 0xFF00C853.toInt(), 0xFF2979FF.toInt(), 0xFFFF1744.toInt(), 0xFFFF6D00.toInt(), 0xFFD500F9.toInt()),
    )
    val markerWidths = floatArrayOf(1.4f, 2.0f, 3.0f, 4.4f)
    /** The colour menu's presets (core pens::PRESETS). */
    val presets = listOf(
        0xFF111111, 0xFF4A4A4F, 0xFF8A8A92, 0xFF1E5BD8, 0xFF2F7DF6, 0xFF0AA4B8, 0xFF138A47, 0xFF34B36B, 0xFF8CBF26,
        0xFFD71921, 0xFFF0483E, 0xFFE0408A, 0xFFE08A00, 0xFFF5B400, 0xFFFFD60A, 0xFF7B3FD0, 0xFFA066F0, 0xFF8B5A2B,
    ).map { it.toInt() }
}
