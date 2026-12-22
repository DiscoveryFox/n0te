package dev.n0bridge.n0te

import android.content.Context
import uniffi.n0te_ffi.FfiSettingsEntry

/**
 * Einstellungen on Android (1.0): what every setting of the core's index (settings_index.rs:
 * areas, cards, names, help, choices) is in this app's store — its value as a raw string, how it
 * is set (and what has to follow at once), how it reads — and the log of changes ("Zuletzt
 * geändert", "Oft gebraucht"). The screens (SettingsActivity) are built from the index; this is
 * the one place that knows the keys.
 */
object SettingsModel {
    /** core settings_index::on::ANDROID. */
    val PLATFORM: UByte = 1u

    val entries: List<FfiSettingsEntry> by lazy { uniffi.n0te_ffi.settingsEntries(PLATFORM, false) }
    private val byKey by lazy { entries.associateBy { it.key } }
    fun entry(key: String): FfiSettingsEntry? = byKey[key]
    val areas by lazy { uniffi.n0te_ffi.settingsAreas(false) }

    /** Whether a setting can be the same on every device ("Gilt für"; core `together::topic_of`). */
    fun syncs(e: FfiSettingsEntry) = e.kind in VALUE_KINDS && uniffi.n0te_ffi.togetherTopicOf(e.key) != null

    /** The kinds of rows that hold a value (they can be reset and logged). */
    val VALUE_KINDS = setOf("switch", "segments", "select", "counter", "slider")

    /**
     * The cards of [area] (or of the topic [parent]) as (title, entries), in the index's order;
     * what [show] refuses goes, and so does a card left empty.
     */
    fun cards(list: List<FfiSettingsEntry>, area: String, parent: String, show: (FfiSettingsEntry) -> Boolean = { true }): List<Pair<String, List<FfiSettingsEntry>>> {
        val out = ArrayList<Pair<String, MutableList<FfiSettingsEntry>>>()
        for (e in list) {
            if (e.area != area || e.parent != parent || !show(e)) continue
            if (out.isNotEmpty() && out.last().first == e.card) out.last().second.add(e) else out.add(e.card to mutableListOf(e))
        }
        return out
    }

    /** What this tablet can't offer right now (left out of the areas and the search). */
    fun shows(e: FfiSettingsEntry): Boolean = when (e.key) {
        "web_block_off" -> Settings.webBlockOff.isNotBlank()
        "spacing" -> Settings.defaultPaper != uniffi.n0te_ffi.FfiBackground.BLANK
        "decor_motion" -> Settings.decorShow
        "handle_hold_ms" -> Settings.handles
        else -> true
    }

    // --- values ----------------------------------------------------------------------------

    private val switches: Map<String, () -> Boolean> = mapOf(
        "guest_frames" to { Settings.guestFrames }, "share_view" to { Settings.shareView }, "remote_frame" to { Settings.remoteFrame },
        "plain_first" to { Settings.plainFirst }, "decor_show" to { Settings.decorShow }, "decor_motion" to { Settings.decorMotion },
        "tool_fill" to { Settings.toolFill }, "pen_only" to { Settings.penOnlyDefault }, "hover_cursor" to { Settings.hoverCursor },
        "write_flow" to { Settings.writeFlow }, "double_tap" to { Settings.doubleTapFit }, "lock_momentum" to { Settings.lockMomentum },
        "shapes" to { Settings.shapes }, "arrows" to { Settings.arrows }, "scribble_erase" to { Settings.scribbleErase },
        "handwriting_search" to { Settings.handwritingSearch }, "formula_center" to { Settings.formulaCenter },
        "side_pages" to { Settings.sidePages }, "handles" to { Settings.handles }, "boards" to { Settings.boards }, "groups" to { Settings.groups },
        "pdf_chapters" to { Settings.pdfChapters }, "snip_paper" to { Settings.snipPaper }, "picture_paper" to { Settings.picturePaper },
        "show_zoom" to { Settings.showZoom }, "page_numbers" to { Settings.pageNumbers }, "main_column" to { Settings.mainColumn },
        "minimap" to { Settings.minimap }, "many_panes" to { Settings.manyPanes },
        "web_desktop" to { Settings.webDesktop }, "web_dark" to { Settings.webDark }, "web_restore" to { Settings.webRestore },
        "web_guests_type" to { Settings.webGuestsType }, "web_block_ads" to { Settings.webBlockAds }, "web_block_cookies" to { Settings.webBlockCookies },
        "web_sources" to { Settings.webSources }, "web_cards" to { Settings.webCards }, "web_mark_snap" to { Settings.webMarkSnap },
        "web_mark_keep" to { Settings.webMarkKeep }, "video_ink_time" to { Settings.videoInkTime }, "video_pause_writing" to { Settings.videoPauseWriting },
        "web_sync_marks" to { Settings.webSyncMarks }, "web_sync_history" to { Settings.webSyncHistory }, "web_lookup" to { Settings.webLookup },
        "update_pre" to { Updater.prerelease }, "left_handed" to { Settings.leftHanded },
        "sounds_on" to { Settings.soundsOn }, "folder_designs" to { Settings.folderDesigns }, "day_night" to { Settings.dayNight },
    )

    /** The pref key a setting is kept under (the paper's spacing has one per kind of paper). */
    fun prefKey(key: String): String = when (key) {
        "spacing" -> when (Settings.defaultPaper) {
            uniffi.n0te_ffi.FfiBackground.GRID -> "grid_size"
            uniffi.n0te_ffi.FfiBackground.DOTS -> "dot_spacing"
            else -> "line_spacing"
        }
        else -> key
    }

    /** [key]'s value as a raw string ("1"/"0" for switches, numbers plainly); null: not a value. */
    fun raw(key: String): String? {
        switches[key]?.let { return if (it()) "1" else "0" }
        return when (key) {
            "palm_mm" -> num(Settings.palmMm)
            "pencil_grain" -> num(Settings.pencilGrain)
            "pencil_softness" -> num(Settings.pencilSoftness)
            "pencil_opacity" -> num(Settings.pencilOpacity)
            "page_gap_v" -> num(Settings.pageGapV)
            "page_gap_h" -> num(Settings.pageGapH)
            "jump_zoom" -> num(Settings.jumpZoom)
            "spacing" -> num(Settings.spacingFor(Settings.defaultPaper))
            "handle_hold_ms" -> Settings.handleHoldMs.toInt().toString()
            "video_back" -> Settings.videoBack.toInt().toString()
            "bars_scope" -> Settings.barsScope
            "gesture_two", "gesture_three", "gesture_pen" -> Settings.gesture(key)
            "pen_button" -> Settings.penButton
            "pen_button2" -> Settings.penButton2
            "pen_eraser_end" -> Settings.penEraserEnd
            "hold_menu" -> Settings.str("hold_menu", "card")
            "paper" -> Settings.defaultPaper.name.lowercase()
            "page_scale" -> Settings.pageScale
            "web_engine" -> Settings.webEngine
            "links_open" -> Settings.linksOpen
            "update_mode" -> Updater.mode
            "update_repo" -> Updater.repo
            "update_token" -> Settings.str("update_token", "")
            "person_name" -> Settings.personName
            "display_name" -> Settings.displayName
            "web_home" -> Settings.webHome
            "pen_id" -> PenNow.name()
            "web_translate_to" -> Settings.webTranslateTo
            "web_say_speed" -> num(Settings.webSaySpeed)
            "night_design" -> Settings.nightDesign
            "night_when" -> Settings.nightWhen
            else -> null
        }
    }

    /** A float as a raw value: no needless ".0". */
    fun num(v: Float): String = if (v == kotlin.math.floor(v) && kotlin.math.abs(v) < 1e6f) v.toInt().toString() else v.toString()

    /**
     * Sets [key] to [raw] and does what has to follow at once (the recogniser loads, the blocker
     * hears, the sync tells the guests …). True when the screen must be drawn anew in another look
     * ("Lesbarkeit zuerst").
     */
    fun apply(ctx: Context, key: String, raw: String): Boolean {
        if (key in switches) {
            val on = raw == "1"
            when (key) {
                "update_pre" -> Settings.set("update_pre", if (on) "1" else "0")
                "share_view" -> SyncHub.setShareView(on)
                "left_handed" -> Settings.setLeftHanded(on)
                else -> Settings.set(key, on)
            }
            when (key) {
                "handwriting_search" -> if (on) Handwriting.check(fetch = true)
                "web_sync_marks", "web_sync_history" -> Browser.changed()
                "web_sources" -> uniffi.n0te_ffi.webSourcesShown(on)
                "web_block_ads", "web_block_cookies" -> WebBlock.configure(ctx)
                "plain_first" -> { Ui.plainFirst = on; return true }
                "sounds_on" -> Sounds.play("toggle")
                "folder_designs", "day_night" -> return Looks.follow(null, ctx)
            }
            return false
        }
        when (key) {
            "palm_mm", "pencil_grain", "pencil_softness", "pencil_opacity", "page_gap_v", "page_gap_h", "jump_zoom", "handle_hold_ms", "video_back", "web_say_speed" ->
                raw.toFloatOrNull()?.let { Settings.set(key, it) }
            "spacing" -> raw.toFloatOrNull()?.let { Settings.set(prefKey(key), it) }
            "paper" -> Settings.set("paper", raw.uppercase())
            "person_name" -> { Settings.set("person_name", raw.trim()); Settings.set("name_asked", true); PersonName.apply() }
            "display_name" -> { Settings.set("display_name", raw.trim()); PersonName.apply() }
            "update_repo", "update_token" -> Settings.set(key, raw.trim())
            "pen_id" -> PenNow.rename(raw)
            "bars_scope" -> Together.setTopic("bars", raw == "all")
            // An undone design change (Zuletzt geändert): the design again, drawn anew.
            "theme" -> { Settings.set("theme", raw); Ui.theme = Themes.byId(raw); Looks.follow(null, ctx); return true }
            "night_design", "night_when" -> { Settings.set(key, raw); return Looks.follow(null, ctx) }
            else -> Settings.set(key, raw)
        }
        if (key.startsWith("pencil_")) Pencil.refresh()
        return false
    }

    /** Back to its default (the key goes from the store); what has to follow, follows. */
    fun reset(ctx: Context, key: String) {
        Settings.remove(prefKey(key))
        when (key) {
            "plain_first" -> Ui.plainFirst = Settings.plainFirst
            "share_view" -> SyncHub.setShareView(Settings.shareView)
            "folder_designs", "day_night", "night_design", "night_when" -> Looks.follow(null, ctx)
            "bars_scope" -> Together.setTopic("bars", false)
            "web_block_ads", "web_block_cookies" -> WebBlock.configure(ctx)
            "web_sources" -> uniffi.n0te_ffi.webSourcesShown(Settings.webSources)
            "web_sync_marks", "web_sync_history" -> Browser.changed()
        }
        if (key.startsWith("pencil_")) Pencil.refresh()
    }

    /** Whether [key] holds a value of its own (Zurücksetzen has something to do). */
    fun changed(key: String) = Settings.has(prefKey(key))

    /** The choices of a selection (the index's, or the ones this app has: search engines). */
    fun choices(e: FfiSettingsEntry): List<Pair<String, String>> = when (e.key) {
        "night_design" -> Themes.all.map { it.id to it.name }
        "web_engine" -> runCatching { uniffi.n0te_ffi.browserEngines().map { it.key to it.name } }.getOrDefault(emptyList())
        else -> e.choices.map { it.value to it.name }
    }

    /** How [raw] reads in a row and in the log ("Radieren", "30 mm", "An"). */
    fun shown(e: FfiSettingsEntry, raw: String): String = shownValue(e.key, e.kind, e.unit, raw, choices(e))

    /** [shown] without the store (JVM-tested). */
    fun shownValue(key: String, kind: String, unit: String, raw: String, choices: List<Pair<String, String>>): String = when (kind) {
        "switch" -> if (raw == "1") "An" else "Aus"
        "select", "segments" -> choices.firstOrNull { it.first == raw }?.second ?: raw
        "counter" -> (raw.toFloatOrNull()?.let { num(it) } ?: raw) + if (unit.isNotEmpty()) " $unit" else ""
        "slider" -> raw.toFloatOrNull()?.let { v ->
            when (key) {
                "jump_zoom" -> if (v <= 0f) "Aus" else "%.0f %%".format(v * 100f)
                // The paper's spacing and the page gaps are kept in page points.
                "spacing" -> "%.1f mm".format(java.util.Locale.GERMANY, v * 0.3528f)
                "page_gap_v", "page_gap_h" -> "%.0f mm".format(v * 0.3528f)
                else -> if (unit == "%") "%.0f %%".format(v * 100f) else num(v) + if (unit.isNotEmpty()) " $unit" else ""
            }
        } ?: raw
        else -> raw
    }

    /** A counter one step on, inside its range; null when it can't go further. */
    fun step(raw: String, delta: Int, min: Float, max: Float, step: Float): String? {
        val v = raw.toFloatOrNull() ?: return null
        // Values from before (a slider) land on the next step.
        val k = kotlin.math.round((v - min) / step)
        val next = (min + (k + delta) * step).coerceIn(min, max)
        return if (kotlin.math.abs(next - v) < 1e-4f) null else num(next)
    }

    // --- the log -----------------------------------------------------------------------------

    private const val LOG = "settings_log"

    /** Sets [key] like [apply] and writes it into the log (with how both values read). */
    fun change(ctx: Context, key: String, raw: String): Boolean {
        val old = raw(key)
        val again = apply(ctx, key, raw)
        val e = entry(key)
        if (old != null && e != null && old != raw && e.kind in VALUE_KINDS) record(key, old, raw, shown(e, old), shown(e, raw))
        return again
    }

    /** Sets [key] to [raw] and logs it as a change from [old] (a slider: the value before it moved). */
    fun changeFrom(ctx: Context, key: String, old: String, raw: String): Boolean {
        val again = apply(ctx, key, raw)
        val e = entry(key)
        if (e != null && old != raw && e.kind in VALUE_KINDS) record(key, old, raw, shown(e, old), shown(e, raw))
        return again
    }

    fun record(key: String, old: String, new: String, was: String, now: String) {
        Settings.set(LOG, uniffi.n0te_ffi.settingsLogRecord(Settings.str(LOG, ""), key, old, new, was, now, System.currentTimeMillis().toULong()))
        // pkg G: "Gilt auf 4 Geräten · Rückgängig" when it is the same everywhere.
        Together.changed(key, old)
    }

    fun changes() = uniffi.n0te_ffi.settingsLogChanges(Settings.str(LOG, ""))

    /** Undoes change [i] exactly: its key gets its old value back, the change leaves the list. */
    fun undo(ctx: Context, i: Int): Boolean {
        val c = changes().getOrNull(i) ?: return false
        Settings.set(LOG, uniffi.n0te_ffi.settingsLogUndo(Settings.str(LOG, ""), i.toUInt()))
        return apply(ctx, c.key, c.old)
    }

    /** "Oft gebraucht": what was changed most, else the core's defaults, only what shows here. */
    fun often(n: Int): List<FfiSettingsEntry> {
        val have = entries.filter { it.kind in VALUE_KINDS && it.parent.isEmpty() && shows(it) }.map { it.key }
        return uniffi.n0te_ffi.settingsOften(Settings.str(LOG, ""), have, n.toUInt()).mapNotNull { entry(it) }
    }

    /** "heute", "gestern", "am Montag" … in this tablet's time zone. */
    fun whenText(at: ULong): String {
        val now = System.currentTimeMillis()
        val offset = java.util.TimeZone.getDefault().getOffset(now) / 60_000
        return uniffi.n0te_ffi.settingsWhen(at, now.toULong(), offset, false)
    }
}
