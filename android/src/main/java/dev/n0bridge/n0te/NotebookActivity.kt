package dev.n0bridge.n0te

import android.content.Intent
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import kotlinx.coroutines.launch
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.ui.graphics.toArgb
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.layout
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiOutlineRow
import java.io.File

/** The selection button's modes, in the order a swipe goes through them. */
private val SELECT_MODES = listOf("free", "rect", "snip", "space")

/** One notebook: the pages ([NotebookView]) with the low-latency ink layer and the tools. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class, androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
/** A text box (or a text page's body) being edited. */
internal class TextEdit(val sheetId: String, val boxId: String, val body: Boolean)

/** Where a dragged outline row would land (data classes: the same place is no new state, so a move
 * by a pixel doesn't recompose every row of the outline). */
internal sealed class Drop {
    /** Between rows: into [parent] (null = main column) at [index], indicator at [lineY]/[depth]. */
    data class Gap(val parent: String?, val index: Int, val depth: Int, val lineY: Float) : Drop()
    /** Onto a group: at its end. */
    data class Into(val group: String) : Drop()
}

/** Sends the lasso selection as an image to the laptop clipboard (through n0bridge). */
/** What the LaTeX dialog is about: the selected handwriting and who read it. */
internal class LatexFound(val sheetId: String, val ids: Set<String>, val bounds: android.graphics.RectF, val engine: String)

class NotebookActivity : ComponentActivity() {

    companion object {
        const val EXTRA_ID = "notebook_id"
        /** Open at this page (sheet id): "Zuletzt bearbeitet" on the start page. */
        const val EXTRA_SHEET = "sheet_id"
        /** Opened by the laptop's LIVE button (the device id). */
        const val EXTRA_LIVE = "live_device"
        /** pkg G: what that page shows (x0, y0, x1, y1 in sheet points): Weitermachen, "Dort öffnen". */
        const val EXTRA_VIEW = "sheet_view"
        /** Shared pictures/PDF (content URIs) to put in once the notebook is open. */
        const val EXTRA_SHARE = "shared_items"
        private val PAPERS = listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte", FfiBackground.CORNELL to "Cornell")
        private const val STATE_PANES = "panes"
        /** Time per frame for drawing outline pictures (the rest wait for the next frame). */
        private const val THUMB_FRAME_MS = 10L
        /** A floating bar and one a rule makes small. */
        private const val SMALL_BAR = 0.84f
        /** How long the zoom rests before text being typed is laid out at its new size. */
        private const val INLINE_SETTLE_MS = 160L
        /** A page being written on gets a new outline picture at most this often (and once the pen rests). */
        private const val THUMB_REST_MS = 1500L
        private const val STATE_CAMERAS = "pane_cameras"
        private val PRESETS get() = Palettes.presets
    }


    // UI state mirrored from the view/model.
    // Pen, highlighter or eraser, colour and width as they were last time (the pen type, the
    // colours and widths themselves are kept in Tools already).
    private var toolState by mutableStateOf(rememberedTool())
    /** Pen and marker each have their inks: picking one of them shows its palettes, colour and width in the bar. */
    private var tool: NotebookView.Tool
        get() = toolState
        set(v) {
            showInks(v)
            // Away from the laser: what it kept fades.
            if (toolState == NotebookView.Tool.LASER && v != NotebookView.Tool.LASER) panes.forEach { it.view.releaseLaser() }
            if (toolState != v) lastTool = toolState
            toolState = v
        }

    private var colorIdx by mutableIntStateOf(Tools.savedColor)

    private var widthIdx by mutableIntStateOf(Tools.savedWidth)
    /** A favourite's colour / width that no slot holds (cleared by picking a slot). */
    private var freeInk by mutableStateOf<Int?>(null)
    private var freeWidth by mutableStateOf<Float?>(null)


    private var nbToolsSaved = ""


    /**
     * The bar's colours and widths become [t]'s (the pen's or the marker's; other tools keep the
     * last ones): the colour and width in use now stay with the inks they belong to.
     */
    private fun showInks(t: NotebookView.Tool) {
        val marker = when (t) { NotebookView.Tool.MARKER -> true; NotebookView.Tool.PEN -> false; else -> return }
        showInks(marker)
    }

    private fun showInks(marker: Boolean) {
        if (marker == Tools.markerShown) return
        Tools.shown.let { it.color = colorIdx; it.width = widthIdx; it.free = freeInk; it.freeWidth = freeWidth }
        Tools.markerShown = marker
        Tools.shown.let { colorIdx = it.color.coerceIn(0, 5); widthIdx = it.width.coerceIn(0, 3); freeInk = it.free; freeWidth = it.freeWidth }
    }

    /** This notebook's last pen, colour, width, pen type and palette (else the last ones anywhere). */
    private fun restoreNotebookTools(id: String) {
        val f = Settings.str("nb_tools_$id", "").split('|')
        if (f.size < 5) return
        tool = parseTool(f[0])
        // Whose inks the colour and width are (before 0.49: the tool's, there was one set).
        if (f.size > 5) showInks(f[5] == "1")
        f[4].toIntOrNull()?.let { Tools.choosePalette(it) }
        f[1].toIntOrNull()?.let { colorIdx = it.coerceIn(0, Tools.inks.size - 1) }
        f[2].toIntOrNull()?.let { widthIdx = it.coerceIn(0, Tools.widths.size - 1) }
        runCatching { Tools.choosePen(PenType.valueOf(f[3])) }
        nbToolsSaved = Settings.str("nb_tools_$id", "")
    }


    private fun parseTool(name: String?): NotebookView.Tool = when (name) {
        "MARKER" -> if (Settings.toolMarker) NotebookView.Tool.MARKER else NotebookView.Tool.PEN
        "ERASER" -> NotebookView.Tool.ERASER
        else -> NotebookView.Tool.PEN
    }


    private fun rememberedTool(): NotebookView.Tool = when (Tools.savedTool) {
        "MARKER" -> if (Settings.toolMarker) NotebookView.Tool.MARKER else NotebookView.Tool.PEN
        "ERASER" -> NotebookView.Tool.ERASER
        else -> NotebookView.Tool.PEN // lasso, ruler, laser, text: chosen for a moment, not to start with
    }

    private var penOnly by mutableStateOf(Settings.penOnlyDefault)

    private var tick by mutableIntStateOf(0) // bumps when presets change, so swatches redraw

    private var settingsOpen = false
    /** The bar's editor open over the notebook (held on the bar's empty spot or its ⚙). */
    private var barEditing by mutableStateOf(false)
    // 1.0 (pkg L): the bar (core bars.rs). The tool before this one ("Letztes Werkzeug").
    private var lastTool = NotebookView.Tool.PEN
    /** The bar that shows (by hand or by a rule). */
    private var shownBar by mutableStateOf("")
    private val barDef get() = Settings.bars.bars.let { l -> l.firstOrNull { it.id == shownBar } ?: l.firstOrNull { it.id == Settings.bars.active } ?: l.first() }
    /** Folded or open against what the bar is set to (null: as set). */
    private var barFold by mutableStateOf<Boolean?>(null)
    /** The pen writes: a bar set to go away for it is gone; how far a floating one gave way (px). */
    private var barAway by mutableStateOf(false)
    private var barDodge by androidx.compose.runtime.mutableFloatStateOf(0f)
    /** The room a bar at the foot or a side takes from the pages' controls (root px): left, right, bottom. */
    private var barRoom by mutableStateOf(Triple(0f, 0f, 0f))
    /** The button last tapped and when; the width shown while a pen button is pulled (and at which). */
    private var barTapped: Pair<String, Long>? = null
    private var barPull by mutableStateOf<Pair<String, Float>?>(null)
    /** The pen as it was before a button with a pen of its own lent its. */
    private var plainPen: Tools.Favourite? = null
    private val fingerTaps by lazy { uniffi.n0te_ffi.FingerTaps() }
    private val penTaps by lazy { uniffi.n0te_ffi.PenTaps() }
    /** The pen's touch: when, where, how far it went; the undo step on top before the first of two taps. */
    private var penDown: Triple<Long, androidx.compose.ui.geometry.Offset, Float>? = null
    private var undoTop: Any? = null
    private var undoTopAt = 0L
    private val barBack = Runnable { barAway = false; barDodge = 0f }
    /** The default paper when the settings were opened (new pages follow it only when it changed). */
    private var paperBeforeSettings = Settings.defaultPaper

    /** Following the laptop's view (its device id). */
    private var following by mutableStateOf<String?>(null)

    /** The laptop was asked to follow this view. */
    private var laptopFollows by mutableStateOf(false)


    private var themeId = Ui.theme.id
    /** The notebook's folder, for its own design. */
    private var designFolder: String? = null

    /** Something is on the ink clipboard (shows "Einfügen"). */
    private var canPaste by mutableStateOf(N0te.clip != null)
    /** "Einfügen" chosen while the cut-out was still being taken: done when it is (either pane). */
    private var afterSnip: (() -> Unit)? = null

    private var rulerOn by mutableStateOf(false)
    /** Which instrument the ruler button lays down (Settings.instrument). */
    private var instrument by mutableIntStateOf(Settings.instrument)

    /** A picture from the gallery or files: upright, JPEG on white, onto the page in view. */
    private val pickImage = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.GetContent()) { uri ->
        val p = pickFor?.takeIf { it in panes } ?: active ?: return@registerForActivityResult
        pickFor = null
        if (uri == null) { p.pickAt = null; return@registerForActivityResult }
        p.status = "Bild wird eingefügt …"
        N0te.background({
            val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: error("nicht lesbar")
            val (jpeg, w, h) = Images.prepare(bytes) ?: error("kein Bild")
            Triple(N0te.library.putBlob(jpeg), w, h)
        }) { r ->
            p.status = null
            val at = p.pickAt.also { p.pickAt = null }
            if (p !in panes) return@background
            r.onSuccess { (blob, w, h) -> tool = NotebookView.Tool.LASSO; applyTools(); if (at != null) p.view.insertImageAt(blob, w, h, at.x, at.y) else p.view.insertImage(blob, w, h) }
                .onFailure { p.flash("Bild einfügen fehlgeschlagen: ${it.message}") }
        }
    }

    // --- pkg2 V: video notes (Video.kt, VideoUi.kt, VideoNotes.kt) ------------------------------

    /** The screen's root (the player's web view goes into it, under the controls). */
    private lateinit var rootFrame: FrameLayout
    /** The video player (one per screen), made when first used. */
    private var player by mutableStateOf<VideoPlayer?>(null)
    /** "Videodatei einfügen": as a video page in this format (null: only into the player). */
    private var videoFileFormat: String? = null

    /** pkg2 D: a download card's button: "attach" (In dieses Notizbuch), "page" (Als Video-Seite), "player" (Im Mini-Player). */
    private fun downloadAction(j: VideoJob, what: String) {
        if (what == "attach") { attachDownload(j); return }
        val (nb, id) = j.attached ?: return
        val pl = ensurePlayer()
        if (what == "page") videoHost.pane(nb)?.let { vp -> pl.videoPage(vp, id, "a4") { pl.open(nb, id) } } else pl.open(nb, id)
    }

    /** pkg2 D: a finished download into its target notebook (a video's panel started it) or the active one. */
    private fun attachDownload(j: VideoJob) {
        val pane = j.target?.first?.let { t -> panes.firstOrNull { it.nbId == t } }?.videoPane() ?: active?.videoPane()
        if (pane == null) { act.flash("Öffne zuerst das Notizbuch, in das das Video soll"); return }
        // From a video's panel: the player shows that video again, now from the file.
        VideoDl.attach(j, pane) { id -> if (j.target != null && player?.video?.id == id) ensurePlayer().open(pane.nbId, id) }
    }

    private val videoHost = object : VideoHost {
        override val activity: android.app.Activity get() = this@NotebookActivity
        override fun pane(nbId: String): VideoPane? = panes.firstOrNull { it.nbId == nbId }?.videoPane()
        override fun activePane(): VideoPane? = active?.videoPane()
        override fun openWeb(url: String) { this@NotebookActivity.openWeb(act, url) }
        override fun flash(text: String) { act.flash(text) }
        override fun top(): Float = toolbarBottom + 12f * resources.displayMetrics.density
    }

    private fun ensurePlayer(): VideoPlayer = player ?: VideoPlayer(videoHost, rootFrame).also { pl ->
        pl.onPickFile = { videoFileFormat = null; pickVideo.launch(arrayOf("video/*", "audio/*")) }
        player = pl
    }

    /** A video name and "Weiter bei" for the frames on the pages (read at most every 2 s per video). */
    private val videoLabels = HashMap<String, Pair<Pair<String, Double>?, Long>>()

    private val pickVideo = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.OpenDocument()) { uri ->
        val p = act
        val format = videoFileFormat
        videoFileFormat = null
        if (uri == null) return@registerForActivityResult
        val vp = p.videoPane() ?: return@registerForActivityResult
        ensurePlayer().addFile(vp, uri, format != null, format ?: uniffi.n0te_ffi.videoPageFormats().first())
    }

    /** The player's keys with a keyboard (as on the laptop): Alt+K pause, Alt+J/L ±5 s, Alt+,/. speed, Alt+T chip, Alt+S still, Alt+W Wichtig; the media key. */
    private fun videoKey(event: android.view.KeyEvent): Boolean {
        val pl = player?.takeIf { it.isOpen } ?: return false
        if (act.textEdit != null || currentFocus is android.widget.EditText) return false
        val k = event.keyCode
        val media = k == android.view.KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
        if (!media && !(event.isAltPressed && !event.isCtrlPressed)) return false
        val run: (() -> Unit) = when {
            media -> ({ pl.toggle() })
            k == android.view.KeyEvent.KEYCODE_K -> ({ pl.toggle() })
            k == android.view.KeyEvent.KEYCODE_J -> ({ pl.skip(-5.0) })
            k == android.view.KeyEvent.KEYCODE_L -> ({ pl.skip(5.0) })
            k == android.view.KeyEvent.KEYCODE_COMMA -> ({ pl.speed(false) })
            k == android.view.KeyEvent.KEYCODE_PERIOD -> ({ pl.speed(true) })
            k == android.view.KeyEvent.KEYCODE_T -> ({ pl.chip() })
            k == android.view.KeyEvent.KEYCODE_S -> ({ pl.still() })
            k == android.view.KeyEvent.KEYCODE_W -> ({ pl.mark() })
            else -> return false
        }
        if (event.action == android.view.KeyEvent.ACTION_DOWN && event.repeatCount == 0) run()
        return true
    }

    private val pickPdf = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.OpenDocument()) { uri ->
        val p = pickFor?.takeIf { it in panes } ?: active ?: return@registerForActivityResult
        pickFor = null
        if (uri == null) return@registerForActivityResult
        p.importPdfUri(uri)
    }

    /** A page's file field: the file chosen in the system's picker goes to the page (pkg2 T). */
    private val pickForPage = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()) { r ->
        val a = webFileAsk ?: return@registerForActivityResult
        webFileAsk = null
        a.answer(android.webkit.WebChromeClient.FileChooserParams.parseResult(r.resultCode, r.data))
    }

    /** The notebook as a `.n0te` file where the system's save dialog said (the pane that asked for it). */
    private val saveBundle = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.CreateDocument(NotebookFile.MIME)) { uri ->
        val p = pickFor?.takeIf { it in panes } ?: active ?: return@registerForActivityResult
        pickFor = null
        if (uri == null) return@registerForActivityResult
        // Written behind what is still being saved (both on the one I/O thread).
        p.model?.flush()
        p.status = "Speichere Notizbuch …"
        NotebookFile.save(this, p.nbId, p.title, uri) { r ->
            p.status = null
            p.flash(r.fold({ "Als .n0te gespeichert" }, { "Export fehlgeschlagen: ${it.message}" }))
        }
    }

    /** Which way the last swipe went (the content slides that way). */
    private var paletteDir by mutableIntStateOf(1)

    private var eraserDir by mutableIntStateOf(1)


    private var selectDir by mutableIntStateOf(1)

    /** The page of favourites the bar shows, and the way the last swipe went. */
    private var favPage by mutableIntStateOf(0)
    private var favDir by mutableIntStateOf(1)

    /** The selection tool's mode (Settings.selectMode), as state: the button follows the menu. */
    private var selectMode by mutableStateOf(Settings.selectMode)

    /** The eraser's mode (Settings.eraserArea), as state: the button follows the menu. */
    private var eraserArea by mutableStateOf(Settings.eraserArea)


    // --- the panes: one notebook, or two side by side ------------------------------------------

    /** The notebooks on screen, left to right (top to bottom when upright): one or two. */
    private val panes = androidx.compose.runtime.mutableStateListOf<Pane>()
    /** The pane the toolbar works on: the one touched last. */
    private var active by mutableStateOf<Pane?>(null)
    /** ★: the pane the laptop follows and shows, where the laser and summons go. */
    private var mainPane by mutableStateOf<Pane?>(null)
    /** A pane shown alone for a while (⤢); the other stays open behind it. */
    private var maxed by mutableStateOf<Pane?>(null)
    /** The first pane's share of the room. */
    private var split by androidx.compose.runtime.mutableFloatStateOf(0.5f)
    /** While the divider is dragged towards an edge: the pane that would close (or -1). */
    private var closingPane by mutableIntStateOf(-1)
    /** Where the panes are (px, window coordinates), in [panes] order. */
    private var paneRects by mutableStateOf<List<Area>>(emptyList())
    /** The split's places (slot order: left / top first): the panes' and the web page's. */
    private var slotRects by mutableStateOf<List<Area>>(emptyList())
    /** A web page beside the notebook (a link followed in a PDF), or null; [webRect]: where. */
    private var web by mutableStateOf<WebPane?>(null)
    private var webRect by mutableStateOf(Area.NONE)
    /** As a guest: the page the owner shares, beside the notebook in the web page's place (WebShare.kt), or null. */
    private var seen by mutableStateOf<SharedPage?>(null)
    /** Shares closed here by hand (✕): not opened again by themselves, a chip offers them. */
    private val seenClosed = HashSet<ULong>()
    /** Invites per notebook (any; any with write rights), asked when a web page opens: who could see it shared. */
    private var webInvites by mutableStateOf<Map<String, Boolean>>(emptyMap())
    private var webShareAsk by mutableStateOf<WebPane?>(null)
    /** What stands in the split's other place (the web page, or the shared one) and which place it is. */
    private val sideView: View? get() = web?.container ?: seen?.container
    private val sideSlot: Int get() = web?.slot ?: seen?.slot ?: 1
    /** The shared toolbar's bounds: touching it doesn't change the active pane. */
    private var toolbarRect: androidx.compose.ui.geometry.Rect? = null

    /** A colour dragged out of the tool bar (to fill a closed area): which, and where the finger is (root px). */
    private data class ColorDrop(val color: Int, val at: androidx.compose.ui.geometry.Offset)
    private var colorDrop by mutableStateOf<ColorDrop?>(null)

    /** The dragged colour let go: the closed area under the finger fills with it (nothing on the bar). */
    private fun dropColor() {
        val d = colorDrop ?: return
        colorDrop = null
        if (toolbarRect?.contains(d.at) == true) return
        val i = paneRects.indexOfFirst { it.contains(d.at.x.toInt(), d.at.y.toInt()) }
        val p = panes.getOrNull(i) ?: return
        val r = paneRects[i]
        if (p.readOnly) { p.flash("Nur lesen: hier wird nichts gefüllt"); return }
        activate(p)
        p.view.dropFill(d.at.x - r.left, d.at.y - r.top, d.color, Settings.fillHatch)
    }
    private var toolbarBottom by androidx.compose.runtime.mutableFloatStateOf(0f)
    private lateinit var splitLayout: SplitLayout

    /** Pages are shown to others now: nothing of friends appears. */
    val presenting get() = panes.any { it.slides != null }
    /** There is room for a friend's small message (FriendsQuick.kt). */
    var quickFits = true
        private set
    /** Friends beside the notebook (FriendsSide.kt). */
    private lateinit var side: FriendsSide

    /** A jump from a conversation: in the pane that shows [nb], else [nb] comes into the main one; then the spot lights up. */
    private fun friendSpot(nb: String, sheet: String, at: List<Float>) {
        if (at.size >= 2) FriendsSpot.next = FriendsSpot(nb, sheet, at[0], at[1])
        val p = panes.firstOrNull { it.nbId == nb }
        if (p == null) { mainPane?.let { replacePane(it, nb, sheet.ifEmpty { null }) }; showAlone(null); return }
        if (maxed != null && maxed !== p) showAlone(null)
        p.friendJump(sheet)
    }
    /** The pane that asked for a picture or a PDF (the answer goes there). */
    private var pickFor: Pane? = null
    private val act: Pane get() = active ?: panes.first()
    /** More than two panes (settings): how the room is cut (core panes as text; "" the usual split), the cuts as laid out, the next pane's key. */
    private var cuts by mutableStateOf("")
    private var gridCuts by mutableStateOf<List<uniffi.n0te_ffi.FfiPaneCut>>(emptyList())
    private var paneKeys = 1L
    private val isSplit get() = panes.size > 1 && maxed == null
    /** A divider on screen (two panes, or a web page beside): the chips are in its menu then, not over the pages. */
    private val divided get() = isSplit || sideView != null
    /** The divider's menu (a tap on the divider), at that root point, or null. */
    private var dividerAt by mutableStateOf<androidx.compose.ui.geometry.Offset?>(null)

    private val syncListener: (uniffi.n0te_ffi.FfiSyncEvent) -> Unit = { e -> onSync(e) }
    /** Remote changes per notebook when paused (see [SyncHub.remoteChangeCount]). */
    private val remoteSeen = HashMap<String, Int>()
    private val handwritingListener: () -> Unit = {
        tick++
        if (Handwriting.ready) panes.mapNotNull { it.model }.distinct().forEach { it.indexAll() }
    }
    private val redraw: () -> Unit = { panes.forEach { it.view.invalidate() } }
    /** A picture arrived (decoded): the pages and the outline's page pictures that lacked it. */
    private val redrawPictures: () -> Unit = { panes.forEach { it.view.invalidate(); it.thumbTick++ } }
    private val redrawPlots: () -> Unit = { panes.forEach { it.view.invalidate() }; tick++ }

    override fun onCreate(savedInstanceState: Bundle?) {
        val createdAt = android.os.SystemClock.uptimeMillis()
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        // A folder's own design (and the night's) from the first frame.
        designFolder = if (Settings.folderDesigns) intent.getStringExtra(EXTRA_ID)?.let { runCatching { N0te.library.loadNotebook(it).use { nb -> nb.folder() } }.getOrNull() } else null
        Looks.follow(designFolder, this)
        themeId = Ui.theme.id
        Themes.applyWindow(this)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.navigationBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
        val id = intent.getStringExtra(EXTRA_ID) ?: return finish()
        // The remembered pen / highlighter / eraser, colour and width from the start (this
        // notebook's, else the last ones used anywhere).
        restoreNotebookTools(id)
        splitLayout = SplitLayout(this).apply {
            gap = (resources.displayMetrics.density * 6).toInt()
            setBackgroundColor(android.graphics.Color.BLACK)
            onLaidOut = { r ->
                if (r != slotRects) slotRects = r
                // With a web page (or a shared one) beside: the notebook has the other place.
                val side = sideView
                val mine = if (side != null && r.size == 2) listOf(r[1 - sideSlot]) else r
                if (mine != paneRects) paneRects = mine
                val wr = if (side != null) r.getOrElse(sideSlot) { Area.NONE } else Area.NONE
                if (wr != webRect) webRect = wr
            }
            keys = { panes.map { it.key } }
            onCuts = { c -> if (c != gridCuts) gridCuts = c }
            // Each pane's container in its pane's place (swapping changes the panes' order only).
            slotOf = { v ->
                val side = sideView
                if (side != null && v === side) sideSlot
                else panes.indexOfFirst { it.container === v }.let { i -> if (side != null && i == 0) 1 - sideSlot else i }
            }
        }
        // The design's type for all of it (the sidebar, dialogs and the status line had the system font).
        val chrome = ComposeView(this).apply { setContent { N0teType { Chrome() } } }
        side = FriendsSide(this, now = { active?.friendly }, jump = { nb, sheet, at -> friendSpot(nb, sheet, at) })
        setContentView(FrameLayout(this).also { rootFrame = it }.apply {
            addView(splitLayout, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            // The keyboard: keep the cursor above it.
            androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(this) { v, insets ->
                panes.forEach { p -> if (p.inlineReady) p.inline.post { p.keepCursorVisible() } }
                androidx.core.view.ViewCompat.onApplyWindowInsets(v, insets)
            }
            addView(chrome, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        })
        PdfTiles.listener = redraw
        Images.listener = redrawPictures
        Plots.listener = redrawPlots
        // Handwriting search: the recogniser's model (loaded once over Wi-Fi); once it is
        // there, the notebooks' pages are read in the background.
        Handwriting.onChange(handwritingListener)
        if (Settings.handwritingSearch) Handwriting.check(fetch = true)
        // pkg2 V: the frames' names on the pages.
        VideoNotes.labelOf = { id ->
            val now = android.os.SystemClock.uptimeMillis()
            videoLabels[id]?.takeIf { now - it.second < 2000 }?.first ?: panes.firstNotNullOfOrNull { p -> runCatching { p.model?.nb?.video(id) }.getOrNull() }
                ?.let { it.name to it.resumeAt }.also { videoLabels[id] = it to now }
        }
        // Rebuilt (the system ended the app while away): the same panes again.
        val saved = SplitGeometry.readState(savedInstanceState?.getString(STATE_PANES))
        if (saved != null) {
            split = saved.fraction
            splitLayout.fraction = split
            val cams = savedInstanceState?.getStringArrayList(STATE_CAMERAS).orEmpty()
            saved.ids.forEachIndexed { i, nb -> addPane(Pane(nb, null, null, null, cams.getOrNull(i)?.takeIf { it.isNotEmpty() })) }
            mainPane = panes.getOrNull(saved.main) ?: panes.first()
            active = panes.getOrNull(saved.active) ?: panes.first()
        } else {
            val first = Pane(id, intent.getStringExtra(EXTRA_SHEET), intent.getStringArrayListExtra(EXTRA_SHARE), intent.getStringExtra(EXTRA_LIVE), null)
            first.startView = intent.getFloatArrayExtra(EXTRA_VIEW)
            addPane(first)
            mainPane = first
            active = first
            // Frame times for performance work (adb only, see PerfBench).
            intent.getStringExtra(PerfBench.EXTRA)?.let { PerfBench.start(this, first.view, intent.getStringExtra(EXTRA_SHEET), it, createdAt) }
        }
        // Only for the first opening (not again when rebuilt).
        intent.removeExtra(EXTRA_SHEET)
        intent.removeExtra(EXTRA_SHARE)
        intent.removeExtra(EXTRA_LIVE)
        intent.removeExtra(EXTRA_VIEW)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (panes.isEmpty()) return
        outState.putString(STATE_PANES, SplitGeometry.saveState(panes.map { it.nbId }, panes.indexOf(mainPane).coerceAtLeast(0), panes.indexOf(active).coerceAtLeast(0), split))
        outState.putStringArrayList(STATE_CAMERAS, ArrayList(panes.map { it.view.cameraState() ?: "" }))
    }

    /** Presenting a pane: it alone over the whole screen, the system bars away (a swipe brings them back for a moment). */
    private var maxedBeforePresent: Pane? = null
    private fun presentPane(p: Pane, on: Boolean) {
        val c = androidx.core.view.WindowCompat.getInsetsController(window, window.decorView)
        if (on) {
            maxedBeforePresent = maxed
            if (panes.size > 1) showAlone(p)
            c.systemBarsBehavior = androidx.core.view.WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            c.hide(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        } else {
            if (panes.size > 1) showAlone(maxedBeforePresent)
            c.show(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        }
    }

    /** A keyboard or a presenter in slide mode: Bild↓ / → / space on, Bild↑ / ← back, Esc leaves. */
    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean {
        if (videoKey(event)) return true // pkg2 V
        val a = active
        val s = a?.slides
        if (a != null && s != null && a.textEdit == null) {
            val k = Slides.key(event.keyCode)
            if (k != null) {
                if (event.action == android.view.KeyEvent.ACTION_DOWN) { if (k == 0) a.stopSlides(s.present) else a.turnSlide(k) }
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    @Deprecated("predictive back handled by the toolbar")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        if (panes.isEmpty()) return super.onBackPressed()
        val a = act
        if (a.graph == null && a.slides == null && side.back()) return
        a.graph?.let { g -> if (g.keys.active != null) { g.keys.active = null; return } }
        // A graph being edited: back finishes it (kept). It used to close the notebook and the edits were gone.
        if (a.graph != null) { a.finishGraph(true); return }
        a.slides?.let { s -> a.stopSlides(s.present); return }
        if (a.view.board != null) { a.view.exitBoard(); return }
        // Followed a link in a PDF: back goes back to where it was.
        if (a.view.linkBack()) return
        // Two notebooks: back first shows one alone again, then closes the second.
        if (maxed != null) { showAlone(null); return }
        if (panes.size > 1) { closePane(panes.first { it !== mainPane }); return }
        super.onBackPressed()
    }

    override fun onResume() {
        super.onResume()
        web?.resume()
        player?.resume() // pkg2 V
        VideoDl.attacher = { j -> attachDownload(j) } // pkg2 D
        panes.forEach { it.livePages.paused = false }
        // Einstellungen › Browser may have changed meanwhile.
        web?.applyPrefs(webDarkNow(), Settings.webDesktop)
        // pkg2 K: marking's switches too.
        web?.let { it.markSnap = Settings.webMarkSnap; it.markKeep = Settings.webMarkKeep }
        seen?.let { SyncHub.webWatch(it.notebook, true) }
        SyncHub.listen(syncListener)
        SyncHub.refreshGuests()
        togetherHere(true)
        // Changed elsewhere while paused (nobody listened): read it now, not only at the next change.
        for (m in panes.mapNotNull { it.model }.distinct()) {
            val id = panes.first { it.model === m }.nbId
            if (remoteSeen[id]?.let { it != SyncHub.remoteChangeCount(id) } == true) m.refreshFromDisk(true, emptyList()) { ids -> panes.filter { it.model === m }.forEach { it.reloaded(ids) } }
        }
        publishOpen()
        SyncHub.openHere = { nb, device -> openFromOutside(nb, device) }
        BarTimer.say = { act.flash(it) }
        // The laptop's "Auf dem Tablet daneben öffnen": that page beside the active pane.
        SyncHub.openBesideHere = { nb, sheet -> openBeside(act, nb, sheet); act.flash("Der Laptop zeigt hier eine Seite daneben"); true }
        Looks.follow(designFolder, this)
        if (Ui.theme.id != themeId) { recreate(); return }
        canPaste = N0te.clip != null
        if (settingsOpen) {
            // Back from the settings: apply what changed.
            settingsOpen = false
            settingsTaken()
        }
    }

    /** Settings changed in Einstellungen, or on another device (pkg G): taken over here. */
    private fun settingsTaken() {
        keepToolsInBar()
        Pencil.refresh()
        // Only when the default changed there: else every visit reset a grid notebook's new pages to lines.
        if (Settings.defaultPaper != paperBeforeSettings) panes.forEach { it.newPaper = Settings.defaultPaper }
        panes.mapNotNull { it.model }.distinct().forEach { it.relayout() }
        applyTools()
        tick++
        panes.forEach { it.view.invalidate() }
    }

    // --- pkg G: own devices working together (Together.kt) ------------------------------------

    override fun onUserInteraction() { super.onUserInteraction(); Together.touched() }

    /** In front ([on]): where this tablet is, places to show, settings and copies from other devices. */
    private fun togetherHere(on: Boolean) {
        Together.where = if (on) ({ mainPane?.place() }) else null
        Together.showHere = if (on) ({ p -> showPlace(p) }) else null
        Together.applied = if (on) ({ settingsTaken(); paperBeforeSettings = Settings.defaultPaper; web?.applyPrefs(webDarkNow(), Settings.webDesktop) }) else null
        if (on && Together.missed && !settingsOpen) { Together.missed = false; Together.applied?.invoke() }
        Together.writing = if (on) ({ panes.any { it.view.penBusy } }) else null
        Together.pasted = if (on) ({ canPaste = N0te.clip != null }) else null
    }

    /** Shows a place of a notebook open here (or, with two panes, opens it in the main one). */
    private fun showPlace(p: uniffi.n0te_ffi.FfiPlace): Boolean {
        val open = panes.firstOrNull { it.nbId == p.notebook }
        if (open != null) { showAlone(maxed?.let { open }); open.goTo(p.sheet, p.viewport.toFloatArray()); return true }
        val m = mainPane?.takeIf { panes.size > 1 } ?: return false
        replacePane(m, p.notebook, p.sheet.ifEmpty { null })
        mainPane?.startView = p.viewport.toFloatArray()
        showAlone(null)
        return true
    }

    /** Two views together began or ended: following one way ends; the big page and the writing surface fold their outline. */
    private var outlineWas = false
    private fun pairChanged(now: Together.Pair?) {
        if (now != null) { following = null; laptopFollows = false; panes.forEach { it.view.followDevice = it.ledBy } }
        val p = panes.firstOrNull { it.nbId == now?.notebook } ?: mainPane ?: return
        if (now != null && now.role != Together.MUTUAL) { outlineWas = outlineWas || p.sidebar; p.sidebar = false }
        else if (outlineWas) { outlineWas = false; p.sidebar = true }
        p.view.pushPresence()
    }

    /** A tool whose button was taken out of the bar isn't kept on: the pen instead. */
    private fun keepToolsInBar() {
        if (!Settings.toolMarker && tool == NotebookView.Tool.MARKER) tool = NotebookView.Tool.PEN
        if (!Settings.toolLasso && tool == NotebookView.Tool.LASSO) tool = NotebookView.Tool.PEN
        if (!Settings.toolRuler) rulerOn = false
        if (!Settings.toolLaser && tool == NotebookView.Tool.LASER) tool = NotebookView.Tool.PEN
        if (!Settings.toolTape && tool == NotebookView.Tool.TAPE) tool = NotebookView.Tool.PEN
    }

    /** A gesture's action (core bars::GESTURE_ACTIONS). */
    private fun gestureAction(what: String) {
        when (what) {
            "undo" -> act.model?.undo()
            "redo" -> act.model?.redo()
            "last" -> { tool = lastTool; applyTools(); tick++ }
            "eraser" -> { tool = if (tool == NotebookView.Tool.ERASER) lastTool else NotebookView.Tool.ERASER; applyTools(); tick++ }
            "bar" -> { val now = barFold ?: barDef.folded; barFold = if (now != barDef.folded) null else !now }
        }
    }

    /** Every touch before anything else sees it: fingers tapped together, the pen (the bar gives way, tapped twice). */
    private fun barTouches(ev: android.view.MotionEvent) {
        val a = active
        if (a == null || a.graph != null || barEditing) { fingerTaps.cancel(); return }
        val i = ev.actionIndex
        val t = ev.eventTime.toULong()
        val pen = ev.getToolType(i) == android.view.MotionEvent.TOOL_TYPE_STYLUS
        val x = ev.getX(i); val y = ev.getY(i)
        fun onPage(): Boolean {
            if (toolbarRect?.contains(androidx.compose.ui.geometry.Offset(x, y)) == true) return false
            val k = paneRects.indexOfFirst { it.contains(x.toInt(), y.toInt()) }.takeIf { it >= 0 } ?: return false
            return !(panes.getOrNull(k)?.sidebar == true && x - paneRects[k].left < 330 * resources.displayMetrics.density)
        }
        when (ev.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN, android.view.MotionEvent.ACTION_POINTER_DOWN -> {
                if (pen) {
                    fingerTaps.cancel()
                    if (onPage() && ev.buttonState == 0) { penDown = Triple(ev.eventTime, androidx.compose.ui.geometry.Offset(x, y), 0f); barPen(true, x, y) }
                } else if (onPage()) fingerTaps.down(ev.getPointerId(i).toULong(), x, y, t) else fingerTaps.cancel()
            }
            android.view.MotionEvent.ACTION_MOVE -> for (k in 0 until ev.pointerCount) {
                val at = androidx.compose.ui.geometry.Offset(ev.getX(k), ev.getY(k))
                if (ev.getToolType(k) == android.view.MotionEvent.TOOL_TYPE_STYLUS) penDown?.let { d -> penDown = d.copy(third = maxOf(d.third, (at - d.second).getDistance())); barPen(true, at.x, at.y) }
                else fingerTaps.moved(ev.getPointerId(k).toULong(), at.x, at.y, android.view.ViewConfiguration.get(this).scaledTouchSlop.toFloat())
            }
            android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_POINTER_UP -> if (pen) penDown?.let { d ->
                penDown = null
                barPen(false, x, y)
                penTapped(d, ev.eventTime)
            } else when (fingerTaps.up(ev.getPointerId(i).toULong(), t).toInt()) {
                2 -> gestureAction(Settings.gesture("gesture_two"))
                3 -> gestureAction(Settings.gesture("gesture_three"))
            }
            android.view.MotionEvent.ACTION_CANCEL -> { fingerTaps.cancel(); if (penDown != null) { penDown = null; barPen(false, 0f, 0f) } }
        }
    }

    /** The pen is down at a root point (or lifted): the bar goes away or gives way, and comes back a little later. */
    private fun barPen(down: Boolean, x: Float, y: Float) {
        N0te.main.removeCallbacks(barBack)
        if (!down) { if (barAway || barDodge != 0f) N0te.main.postDelayed(barBack, 900); return }
        val d = barDef
        barAway = d.hideWriting
        // Opened to use one thing: it folds again.
        if (d.folded && barFold == false) barFold = null
        val r = toolbarRect
        if (d.place == "float" && !d.hideWriting && r != null) {
            val near = 48f * resources.displayMetrics.density
            val h = window.decorView.height.toFloat()
            val move = uniffi.n0te_ffi.barsDodge(r.left, r.top - barDodge, r.width, r.height, x, y, near, h)
            if (move != 0f || !r.inflate(near).contains(androidx.compose.ui.geometry.Offset(x, y))) barDodge = move
        }
    }

    /** The pen lifted: two short taps on one spot are a gesture; the dots they left are taken back. */
    private fun penTapped(d: Triple<Long, androidx.compose.ui.geometry.Offset, Float>, now: Long) {
        val what = Settings.gesture("gesture_pen")
        if (what == "none" || tool !in listOf(NotebookView.Tool.PEN, NotebookView.Tool.MARKER, NotebookView.Tool.ERASER, NotebookView.Tool.LASSO)) return
        val m = act.model ?: return
        // (Strokes land a moment after the pen lifted: what is on top now was there before this tap.)
        if (d.first - undoTopAt > 600) undoTop = m.undoTop()
        undoTopAt = now
        val slop = 4f * resources.displayMetrics.density
        if (!penTaps.touch(d.first.toULong(), now.toULong(), d.second.x, d.second.y, d.third, slop)) return
        undoTopAt = 0L
        val before = undoTop
        fun back(tries: Int) {
            if (m.undoTop() === before && tries > 0) { N0te.main.postDelayed({ back(tries - 1) }, 80); return }
            m.undoTo(before, 2)
            gestureAction(what)
        }
        N0te.main.postDelayed({ back(3) }, 120)
    }

    override fun onPause() {
        BarTimer.say = null
        VideoDl.attacher = null // pkg2 D
        if (isFinishing && laptopFollows) {
            SyncHub.laptop?.let { SyncHub.setFollow(it.id, false) }
            laptopFollows = false
        }
        SyncHub.unlisten(syncListener)
        togetherHere(false)
        web?.pause()
        player?.pause() // pkg2 V
        // Away: no pictures of a shared page meanwhile (they come again with the newest).
        seen?.let { SyncHub.webWatch(it.notebook, false) }
        remoteSeen.clear()
        for (p in panes) remoteSeen[p.nbId] = SyncHub.remoteChangeCount(p.nbId)
        if (SyncHub.openNotebook == mainPane?.nbId) SyncHub.openNotebook = null
        if (SyncHub.openNotebooks == panes.map { it.nbId }.toSet()) SyncHub.openNotebooks = emptySet()
        // Closed for good (not just paused): the owner of a joined notebook hears it at once.
        if (isFinishing) SyncHub.closedNow()
        SyncHub.openHere = null
        SyncHub.openBesideHere = null
        // The main pane last: when one notebook is open twice, its view is where it opens next time.
        panes.sortedBy { it === mainPane }.forEach { it.pause() }
        // Closed: the laptop and guests no longer see a frame of where this tablet looked.
        if (isFinishing) for (nb in panes.map { it.nbId }.distinct()) if (SyncHub.sharing(nb)) SyncHub.presence(nb, null, FloatArray(4), 0f, null)
        super.onPause()
    }

    override fun onDestroy() {
        player?.close() // pkg2 V
        dropWeb()
        dropSeen()
        panes.forEach { it.inkOverlay.release() }
        Handwriting.offChange(handwritingListener)
        if (PdfTiles.listener === redraw) PdfTiles.listener = null
        if (Images.listener === redrawPictures) Images.listener = null
        if (Plots.listener === redrawPlots) Plots.listener = null
        super.onDestroy()
    }

    /** A touch in a pane makes it the active one (not on the shared toolbar). */
    override fun dispatchTouchEvent(ev: android.view.MotionEvent): Boolean {
        barTouches(ev)
        if (ev.actionMasked == android.view.MotionEvent.ACTION_DOWN && panes.size > 1) {
            val onBar = toolbarRect?.contains(androidx.compose.ui.geometry.Offset(ev.x, ev.y)) == true
            if (!onBar) paneRects.indexOfFirst { it.contains(ev.x.toInt(), ev.y.toInt()) }.takeIf { it >= 0 }?.let { panes.getOrNull(it)?.let { p -> activate(p) } }
        }
        return super.dispatchTouchEvent(ev)
    }

    /** The pen, colour and width (and pen-only, ruler) for every pane; remembered for the active notebook. */
    private fun applyTools() {
        Tools.saveSelection(tool.name, colorIdx, widthIdx)
        // And per notebook: pen, colour, width, pen type and palette as last used in this one.
        active?.nbId?.let { id ->
            val v = "${tool.name}|$colorIdx|$widthIdx|${Tools.pen.name}|${Tools.palette}|${if (Tools.markerShown) 1 else 0}"
            if (v != nbToolsSaved) { nbToolsSaved = v; Settings.set("nb_tools_$id", v) }
        }
        panes.forEach { p ->
            p.view.tool = tool
            p.view.colorIdx = colorIdx
            p.view.widthIdx = widthIdx
            p.view.freeInk = freeInk
            p.view.freeWidth = freeWidth
            p.view.penOnly = penOnly
            p.view.instrumentKind = instrument
            p.view.rulerOn = rulerOn
        }
    }

    private fun addPane(p: Pane, index: Int = panes.size) {
        // A second notebook takes the web page's place (or the shared one's).
        if (panes.isNotEmpty()) { dropWeb(); dropSeen() }
        val container = p.build()
        panes.add(index, p)
        splitLayout.addView(container, index)
        applyTools()
        p.start()
        publishOpen()
    }

    /** Closes [p] (the other stays, alone). */
    private fun closePane(p: Pane) {
        if (panes.size < 2 || p !in panes) return
        val wasMain = mainPane === p
        // More than two: its part goes to the part beside it (one left: the usual split).
        if (cuts.isNotEmpty()) { cuts = uniffi.n0te_ffi.panesWithout(cuts, p.key.toULong()); splitLayout.cuts = cuts }
        p.close()
        panes.remove(p)
        splitLayout.removeView(p.container)
        showAlone(null)
        val rest = panes.first()
        if (active === p) activate(rest)
        if (wasMain) setMain(rest)
        publishOpen()
    }

    /** Puts notebook [nb] (at page [sheet]) where [old] is. */
    private fun replacePane(old: Pane, nb: String, sheet: String? = null, live: String? = null) {
        val i = panes.indexOf(old)
        if (i < 0) return
        val wasMain = mainPane === old
        val wasActive = active === old
        val wasMaxed = maxed === old
        old.close()
        panes.removeAt(i)
        splitLayout.removeView(old.container)
        val p = Pane(nb, sheet, null, live, null)
        // More than two: the new one where the old one was.
        if (cuts.isNotEmpty()) { cuts = cuts.replace(Regex("p${old.key}(?![0-9])"), "p${p.key}"); splitLayout.cuts = cuts }
        addPane(p, i)
        if (wasActive) active = p
        if (wasMain) { mainPane = null; setMain(p) }
        // Shown alone: the new one is (the layout and the other pane's visibility follow too).
        if (wasMaxed) showAlone(p) else if (maxed != null) showAlone(maxed)
    }

    /** Opens [nb] (at [sheet]) beside [from]: in the other pane when there are two. */
    private fun openBeside(from: Pane, nb: String, sheet: String?) {
        from.menu = null
        val other = if (cuts.isNotEmpty()) uniffi.n0te_ffi.panesNextAfter(cuts, from.key.toULong())?.let { k -> panes.firstOrNull { it.key.toULong() == k } } else panes.firstOrNull { it !== from }
        if (other != null) {
            showAlone(null)
            if (other.nbId == nb) { if (sheet != null) other.view.showPage(sheet) }
            else replacePane(other, nb, sheet)
            return
        }
        addPane(Pane(nb, sheet, null, null, null), panes.indexOf(from) + 1)
        if (Settings.str("split_hint_seen", "") != "1") {
            Settings.set("split_hint_seen", "1")
            from.flash("Zwei nebeneinander: der Strich in der Mitte ändert die Breite, ★ ist für Laptop und Gäste")
        }
    }

    /**
     * "Daneben öffnen" from its window: [nb] (at [sheet]) into place [slot] (0: left / top, 1:
     * right / bottom). Alone it goes to that side (remembered for next time); with two open it
     * replaces the pane there. -1 (more than two panes): beside [from] as ever.
     */
    private fun openBesideAt(from: Pane, nb: String, sheet: String?, slot: Int) {
        if (slot !in 0..1 || cuts.isNotEmpty()) return openBeside(from, nb, sheet)
        from.menu = null
        if (panes.size >= 2) {
            val there = panes.getOrNull(slot) ?: return openBeside(from, nb, sheet)
            showAlone(null)
            if (there.nbId == nb) { if (sheet != null) there.view.showPage(sheet) } else replacePane(there, nb, sheet)
            return
        }
        Settings.set("beside_slot", "$slot")
        openBeside(from, nb, sheet)
        if (slot == 0 && panes.size == 2) swapPanes()
    }

    /** The window's "Webseite": [url] beside [from] on side [slot] (a second notebook gives way to it). */
    private fun openWebAt(from: Pane, url: String, slot: Int) {
        openWeb(from, url)
        webToSide(slot)
    }

    /** The window's "Browser öffnen": the start page (or the tabs kept) beside [from] on side [slot]. */
    private fun startBrowserAt(from: Pane, slot: Int) {
        startBrowser(from)
        webToSide(slot)
    }

    /** The web page beside onto side [slot] (0: left / top; -1: where it is). */
    private fun webToSide(slot: Int) {
        val w = web ?: return
        if (slot !in 0..1) return
        if (panes.size == 1) Settings.set("beside_slot", "$slot")
        if (w.slot != slot) swapPanes()
    }

    /**
     * Opens the web page [url] beside the notebook, in n0te (a link in a PDF): in the web pane if
     * one is open, else a new one, sliding in; a second notebook gives way to it.
     */
    private fun openWeb(from: Pane, url: String) {
        from.menu = null
        showAlone(null)
        // A page the owner shares gives way (the chip offers it again).
        panes.forEach { p -> SyncHub.webShares[p.nbId]?.let { seenClosed.add(it.id) } }
        dropSeen()
        web?.let { it.closing = false; it.load(url); return }
        panes.firstOrNull { it !== from }?.let { closePane(it) }
        val w = WebPane(this, url) { u -> openOutside(u) }
        w.reading.flash = { act.flash(it) }
        w.applyPrefs(webDarkNow(), Settings.webDesktop)
        // pkg2 K: its marks are kept with the notebook it was opened from.
        w.notebookId = from.nbId
        w.markSnap = Settings.webMarkSnap
        w.markKeep = Settings.webMarkKeep
        w.onEmpty = { closeWeb() }
        w.onPdf = { a -> webInto.ask(a) }
        // pkg2 T: the notebook's own tabs, a page's file field ("Aus n0te"), downloads.
        w.notebook = panes.firstOrNull()?.nbId ?: ""
        w.onFileAsk = { a ->
            webFileAsk?.answer(null)
            // Shared: a guest may have pressed it; nothing goes out of n0te then.
            if (w.sharer != null) a.answer(null) else webFileAsk = a
            true
        }
        w.onDownload = { a -> downloadFile(a) }
        // pkg2 Q: selected text into the notebook as a quote.
        w.onQuote = { t -> webQuote(t) }
        w.slot = 1
        w.background(Ui.Black.toArgb())
        // Off to the side until the slide moves it in (no flash of it in place first).
        w.container.translationX = resources.displayMetrics.widthPixels.toFloat()
        web = w
        splitLayout.addView(w.container)
        splitLayout.requestLayout()
    }

    /** Closes the web page beside the notebook: it slides out, then goes ([dropWeb]). */
    private fun closeWeb() {
        val w = web ?: return
        // Its tabs, newest first among "Zuletzt geschlossen" (never private ones), pkg2 T.
        w.tabs.toList().forEach { Browser.closedTab(it.url, it.title, if (it.nb) w.notebook else "", it.private) }
        webOverview = false; webDownloadsOpen = false
        webFileAsk?.answer(null); webFileAsk = null
        webSnip = false
        webTools = false
        webEditing = null
        webMore = false; webList = null; webFind = null
        w.closing = true
    }

    /** Takes the web page away at once (a second notebook comes, the activity ends). */
    private fun dropWeb() {
        val w = web ?: return
        web = null
        webInto.busy?.takeIf { it.taking }?.stop?.set(true)
        webInto.pdf = null
        webInto.dialog = null
        webSnip = false
        webTools = false
        webRect = Area.NONE
        splitLayout.removeView(w.container)
        w.destroy()
        splitLayout.requestLayout()
    }

    /**
     * As a guest: the page the owner shares in a notebook on screen, beside it (WebShare.kt). It
     * opens by itself when the place is free; closed by hand (or with a web page or a second
     * notebook there) a chip offers it. Called whenever shares or panes change.
     */
    private fun showShares(open: Boolean = false) {
        val e = panes.firstNotNullOfOrNull { p -> SyncHub.webShares[p.nbId]?.takeIf { SyncHub.joinedRole(p.nbId) != null } }
        val s = seen
        if (e == null) { dropSeen(); return }
        if (s != null && s.notebook == e.notebook) {
            if (s.id != e.id) { s.id = e.id; s.pictured = false; s.restart() }
            s.update(e.url, e.title, e.by, e.w.toInt(), e.h.toInt())
            return
        }
        if (!open && (e.id in seenClosed || web != null || panes.size > 1)) return
        seenClosed.remove(e.id)
        dropSeen()
        val n = SharedPage(this, e.notebook, e.id)
        n.update(e.url, e.title, e.by, e.w.toInt(), e.h.toInt())
        n.background(Ui.Black.toArgb())
        seen = n
        // It takes the web page's place, or the other notebook's.
        dropWeb()
        panes.firstOrNull { it.nbId != e.notebook }?.let { closePane(it) }
        showAlone(null)
        splitLayout.addView(n.container)
        splitLayout.requestLayout()
        SyncHub.webWatch(e.notebook, true)
    }

    /** Takes the shared page away (here only: the owner goes on sharing). */
    private fun dropSeen() {
        val s = seen ?: return
        seen = null
        webRect = Area.NONE
        splitLayout.removeView(s.container)
        s.destroy()
        SyncHub.webWatch(s.notebook, false)
        splitLayout.requestLayout()
    }

    /** The web page beside, shared with the notebook's guests or no longer (asks first when guests may use it). */
    private fun toggleWebShare(w: WebPane) {
        w.sharer?.let { it.stop(); w.sharer = null; return }
        val nb = panes.firstOrNull()?.nbId ?: return
        if (webWriters(nb) && Settings.str("web_share_ok", "") != "1") { webShareAsk = w; return }
        startWebShare(w, nb)
    }

    private fun startWebShare(w: WebPane, nb: String) {
        WebSharer(w, nb, window).also { it.guestsType = Settings.webGuestsType; w.sharer = it }.start()
        act.flash("Geteilt: deine Gäste sehen die Seite")
    }

    /** Guests in [nb] (here or at the laptop) or invites to it: someone a page could be shared with. */
    private fun webGuests(nb: String) = SyncHub.joinedRole(nb) == null && SyncHub.engine != null && (SyncHub.guests.any { it.notebook == nb } || webInvites.containsKey(nb))
    private fun webWriters(nb: String) = SyncHub.guests.any { it.notebook == nb && it.write } || webInvites[nb] == true

    private fun refreshWebInvites() {
        val e = SyncHub.engine ?: return
        N0te.io.execute {
            val list = runCatching { e.listInvites() }.getOrNull() ?: return@execute
            val m = list.filter { !it.revoked }.groupBy { it.notebook }.mapValues { (_, v) -> v.any { it.role == uniffi.n0te_ffi.FfiRole.READ_WRITE } }
            N0te.main.post { webInvites = m }
        }
    }

    /** A link that leaves n0te (mail, phone, a page in the browser). */
    private fun openOutside(u: android.net.Uri, pkg: String? = null) {
        runCatching { startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, u).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK).apply { if (pkg != null) setPackage(pkg) }) }
            .recoverCatching { if (pkg != null) startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, u).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) else throw it }
            .onFailure { act.flash("Kein Programm für diesen Link") }
    }

    /** The web page's tools menu is open / a cut-out is being framed. */
    private var webTools by mutableStateOf(false)
    /** Into the notebook from the web page: the whole page as pages, PDFs (WebInto.kt). */
    private val webInto = WebIntoState()
    /** The shared web page's badge menu is open (guests may type, stop sharing). */
    private var webBadge by mutableStateOf(false)
    private var webSnip by mutableStateOf(false)
    /** The web page's address bar is open for typing: what is typed (null: it shows the host). */
    private var webEditing by mutableStateOf<androidx.compose.ui.text.input.TextFieldValue?>(null)
    /** The page last kept among the recent addresses (each kept once it has loaded). */
    private var webKept = ""

    /**
     * "+" → Browser: the search's page beside the notebook (a new tab when a page is open
     * there), the address bar ready for typing.
     */
    private fun startBrowser(from: Pane) {
        from.menu = null
        val start = Browser.start()
        val w = web
        if (w != null && !w.closing) {
            if (w.newTab(start) == null) return from.flash("Höchstens ${WebPane.MAX_TABS} Tabs")
        } else {
            // The notebook's own tabs and ("Tabs wiederherstellen") the general ones of last time,
            // the one shown then shown (pkg2 T).
            val (tabs, at) = Browser.keptTabs()
            val general = if (Settings.webRestore) tabs else emptyList()
            val mine = Browser.nbTabs(panes.firstOrNull()?.nbId ?: "")
            val all = general.map { it to false } + (mine?.urls ?: emptyList()).map { it to true }
            if (all.isNotEmpty() && w == null) {
                openWeb(from, all[0].first)
                web?.let { p ->
                    p.current.nb = all[0].second
                    all.drop(1).take(WebPane.MAX_TABS - 1).forEach { (u, nb) -> p.newTab(u, nb, false) }
                    val shown = when {
                        mine != null && mine.shown >= 0 -> general.size + mine.shown
                        general.isNotEmpty() -> at.coerceAtMost(general.size - 1)
                        else -> general.size
                    }
                    p.tabs.getOrNull(shown)?.let { p.show(it) }
                }
                return
            }
            openWeb(from, start)
        }
        webEditing = androidx.compose.ui.text.input.TextFieldValue("")
    }

    /** A Schnellzugriff tile held: its dialog (pkg2 T). */
    private fun editTile(key: String) {
        val q = Browser.quickAll().firstOrNull { it.key == key } ?: return
        webEditing = null
        webQuick = QuickEditState(key, q.url, q.title, q.scope)
    }

    /** The Schnellzugriff dialog's "Speichern" / "Entfernen" (pkg2 T). */
    private fun quickDone(q: QuickEditState, remove: Boolean) {
        webQuick = null
        val title = webNb().second
        val label = when { q.scope.startsWith("n:") -> title; q.scope.startsWith("f:") -> q.scope.substringAfterLast('/'); else -> "" }
        val k = q.key
        when {
            remove && k != null -> { Browser.unpin(k); act.flash("Aus dem Schnellzugriff genommen") }
            k != null -> act.flash(if (Browser.editTile(k, q.name, q.scope, label)) "Schnellzugriff gespeichert" else "Dort ist die Seite schon im Schnellzugriff")
            else -> act.flash(if (Browser.pin(q.url, q.name, q.scope, label)) "Im Schnellzugriff" else "Höchstens 60 im Schnellzugriff")
        }
        webMarks++
    }

    /** The address bar's Enter (or a page picked): the address, or a search for what was typed (the engine chosen). */
    private fun webGo(w: WebPane, typed: String) {
        val u = Browser.address(typed) ?: return
        webEditing = null
        w.load(u)
    }

    // pkg B: ⋮, the bookmarks / the history over the page, the find bar
    private var webKeptTitle = ""
    private var webMore by mutableStateOf(false)
    /** ⋮'s smaller menu shown in its place ("page": "Diese Seite ›"), null: the main one (0.51.1). */
    private var webMorePage by mutableStateOf<String?>(null)
    /** Whether the page shown has a video (asked when ⋮ or the camera menu opens; null: not yet). */
    private var webPageVideo by mutableStateOf<Boolean?>(null)
    /** 0.52.0: the page's videos (its own and other sites' players), top to bottom. */
    private var webPageVideos by mutableStateOf<List<uniffi.n0te_ffi.FfiPageVideo>>(emptyList())
    /** ⋮ › "Video herunterladen": its small menu's state. */
    private var webDl by mutableStateOf<DlSheet?>(null)
    /** "In die Notizen" › a video with several on the page: which one (true: as a video page). */
    private var webVideoPick by mutableStateOf<Boolean?>(null)
    /** "bookmarks" or "history" over the page (null: none) and what is searched in the history. */
    private var webList by mutableStateOf<String?>(null)
    private var webListQuery by mutableStateOf("")
    /** "Auf der Seite suchen" is open: what is searched for. */
    private var webFind by mutableStateOf<String?>(null)
    private var webFoundOn = ""
    /** Counts changes to the bookmarks and the history (what shows them redraws). */
    private var webMarks by mutableIntStateOf(0)

    // pkg2 T: the tab overview, Schnellzugriff, downloads, a page's file field
    private var webOverview by mutableStateOf(false)
    private var webQuick by mutableStateOf<QuickEditState?>(null)
    private var webDownloadsOpen by mutableStateOf(false)
    private var webFileAsk by mutableStateOf<FileAsk?>(null)

    /** The notebook beside the browser: its id, title, library folder. */
    private fun webNb(): Triple<String, String, String> {
        val p = panes.firstOrNull() ?: return Triple("", "", "")
        return Triple(p.nbId, p.title, runCatching { p.model?.nb?.folder() }.getOrNull() ?: "")
    }

    /** A new private tab (its own WebView profile), the address bar ready. */
    private fun newPrivate(w: WebPane) {
        webOverview = false
        if (w.newTab(Browser.start(), false, true) != null) {
            webEditing = androidx.compose.ui.text.input.TextFieldValue("")
            act.flash("Privater Tab: kein Verlauf, nichts bleibt nach dem Schließen")
        } else act.flash(if (PrivateWeb.supported()) "Höchstens ${WebPane.MAX_TABS} Tabs" else "Private Tabs brauchen ein neueres Android System WebView")
    }

    /** A tab closed lately again (its group: the notebook's when it was this notebook's). */
    private fun reopenTab(w: WebPane, i: Int = 0) {
        val c = Browser.reopen(i) ?: return act.flash("Kein geschlossener Tab")
        webOverview = false
        if (w.newTab(c.url, c.notebook.isNotEmpty() && c.notebook == w.notebook, false) == null) {
            Browser.closedTab(c.url, c.title, c.notebook, false)
            act.flash("Höchstens ${WebPane.MAX_TABS} Tabs")
        }
    }

    /** A file the page leads to: into Downloads (DownloadManager, with the page's login). */
    private fun downloadFile(a: DownloadAsk) {
        val name = WebDownloads.start(this, a)
        act.flash(if (name != null) "Lädt herunter: $name" else "Der Download ging nicht los")
        if (name != null) WebDownloads.watch(this)
    }

    /** "Aus n0te: Seiten als PDF": the page picker of the notebook beside, its PDF to the page's field. */
    private fun uploadPages(a: FileAsk) {
        val p = panes.firstOrNull() ?: return a.answer(null)
        p.uploading = { f -> answerFile(a, f) }
        p.forFriends = false
        p.openPicker()
    }

    /** "Aus n0te: Seite als Bild": the page in view as a PNG for the page's field. */
    private fun uploadPicture(a: FileAsk) {
        val p = panes.firstOrNull() ?: return a.answer(null)
        p.pagePng { f -> answerFile(a, f) }
    }

    /** n0te's file to the page's field (as a content address; at most the upload limit), or nothing. */
    private fun answerFile(a: FileAsk, f: java.io.File?) {
        if (webFileAsk === a) webFileAsk = null
        if (f == null || !f.exists()) return a.answer(null)
        if (f.length() > uniffi.n0te_ffi.webUploadMax()) { act.flash("Zu groß für die Seite (höchstens ${uniffi.n0te_ffi.webUploadMax() / 1048576} MB)"); return a.answer(null) }
        val uri = androidx.core.content.FileProvider.getUriForFile(this, "$packageName.files", f)
        a.answer(arrayOf(uri))
        act.flash("An die Seite gegeben: ${f.name}")
    }

    /** Web pages dark: the setting on and the design dark. */
    private fun webDarkNow() = Settings.webDark && Ui.theme.dark

    /**
     * The page shown loaded: into the history (its title when it comes), its host's zoom, the
     * search again on a new page, the tabs kept to bring back.
     */
    private fun browserFollow(w: WebPane) {
        val url = w.url
        if (!WebLinks.isWeb(url)) return
        // (A private tab's pages never go into the history, pkg2 T.)
        if (w.current.private) { webKept = url; webKeptTitle = w.title }
        else if (url != webKept) { webKept = url; webKeptTitle = w.title; Browser.visited(url, w.title); webMarks++ }
        else if (w.title != webKeptTitle) { webKeptTitle = w.title; Browser.retitle(url, w.title) }
        val z = Browser.zoomOf(url)
        if (z != w.current.zoom) w.current.zoomTo(z)
        webFind?.takeIf { it.isNotEmpty() && webFoundOn != url }?.let { webFoundOn = url; w.find(it) }
        // The general tabs to bring back, the notebook's own (never private ones), pkg2 T.
        val general = w.tabs.filter { !it.nb && !it.private }
        if (Settings.webRestore && general.all { WebLinks.isWeb(it.url) }) Browser.keepTabs(general.map { it.url }, general.indexOf(w.current).coerceAtLeast(0))
        val mine = w.tabs.filter { it.nb && !it.private }
        if (mine.all { WebLinks.isWeb(it.url) }) Browser.keepNbTabs(w.notebook, mine.map { it.url }, mine.indexOf(w.current))
    }

    /** Zoom in, out (or 100 % for null), kept for the page's host. */
    private fun webZoom(w: WebPane, up: Boolean?) {
        val t = w.current
        val z = if (up == null) 100 else Browser.zoomStep(t.zoom, up)
        t.zoomTo(z)
        Browser.setZoom(w.url, z)
    }

    /**
     * The browser web pages open in when they leave n0te: its package and icon (Chrome on most
     * tablets), so the button shows the browser it opens; null: none found (a globe then).
     */
    private val browserApp: Pair<String, androidx.compose.ui.graphics.ImageBitmap>? by lazy {
        runCatching {
            val pm = packageManager
            val probe = android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse("https://example.org/"))
            val ri = pm.resolveActivity(probe, android.content.pm.PackageManager.MATCH_DEFAULT_ONLY)?.takeIf { it.activityInfo.packageName != "android" && it.activityInfo.packageName != packageName }
                ?: pm.queryIntentActivities(probe, android.content.pm.PackageManager.MATCH_DEFAULT_ONLY).firstOrNull { it.activityInfo.packageName != packageName }
            ri?.let {
                val icon = it.loadIcon(pm)
                val b = android.graphics.Bitmap.createBitmap(96, 96, android.graphics.Bitmap.Config.ARGB_8888)
                icon.setBounds(0, 0, 96, 96)
                icon.draw(android.graphics.Canvas(b))
                it.activityInfo.packageName to b.asImageBitmap()
            }
        }.getOrNull()
    }

    /** Shares the page: its title and address, to any app. */
    private fun shareWeb(w: WebPane) {
        val send = android.content.Intent(android.content.Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(android.content.Intent.EXTRA_TEXT, WebLinks.text(w.title, w.url))
            putExtra(android.content.Intent.EXTRA_SUBJECT, w.title)
        }
        runCatching { startActivity(android.content.Intent.createChooser(send, "Webseite teilen")) }.onFailure { act.flash("Teilen geht hier nicht") }
    }

    /** A picture of the page (all that shows, or [part] in the page view's px) onto the notebook's page in view. */
    private fun captureToNotes(w: WebPane, part: android.graphics.Rect? = null) {
        val p = act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        // pkg2 Q: where it came from goes with it.
        val source = uniffi.n0te_ffi.webSourceNow(w.title, w.url)
        w.capture(window, part) { bmp ->
            if (bmp == null) { p.flash("Kein Bild von der Seite möglich"); return@capture }
            N0te.background({
                val out = java.io.ByteArrayOutputStream()
                bmp.compress(android.graphics.Bitmap.CompressFormat.JPEG, 94, out)
                bmp.recycle()
                Images.prepare(out.toByteArray())?.let { (jpeg, iw, ih) -> Triple(N0te.library.putBlob(jpeg), iw, ih) }
            }) { r ->
                val img = r.getOrNull()
                if (img == null) { p.flash("Das Bild ließ sich nicht speichern"); return@background }
                tool = NotebookView.Tool.LASSO; applyTools()
                if (source != null) p.view.insertWebImage(img.first, img.second, img.third, source) else p.view.insertImage(img.first, img.second, img.third)
                p.flash(if (part == null) "Bildschirmfoto in den Notizen · verschieben, wohin es soll" else "Ausschnitt in den Notizen · verschieben, wohin es soll")
            }
        }
    }

    /** pkg2 V: the video of the browser's page (its own, or a player of another site in it) into the notebook and the player (paused in the tab, it goes on there). */
    private fun videoFromWeb(w: WebPane, page: Boolean, chosen: uniffi.n0te_ffi.FfiPageVideo? = null, name: String = "") {
        val target = (mainPane ?: panes.firstOrNull())?.videoPane() ?: return
        val tab = w.web
        val url = w.url
        val title = w.current.title
        tab.evaluateJavascript(uniffi.n0te_ffi.videoScript(uniffi.n0te_ffi.FfiPlayerCmd.Pause)) { json ->
            val st = uniffi.n0te_ffi.videoParseState(json ?: "")
            when {
                // One of several (0.52.0): that one; at its time when it is the one that played.
                chosen != null -> ensurePlayer().addFromWeb(target, chosen.playerUrl, name.ifEmpty { title }, if (chosen.playing && st?.ok == true) st.t else null, page)
                st?.ok == true -> ensurePlayer().addFromWeb(target, st.url.ifEmpty { url }, st.title.ifEmpty { title }, st.t, page)
                st != null && st.embeds.isNotEmpty() -> ensurePlayer().addFromWeb(target, st.embeds[0], title, null, page)
                uniffi.n0te_ffi.videoYoutubeId(url) != null -> ensurePlayer().addFromWeb(target, url, title, null, page)
                else -> act.flash("Auf dieser Seite ist kein Video")
            }
        }
    }

    /** pkg2 R: what a lookup or translation found as a text box on the notebook's page in view. */
    private fun readingNote(text: String) {
        val p = act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        if (p.view.insertText(text)) p.flash("In den Notizen") else p.flash("Keine Seite im Blick")
    }

    /** The page's link into the notes: a card (pkg2 Q), with cards off its title and address as text. */
    private fun linkToNotes(w: WebPane) = webLinkIn(w.url)

    // --- pkg2 Q: from the web into the notebook, with its source (WebSources.kt) ------------------

    /**
     * A link into the notes, at screen point [at] of the notebook (a drop) or on the page in view:
     * a card — its words from the page when it is the page shown, else from its own server, its
     * picture — or, with cards off, the plain link (its source kept).
     */
    private fun webLinkIn(url: String, at: android.graphics.PointF? = null, into: Pane? = null) {
        val p = into ?: act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        if (!WebLinks.isWeb(url)) return
        val w = web
        val shown = w?.takeIf { it.url.trimEnd('/') == url.trim().trimEnd('/') }
        if (!Settings.webCards) {
            val title = shown?.title ?: ""
            val src = uniffi.n0te_ffi.webSourceNow(title, url) ?: return
            p.flash(if (p.view.insertLinkText(WebLinks.text(title, url), src, at?.x, at?.y)) "Link in den Notizen" else "Keine Seite im Blick")
            return
        }
        p.flash("Link-Karte wird gemacht …")
        val referer = w?.url
        fun go(dom: String?) {
            WebFetch.offMain({ WebFetch.card(url, dom, referer) }) { r ->
                val info = r.getOrNull() ?: return@offMain p.flash("Link nicht eingefügt")
                val src = uniffi.n0te_ffi.webSourceNow(info.title, info.url) ?: return@offMain
                p.flash(if (p.view.insertCard(info, src, at?.x, at?.y)) "Link-Karte in den Notizen" else "Keine Seite im Blick")
            }
        }
        if (shown != null) shown.web.evaluateJavascript(uniffi.n0te_ffi.linkCardJs()) { json -> go(json) } else go(null)
    }

    /** Selected text from the page as a quote with its source (at a drop point or the page in view). */
    private fun webQuote(text: String, at: android.graphics.PointF? = null, into: Pane? = null) {
        val p = into ?: act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        val w = web
        val src = w?.let { uniffi.n0te_ffi.webSourceNow(it.title, it.url) }
        // A text page in view (not a drop): the quote at the end of its text.
        if (src != null && at == null && p.view.insertQuoteOnTextPage(text, src)) { p.flash("Zitat am Ende der Textseite"); return }
        val ok = if (src != null) p.view.insertQuote(text, src, at?.x, at?.y) else p.view.insertText(text)
        p.flash(if (ok) "Zitat in den Notizen" else "Keine Seite im Blick")
    }

    /**
     * "Bild ins Notizbuch": the picture at [src] in full size — downloaded with the page's cookies,
     * read from a `data:` address, else drawn by the page itself ((x, y): where it was held, view px).
     */
    private fun webPicture(src: String, x: Float = -1f, y: Float = -1f, at: android.graphics.PointF? = null) {
        val p = act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        val w = web ?: return
        val source = uniffi.n0te_ffi.webSourceNow(w.title, w.url) ?: return
        val ua = w.web.settings.userAgentString
        val referer = w.url
        fun put(img: Triple<String, Int, Int>) {
            tool = NotebookView.Tool.LASSO; applyTools()
            p.flash(if (p.view.insertWebImage(img.first, img.second, img.third, source, at?.x, at?.y)) "Bild in den Notizen · verschieben, wohin es soll" else "Keine Seite im Blick")
        }
        p.flash("Bild wird geladen …")
        WebFetch.offMain({ WebFetch.picture(src, referer, ua)?.let { (jpeg, iw, ih) -> Triple(N0te.library.putBlob(jpeg), iw, ih) } }) { r ->
            r.getOrNull()?.let { return@offMain put(it) }
            // What n0te can't download or read (blob:, SVG, a server that says no): drawn by the page.
            @Suppress("DEPRECATION") val k = w.web.scale.takeIf { it > 0f } ?: 1f
            w.web.evaluateJavascript(WebFetch.drawScript(if (x < 0) -1f else x / k, if (y < 0) -1f else y / k, src)) { json ->
                val bytes = WebFetch.dataBytes(WebSelect.decode(json))
                if (bytes == null) { p.flash("Das Bild lässt sich nicht lesen"); return@evaluateJavascript }
                WebFetch.offMain({ Images.prepare(bytes)?.let { (jpeg, iw, ih) -> Triple(N0te.library.putBlob(jpeg), iw, ih) } }) { r2 ->
                    r2.getOrNull()?.let { put(it) } ?: p.flash("Das Bild lässt sich nicht lesen")
                }
            }
        }
    }

    /** "Ganze Seite als Seiten": the dialog, the pages going after the page in view at first. */
    private fun openWhole() {
        val p = act
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        if (webInto.busy != null) { p.flash("Das läuft noch …"); return }
        val m = p.model ?: return
        webInto.dialog = webInto.last.copy(place = p.view.currentSheet()?.node?.let { PdfPlaces.after(it) } ?: "end")
        N0te.background({ PdfPlaces.pages(m.nb.outline(true)) }) { r -> webInto.pages = r.getOrDefault(emptyList()) }
    }

    /** The whole page photographed (the page scrolls through once), cut and put into the notebook, then shown. */
    private fun takeWhole(w: WebPane, c: WholeChoice) {
        val p = act
        val m = p.model ?: return
        webInto.dialog = null
        webInto.last = c
        val busy = IntoBusy(true, "")
        webInto.busy = busy
        webInto.progress = 0f
        val caption = WebLinks.text(w.title, w.url)
        // pkg2 Q: with where it came from and its text (the "Quellen", the search).
        val source = uniffi.n0te_ffi.webSourceNow(w.title, w.url)
        WebInto.captureWhole(w, window, c.format, { webInto.progress = it }, busy.stop) { r ->
            r.onSuccess { pics ->
                m.addWholePagesFrom(c.place, pics.plan, pics.blobs, c.paper, caption, source, pics.text, pics.pxPerCss) { res ->
                    webInto.busy = null
                    res.onSuccess { ids -> p.flash(WebInto.insertedText(ids.size, pics.plan.cut)); ids.firstOrNull()?.let { p.view.showPage(it) } }
                        .onFailure { p.flash("Nicht eingefügt: ${it.message}") }
                }
            }.onFailure { webInto.busy = null; p.flash("Nicht eingefügt: ${it.message}") }
        }
    }

    /** "Ins Notizbuch einfügen": n0te downloads the PDF (the page's cookies), then asks where its pages go. */
    private fun pdfInto(w: WebPane, a: PdfAsk) {
        val p = act
        webInto.pdf = null
        if (p.readOnly) { p.flash("Nur lesen: hier kommt nichts dazu"); return }
        val m = p.model ?: return
        val busy = IntoBusy(false, uniffi.n0te_ffi.webPdfName(a.url, a.disposition))
        webInto.busy = busy
        webInto.progress = 0f
        val referer = w.url
        val dir = java.io.File(filesDir, "web-pdfs")
        Thread({
            val r = runCatching { WebInto.download(a.url, { android.webkit.CookieManager.getInstance().getCookie(it) }, a.userAgent, referer, dir, { f -> N0te.main.post { webInto.progress = f } }, busy.stop) }
            N0te.main.post {
                webInto.busy = null
                r.onSuccess { f ->
                    webInto.pdfPlace = p.view.currentSheet()?.node?.let { PdfPlaces.after(it) } ?: "end"
                    webInto.pdfFile = f
                    N0te.background({ PdfPlaces.pages(m.nb.outline(true)) }) { res -> webInto.pages = res.getOrDefault(emptyList()) }
                }.onFailure { p.flash("PDF nicht geladen: ${it.message}") }
            }
        }, "n0te-web-pdf").start()
    }

    /** The dialogs of [webInto] and its chip (on the notebook's side: never over the page being photographed). */
    @Composable
    private fun WebIntoLayer(w: WebPane) {
        val s = webInto
        s.dialog?.let { c -> WholePageDialog(w.title, WebLinks.shown(w.url), c, s.pages, { s.dialog = it }, { takeWhole(w, c) }, { s.dialog = null }) }
        s.pdf?.let { a ->
            WebPdfAsk(uniffi.n0te_ffi.webPdfName(a.url, a.disposition), WebLinks.shown(a.url), onInto = { pdfInto(w, a) },
                onDownload = { s.pdf = null; downloadFile(DownloadAsk(a.url, a.userAgent, a.disposition, a.mime, w.current.private)) },
                onNo = { s.pdf = null; s.quietUntil = android.os.SystemClock.uptimeMillis() + 3000 })
        }
        s.pdfFile?.let { f ->
            WebPdfPlaceDialog(f, s.pages, s.pdfPlace, { s.pdfPlace = it }, {
                s.pdfFile = null
                act.pdfPlace = s.pdfPlace
                act.importPdfUri(android.net.Uri.fromFile(f))
            }, { s.pdfFile = null })
        }
        val b = s.busy
        val r = paneRects.firstOrNull()
        if (b != null && r != null && !r.isEmpty) {
            val density = androidx.compose.ui.platform.LocalDensity.current
            Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })) {
                WebIntoChip(WebInto.chipText(b, s.progress), { b.stop.set(true) }, Modifier.align(Alignment.BottomCenter).padding(bottom = 130.dp))
            }
        }
    }

    private fun copyLink(w: WebPane) {
        val cm = getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
        cm.setPrimaryClip(android.content.ClipData.newPlainText(w.title, w.url))
        act.flash("Link kopiert")
    }

    /**
     * The web page's bar, as a browser's: back, forward, reload (stop while it loads), the
     * address (lock + host; a tap copies it), into the notes (picture, cut-out, link), share,
     * the browser (its own icon), swap, close; a line while it loads.
     */
    @Composable
    private fun WebBar(w: WebPane, modifier: Modifier) {
        @Composable
        fun Btn(g: Glyph, label: String, enabled: Boolean = true, selected: Boolean = false, onClick: () -> Unit) =
            Box(Modifier.size(38.dp).clip(CircleShape).background(if (selected) Ui.Chalk.copy(alpha = 0.14f) else Color.Transparent)
                .clickable(enabled = enabled, onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) {
                GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
            }
        // A page that loaded: into the history (title too), its host's zoom, the search again, the tabs kept.
        androidx.compose.runtime.LaunchedEffect(w.url, w.loading, w.title, w.current) { if (!w.loading) browserFollow(w) }
        Column(modifier) {
            // A private tab: the bar tinted, so it is never taken for an ordinary one (pkg2 T).
            val privateLook = if (w.current.private) Modifier.clip(RoundedCornerShape(24.dp)).background(PrivateTint).border(1.dp, PrivateLine, RoundedCornerShape(24.dp)) else Modifier
            Row(Modifier.fillMaxWidth().bar(24f).then(privateLook).padding(horizontal = 6.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                // Typing an address: the field grows over the whole bar, the controls slide away
                // to both sides (and come back when it closes).
                val editing = webEditing
                AnimatedVisibility(visible = editing == null, enter = webBarIn(), exit = webBarOut()) {
                    Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                        Btn(Glyph.BACK, "Zurück", w.canBack) { w.back() }
                        Btn(Glyph.FORWARD, "Vor", w.canForward) { w.forward() }
                        if (w.loading) Btn(Glyph.CLOSE, "Laden abbrechen") { w.stop() } else Btn(Glyph.RELOAD, "Neu laden") { w.reload() }
                    }
                }
                // The address: a lock for https, the host; a tap opens it for typing (an address
                // or a search; the recent pages that fit under it).
                if (editing != null) WebAddressField(w, editing)
                else Row(Modifier.weight(1f).padding(horizontal = 4.dp).height(38.dp).clip(RoundedCornerShape(19.dp)).background(Ui.Black.copy(alpha = 0.7f))
                    .clickable(onClickLabel = "Adresse eingeben") {
                        val u = w.url
                        val t = if (Browser.isStart(u)) "" else u
                        webTools = false
                        webEditing = androidx.compose.ui.text.input.TextFieldValue(t, androidx.compose.ui.text.TextRange(0, t.length))
                    }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(if (w.current.private) Glyph.PRIVATE else if (w.url.startsWith("https://", ignoreCase = true)) Glyph.LOCK else Glyph.GLOBE, if (w.current.private) Ui.Chalk else Ui.Muted, 15.dp)
                    Spacer(Modifier.width(7.dp))
                    Text(WebLinks.shown(w.url), color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = w.sharer == null))
                    // Shared with guests: a small badge (who types), no banner or frame.
                    w.sharer?.let { sh ->
                        Spacer(Modifier.weight(1f))
                        Box {
                            SharedBadge(webWriters(sh.notebook), sh.typist) { webBadge = !webBadge }
                            if (webBadge) androidx.compose.ui.window.Popup(alignment = Alignment.TopEnd, offset = androidx.compose.ui.unit.IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 36.dp.roundToPx() }),
                                onDismissRequest = { webBadge = false }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                                N0teType {
                                    Column(Modifier.width(320.dp).panel().padding(vertical = 8.dp)) {
                                        Text(Voice.cased("Geteilt"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                                        Row(Modifier.fillMaxWidth().clickable { sh.guestsType = !sh.guestsType }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                            Column(Modifier.weight(1f)) {
                                                Text("Gäste dürfen tippen", color = Ui.Chalk, fontSize = 15.sp)
                                                Text("Gäste mit Schreibrecht tippen in Felder der Seite", color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
                                            }
                                            Switch(sh.guestsType)
                                        }
                                        MenuDividerLine()
                                        Row(Modifier.fillMaxWidth().clickable { webBadge = false; toggleWebShare(w) }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                            GlyphIcon(Glyph.CAST, Ui.Chalk, 22.dp)
                                            Text("Teilen beenden", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.padding(start = 14.dp))
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // pkg2 R: the book (and "Aa" on the reader page) before ★ (WebReader.kt).
                    ReaderButtons(w)
                    // ★ at the address's end: red while the page is a bookmark.
                    WebStar(w)
                }
                AnimatedVisibility(visible = editing == null, enter = webBarIn(), exit = webBarOut()) {
                Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                // How many tabs: the overview (pkg2 T).
                WebTabCount(w.tabs.size, webOverview) { webOverview = !webOverview; webMore = false; webTools = false; webEditing = null }
                // A new tab at the search's page, the address bar ready (links that open a new
                // window get one too).
                Btn(Glyph.PLUS, "Neuer Tab", w.tabs.size < WebPane.MAX_TABS) {
                    if (w.newTab(Browser.start()) != null) webEditing = androidx.compose.ui.text.input.TextFieldValue("")
                }
                // Marking with the pen (on: its strip over the page; WebMarks.kt).
                Btn(Glyph.MARKER, if (w.marking != null) "Markieren beenden" else "Markieren", selected = w.marking != null) { webTools = false; w.mark(w.marking == null) }
                // Into the notes: a picture of the page, a cut-out of it, its link.
                Box {
                    Btn(Glyph.CAMERA, "In die Notizen", selected = webTools) { webTools = !webTools; webMore = false; webVideoPick = null; if (webTools) askPageVideo(w) }
                    // 0.51.1: short items without descriptions; the video ones only with a video on the page.
                    if (webTools) androidx.compose.ui.window.Popup(alignment = Alignment.TopEnd, offset = androidx.compose.ui.unit.IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 46.dp.roundToPx() }),
                        onDismissRequest = { webTools = false }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                        MenuPanel {
                            val pick = webVideoPick
                            if (pick != null) {
                                MenuBack(if (pick) "Welches Video als Seite?" else "Welches Video?") { webVideoPick = null }
                                webPageVideos.forEachIndexed { i, v ->
                                    Row(Modifier.fillMaxWidth().clickable { webTools = false; webVideoPick = null; videoFromWeb(w, page = pick, chosen = v, name = VideoDlText.name(v, i, "")) }.padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                                        GlyphIcon(if (v.playing) Glyph.PLAY else Glyph.VIDEO, if (v.playing) Ui.Red else Ui.Chalk, 16.dp)
                                        Column(Modifier.weight(1f).padding(start = 12.dp)) {
                                            Text(VideoDlText.name(v, i, ""), color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                                            Text(listOfNotNull(VideoDlText.about(v).ifEmpty { null }, "läuft".takeIf { v.playing }).joinToString(" · "), color = Ui.Muted, fontSize = 11.sp, maxLines = 1)
                                        }
                                    }
                                }
                                return@MenuPanel
                            }
                            Text(Voice.cased("In die Notizen"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp))
                            MenuRow(Glyph.CAMERA, "Bildschirmfoto") { webTools = false; captureToNotes(w) }
                            MenuRow(Glyph.CROP, "Ausschnitt") { webTools = false; webSnip = true }
                            MenuRow(Glyph.LINK, "Link") { webTools = false; linkToNotes(w) }
                            MenuRow(Glyph.PAGE, "Ganze Seite als Seiten") { webTools = false; openWhole() }
                            MenuRow(Glyph.WEB_PAGE, "Als Live-Seite") {
                                webTools = false
                                val target = mainPane ?: panes.firstOrNull()
                                if (target != null && target.readOnly) {
                                    target.flash("Nur lesen: hier kommt nichts dazu")
                                } else if (target != null) {
                                    target.webAsk = WebPageAsk(w.url, uniffi.n0te_ffi.webDefaultFormat(), null)
                                }
                            }
                            // The page's video into the mini player, or a video page (pkg2 V).
                            if (webPageVideo == true) {
                                MenuLine()
                                // Several on the page: which one (0.52.0).
                                val several = webPageVideos.size > 1
                                MenuRow(Glyph.PLAY, "Video im Mini-Player", trailing = { if (several) MenuMore() }) { if (several) webVideoPick = false else { webTools = false; videoFromWeb(w, page = false) } }
                                MenuRow(Glyph.VIDEO, "Video als Seite", trailing = { if (several) MenuMore() }) { if (several) webVideoPick = true else { webTools = false; videoFromWeb(w, page = true) } }
                            }
                            MenuLine()
                            MenuRow(Glyph.COPY, "Link kopieren") { webTools = false; copyLink(w) }
                        }
                    }
                }
                // With the notebook's guests, as a live picture (only when there are guests or invites).
                androidx.compose.runtime.LaunchedEffect(w) { refreshWebInvites() }
                val nb = panes.firstOrNull()?.nbId
                if (nb != null && (w.sharer != null || webGuests(nb))) Btn(Glyph.CAST, if (w.sharer != null) "Teilen beenden" else "Mit Gästen teilen", selected = w.sharer != null) { toggleWebShare(w) }
                // ⋮: bookmarks, history, find, zoom, the desktop version, the browser's settings — and
                // (0.51, so the address has room) share, open in the system's browser, swap the panes.
                // 0.52.0: the video downloads, how far (its list on a tap).
                DownloadRing(canAttach = active?.readOnly == false) { j, what -> downloadAction(j, what) }
                WebMoreMenu(w)
                Btn(Glyph.CLOSE, "Schließen") { closeWeb() }
                }
                }
            }
            // Two tabs or more: the strip under the bar (title, ✕; the one shown stands out), the
            // notebook's own after its name (pkg2 T).
            WebTabStrip(w, webNb().second, { t -> webEditing = null; webOverview = false; w.show(t) }) { t -> webEditing = null; w.close(t) }
            // "Auf der Seite suchen": the field, "n von m", ↑ ↓, ✕.
            webFind?.let { q -> WebFindBar(w, q) }
            // Loading: a thin line under the bar.
            Box(Modifier.padding(horizontal = 22.dp).height(2.dp).fillMaxWidth()) {
                if (w.loading && w.progress in 1..99) Box(Modifier.fillMaxWidth(w.progress / 100f).height(2.dp).clip(RoundedCornerShape(1.dp)).background(Ui.Red))
            }
        }
    }

    /**
     * The address bar open for typing: an address or a search (Enter goes there, ✕ closes it),
     * the recent pages that fit under it (a tap goes there).
     */
    @Composable
    private fun androidx.compose.foundation.layout.RowScope.WebAddressField(w: WebPane, value: androidx.compose.ui.text.input.TextFieldValue) {
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        // Bookmarks first, then the pages seen (titles too); Schnellzugriff before all (pkg2 T).
        val (nbId, _, folder) = webNb()
        val tiles = remember(value.text, webMarks, Browser.came) { if (value.text.isBlank()) Browser.quickShown(nbId, folder) else emptyList() }
        val pinned = remember(value.text, webMarks, Browser.came) { Browser.quickFitting(value.text, nbId, folder) }
        val fits = remember(value.text, webMarks, Browser.came) { Browser.suggestions(value.text).filter { f -> pinned.none { uniffi.n0te_ffi.webShownFull(it.url) == uniffi.n0te_ffi.webShownFull(f.url) } }.take(6 - pinned.size) }
        val shape = RoundedCornerShape(19.dp)
        // The list is as wide as the field (it would run off the screen's edge otherwise).
        var fieldW by remember { mutableIntStateOf(0) }
        Box(Modifier.weight(1f).padding(horizontal = 4.dp).onSizeChanged { fieldW = it.width }) {
            Row(Modifier.fillMaxWidth().height(38.dp).clip(shape).background(Ui.Black.copy(alpha = 0.7f)).border(1.dp, Ui.Red, shape).padding(start = 12.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(Glyph.SEARCH, Ui.Muted, 15.dp)
                Spacer(Modifier.width(7.dp))
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.text.isEmpty()) Text("Mit ${Browser.engineName()} suchen oder Adresse eingeben", color = Ui.Muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    // (Only while it is open: the keyboard sends the word it was composing once more after a
                    // tap on a suggestion went there, and that mustn't open the field again.)
                    BasicTextField(value, { if (webEditing != null) webEditing = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri, imeAction = androidx.compose.ui.text.input.ImeAction.Go),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { webGo(w, value.text) }),
                        modifier = Modifier.fillMaxWidth().focusRequester(focus))
                }
                Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Abbrechen") { webEditing = null }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp)
                }
            }
            // The recent pages that fit, under the field (it keeps the keyboard).
            if (fits.isNotEmpty() || tiles.isNotEmpty() || pinned.isNotEmpty()) androidx.compose.ui.window.Popup(alignment = Alignment.TopStart,
                offset = androidx.compose.ui.unit.IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 42.dp.roundToPx() }),
                properties = androidx.compose.ui.window.PopupProperties(focusable = false)) {
                N0teType {
                    Column(Modifier.width(with(androidx.compose.ui.platform.LocalDensity.current) { fieldW.toDp() }.coerceAtLeast(240.dp)).panel().padding(vertical = 6.dp)) {
                        QuickTiles(tiles, { u -> webGo(w, u) }) { key -> editTile(key) }
                        pinned.forEach { q ->
                            Row(Modifier.fillMaxWidth().clickable(onClickLabel = "Öffnen") { webGo(w, q.url) }.padding(horizontal = 14.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                                GlyphIcon(Glyph.PIN, Ui.Red, 15.dp)
                                Text(q.title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
                                Text(uniffi.n0te_ffi.webShownFull(q.url), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp))
                            }
                        }
                        fits.forEach { f ->
                            Row(Modifier.fillMaxWidth().clickable(onClickLabel = "Öffnen") { webGo(w, f.url) }.padding(horizontal = 14.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                                GlyphIcon(if (f.bookmark) Glyph.STAR else Glyph.GLOBE, if (f.bookmark) Ui.Red else Ui.Muted, 15.dp)
                                if (f.title.isNotBlank()) Text(f.title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
                                Text(uniffi.n0te_ffi.webShownFull(f.url), color = if (f.title.isBlank()) Ui.Chalk else Ui.Muted, fontSize = if (f.title.isBlank()) 14.sp else 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp))
                            }
                        }
                    }
                }
            }
        }
        androidx.compose.runtime.LaunchedEffect(Unit) { focus.requestFocus() }
    }

    // --- pkg B: ★, ⋮, the find bar, the bookmarks and the history, a link's menu -----------------

    /** ★ in the address: red while the page is a bookmark; a tap keeps it or lets it go. */
    @Composable
    private fun WebStar(w: WebPane) {
        val on = remember(w.url, webMarks) { Browser.isBookmark(w.url) }
        Box(Modifier.size(30.dp).clip(CircleShape).clickable(enabled = WebLinks.isWeb(w.url), onClickLabel = if (on) "Lesezeichen entfernen" else "Lesezeichen") {
            val now = Browser.toggleStar(w.url, w.title)
            webMarks++
            act.flash(if (now) "Lesezeichen gespeichert" else "Lesezeichen entfernt")
        }, contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.STAR, if (on) Ui.Red else Ui.Muted, 16.dp)
        }
    }

    /** The page's videos (its own, players of other sites; core page videos, 0.52.0): video items show only with one, a choice with several. */
    private fun askPageVideo(w: WebPane) {
        val url = w.url
        webPageVideos = uniffi.n0te_ffi.videoParsePageVideos("", url)
        webPageVideo = webPageVideos.isNotEmpty().takeIf { it }
        if (webPageVideo == true) return
        w.web.evaluateJavascript(uniffi.n0te_ffi.videoPageVideosScript()) { a ->
            if (w.url != url) return@evaluateJavascript
            webPageVideos = uniffi.n0te_ffi.videoParsePageVideos(a ?: "", url)
            webPageVideo = webPageVideos.isNotEmpty()
        }
    }

    /**
     * ⋮ (0.51.1): small, at its button. On top the most used things as icons (Lesezeichen, Verlauf,
     * Suchen, Teilen), then a few short rows; what concerns only this page sits under "Diese Seite ›".
     */
    @Composable
    private fun WebMoreMenu(w: WebPane) {
        Box {
            Box(Modifier.size(38.dp).clip(CircleShape).background(if (webMore) Ui.Chalk.copy(alpha = 0.14f) else Color.Transparent).clickable(onClickLabel = "Mehr") {
                webMore = !webMore; webMorePage = null; webTools = false
                if (webMore) askPageVideo(w)
            }, contentAlignment = Alignment.Center) {
                Column(verticalArrangement = Arrangement.spacedBy(3.dp), horizontalAlignment = Alignment.CenterHorizontally) { repeat(3) { Box(Modifier.size(4.dp).clip(CircleShape).background(Ui.Chalk)) } }
            }
            if (webMore) androidx.compose.ui.window.Popup(alignment = Alignment.TopEnd, offset = androidx.compose.ui.unit.IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 46.dp.roundToPx() }),
                onDismissRequest = { webMore = false; webMorePage = null }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                MenuPanel {
                    val done = { webMore = false; webMorePage = null }
                    if (webMorePage == "page") {
                        MenuBack("Diese Seite") { webMorePage = null }
                        if (!w.current.private && WebLinks.isWeb(w.url)) MenuRow(Glyph.PIN, "Zum Schnellzugriff …") {
                            done()
                            val name = w.title.trim().take(60).let { if (it.isBlank() || it == w.url) WebLinks.shown(w.url) else it }
                            webQuick = QuickEditState(null, w.url, name, "*")
                        }
                        if (!w.current.private && w.notebook.isNotEmpty()) MenuRow(Glyph.PAGE, if (w.current.nb) "Tab zu den allgemeinen" else "Tab ins Notizbuch") {
                            done()
                            val nb = !w.current.nb
                            w.moveTab(w.current, nb)
                            browserFollow(w)
                            act.flash(if (nb) "Der Tab gehört jetzt zu „${webNb().second}“" else "Der Tab ist jetzt ein allgemeiner")
                        }
                        if ((Settings.webBlockAds || Settings.webBlockCookies) && WebLinks.isWeb(w.url)) {
                            val on = !uniffi.n0te_ffi.blockerOffHere(Settings.webBlockOff, w.url)
                            MenuRow(if (on) Glyph.LOCK else Glyph.UNLOCK, "Blocker", trailing = {
                                if (on) MenuNote("${w.current.blocked}")
                                Box(Modifier.padding(start = 8.dp)) { Switch(on) }
                            }) {
                                Settings.set("web_block_off", uniffi.n0te_ffi.blockerSetOff(Settings.webBlockOff, w.url, on))
                                WebBlock.configure(this@NotebookActivity)
                                done()
                                w.reload()
                                act.flash(if (on) "Blocker auf dieser Seite aus" else "Blocker auf dieser Seite an")
                            }
                        }
                        MenuRow(Glyph.LAPTOP, "Desktop-Version", trailing = { Switch(w.current.desktop) }) { w.current.askDesktop(!w.current.desktop) }
                        MenuRow(Glyph.GLOBE, "Im Browser öffnen") { done(); openOutside(android.net.Uri.parse(w.url), browserApp?.first) }
                        MenuRow(Glyph.SWAP, "Seiten tauschen") { done(); swapPanes() }
                        return@MenuPanel
                    }
                    // 0.52.0: the page's videos to tick, the quality, "Laden" — then all in the background (the ring).
                    if (webMorePage == "download") {
                        webDl?.let { d -> DownloadSheet(d, onBack = { webMorePage = null }) { done(); webDl = null } }
                        return@MenuPanel
                    }
                    MenuIcons(listOf(
                        Triple(Glyph.STAR, "Lesezeichen") { done(); webEditing = null; webList = "bookmarks" },
                        Triple(Glyph.LIST, "Verlauf") { done(); webEditing = null; webListQuery = ""; webList = "history" },
                        Triple(Glyph.SEARCH, Ui.word("search", "Suchen")) { done(); if (webFind == null) webFind = "" },
                        Triple(Glyph.SHARE, Ui.word("share", "Teilen")) { done(); shareWeb(w) },
                    ))
                    MenuLine()
                    // Zoom: − 100 % + (the text of pages from this host).
                    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).padding(start = 14.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        GlyphIcon(Glyph.LOUPE, Ui.Chalk, 18.dp)
                        Text("Zoom", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(start = 12.dp).weight(1f))
                        Box(Modifier.size(36.dp, 32.dp).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Kleiner") { webZoom(w, false) }, contentAlignment = Alignment.Center) { Text("−", color = Ui.Chalk, fontSize = 18.sp) }
                        Text("${w.current.zoom} %", color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "100 %") { webZoom(w, null) }.padding(horizontal = 6.dp, vertical = 6.dp))
                        Box(Modifier.size(36.dp, 32.dp).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Größer") { webZoom(w, true) }, contentAlignment = Alignment.Center) { Text("+", color = Ui.Chalk, fontSize = 18.sp) }
                    }
                    MenuRow(Glyph.DOWN, "Downloads") { done(); webList = null; webDownloadsOpen = true }
                    if (PrivateWeb.supported()) MenuRow(Glyph.PRIVATE, "Privater Tab") { done(); newPrivate(w) }
                    if (Browser.closed.isNotEmpty()) MenuRow(Glyph.RELOAD, "Tab wieder öffnen") { done(); reopenTab(w) }
                    // Reading: aloud, translated (WebReader.kt).
                    if (w.reading.speaking != null) MenuRow(Glyph.SPEAKER, "Vorlesen beenden") { done(); w.reading.hush() }
                    else MenuRow(Glyph.SPEAKER, "Vorlesen") { done(); w.reading.say(false) }
                    if (w.reading.translating != null) MenuRow(Glyph.TRANSLATE, "Original zeigen") { done(); w.reading.original() }
                    else MenuRow(Glyph.TRANSLATE, "Übersetzen") { done(); w.reading.translatePage() }
                    // Only with a video on the page.
                    if (webPageVideo == true) MenuRow(Glyph.DOWN, "Video herunterladen", trailing = { if (webPageVideos.size > 1) MenuNote("${webPageVideos.size}"); MenuMore() }) {
                        webDl = DlSheet(webPageVideos, w.url, w.title)
                        webMorePage = "download"
                    }
                    MenuLine()
                    MenuRow(Glyph.PAGE, "Diese Seite", trailing = { MenuMore() }) { webMorePage = "page" }
                    MenuRow(Glyph.SETTINGS, Ui.word("settings", "Einstellungen")) {
                        done()
                        startActivity(Intent(this@NotebookActivity, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "browser"))
                    }
                }
            }
        }
    }

    /** "Auf der Seite suchen" under the bar: the field (Enter: the next match), "n von m", ↑ ↓, ✕. */
    @Composable
    private fun WebFindBar(w: WebPane, q: String) {
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        val shape = RoundedCornerShape(20.dp)
        Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 5.dp).fillMaxWidth().bar(20f).padding(start = 12.dp, end = 4.dp, top = 3.dp, bottom = 3.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.SEARCH, Ui.Muted, 16.dp)
            Box(Modifier.weight(1f).padding(start = 8.dp).height(34.dp).clip(shape).background(Ui.Black.copy(alpha = 0.7f)).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
                if (q.isEmpty()) Text("Auf der Seite suchen", color = Ui.Muted, fontSize = 14.sp, maxLines = 1)
                BasicTextField(q, { t -> webFind = t; webFoundOn = w.url; w.find(t) }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                    keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Search),
                    keyboardActions = androidx.compose.foundation.text.KeyboardActions(onSearch = { w.findNext(true) }),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus))
            }
            Text(Browser.findLabel(q, w.current.findActive, w.current.findTotal), color = Ui.Muted, fontSize = 13.sp, maxLines = 1, modifier = Modifier.padding(horizontal = 10.dp))
            @Composable
            fun Small(g: Glyph, label: String, onClick: () -> Unit) =
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) { GlyphIcon(g, Ui.Chalk, 16.dp) }
            Small(Glyph.UP_ARROW, "Vorheriger Treffer") { w.findNext(false) }
            Small(Glyph.DOWN_ARROW, "Nächster Treffer") { w.findNext(true) }
            Small(Glyph.CLOSE, "Suche schließen") { webFind = null; webFoundOn = ""; w.find("") }
        }
        androidx.compose.runtime.LaunchedEffect(Unit) { focus.requestFocus() }
    }

    /**
     * Over the page: the bookmarks or the history (a tap opens, ✕ or holding takes out; the
     * history searchable), and the menu of a link held (new tab, copy, share).
     */
    @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
    @Composable
    private fun androidx.compose.foundation.layout.BoxScope.WebOverlays(w: WebPane, top: Float, r: Area) {
        val density = androidx.compose.ui.platform.LocalDensity.current
        webList?.let { kind ->
            val history = kind == "history"
            val rows = remember(kind, webListQuery, webMarks) {
                if (history) Browser.history(webListQuery).map { Triple(it.url, it.title, if (it.at > 0) timeAgo(it.at) else "") }
                else Browser.bookmarks().map { Triple(it.url, it.title, "") }
            }
            Column(Modifier.align(Alignment.TopEnd).padding(top = with(density) { top.toDp() }, end = 12.dp, start = 12.dp).widthIn(max = 520.dp).heightIn(max = 520.dp).panel().padding(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(if (history) "Verlauf" else "Lesezeichen", color = Ui.Chalk, fontSize = 16.sp, modifier = Modifier.weight(1f).padding(start = 6.dp))
                    Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Schließen") { webList = null }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp) }
                }
                if (history) Box(Modifier.padding(vertical = 6.dp).fillMaxWidth().height(36.dp).clip(RoundedCornerShape(18.dp)).background(Ui.Black.copy(alpha = 0.7f)).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
                    if (webListQuery.isEmpty()) Text("Im Verlauf suchen", color = Ui.Muted, fontSize = 14.sp)
                    BasicTextField(webListQuery, { webListQuery = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
                }
                if (rows.isEmpty()) Text(
                    when { !history -> "Noch keine Lesezeichen: ★ in der Adressleiste merkt sich eine Seite"; webListQuery.isEmpty() -> "Noch keine Seiten besucht"; else -> "Nichts gefunden" },
                    color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(12.dp))
                LazyColumn {
                    items(rows, key = { it.first }) { (url, title, ago) ->
                        val remove: () -> Unit = { if (history) Browser.forget(url) else Browser.unstar(url); webMarks++ }
                        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).combinedClickable(onLongClick = remove) { webList = null; webGo(w, url) }.padding(horizontal = 8.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically) {
                            GlyphIcon(if (history) Glyph.GLOBE else Glyph.STAR, if (history) Ui.Muted else Ui.Red, 15.dp)
                            Column(Modifier.weight(1f).padding(start = 10.dp)) {
                                Text(title.ifBlank { uniffi.n0te_ffi.webShownFull(url) }, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(listOf(uniffi.n0te_ffi.webShownFull(url), ago).filter { it.isNotEmpty() }.joinToString("  ·  "), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            Box(Modifier.size(28.dp).clip(CircleShape).clickable(onClickLabel = if (history) "Aus dem Verlauf nehmen" else "Lesezeichen entfernen", onClick = remove), contentAlignment = Alignment.Center) {
                                GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp)
                            }
                        }
                    }
                }
            }
        }
        // A link held: In neuem Tab öffnen, Link kopieren, Link teilen (at the press).
        w.linkMenu?.let { m ->
            val at = IntArray(2).also { w.web.getLocationInWindow(it) }
            val x = (at[0] - r.left + m.x).toInt()
            val y = (at[1] - r.top + m.y).toInt()
            androidx.compose.ui.window.Popup(popupPositionProvider = AtPoint(x, y), onDismissRequest = { w.linkMenu = null },
                properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                // 0.51.1: the small menu's rows (CompactMenu).
                MenuPanel {
                        Text(uniffi.n0te_ffi.webShownFull(m.url.ifEmpty { m.image?.takeIf { WebLinks.isWeb(it) } ?: "" }), color = Ui.Muted, fontSize = 12.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                        @Composable
                        fun Item(g: Glyph, title: String, onClick: () -> Unit) = MenuRow(g, title) { w.linkMenu = null; onClick() }
                        // pkg2 Q: a picture, a link into the notebook.
                        m.image?.let { src -> Item(Glyph.PICTURE, "Bild ins Notizbuch") { webPicture(src, m.x, m.y) } }
                        if (m.url.isNotEmpty()) Item(Glyph.LINK, if (Settings.webCards) "Als Karte ins Notizbuch" else "Link ins Notizbuch") { webLinkIn(m.url) }
                        if (m.url.isNotEmpty()) Item(Glyph.PLUS, "In neuem Tab öffnen") { if (w.newTab(m.url) == null) act.flash("Höchstens ${WebPane.MAX_TABS} Tabs") }
                        if (m.url.isNotEmpty()) Item(Glyph.COPY, "Link kopieren") {
                            val cm = getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                            cm.setPrimaryClip(android.content.ClipData.newPlainText(m.url, m.url))
                            act.flash("Link kopiert")
                        }
                        if (m.url.isNotEmpty()) Item(Glyph.SHARE, "Link teilen") {
                            val send = Intent(Intent.ACTION_SEND).apply { type = "text/plain"; putExtra(Intent.EXTRA_TEXT, m.url) }
                            runCatching { startActivity(Intent.createChooser(send, "Link teilen")) }.onFailure { act.flash("Teilen geht hier nicht") }
                        }
                }
            }
        }
    }

    /** The web bar's controls coming back / sliding away while the address field grows over the bar. */
    private fun webBarIn() = androidx.compose.animation.fadeIn(Move.spec(180, delay = 60)) +
        androidx.compose.animation.expandHorizontally(Move.spec(240))
    private fun webBarOut() = androidx.compose.animation.fadeOut(Move.spec(120)) +
        androidx.compose.animation.shrinkHorizontally(Move.spec(240))

    /** A thin line between menu parts. */
    @Composable
    private fun MenuDividerLine() = Box(Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(1.dp).background(Ui.Border))

    /**
     * Framing a cut-out of the web page: drag a frame (the rest dims), let go and it goes into
     * the notes; a tap without dragging or ✕ stops.
     */
    @Composable
    private fun SnipOverlay(w: WebPane, top: Float, modifier: Modifier) {
        var from by remember { mutableStateOf<androidx.compose.ui.geometry.Offset?>(null) }
        var to by remember { mutableStateOf<androidx.compose.ui.geometry.Offset?>(null) }
        Box(modifier.pointerInput(Unit) {
            detectDragGestures(
                onDragStart = { from = it; to = it },
                onDragEnd = {
                    val a = from; val b = to
                    from = null; to = null
                    webSnip = false
                    if (a == null || b == null) return@detectDragGestures
                    // Overlay → page view px (the overlay lies over the whole pane).
                    val at = IntArray(2).also { w.web.getLocationInWindow(it) }
                    val r = webRect
                    val rect = android.graphics.Rect(
                        (minOf(a.x, b.x) + r.left - at[0]).toInt(), (minOf(a.y, b.y) + r.top - at[1]).toInt(),
                        (maxOf(a.x, b.x) + r.left - at[0]).toInt(), (maxOf(a.y, b.y) + r.top - at[1]).toInt())
                    // The frame and the dimming leave the screen first (the copy is of what shows).
                    splitLayout.postDelayed({ captureToNotes(w, rect) }, 160)
                },
                onDragCancel = { from = null; to = null },
            ) { change, d -> change.consume(); to = to?.plus(d) }
        }.pointerInput(Unit) { detectTapGestures { if (from == null) webSnip = false } }) {
            androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
                val a = from; val b = to
                val dim = Color.Black.copy(alpha = 0.35f)
                if (a == null || b == null) { drawRect(dim, topLeft = androidx.compose.ui.geometry.Offset(0f, top), size = androidx.compose.ui.geometry.Size(size.width, size.height - top)); return@Canvas }
                val l = minOf(a.x, b.x); val t = maxOf(minOf(a.y, b.y), top); val rr = maxOf(a.x, b.x); val bb = maxOf(a.y, b.y)
                // Dimmed around the frame, the frame in the accent colour.
                drawRect(dim, topLeft = androidx.compose.ui.geometry.Offset(0f, top), size = androidx.compose.ui.geometry.Size(size.width, t - top))
                drawRect(dim, topLeft = androidx.compose.ui.geometry.Offset(0f, bb), size = androidx.compose.ui.geometry.Size(size.width, size.height - bb))
                drawRect(dim, topLeft = androidx.compose.ui.geometry.Offset(0f, t), size = androidx.compose.ui.geometry.Size(l, bb - t))
                drawRect(dim, topLeft = androidx.compose.ui.geometry.Offset(rr, t), size = androidx.compose.ui.geometry.Size(size.width - rr, bb - t))
                drawRect(Ui.Red, topLeft = androidx.compose.ui.geometry.Offset(l, t), size = androidx.compose.ui.geometry.Size(rr - l, bb - t), style = androidx.compose.ui.graphics.drawscope.Stroke(width = 2.dp.toPx()))
            }
            if (from == null) Row(Modifier.align(Alignment.TopCenter).padding(top = with(androidx.compose.ui.platform.LocalDensity.current) { top.toDp() } + 14.dp)
                .clip(RoundedCornerShape(16.dp)).background(Ui.Red).padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Rahmen um den Teil ziehen, der in die Notizen soll", color = Ui.OnAccent, fontSize = 13.sp)
                Box(Modifier.size(32.dp).clip(CircleShape).clickable(onClickLabel = "Abbrechen") { webSnip = false }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.OnAccent, 16.dp) }
            }
        }
    }

    /** Swaps left and right (top and bottom). */
    private fun swapPanes() {
        web?.let { w ->
            w.slot = 1 - w.slot
            split = 1f - split
            splitLayout.fraction = split
            splitLayout.requestLayout()
            return
        }
        seen?.let { s ->
            s.slot = 1 - s.slot
            split = 1f - split
            splitLayout.fraction = split
            splitLayout.requestLayout()
            return
        }
        if (panes.size < 2) return
        // More than two: the active one and the one beside it in its cut.
        if (cuts.isNotEmpty()) { cuts = uniffi.n0te_ffi.panesSwap(cuts, act.key.toULong()); splitLayout.cuts = cuts; return }
        val a = panes[0]
        panes.removeAt(0)
        panes.add(a)
        // The places swap, the views stay where they are in the layout (see SplitLayout.slotOf).
        split = 1f - split
        splitLayout.fraction = split
        // The one shown alone moved: the layout's index follows (else the hidden one got the room).
        splitLayout.maxed = maxed?.let { panes.indexOf(it) } ?: -1
        splitLayout.requestLayout()
    }

    /** [p] alone on screen for a while (null: both again). */
    private fun showAlone(p: Pane?) {
        maxed = p
        panes.forEach { it.container.visibility = if (p == null || it === p) View.VISIBLE else View.GONE }
        splitLayout.maxed = p?.let { panes.indexOf(it) } ?: -1
        if (p != null) activate(p)
    }

    private fun activate(p: Pane) {
        val prev = active
        if (prev === p) return
        active = p
        nbToolsSaved = Settings.str("nb_tools_${p.nbId}", "")
        prev?.let {
            it.menu = null
            it.held = null
            // The keyboard goes with the pane: typing there ends.
            it.finishText()
        }
    }

    /** ★ to [p]: the laptop (following or followed) and the laser go with it. */
    private fun setMain(p: Pane) {
        val old = mainPane
        if (old === p) return
        mainPane = p
        publishOpen()
        // (A pane led by the owner keeps following it.)
        old?.let { it.view.followDevice = it.ledBy }
        val laptop = SyncHub.laptop?.takeIf { it.online }
        if (laptop != null && (laptopFollows || following == laptop.id) && old?.nbId != p.nbId) SyncHub.requestOpen(laptop.id, p.nbId)
        p.view.followDevice = p.ledBy ?: following
        p.view.pushPresence()
    }

    /** The pane that tells others where I look in [nb]: the main one, else the first showing it. */
    private fun presenceOwner(nb: String): Pane? = mainPane?.takeIf { it.nbId == nb } ?: panes.firstOrNull { it.nbId == nb }

    private fun publishOpen() {
        SyncHub.openNotebook = mainPane?.nbId ?: panes.firstOrNull()?.nbId
        SyncHub.openNotebooks = panes.map { it.nbId }.toSet()
        showShares()
    }

    /**
     * The laptop's LIVE button or a summon for a notebook not on screen: with two panes it opens
     * in the main one (true); alone, a notebook opens on top as before (false).
     */
    private fun openFromOutside(nb: String, device: String?): Boolean {
        if (panes.size < 2) return false
        val m = mainPane ?: return false
        replacePane(m, nb, live = device)
        // It must be seen: not loaded into a pane hidden behind the other.
        showAlone(null)
        return true
    }

    /** Sync events to the panes showing that notebook; following the laptop is the main pane's. */
    private fun onSync(e: uniffi.n0te_ffi.FfiSyncEvent) {
        when (e) {
            // A shared web page (WebShare.kt): the owner's, shown beside; a guest's input for this tablet's.
            is uniffi.n0te_ffi.FfiSyncEvent.WebShare -> { showShares(); return }
            // pkg2 V: someone steers a video of an open notebook ("Gemeinsam schauen").
            is uniffi.n0te_ffi.FfiSyncEvent.Watch -> { if (panes.any { it.nbId == e.watch.notebook }) ensurePlayer().heard(e.guest, e.watch); return }
            is uniffi.n0te_ffi.FfiSyncEvent.WebFrame -> { seen?.takeIf { it.notebook == e.notebook && it.id == e.id }?.frame(e.seq.toLong(), e.jpeg); return }
            is uniffi.n0te_ffi.FfiSyncEvent.WebTiles -> { seen?.takeIf { it.notebook == e.notebook && it.id == e.id }?.tiles(e.seq.toLong(), e.base.toLong(), e.w.toInt(), e.h.toInt(), e.tiles); return }
            is uniffi.n0te_ffi.FfiSyncEvent.WebState -> { seen?.takeIf { it.notebook == e.notebook && it.id == e.id }?.state(e.typing, e.field, e.typist); return }
            is uniffi.n0te_ffi.FfiSyncEvent.WebInput -> {
                web?.sharer?.takeIf { it.notebook == e.notebook && it.takes(e.input) }?.let { sh -> sh.inject(e.guest, e.input); if (WebInputs.typing(e.input)) sh.typing(SyncHub.nameOf(e.guest)) }
                return
            }
            // A guest's mark on this tablet's shared page (WebMarks.kt).
            is uniffi.n0te_ffi.FfiSyncEvent.WebMark -> { web?.takeIf { it.sharer?.notebook == e.notebook }?.guestMark(e.guest, e.mark); return }
            is uniffi.n0te_ffi.FfiSyncEvent.GuestJoined, is uniffi.n0te_ffi.FfiSyncEvent.GuestLeft -> if (web != null) refreshWebInvites()
            else -> {}
        }
        when (e) {
            is uniffi.n0te_ffi.FfiSyncEvent.FollowRequest, is uniffi.n0te_ffi.FfiSyncEvent.DeviceOffline -> mainPane?.onSync(e)
            else -> panes.toList().forEach { it.onSync(e) }
        }
    }

    /** The controls over the pages: the toolbar for the active pane, each pane's own, the divider. */
    @Composable
    private fun Chrome() {
        val density = androidx.compose.ui.platform.LocalDensity.current
        val rects = paneRects
        Box(Modifier.fillMaxSize()) {
            panes.forEachIndexed { i, p ->
                val r = rects.getOrNull(i)
                androidx.compose.runtime.key(p) {
                    if (r != null && !r.isEmpty) {
                        Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })) {
                            // Two open (also while one is shown alone): each has its head.
                            p.Overlay(panes.size > 1, kotlin.math.max(0f, toolbarBottom - r.top))
                        }
                    }
                }
            }
            if (isSplit && rects.size == 2) {
                // The active pane: a thin frame in the accent colour.
                val ai = panes.indexOf(active)
                rects.getOrNull(ai)?.let { r ->
                    Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })
                        .border(2.dp, Ui.Red.copy(alpha = 0.75f)))
                }
            }
            // The web page beside: it slides in (and out when closed), its bar at its top where
            // the tool bar is on the notebook's side, the page as a card below.
            web?.let { w ->
                androidx.compose.runtime.key(w) {
                    val slide = remember { androidx.compose.animation.core.Animatable(0f) }
                    androidx.compose.runtime.LaunchedEffect(w.closing) {
                        if (w.closing) { slide.animateTo(0f, Move.spec(240, easing = androidx.compose.animation.core.FastOutLinearInEasing)); dropWeb() }
                        else slide.animateTo(1f, Move.spec(360))
                    }
                    val r = webRect
                    if (!r.isEmpty) {
                        val dx = ((1f - slide.value) * (r.width() + 60) * (if (w.slot == 1) 1 else -1)).toInt()
                        val bg = Ui.Black.toArgb()
                        val pen = penOnly
                        androidx.compose.runtime.SideEffect { w.container.translationX = dx.toFloat(); w.background(bg); w.marksView.penOnly = pen }
                        var roomTop by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
                        Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left + dx, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })) {
                            val gap = with(density) { 8.dp.toPx() }
                            WebBar(w, Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp, start = 10.dp, end = 10.dp).onGloballyPositioned { c ->
                                val room = c.boundsInRoot().bottom - r.top + gap
                                roomTop = room
                                w.topRoom(room.toInt())
                            })
                            if (webSnip) SnipOverlay(w, roomTop, Modifier.fillMaxSize())
                            // The bookmarks or the history over the page; a long press on a link's menu.
                            WebOverlays(w, roomTop, r)
                            // pkg2 T: the tab overview, ⋮ › Downloads, a swipe's arrow / the pull to refresh.
                            val topDp = with(density) { roomTop.toDp() }
                            if (webOverview) WebOverview(w, webNb().second, Modifier.padding(top = topDp, start = 8.dp, end = 8.dp, bottom = 8.dp).fillMaxSize(),
                                onShow = { t -> webOverview = false; w.show(t) }, onClose = { t -> w.close(t) },
                                onNew = { webOverview = false; if (w.newTab(Browser.start()) != null) webEditing = androidx.compose.ui.text.input.TextFieldValue("") },
                                onPrivate = if (PrivateWeb.supported()) ({ newPrivate(w) }) else null, onReopen = { i -> reopenTab(w, i) }) { webOverview = false }
                            if (webDownloadsOpen) DownloadsPanel(Modifier.align(Alignment.TopEnd).padding(top = topDp, end = 12.dp, start = 12.dp)) { webDownloadsOpen = false }
                            SwipeArrow(w, Modifier.padding(top = topDp))
                            // The whole page being photographed: it scrolls by itself, hands off (draws nothing).
                            if (webInto.busy?.taking == true) Box(Modifier.fillMaxSize().pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } })
                            // Marking: how, the colour, clear, end — floating over the page's bottom (it keeps its size).
                            if (w.marking != null) MarkStrip(w.markKind, w.markColour, "Markierungen dieser Seite löschen", Modifier.align(Alignment.BottomCenter).padding(bottom = 20.dp).widthIn(max = 448.dp),
                                { w.markLook(kind = it) }, { w.markLook(colour = it) }, { w.clearMarks() }) { w.mark(false) }
                            // pkg2 R: reading aloud's strip, the lookup's card, a translation's chip (WebReader.kt).
                            ReadingLayer(w, r, w.marking != null, insertNote = { n -> readingNote(n) }) { u -> if (w.newTab(u) == null) act.flash("Höchstens ${WebPane.MAX_TABS} Tabs") }
                        }
                    }
                }
            }
            // As a guest: the page the owner shares, its bar over its picture (WebShare.kt).
            seen?.let { s ->
                androidx.compose.runtime.key(s) {
                    val r = webRect
                    if (!r.isEmpty) {
                        val bg = Ui.Black.toArgb()
                        val pen = penOnly
                        androidx.compose.runtime.SideEffect { s.background(bg); s.penOnly = pen }
                        Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })) {
                            val gap = with(density) { 4.dp.toPx() }
                            SharedBar(s, Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp, start = 10.dp, end = 10.dp).onGloballyPositioned { c ->
                                s.topRoom((c.boundsInRoot().bottom - r.top + gap).toInt())
                            }) { seenClosed.add(s.id); dropSeen() }
                        }
                    }
                }
            }
            // pkg G: Weitermachen, two views together, "Gilt auf 4 Geräten".
            androidx.compose.runtime.LaunchedEffect(Together.pair) { pairChanged(Together.pair) }
            // (Above a bar at the bottom.)
            val barFoot = with(androidx.compose.ui.platform.LocalDensity.current) { barRoom.third.coerceAtLeast(0f).toDp() }
            TogetherLayer(Modifier.align(Alignment.BottomCenter).padding(bottom = barFoot + if (panes.any { it.selection != null }) 98.dp else 18.dp), panes.map { it.nbId })
            // As a guest, a shared page that isn't beside the notebook: offered.
            if (seen == null) panes.firstNotNullOfOrNull { p -> SyncHub.webShares[p.nbId]?.takeIf { SyncHub.joinedRole(p.nbId) != null } }?.let { e ->
                SharedOffer(e.by, Modifier.align(Alignment.BottomCenter).padding(bottom = barFoot + 64.dp)) { showShares(open = true) }
            }
            webShareAsk?.let { w -> WebShareConfirm(onClose = { webShareAsk = null }) { webShareAsk = null; Settings.set("web_share_ok", "1"); panes.firstOrNull()?.let { startWebShare(w, it.nbId) } } }
            // Shared: the page wants to open a link out or a download; the owner decides.
            web?.let { w -> w.asking?.let { a -> OutsideAsk(a) { w.answer(it) } } }
            // Into the notebook: the whole page's dialog, a PDF's question and where it goes, how far it is (WebInto.kt).
            web?.let { w -> WebIntoLayer(w) }
            // pkg2 T: the Schnellzugriff dialog; a page's file field asking ("Aus n0te").
            webQuick?.let { q -> val (nb, title, folder) = webNb(); QuickDialog(q, QuickFit.scopes(nb, title, folder), { quickDone(q, false) }, { quickDone(q, true) }) { webQuick = null } }
            webFileAsk?.let { a ->
                val (nb, title, _) = webNb()
                FileAskSheet(a, title, if (nb.isNotEmpty()) ({ webFileAsk = null; uploadPages(a) }) else null, { webFileAsk = null; uploadPicture(a) },
                    { runCatching { pickForPage.launch(a.params.createIntent()) }.onFailure { webFileAsk = null; a.answer(null) } }) { webFileAsk = null; a.answer(null) }
            }
            val sr = slotRects
            if (cuts.isEmpty() && (isSplit || sideView != null) && sr.size == 2) SplitDivider(sr[0], sr[1])
            if (cuts.isNotEmpty() && maxed == null) gridCuts.forEach { c -> androidx.compose.runtime.key(c.index) { CutDivider(c) } }
            dividerAt?.let { at -> if (divided && (sr.size == 2 || cuts.isNotEmpty())) DividerMenu(at) else androidx.compose.runtime.SideEffect { dividerAt = null } }
            // A page dragged out of the outline: where it would open beside (bright when it would).
            panes.firstOrNull { p -> p.dragNode != null && p.dragMoved && p.rows.any { it is FfiOutlineRow.Sheet && it.node == p.dragNode } }?.let { src ->
                val si = panes.indexOf(src)
                val zone = if (panes.size > 1) rects.getOrNull(1 - si)
                    else rects.getOrNull(si)?.let { r -> Area(r.left + (r.width() * 0.62f).toInt(), r.top, r.right, r.bottom) }
                val hot = src.besideSheet != null
                zone?.takeIf { !it.isEmpty }?.let { r ->
                    Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() })
                        .padding(14.dp).clip(RoundedCornerShape(22.dp)).background(Ui.Red.copy(alpha = if (hot) 0.22f else 0.07f))
                        .border(if (hot) 3.dp else 1.dp, Ui.Red.copy(alpha = if (hot) 1f else 0.5f), RoundedCornerShape(22.dp)), contentAlignment = Alignment.Center) {
                        Text(Voice.cased(if (panes.size > 1) "Hier öffnen" else "Daneben öffnen"), color = if (hot) Ui.OnAccent else Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold,
                            modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(if (hot) Ui.Red else Ui.Bar).padding(horizontal = 16.dp, vertical = 9.dp))
                    }
                }
            }
            panes.forEach { androidx.compose.runtime.key(it) { it.Ghost() } }
            val a = active
            val presents = a?.slides?.present == true
            // (Presenting has a bar only where a rule gives it one.)
            val barShows = a != null && a.graph == null && (!presents || Settings.bars.rules.any { it.`when` == "presenting" })
            if (!barShows) { toolbarRect = null; androidx.compose.runtime.SideEffect { barRoom = Triple(0f, 0f, 0f) } }
            if (a != null && barShows) androidx.compose.runtime.key(a) {
                // With a web page beside: compact, over the notebook only (it glides there and back).
                val w = web
                val full = slotRects.takeIf { it.isNotEmpty() }?.let { rs -> Area(0, 0, rs.maxOf { it.right }, rs.maxOf { it.bottom }) }
                val sideOpen = (w != null && !w.closing) || seen != null
                val over = if (sideOpen && paneRects.size == 1) paneRects[0] else full
                val compact = sideOpen
                // Glides when the web page comes or goes; follows at once otherwise (turning the
                // tablet, dragging the divider), and starts where it is (no growing in).
                val leftA = remember { androidx.compose.animation.core.Animatable(-1f) }
                val widthA = remember { androidx.compose.animation.core.Animatable(-1f) }
                var wasCompact by remember { mutableStateOf(compact) }
                androidx.compose.runtime.LaunchedEffect(over, compact) {
                    val o = over ?: return@LaunchedEffect
                    val glide = compact != wasCompact && widthA.value > 0f
                    wasCompact = compact
                    if (!glide) { leftA.snapTo(o.left.toFloat()); widthA.snapTo(o.width().toFloat()); return@LaunchedEffect }
                    val spec = androidx.compose.animation.core.tween<Float>(360, easing = androidx.compose.animation.core.FastOutSlowInEasing)
                    kotlinx.coroutines.coroutineScope {
                        launch { leftA.animateTo(o.left.toFloat(), spec) }
                        launch { widthA.animateTo(o.width().toFloat(), spec) }
                    }
                }
                val left = leftA.value.toInt()
                val width = widthA.value.toInt()
                Box((if (over == null || width <= 0) Modifier.fillMaxWidth() else Modifier.offset { androidx.compose.ui.unit.IntOffset(left, 0) }.width(with(density) { width.toDp() })).fillMaxHeight()) {
                    a.Toolbar(compact)
                }
            }
            if (barEditing) BarEditor(shownBar.ifEmpty { null }) { barEditing = false; barFold = null; keepToolsInBar(); applyTools(); tick++ }
            // pkg2 V: the video player over everything (its picture is the web view under this layer), "+ → Video".
            player?.let { pl ->
                if (pl.isOpen) {
                    if (panes.none { it.nbId == pl.nbId }) androidx.compose.runtime.SideEffect { pl.close() }
                    else {
                        // (Hidden under the tab overview: its picture can't be drawn over it, 0.51.1.)
                        val covered = webOverview
                        androidx.compose.runtime.SideEffect { pl.covered = covered }
                        if (!covered) VideoLayer(pl, panes.firstOrNull { it.nbId == pl.nbId }?.readOnly ?: true)
                    }
                }
                if (pl.asking) VideoAskDialog(
                    onDone = { url, format -> pl.asking = false; act.videoPane()?.let { vp -> pl.addFromWeb(vp, url, "", null, true, format) } },
                    onFile = { format -> pl.asking = false; videoFileFormat = format; pickVideo.launch(arrayOf("video/*", "audio/*")) },
                    onCancel = { pl.asking = false },
                )
            }
            // Friends beside the notebook: it makes room where there is some, else they lie over it.
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
                val screen = maxWidth.value
                val shows = side.shown && panes.none { it.slides != null || it.graph != null }
                val room = if (shows && screen >= FriendsSide.WIDE) with(density) { FriendsSide.WIDTH.dp.roundToPx() } else 0
                androidx.compose.runtime.SideEffect {
                    val lp = splitLayout.layoutParams as? FrameLayout.LayoutParams
                    if (lp != null && lp.rightMargin != room) { lp.rightMargin = room; splitLayout.layoutParams = lp }
                }
                if (shows) FriendsPanel(side, screen, Modifier.align(Alignment.CenterEnd))
                // A panel that lies over the notebook leaves no room for the small message (then a toast says it).
                quickFits = !shows || room > 0
                val q = Friends.quick
                if (q != null && !presenting && quickFits && !Friends.isShown(q.chat).and(!Friends.quickOpen)) androidx.compose.runtime.key(q.chat) {
                    QuickCard(q, Modifier.align(Alignment.BottomEnd).navigationBarsPadding().imePadding().padding(start = 18.dp, end = 18.dp + with(density) { room.toDp() }, bottom = barFoot + 62.dp)) { side.open(it) }
                }
            }
            side.draft?.let { d -> androidx.compose.runtime.key(d) { FriendsSendCard(d) { side.draft = null } } }
            // The colour being dragged to fill: a drop of it under the finger.
            colorDrop?.let { d ->
                Box(Modifier.offset { androidx.compose.ui.unit.IntOffset((d.at.x - 20.dp.toPx()).toInt(), (d.at.y - 20.dp.toPx()).toInt()) }.size(40.dp)
                    .shadow(6.dp, CircleShape).clip(CircleShape).background(Color(d.color)).border(3.dp, Ui.Chalk, CircleShape), contentAlignment = Alignment.Center) {
                    val dark = androidx.core.graphics.ColorUtils.calculateLuminance(d.color) < 0.5
                    GlyphIcon(Glyph.BUCKET, if (dark) Color.White else Color.Black, 20.dp)
                }
            }
        }
    }

    /** More than two panes: the strip at one cut — dragged, it moves that cut; a tap: the chips' menu. */
    @Composable
    private fun CutDivider(c: uniffi.n0te_ffi.FfiPaneCut) {
        val density = androidx.compose.ui.platform.LocalDensity.current
        val touch = with(density) { 32.dp.toPx() }
        val mid = if (c.across) c.x + c.w * c.at else c.y + c.h * c.at
        val cut by androidx.compose.runtime.rememberUpdatedState(c)
        val drag = Modifier.pointerInput(c.index, c.across) {
            var at = 0f
            detectDragGestures(onDragStart = { at = if (cut.across) cut.x + cut.w * cut.at else cut.y + cut.h * cut.at }) { change, d ->
                change.consume()
                at += if (cut.across) d.x else d.y
                val share = if (cut.across) (at - cut.x) / cut.w.coerceAtLeast(1f) else (at - cut.y) / cut.h.coerceAtLeast(1f)
                cuts = uniffi.n0te_ffi.panesSetAt(cuts, cut.index.toUInt(), share)
                splitLayout.cuts = cuts
            }
        }
        val origin = if (c.across) androidx.compose.ui.geometry.Offset(mid - touch / 2, c.y) else androidx.compose.ui.geometry.Offset(c.x, mid - touch / 2)
        val tap = Modifier.pointerInput(c.index, origin) { detectTapGestures { p -> dividerAt = if (dividerAt != null) null else origin + p } }
        val (w, h) = if (c.across) touch to c.h else c.w to touch
        Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(origin.x.toInt(), origin.y.toInt()) }.size(with(density) { w.toDp() }, with(density) { h.toDp() }).then(tap).then(drag), contentAlignment = Alignment.Center) {
            Box(Modifier.size(if (c.across) 6.dp else 56.dp, if (c.across) 56.dp else 6.dp).clip(RoundedCornerShape(3.dp)).background(if (dividerAt != null) Ui.Red else Ui.Muted))
        }
    }

    /**
     * "Bereich teilen" (more than two panes, in the settings): pane [p] split once more, side by
     * side ([across]) or above each other; the new part shows the same notebook at the page in
     * view (⧉ → another notebook goes there).
     */
    private fun splitPane(p: Pane, across: Boolean) {
        p.menu = null
        if (!Settings.manyPanes || sideView != null || panes.size >= 4) { p.flash("Höchstens 4 Bereiche"); return }
        val n = Pane(p.nbId, p.view.currentSheet()?.sheetId, null, null, null)
        val wide = splitLayout.width >= splitLayout.height
        val base = when {
            cuts.isNotEmpty() -> cuts
            panes.size == 2 -> uniffi.n0te_ffi.panesTwo(wide, split, panes[0].key.toULong(), panes[1].key.toULong())
            else -> "p${p.key}"
        }
        val next = uniffi.n0te_ffi.panesSplit(base, p.key.toULong(), n.key.toULong(), across)
        if (next.isEmpty()) return
        showAlone(null)
        addPane(n, panes.indexOf(p) + 1)
        cuts = next
        splitLayout.cuts = next
    }

    /** The strip between the panes: drag it to share the room (it snaps to thirds and the half); to an edge closes that pane. */
    @Composable
    private fun SplitDivider(r0: Area, r1: Area) {
        val density = androidx.compose.ui.platform.LocalDensity.current
        val across = r0.top == r1.top // side by side
        val total = if (across) r1.right.toFloat() else r1.bottom.toFloat()
        // The drag below keeps running across resizes of the window: it reads the size now.
        val totalNow by androidx.compose.runtime.rememberUpdatedState(total)
        val mid = if (across) (r0.right + r1.left) / 2f else (r0.bottom + r1.top) / 2f
        val touch = with(density) { 32.dp.toPx() }
        val closing = closingPane
        // The pane that would close: dimmed, saying so.
        if (closing >= 0) (if (closing == 0) r0 else r1).let { r ->
            Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(r.left, r.top) }.size(with(density) { r.width().toDp() }, with(density) { r.height().toDp() }).background(Color.Black.copy(alpha = 0.55f)),
                contentAlignment = Alignment.Center) {
                Text(Voice.cased("Loslassen schließt"), color = Ui.OnAccent, fontSize = 14.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold,
                    modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(Ui.Red).padding(horizontal = 14.dp, vertical = 8.dp))
            }
        }
        val pos = androidx.compose.runtime.rememberUpdatedState(mid)
        val drag = Modifier.pointerInput(across) {
            var at = 0f
            detectDragGestures(
                onDragStart = { at = pos.value },
                onDragEnd = {
                    closingPane = -1
                    when (val rel = SplitGeometry.release(split)) {
                        is SplitGeometry.Release.Close -> {
                            val w = web
                            val shared = seen
                            when {
                                w == null && shared == null -> panes.getOrNull(rel.pane)?.let { closePane(it) }
                                rel.pane == sideSlot -> if (w != null) closeWeb() else if (shared != null) { seenClosed.add(shared.id); dropSeen() }
                                // The notebook doesn't close for the web page: it keeps a little room.
                                else -> { split = if (rel.pane == 0) SplitGeometry.CLOSE_AT else 1f - SplitGeometry.CLOSE_AT; splitLayout.fraction = split }
                            }
                        }
                        is SplitGeometry.Release.Snap -> { split = rel.fraction; splitLayout.fraction = split }
                    }
                },
                onDragCancel = { closingPane = -1; split = SplitGeometry.release(split).let { (it as? SplitGeometry.Release.Snap)?.fraction ?: 0.5f }; splitLayout.fraction = split },
            ) { change, d ->
                change.consume()
                at += if (across) d.x else d.y
                split = (at / totalNow).coerceIn(0.05f, 0.95f)
                closingPane = SplitGeometry.closing(split).let { c -> if (sideView != null && c >= 0 && c != sideSlot) -1 else c }
                splitLayout.fraction = split.coerceIn(0.1f, 0.9f)
            }
        }
        // A tap (no drag): its menu with the chips that lay over the pages.
        val origin = if (across) androidx.compose.ui.geometry.Offset(mid - touch / 2, r0.top.toFloat()) else androidx.compose.ui.geometry.Offset(r0.left.toFloat(), mid - touch / 2)
        val tap = Modifier.pointerInput(across, origin) { detectTapGestures { p -> dividerAt = if (dividerAt != null) null else origin + p } }
        val lit = dividerAt != null
        if (across) {
            Box(Modifier.offset { androidx.compose.ui.unit.IntOffset((mid - touch / 2).toInt(), 0) }.size(with(density) { touch.toDp() }, with(density) { r0.height().toDp() }).then(tap).then(drag), contentAlignment = Alignment.Center) {
                Box(Modifier.size(6.dp, 56.dp).clip(RoundedCornerShape(3.dp)).background(if (lit) Ui.Red else Ui.Muted))
            }
        } else {
            Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(0, (mid - touch / 2).toInt()) }.size(with(density) { r0.width().toDp() }, with(density) { touch.toDp() }).then(tap).then(drag), contentAlignment = Alignment.Center) {
                Box(Modifier.size(56.dp, 6.dp).clip(RoundedCornerShape(3.dp)).background(if (lit) Ui.Red else Ui.Muted))
            }
        }
    }

    /**
     * The divider's menu (a tap on it): each notebook on screen with its chips — guests, live,
     * following, zoom, page — which lay over its pages before. Their own menus open from here.
     */
    @Composable
    private fun DividerMenu(at: androidx.compose.ui.geometry.Offset) {
        val density = androidx.compose.ui.platform.LocalDensity.current
        // A tap beside closes it.
        Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { dividerAt = null } })
        var size by remember { mutableStateOf(androidx.compose.ui.unit.IntSize.Zero) }
        val room = window.decorView.let { androidx.compose.ui.unit.IntSize(it.width, it.height) }
        val gap = with(density) { 14.dp.roundToPx() }
        val (x, y) = SplitGeometry.menuAt(at.x.toInt(), at.y.toInt(), size.width, size.height, room.width, room.height, gap)
        // Beside a web page: the notebook's pane only.
        val shown = if (sideView != null) panes.take(1) else panes.toList()
        Column(Modifier.offset { androidx.compose.ui.unit.IntOffset(x, y) }.onSizeChanged { size = it }.panel().padding(10.dp).widthIn(max = 520.dp)) {
            shown.forEachIndexed { i, p ->
                androidx.compose.runtime.key(p) {
                    if (i > 0) Box(Modifier.padding(vertical = 6.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
                    Row(Modifier.padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        if (p === mainPane && shown.size > 1) GlyphIcon(Glyph.STAR, Ui.Red, 13.dp)
                        Text(p.title, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 6.dp))
                    }
                    Row(Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { p.PaneChips() }
                }
            }
        }
    }

    /** All notebooks for "Daneben öffnen" (BesidePicker.kt): cover, folder, pages, when last opened, pinned, tags. */
    private fun besideBooks(then: (List<Beside.Book>) -> Unit) {
        N0te.background({
            val opened = LibraryOrg.opened(Settings.str("lib_opened", ""))
            N0te.library.notebookIds().mapNotNull { id ->
                runCatching {
                    N0te.library.loadNotebook(id).use { nb -> Beside.Book(id, nb.title(), nb.cover(), nb.folder(), nb.sheetCount().toInt(), opened[id] ?: 0L, nb.pinned(), nb.tags()) }
                }.getOrNull()
            }
        }) { r -> then(r.getOrDefault(emptyList())) }
    }

    /** One notebook on screen (alone, or one of two side by side): its page view, ink layer, outline, menus. */
    @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class, androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    private inner class Pane(val nbId: String, var startSheet: String?, var shareItems: ArrayList<String>?, val liveDevice: String?, var startCamera: String?) : NotebookView.Listener {
        /** Names the pane in the cuts (more than two panes). */
        val key: Long = paneKeys++

        /** pkg G: what [startSheet] shows at first (x0, y0, x1, y1). */
        var startView: FloatArray? = null

        /** Where this pane is, for the own devices. */
        fun place(): uniffi.n0te_ffi.FfiPlace? {
            val (sheet, v) = view.currentView() ?: return null
            return uniffi.n0te_ffi.FfiPlace(nbId, title, sheet, currentPage.coerceAtLeast(0).toUInt(), v.toList(), view.scale, 0uL)
        }

        /** Shows [r] of page [sheet] (nothing known about it: the page as it opens). */
        fun goTo(sheet: String, r: FloatArray?) {
            if (sheet.isEmpty()) return
            if (r == null || r.size < 4 || r[2] - r[0] <= 1f || !view.lookAt(sheet, android.graphics.RectF(r[0], r[1], r[2], r[3]))) view.showPage(sheet)
        }

        /** Where the pair's other view is ([v] of page [sheet]): this one goes along as its role says (core `pair_view`). */
        private fun pairGo(role: Int, sheet: String, v: List<Float>) {
            val p = model?.placed?.firstOrNull { it.sheetId == sheet } ?: return
            val (mySheet, mine) = view.currentView() ?: return
            if (view.penBusy || view.height == 0) return
            uniffi.n0te_ffi.togetherPairView(role.toUByte(), mySheet, mine.toList(), sheet, v, p.rect.width(), p.rect.height(), view.width.toFloat() / view.height, view.handAt.toULong(), System.currentTimeMillis().toULong())
                ?.let { view.followTo(sheet, android.graphics.RectF(it[0], it[1], it[2], it[3])) }
        }

        /** The pair's pen writes on page [sheet]: this big view shows it when it is out of sight. */
        private fun pairInk(sheet: String, samples: ByteArray) {
            if (samples.size < 16 || System.currentTimeMillis() - view.handAt < 1200) return
            val p = model?.placed?.firstOrNull { it.sheetId == sheet } ?: return
            val y = java.nio.ByteBuffer.wrap(samples).order(java.nio.ByteOrder.LITTLE_ENDIAN).getFloat(samples.size - 12)
            val mine = view.currentView()?.takeIf { it.first == sheet }?.second?.toList()
            uniffi.n0te_ffi.togetherPairInk(mine, y, p.rect.width(), p.rect.height(), view.width.toFloat() / view.height.coerceAtLeast(1))
                ?.let { view.followTo(sheet, android.graphics.RectF(it[0], it[1], it[2], it[3])) }
        }

        /** "Kopieren" / "Ausschneiden": into n0te's paste, and to the other devices (picture, words, ink). */
        fun copySelected(cut: Boolean, then: () -> Unit) {
            val sel = selection
            val m = model
            if (sel == null || m == null || !Together.sharesCopies()) return view.copySelection(cut, then)
            var png: ByteArray? = null
            var done = false
            val words = ArrayList<String>()
            // The words first (a cut takes the strokes away; all on the one I/O thread, in order).
            sel.parts.forEach { p -> m.copiedText(p.sheetId, p.ids, null) { t -> if (t.isNotEmpty()) words += t } }
            fun send() {
                val c = N0te.clip
                val bytes = png ?: return
                if (!done || c == null) return
                val ink = c.data.map { view.moved(it, -c.bounds.left, -c.bounds.top) }
                Together.copied(bytes, words.joinToString("\n"), ink, c.bounds.width(), c.bounds.height())
            }
            view.selectionPng { b -> png = b ?: ByteArray(0); send() }
            view.copySelection(cut) { done = true; then(); send() }
        }

        /** A cut-out was taken: to the other devices as a picture, with the words in it. */
        private fun shareSnip() {
            val img = N0te.clip?.image ?: return
            val (sheet, r) = view.snipped ?: return
            if (!Together.sharesCopies()) return
            model?.copiedText(sheet, emptyList(), r) { text ->
                N0te.aside("n0te-snip", {
                    val out = java.io.ByteArrayOutputStream()
                    android.graphics.BitmapFactory.decodeFile(N0te.library.blobPath(img.blob))?.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
                    out.toByteArray()
                }) { res -> res.getOrNull()?.takeIf { it.isNotEmpty() }?.let { Together.copied(it, text, emptyList(), img.w, img.h) } }
            }
        }

        val view = NotebookView(this@NotebookActivity)
        val inkOverlay = InkOverlay(this@NotebookActivity)
        /** Live web pages as pages of this notebook (LivePages): behind the page view. */
        val livePages = LivePages(this@NotebookActivity, view)
        /** "Webseite einfügen" / "Adresse ändern" asked (null: not). */
        var webAsk by mutableStateOf<WebPageAsk?>(null)
        var model: NotebookModel? = null
        /** The pane's views: pages, live ink, the text editor. */
        lateinit var container: FrameLayout
        /** Closed: answers still arriving from the background are dropped. */
        var closed = false
        val inlineReady get() = ::inline.isInitialized

        /** pkg2 V: this pane as the video player sees it (null before its notebook is open). */
        fun videoPane(): VideoPane? = model?.let { VideoPane(nbId, it, view, paneRects.getOrNull(panes.indexOf(this)) ?: Area.NONE, readOnly) }

        /** Builds the pane's views (once, before it is added). */
        fun build(): FrameLayout {
            view.listener = this
            view.setOnDragListener(dragListener)
            view.inkLayer = inkOverlay
            view.tool = tool; view.colorIdx = colorIdx; view.widthIdx = widthIdx
            inline = InlineTextEditor(this@NotebookActivity, view).apply {
                visibility = View.GONE
                onText = { t -> inlineOn?.let { (sid, bid) -> model?.setText(sid, bid, t) }; post { keepCursorVisible() } }
                onBlock = { textBlock = it }
                onInline = { textInline = it }
            }
            // pkg2 V: strokes remember the video's time; chips, stills and videos on the pages.
            view.videoHooks = object : NotebookView.VideoHooks {
                private fun at(): Area = paneRects.getOrNull(panes.indexOf(this@Pane)) ?: Area.NONE
                override fun inkStarts(x: Float, y: Float): Pair<String, Double>? = player?.takeIf { it.isOpen }?.inkStarts(nbId, at().left + x, at().top + y)
                override fun penUp() { player?.penUp() }
                override fun inked(sheetId: String, bounds: android.graphics.RectF) { player?.inked(nbId, sheetId, bounds) }
                private fun hit(p: Placed, lx: Float, ly: Float, scale: Float): VideoNotes.Hit? {
                    val st = model?.sheets?.get(p.sheetId) ?: return null
                    return VideoNotes.hit(p, st, lx, ly, scale, resources.displayMetrics.density)
                }
                override fun hits(p: Placed, lx: Float, ly: Float, scale: Float) = hit(p, lx, ly, scale) != null
                override fun tap(p: Placed, lx: Float, ly: Float, scale: Float): Boolean {
                    when (val h = hit(p, lx, ly, scale)) {
                        is VideoNotes.Hit.Jump -> ensurePlayer().jump(nbId, h.video, h.t)
                        is VideoNotes.Hit.Open -> ensurePlayer().open(nbId, h.video, null, h.sheet to h.frame)
                        null -> return false
                    }
                    return true
                }
            }
            view.live = object : NotebookView.LiveSink {
                override fun samples(sheetId: String, stroke: Long, seq: Int, brush: uniffi.n0te_ffi.FfiBrush, samples: ByteArray, done: Boolean) =
                    SyncHub.liveStroke(nbId, sheetId, stroke, seq, brush, samples, done)
                // One frame per notebook: the same notebook twice tells where the main pane looks.
                override fun presence(sheetId: String?, rect: FloatArray, zoom: Float, laser: FloatArray?) {
                    if (presenceOwner(nbId) === this@Pane) SyncHub.presence(nbId, sheetId, rect, zoom, laser)
                }
                override fun erase(sheetId: String, ids: List<String>, dabs: FloatArray) = SyncHub.liveErase(nbId, sheetId, ids, dabs)
                override fun laser(sheetId: String, samples: FloatArray, down: Boolean) = SyncHub.laser(nbId, sheetId, samples, down)
                override fun cancel(sheetId: String, stroke: Long) = SyncHub.liveCancel(nbId, sheetId, stroke)
            }
            // The pen's hover cursor on a layer of its own (moving it redraws only that).
            val cursor = object : View(this@NotebookActivity) {
                override fun onDraw(canvas: android.graphics.Canvas) = view.drawCursorLayer(canvas)
            }.apply { isClickable = false; isFocusable = false; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
            view.cursorLayer = cursor
            container = FrameLayout(this@NotebookActivity).apply {
                addView(view, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                addView(cursor, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                addView(inkOverlay, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                addView(inline, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            }
            livePages.outside = { u -> openOutside(u) }
            livePages.readOnly = { readOnly }
            livePages.attach(container)
            return container
        }

        /** The notebook's model of another pane showing it (one model per notebook: edits show in both at once). */
        private fun sharedModel(): NotebookModel? = panes.firstOrNull { it !== this && it.nbId == nbId && it.model != null }?.model

        /** Opens the notebook (or joins the other pane's model when it shows the same one). */
        fun start() {
            if (liveDevice != null) flash("Live mit dem Laptop")
            sharedModel()?.let { attach(it); return }
            N0te.background({ N0te.library.loadNotebook(nbId) }) { r ->
                if (closed) return@background
                sharedModel()?.let { attach(it); return@background }
                val nb = r.getOrNull() ?: run {
                    Toast.makeText(this@NotebookActivity, "Notizbuch nicht lesbar", Toast.LENGTH_LONG).show()
                    if (panes.size > 1) closePane(this) else finish()
                    return@background
                }
                lateinit var m: NotebookModel
                m = NotebookModel(nb) { panes.filter { it.model === m }.forEach { it.onModelChanged() } }
                m.onUndoState = { panes.filter { it.model === m }.forEach { p -> p.canUndo = m.canUndo(); p.canRedo = m.canRedo() } }
                attach(m)
                m.refreshOutline { m.indexAll() }
            }
        }

        private fun attach(m: NotebookModel) {
            model = m
            view.model = m
            if (m.placed.isNotEmpty()) onModelChanged()
        }

        /** The first pane holding this model: it reloads and speaks for both. */
        private val leads get() = panes.firstOrNull { it.model === model && model != null } === this

        /** Leaving (the app, or this pane): text done, picture and position kept, saved. */
        fun pause() {
            // Leaving for good or rebuilt: a graph being edited is stored (its edits live only here).
            if (graph != null && (isFinishing || isChangingConfigurations)) finishGraph(true)
            finishText()
            saveThumbnail()
            // Next time the notebook opens where it was left.
            view.cameraState()?.let { Settings.set("last_view_$nbId", it) }
            // Away: the web pages stop (their last pictures kept).
            livePages.paused = true
            model?.flush()
        }

        fun close() {
            if (closed) return
            if (graph != null) finishGraph(true)
            pause()
            closed = true
            menu = null
            // Nobody looks at it here any more: the others' frame of mine goes.
            if (panes.none { it !== this && it.nbId == nbId } && SyncHub.sharing(nbId)) SyncHub.presence(nbId, null, FloatArray(4), 0f, null)
            inkOverlay.release()
            livePages.destroy()
        }

        /** Two panes: which notebook, which page, ★ (laptop and guests), shown alone, close. */
        @Composable
        fun PaneHead(modifier: Modifier) {
            val isMain = mainPane === this
            Row(modifier.bar(18f).padding(start = 4.dp, end = 4.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = if (isMain) "Hauptbereich" else "Zum Hauptbereich machen") {
                    if (isMain) flash("★ Hauptbereich: der Laptop, der Laser und Herbeirufen gehören hierher") else { setMain(this@Pane); flash("★ Laptop und Gäste sehen jetzt diesen Bereich") }
                }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.STAR, if (isMain) Ui.Red else Ui.Muted, 17.dp) }
                // The title gives way first in a narrow pane (any size now): the buttons keep their room.
                Text(title, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false).widthIn(max = 200.dp))
                if (pageCount > 0) Text(Voice.cased(" · $currentPage/$pageCount"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1, softWrap = false)
                Spacer(Modifier.width(4.dp))
                // Swap the two panes, right from the head (it was only in the ⧉ menu).
                if (panes.size > 1 && maxed == null) Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Seiten tauschen") { swapPanes() },
                    contentAlignment = Alignment.Center) { GlyphIcon(Glyph.SWAP, Ui.Chalk, 16.dp) }
                val alone = maxed === this@Pane
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = if (alone) "Beide zeigen" else "Nur diesen zeigen") { showAlone(if (alone) null else this@Pane) },
                    contentAlignment = Alignment.Center) { GlyphIcon(if (alone) Glyph.RESTORE else Glyph.MAXIMIZE, Ui.Chalk, 16.dp) }
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Schließen") { closePane(this@Pane) },
                    contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Chalk, 16.dp) }
            }
        }

        /**
         * ⧉ "Daneben öffnen": a window over the notebook (its rules in BesidePicker.kt). On top
         * where the choice goes: Links/Rechts (Oben/Unten upright); with two open, which of them
         * it replaces. Tabs: Notizbücher (the library's places on the left, their covers on the
         * right, one search through all of them), Seiten von hier (this notebook again, at a
         * page), Webseite (an address, the bookmarks and the pages seen lately). One tap opens.
         * More than two panes (settings): "Bereich teilen" at its foot.
         */
        @Composable
        fun BesideDialog() {
            var books by remember { mutableStateOf<List<Beside.Book>?>(null) }
            androidx.compose.runtime.LaunchedEffect(Unit) { besideBooks { books = it } }
            var tab by remember { mutableStateOf(Beside.Tab.of(Settings.str("beside_tab", "books"))) }
            var place by remember { mutableStateOf<Beside.Place>(Beside.Place.Recent) }
            var find by remember { mutableStateOf("") }
            var pageFind by remember { mutableStateOf("") }
            var address by remember { mutableStateOf("") }
            // More than two panes: it goes beside this one as ever (no Links / Rechts).
            val grid = cuts.isNotEmpty()
            val two = panes.size >= 2 && !grid
            var slot by remember { mutableIntStateOf(Beside.firstSlot(if (two) 2 else 1, panes.indexOf(this@Pane).coerceAtLeast(0), Settings.str("beside_slot", "1").toIntOrNull() ?: 1)) }
            val across = splitLayout.width >= splitLayout.height
            val shared = SyncHub.joined.map { it.notebook }.toSet()
            val close = { menu = null }
            val to = if (grid) -1 else slot
            Dialog(onDismissRequest = close, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
                N0teType {
                    // A tap beside the card closes it (the card keeps its own taps).
                    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().imePadding().pointerInput(Unit) { detectTapGestures { close() } }.padding(16.dp),
                        contentAlignment = Alignment.Center) {
                        val roomy = maxWidth >= 620.dp
                        Column(Modifier.widthIn(max = 780.dp).fillMaxWidth().heightIn(max = 664.dp).fillMaxHeight().pointerInput(Unit) { detectTapGestures { } }.panel()) {
                            Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 10.dp, top = 12.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                                Heading("Daneben öffnen", 20.sp, Modifier.weight(1f), oneLine = true)
                                if (!grid) {
                                    if (two) Caption("Ersetzt", Modifier.padding(end = 8.dp))
                                    SlotSwitch(Beside.slotNames(across), across, slot) { slot = it }
                                }
                                Box(Modifier.padding(start = 6.dp).size(40.dp).clip(CircleShape).clickable(onClickLabel = "Schließen") { close() }, contentAlignment = Alignment.Center) {
                                    GlyphIcon(Glyph.CLOSE, Ui.Chalk, 20.dp)
                                }
                            }
                            Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                                Beside.Tab.entries.forEach { t -> BesideTab(t.label, tab == t) { tab = t; Settings.set("beside_tab", t.key) } }
                            }
                            Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                            Box(Modifier.weight(1f).fillMaxWidth()) {
                                when (tab) {
                                    Beside.Tab.BOOKS -> BesideBooks(books, place, { place = it; find = "" }, find, { find = it }, shared, roomy, to)
                                    Beside.Tab.PAGES -> BesidePages(pageFind, { pageFind = it }, to)
                                    Beside.Tab.WEB -> BesideWeb(address, { address = it }, to)
                                }
                            }
                            // More than two panes (settings): this pane split once more.
                            if (Settings.manyPanes && sideView == null && panes.size < 4) {
                                Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                                Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Caption("Bereich teilen", Modifier.weight(1f))
                                    Btn("Nebeneinander", BtnKind.QUIET) { splitPane(this@Pane, true) }
                                    Btn("Untereinander", BtnKind.QUIET) { splitPane(this@Pane, false) }
                                }
                            }
                        }
                    }
                }
            }
        }

        /** Links | Rechts (Oben | Unten): where the choice goes, each with a little picture of the halves. */
        @Composable
        fun SlotSwitch(names: List<String>, across: Boolean, slot: Int, pick: (Int) -> Unit) {
            val outer = RoundedCornerShape(18.dp)
            Row(Modifier.clip(outer).background(Ui.Black).border(1.dp, Ui.Border, outer).padding(3.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                names.forEachIndexed { i, name ->
                    val on = i == slot
                    val fg = if (on) Ui.Black else Ui.Chalk
                    Row(Modifier.height(30.dp).clip(RoundedCornerShape(15.dp)).background(if (on) Ui.Chalk else Color.Transparent).clickable(onClickLabel = name) { pick(i) }
                        .padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        HalfIcon(across, i, fg)
                        Text(Voice.cased(name), color = fg, fontSize = 11.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold, maxLines = 1, modifier = Modifier.padding(start = 6.dp))
                    }
                }
            }
        }

        /** A frame with the [half] (0: left / top) filled. */
        @Composable
        fun HalfIcon(across: Boolean, half: Int, color: Color) {
            Box(Modifier.size(16.dp, 12.dp).border(1.5.dp, color, RoundedCornerShape(2.dp)).padding(2.dp)) {
                val fill = Modifier.background(color, RoundedCornerShape(1.dp))
                if (across) Box((if (half == 0) Modifier.align(Alignment.CenterStart) else Modifier.align(Alignment.CenterEnd)).fillMaxHeight().width(5.dp).then(fill))
                else Box((if (half == 0) Modifier.align(Alignment.TopCenter) else Modifier.align(Alignment.BottomCenter)).fillMaxWidth().height(3.5.dp).then(fill))
            }
        }

        /** A tab of the "Daneben öffnen" window: its name, underlined in the accent when chosen. */
        @Composable
        fun BesideTab(label: String, on: Boolean, pick: () -> Unit) {
            Column(Modifier.width(androidx.compose.foundation.layout.IntrinsicSize.Max).clickable(onClickLabel = label) { pick() }) {
                Text(label, color = if (on) Ui.Chalk else Ui.Muted, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, modifier = Modifier.padding(vertical = 11.dp))
                Box(Modifier.fillMaxWidth().height(2.dp).background(if (on) Ui.Red else Color.Transparent))
            }
        }

        /** A search field of the "Daneben öffnen" window ([go]: what Enter opens, null: nothing). */
        @Composable
        fun BesideField(value: String, hint: String, glyph: Glyph, go: (() -> Unit)?, change: (String) -> Unit) {
            val shape = RoundedCornerShape(12.dp)
            Row(Modifier.fillMaxWidth().height(42.dp).clip(shape).background(Ui.Black).border(1.dp, Ui.Border, shape).padding(start = 12.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(glyph, Ui.Muted, 16.dp)
                Box(Modifier.weight(1f).padding(start = 10.dp)) {
                    if (value.isEmpty()) Text(hint, color = Ui.Muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    BasicTextField(value, change, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Go),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { go?.invoke() }),
                        modifier = Modifier.fillMaxWidth())
                }
                if (value.isNotEmpty()) Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = "Leeren") { change("") }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp)
                }
            }
        }

        /**
         * "Notizbücher": the library's places (a column; chips in a narrow window), the covers
         * there, one search through all; under "Zuletzt" first this notebook again at its page.
         */
        @Composable
        fun BesideBooks(books: List<Beside.Book>?, place: Beside.Place, pick: (Beside.Place) -> Unit, find: String, setFind: (String) -> Unit,
                        shared: Set<String>, roomy: Boolean, to: Int) {
            val all = books.orEmpty()
            val places = remember(books, shared) { Beside.places(all, shared) }
            val onScreen = panes.map { it.nbId }.toSet()
            val shown = remember(books, place, find, onScreen) { Beside.shown(all, place, find, shared, onScreen) }
            val recent = place == Beside.Place.Recent && find.isBlank()
            val go: (() -> Unit)? = shown.firstOrNull()?.let { b -> { openBesideAt(this@Pane, b.id, null, to) } }
            @Composable fun Covers(modifier: Modifier) {
                if (books == null) { Text("…", color = Ui.Muted, fontSize = 13.sp, modifier = modifier.padding(4.dp)); return }
                androidx.compose.foundation.lazy.grid.LazyVerticalGrid(androidx.compose.foundation.lazy.grid.GridCells.Adaptive(118.dp), modifier,
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                    if (recent) item(key = "again") { AgainCard(to) }
                    items(shown.size, key = { shown[it].id }) { i -> BookCard(shown[i], recent, to) }
                    if (shown.isEmpty()) item(key = "none", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                        Text(when { all.none { it.id !in onScreen } -> "Noch keine anderen Notizbücher"; find.isNotBlank() -> "Nichts gefunden"; else -> "Hier ist nichts" },
                            color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 10.dp))
                    }
                }
            }
            if (roomy) Row(Modifier.fillMaxSize()) {
                Column(Modifier.width(210.dp).fillMaxHeight().verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(horizontal = 10.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    places.forEach { e -> PlaceRow(e, e.place == place && find.isBlank()) { pick(e.place) } }
                }
                Box(Modifier.fillMaxHeight().width(1.dp).background(Ui.Border))
                Column(Modifier.weight(1f).fillMaxHeight().padding(start = 20.dp, end = 20.dp, top = 14.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    BesideField(find, "Alle Notizbücher durchsuchen", Glyph.SEARCH, go, setFind)
                    Covers(Modifier.weight(1f).fillMaxWidth())
                }
            } else Column(Modifier.fillMaxSize().padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                androidx.compose.foundation.lazy.LazyRow(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(places) { e -> SmallChoice(e.name, e.place == place && find.isBlank(), keepCase = true) { pick(e.place) } }
                }
                Box(Modifier.padding(horizontal = 16.dp)) { BesideField(find, "Alle Notizbücher durchsuchen", Glyph.SEARCH, go, setFind) }
                Covers(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp))
            }
        }

        /** A place in the window's left column: its icon, name (folders indented), how many notebooks. */
        @Composable
        fun PlaceRow(e: Beside.Entry, on: Boolean, pick: () -> Unit) {
            val g = when (e.place) {
                Beside.Place.Recent -> Glyph.CLOCK
                Beside.Place.Pinned -> Glyph.PIN
                Beside.Place.All -> Glyph.GRID
                is Beside.Place.Folder -> Glyph.FOLDER
                Beside.Place.Shared -> Glyph.SHARE
            }
            Row(Modifier.fillMaxWidth().height(36.dp).clip(RoundedCornerShape(10.dp)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClickLabel = e.name) { pick() }
                .padding(start = (10 + 14 * e.depth).dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(g, if (on) Ui.Chalk else Ui.Muted, 16.dp)
                Text(e.name, color = Ui.Chalk, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 10.dp))
                if (e.count >= 0) Text("${e.count}", color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont)
            }
        }

        /** A notebook in the window: its cover, title, and when it was opened (under "Zuletzt") or how many pages it has. */
        @Composable
        fun BookCard(b: Beside.Book, recent: Boolean, to: Int) {
            val shape = RoundedCornerShape(minOf(Ui.theme.style.card - 8f, 10f).coerceAtLeast(0f).dp)
            Column(Modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Daneben öffnen") { openBesideAt(this@Pane, b.id, null, to) }) {
                CoverArt(b.cover, b.title, b.id, Modifier.fillMaxWidth().aspectRatio(0.75f).clip(shape).border(1.dp, Ui.Border, shape))
                Text(b.title.ifBlank { "Ohne Titel" }, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 8.dp))
                val meta = if (recent && b.opened > 0) timeAgo(b.opened) else "${b.pages} ${if (b.pages == 1) "Seite" else "Seiten"}"
                Text(Voice.cased(meta), color = Ui.Muted, fontSize = 10.5.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }

        /** "Diese Seite nochmal": this notebook beside itself, at the page in view. */
        @Composable
        fun AgainCard(to: Int) {
            val shape = RoundedCornerShape(10.dp)
            Column(Modifier.clip(shape).clickable(onClickLabel = "Diese Seite nochmal daneben") { openBesideAt(this@Pane, nbId, view.currentSheet()?.sheetId, to) }) {
                Column(Modifier.fillMaxWidth().aspectRatio(0.75f).clip(shape).background(Ui.Red.copy(alpha = 0.08f)).border(1.5.dp, Ui.Red, shape),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                    GlyphIcon(Glyph.COPY, Ui.Red, 28.dp)
                    if (currentPage > 0) Text(Voice.cased("Seite $currentPage"), color = Ui.Red, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(top = 8.dp))
                }
                Text("Diese Seite nochmal", color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 8.dp))
                Text(Voice.cased(title.ifBlank { "Dieses Notizbuch" }), color = Ui.Muted, fontSize = 10.5.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }

        /** "Seiten von hier": this notebook again beside, at a page picked from its pictures (the one in view marked). */
        @Composable
        fun BesidePages(find: String, setFind: (String) -> Unit, to: Int) {
            val pages = rows.filterIsInstance<FfiOutlineRow.Sheet>()
            val cur = view.currentSheet()?.sheetId
            val shown = pages.mapIndexed { i, r -> r to (model?.numberOf(r.node)?.takeIf { it > 0 } ?: (i + 1)) }.filter { (r, n) -> Beside.pageMatches(r.title, n, find) }
            val state = androidx.compose.foundation.lazy.grid.rememberLazyGridState(initialFirstVisibleItemIndex = (shown.indexOfFirst { it.first.sheetId == cur } - 2).coerceAtLeast(0))
            val go: (() -> Unit)? = shown.firstOrNull()?.let { (r, _) -> { openBesideAt(this@Pane, nbId, r.sheetId, to) } }
            Column(Modifier.fillMaxSize().padding(start = 20.dp, end = 20.dp, top = 14.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                BesideField(find, "Seitentitel oder Nummer", Glyph.SEARCH, go, setFind)
                androidx.compose.foundation.lazy.grid.LazyVerticalGrid(androidx.compose.foundation.lazy.grid.GridCells.Adaptive(112.dp), Modifier.weight(1f).fillMaxWidth(), state = state,
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    items(shown.size, key = { shown[it].first.node }) { i ->
                        val (r, n) = shown[i]
                        val here = r.sheetId == cur
                        Column(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = "Daneben öffnen") { openBesideAt(this@Pane, nbId, r.sheetId, to) }.padding(bottom = 2.dp),
                            horizontalAlignment = Alignment.CenterHorizontally) {
                            PageThumb(r, 96.dp, current = here, box = true)
                            Text(if (here) "Diese Seite" else r.title.takeIf { it.isNotBlank() }?.let { "$n · $it" } ?: "Seite $n", color = if (here) Ui.Red else Ui.Muted, fontSize = 11.sp,
                                fontWeight = if (here) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 5.dp))
                        }
                    }
                    if (shown.isEmpty()) item(key = "none", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                        Text(if (pages.isEmpty()) "Noch keine Seiten" else "Nichts gefunden", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 10.dp))
                    }
                }
            }
        }

        /** "Webseite": an address or search words, the browser's start page, the bookmarks and pages seen lately. */
        @Composable
        fun BesideWeb(address: String, setAddress: (String) -> Unit, to: Int) {
            val go = { Browser.address(address)?.let { openWebAt(this@Pane, it, to) }; Unit }
            val found = remember(address) { runCatching { Browser.suggestions(address, 8) }.getOrDefault(emptyList()) }
            Column(Modifier.fillMaxSize().padding(start = 20.dp, end = 20.dp, top = 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.weight(1f)) { BesideField(address, "Adresse oder Suchbegriff", Glyph.GLOBE, go, setAddress) }
                    Btn("Öffnen", BtnKind.PRIMARY, enabled = address.isNotBlank()) { go() }
                }
                WebRow(Glyph.WEB_PAGE, "Browser öffnen", "Startseite und deine Tabs") { startBrowserAt(this@Pane, to) }
                Caption(if (address.isBlank()) "Lesezeichen und zuletzt besucht" else "Vorschläge", Modifier.padding(top = 6.dp))
                LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                    items(found) { f -> WebRow(if (f.bookmark) Glyph.FAVORITE else Glyph.CLOCK, f.title.ifBlank { f.url }, f.url.removePrefix("https://").removePrefix("http://").removePrefix("www.")) { openWebAt(this@Pane, f.url, to) } }
                    if (found.isEmpty()) item { Text(if (address.isBlank()) "Noch keine Lesezeichen" else "Enter öffnet die Adresse oder sucht danach", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 8.dp)) }
                }
            }
        }

        /** A row of the Webseite tab: an icon, the page's name and its address. */
        @Composable
        fun WebRow(g: Glyph, name: String, where: String, open: () -> Unit) {
            Row(Modifier.fillMaxWidth().height(48.dp).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Daneben öffnen") { open() }.padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(g, Ui.Muted, 18.dp)
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(where, color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }

        /** An outline page dragged here opens beside (the other pane, or the right third when alone). */
        var besideSheet by mutableStateOf<String?>(null)
        /** The page being dragged out of the outline and where the finger is (window px): its picture follows. */
        var ghost by mutableStateOf<Pair<FfiOutlineRow.Sheet, androidx.compose.ui.geometry.Offset>?>(null)

        /** The dragged page's picture under the finger (drawn over everything: it crosses to the other pane). */
        @Composable
        fun Ghost() {
            val (row, at) = ghost ?: return
            val dens = androidx.compose.ui.platform.LocalDensity.current
            val half = with(dens) { 45.dp.toPx() }
            Box(Modifier.offset { androidx.compose.ui.unit.IntOffset((at.x - half).toInt(), (at.y - half * 1.4f).toInt()) }
                .graphicsLayer { alpha = 0.9f; shadowElevation = 16f; rotationZ = -3f }) { PageThumb(row, 90.dp, box = true) }
        }
        /** Where each outline row sits in the window (for dragging a page beside). */
        val rowRoot = HashMap<String, androidx.compose.ui.geometry.Offset>()

        fun inBesideZone(x: Float, y: Float): Boolean {
            val me = panes.indexOf(this)
            val other = panes.indices.firstOrNull { it != me } ?: return paneRects.getOrNull(me)?.let { x > it.left + it.width() * 0.62f } == true
            return paneRects.getOrNull(other)?.takeIf { !it.isEmpty }?.contains(x.toInt(), y.toInt()) == true
        }

        var canUndo by mutableStateOf(false)
        var canRedo by mutableStateOf(false)
        var title by mutableStateOf("")
        var rows by mutableStateOf<List<FfiOutlineRow>>(emptyList())
        var sidebar by mutableStateOf(false)
        /** The outline as pages with pictures (else the list with headings), only the marked pages, which are marked. */
        var outlinePics by mutableStateOf(Settings.str("outline_view", "list") == "pics")
        var onlyMarked by mutableStateOf(false)
        var marks by mutableStateOf<Set<String>>(emptySet())
        /** The page whose menu is open in the outline's pictures. */
        var picMenu by mutableStateOf<String?>(null)
        /** The open dropdown: "add", "export", "pen", "width:<i>", "color:<i>" or null. */
        var menu by mutableStateOf<String?>(null)
        val anchors = androidx.compose.runtime.mutableStateMapOf<String, androidx.compose.ui.geometry.Rect>()
        var newPaper by mutableStateOf(Settings.defaultPaper)
        var zoom by mutableIntStateOf(100)
        var lock by mutableStateOf(NotebookView.Lock.NONE)
        val zoomLocked get() = lock != NotebookView.Lock.NONE
        /** "Seiten teilen" (1.0: the notebook as a map, SharePicker.kt) while it is open. */
        var pagePicker by mutableStateOf<SharePick?>(null)
        /** The picker's PDF goes to a web page's file field ("Aus n0te", pkg2 T): where (null: shared as usual). */
        var uploading: ((File?) -> Unit)? = null
        /** [uploading] is for a conversation with friends, not for a web page. */
        var forFriends = false
        /** How many pages the last file for a conversation holds. */
        var sheetsPicked = 0

        /** The picker closed without pages: a waiting file field gets nothing. */
        fun pickerClosed() {
            pagePicker = null
            uploading?.let { uploading = null; it(null) }
        }

        /** Opens "Seiten teilen": every page as a map (also in folded groups), the row in view picked. */
        fun openPicker() {
            val m = model ?: return pickerClosed()
            val node = view.currentSheet()?.node
            N0te.background({ SharePick.of(m.nb, node) }) { r -> r.getOrNull()?.let { pagePicker = it } ?: pickerClosed() }
        }

        /** The page in view as a PNG (its PDF export drawn once, the same look) for a web page's file field. */
        fun pagePng(done: (File?) -> Unit) {
            val m = model ?: return done(null)
            val cur = view.currentSheet() ?: return done(null)
            val ids = listOf(cur.sheetId)
            val dir = File(cacheDir, "share/upload").apply { mkdirs() }
            val pdf = File(dir, "page.pdf")
            m.exportPdf(ids, pdf, false) { r ->
                if (r.isFailure) return@exportPdf done(null)
                N0te.background({
                    android.os.ParcelFileDescriptor.open(pdf, android.os.ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
                        android.graphics.pdf.PdfRenderer(fd).use { pr ->
                            pr.openPage(0).use { pg ->
                                val w = 1600; val h = (w.toFloat() * pg.height / pg.width.coerceAtLeast(1)).toInt().coerceIn(1, 6000)
                                val bmp = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888)
                                bmp.eraseColor(android.graphics.Color.WHITE)
                                pg.render(bmp, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                                val out = File(dir, uniffi.n0te_ffi.webUploadName(title, "png"))
                                out.outputStream().use { bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
                                bmp.recycle()
                                out
                            }
                        }
                    }
                }) { res -> done(res.getOrNull()) }
            }
        }
        var textEdit by mutableStateOf<TextEdit?>(null)
        /** The text editor on the page (over a text box or a text page). */
        lateinit var inline: InlineTextEditor
        var inlineOn: Pair<String, String>? = null
        /** Text pages: STIFT (draw on them) instead of writing. */
        var drawOnTextPages by mutableStateOf(false)
        var onTextPage by mutableStateOf(false)
        var textBlock by mutableStateOf("p")
        var textInline by mutableStateOf(emptySet<String>())
        /** The group whose menu is open (from its title in the page column). */
        var groupMenu by mutableStateOf<Header?>(null)

        // Outline (sidebar) editing: the row showing quick actions, drag state, inline rename.
        var held by mutableStateOf<String?>(null)
        var dragNode by mutableStateOf<String?>(null)
        var dragMoved by mutableStateOf(false)
        var dragX = 0f
        var dragY by mutableStateOf(0f)
        var dragStartX = 0f
        var dragStartY = 0f
        var drop by mutableStateOf<Drop?>(null)
        var inlineRename by mutableStateOf<String?>(null)
        var confirmDelete by mutableStateOf<String?>(null)
        /** The outline's "Auswählen": the pages picked to turn, move or delete together (null: not picking). */
        var picking by mutableStateOf<Set<String>?>(null)
        /** Picking: "Löschen" tapped once (a second tap deletes), the places to move to shown. */
        var pickDelete by mutableStateOf(false)
        var pickMove by mutableStateOf(false)
        /** Picking: "Drehen" tapped (right or left shown under the bar). */
        var pickTurn by mutableStateOf(false)
        /** Top and bottom of each outline row in the sidebar's scrolled content (px). */
        val rowBounds = HashMap<String, Pair<Float, Float>>()

        var selection by mutableStateOf<NotebookView.Selection?>(null)
        /** The outline's search: what is typed, what was found (null: not searched yet). */
        var query by mutableStateOf("")
        var hits by mutableStateOf<List<uniffi.n0te_ffi.FfiSearchHit>?>(null)
        /** pkg2 V: the export's "Videos": 0 still + link, 1 + attached file, 2 + playable in Acrobat; whether the notebook has any; the bytes to attach. */
        var videoExport by mutableIntStateOf(0)
        var hasVideos by mutableStateOf(false)
        var attachBytes by mutableStateOf(0L)
        /** pkg2 V: what the search found in the notebook's videos. */
        var videoHits by mutableStateOf<List<uniffi.n0te_ffi.FfiVideoHit>>(emptyList())
        var searchSeq = 0
        /** Every page's headings, for the outline. */
        var heads by mutableStateOf<List<uniffi.n0te_ffi.FfiPageHeading>>(emptyList())
        /** Marking a heading: the page and its strokes, and the words (suggested by the recogniser). */
        var headingFor by mutableStateOf<Pair<String, Set<String>>?>(null)
        /** Handwriting → text: the selection being turned into text, what was read, and the dialog's state. */
        var toText by mutableStateOf<ToText?>(null)
        var toTextValue by mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(""))
        var toTextReplace by mutableStateOf(true)
        var toTextReading by mutableStateOf(false)
        var headingText by mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(""))
        /** The heading the selection already is (the dialog renames or unmarks it). */
        var headingOld by mutableStateOf<String?>(null)
        /** The coordinate system being edited: its page, the plot, whether it was just put there. */
        /** The heading row held in the outline (its quick action: no longer a heading). */
        var heldHeading by mutableStateOf<String?>(null)
        var currentPage by mutableIntStateOf(0)
        var pageCount by mutableIntStateOf(0)
        var renaming by mutableStateOf<Pair<String, String>?>(null)
        var status by mutableStateOf<String?>(null)

        var inBoard by mutableStateOf(false)
        /** Counts the model's changes. */
        var modelTick by mutableIntStateOf(0)
        /**
         * Each page's version as the outline last saw it: a page picture follows its own page only
         * (reading [modelTick] made every picture of the outline compose again twice per stroke).
         */
        val pageVersions = androidx.compose.runtime.mutableStateMapOf<String, Int>()
        /** Asks the outline to look at its pictures again (a picture held back is due). */
        var thumbTick by mutableIntStateOf(0)
        /** When each page's picture was last drawn (uptime ms), and the pages with a redraw planned. */
        private val thumbDrawnAt = HashMap<String, Long>()
        private val thumbPlanned = HashSet<String>()
        var currentIsBoard by mutableStateOf(false)
        /** A web page is open full screen (its chip says so). */
        var inWebFull by mutableStateOf(false)
        /** How far the toolbar reaches into this pane (px), as the overlay was last laid out. */
        var barSpacePx = 0f

        fun openSettings() {
            menu = null
            settingsOpen = true
            paperBeforeSettings = Settings.defaultPaper
            startActivity(Intent(this@NotebookActivity, SettingsActivity::class.java))
        }

        /** Saves the first page as the library preview (filesDir/thumbs/<id>.png). */
        fun saveThumbnail() {
            val id = nbId
            val bmp = runCatching { view.renderThumbnail(360) }.getOrNull() ?: return
            val dir = File(filesDir, "thumbs").apply { mkdirs() }
            N0te.io.execute {
                runCatching { File(dir, "$id.png").outputStream().use { bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 90, it) } }
                bmp.recycle()
            }
        }

        var defaultSizeApplied = false

        /**
         * A new page like the one on screen: its format, and its spacing while the paper stays the
         * same — so a notebook keeps the paper it was created with (5 mm boxes stay 5 mm).
         */
        fun newSpec(bg: FfiBackground = newPaper): uniffi.n0te_ffi.FfiSheetSpec {
            val cur = (view.currentSheet() ?: model?.placed?.firstOrNull { it.side == 0 })?.spec
                ?.takeIf { it.pdfBlob == null && it.width > 0f && it.height > 0f }
            val spacing = if (cur != null && cur.background == bg && cur.spacing >= 4f) cur.spacing else Settings.spacingFor(bg)
            return uniffi.n0te_ffi.FfiSheetSpec(cur?.width ?: 595f, cur?.height ?: 842f, bg, spacing, null, 0u)
        }

        fun onModelChanged() {
            val m = model ?: return
            modelTick++
            slidesRelayout()
            for ((id, st) in m.sheets) if (pageVersions[id] != st.version) pageVersions[id] = st.version
            // Opening: the page at the default size (page width is what fitWidth already did).
            if (!defaultSizeApplied && m.placed.isNotEmpty()) {
                defaultSizeApplied = true
                applyReadOnly()
                // Scanned PDF pages nobody read yet: read for the search, in the background (PdfOcr.kt).
                PdfOcr.start(m.nb)
                // Opened because the owner summoned us: go where it looks (after the camera is set).
                SyncHub.takeSummon(nbId)?.let { e -> view.postDelayed({ summonedTo(e) }, 500) }
                // Opened while the owner leads: following at once.
                SyncHub.led[nbId]?.let { applyLead(it) }
                // New pages get this notebook's paper (as created), not the global default.
                m.placed.firstOrNull { it.side == 0 && !it.isBoard && it.spec.pdfBlob == null && it.spec.background != FfiBackground.TEXT }?.let { newPaper = it.spec.background }
                // Where it was left last time (page, zoom, position); else the first page at the default size.
                val last = startCamera ?: Settings.str("last_view_$nbId", "")
                startCamera = null
                view.post {
                    val at = startSheet?.also { startSheet = null }?.takeIf { sid -> m.placed.any { it.sheetId == sid } }
                    val spot = FriendsSpot.next?.takeIf { it.notebook == nbId }
                    if (spot != null) friendJump(spot.sheet)
                    else if (at != null) { view.showPage(at, animate = false); startView?.let { v -> startView = null; view.post { goTo(at, v) } } }
                    else if (last.isEmpty() || !view.restoreCamera(last)) {
                        if (Settings.pageScale != "width") m.placed.firstOrNull { it.side == 0 }?.let { view.showPage(it.sheetId, animate = false) } else view.fitWidth()
                    }
                    // Shared from another app ("Teilen → n0te"): onto the page in view, once.
                    shareItems?.takeIf { it.isNotEmpty() }?.let { items ->
                        shareItems = null
                        view.post { placeShared(items) }
                    }
                }
            }
            view.invalidate()
            // Undo / a change from elsewhere: into the editor — never over what is being typed.
            inlineOn?.let { (sid, bid) -> if (!m.isTyping(sid, bid)) m.textOf(sid, bid)?.let { if (it != inline.text?.toString()) inline.show(it, keepCursor = true) } }
            canUndo = m.canUndo(); canRedo = m.canRedo()
            title = m.title
            rows = m.rows
            heads = m.headings
            marks = m.marked
            pageCount = m.totalPages
            onViewState()
        }

        override fun onViewState() {
            viewTick++
            val cur = view.currentSheet()
            onTextPage = cur?.spec?.background == FfiBackground.TEXT && view.board == null
            if (::inline.isInitialized) {
                updateWordMode(cur)
                placeInline()
            }
            // (A board or a web page full screen: its own number.)
            currentPage = view.board?.number ?: cur?.number ?: 0
            currentIsBoard = cur?.isBoard == true
            inBoard = view.board != null
            inWebFull = view.board?.spec?.webUrl != null
            zoom = view.zoomPercent()
        }

        override fun onSelectionChanged(sel: NotebookView.Selection?) {
            selection = sel
        }

        /** The tools changed here: text being typed ends unless it is the text tool; then into every pane. */
        fun applyTools() {
            if (tool != NotebookView.Tool.TEXT && inlineOn != null && inlineOn?.second != BODY_ID) finishText()
            this@NotebookActivity.applyTools()
        }

        // --- actions ----------------------------------------------------------------------------

        /** What a web page's bar does. */
        val webActions = WebPageActions(
            full = { p, on -> if (on) { if (view.board == null) view.enterBoard(p) } else view.exitBoard() },
            reload = { p -> livePages.reload(p.sheetId) },
            back = { p -> livePages.back(p.sheetId) },
            forward = { p -> livePages.forward(p.sheetId) },
            address = { p ->
                val f = uniffi.n0te_ffi.webFormats().firstOrNull { kotlin.math.abs(it.width - p.spec.width) < 1.5f && kotlin.math.abs(it.height - p.spec.height) < 1.5f }?.id ?: uniffi.n0te_ffi.webDefaultFormat()
                webAsk = WebPageAsk(livePages.urlOf(p) ?: "", f, p)
            },
            beside = { p -> livePages.urlOf(p)?.let { openWeb(this, it) } },
            browser = { p -> livePages.urlOf(p)?.let { openOutside(android.net.Uri.parse(it), browserApp?.first) } },
            freeze = { p ->
                if (view.board?.sheetId == p.sheetId) view.exitBoard()
                livePages.freeze(p.sheetId) { model?.freezeWeb(p.node, p.sheetId) { flash("Als Bild festgehalten") } }
            },
        )

        /** The web page dialog's answer: a new web page after the one in view (shown), or the page's new address and format. */
        fun webPageDone(a: WebPageAsk, url: String, format: String) {
            val m = model ?: return
            val page = a.page
            if (page == null) {
                val spec = uniffi.n0te_ffi.webPageSpec(url, format) ?: return
                // The whole page in view, its own bar below the toolbar.
                m.addSheetAfter(view.currentSheet()?.node, spec) { view.showWhole(it, barSpacePx + (LivePages.BAR_H_DP + 14f) * resources.displayMetrics.density); flash("Webseite eingefügt") }
                return
            }
            m.setWebUrl(page.node, url, true)
            uniffi.n0te_ffi.webFormats().firstOrNull { it.id == format }?.let { f ->
                if (kotlin.math.abs(f.width - page.spec.width) > 1f || kotlin.math.abs(f.height - page.spec.height) > 1f) m.setSize(listOf(page.node), f.width, f.height)
            }
        }

        fun addPage(where: String) {
            val m = model ?: return
            val cur = view.currentSheet()
            when (where) {
                "below" -> m.addSheetAfter(cur?.node, newSpec()) { view.showPage(it) }
                "board" -> m.addSheetAfter(cur?.node, NotebookModel.boardSpec()) { view.scrollTo(it) }
                "left", "right" -> cur?.let { m.addSideSheet(it.mainNode, where == "right", newSpec()) { s -> view.showPage(s) } }
                "group" -> m.addGroupAfter(cur?.node, "Neue Gruppe") { node -> renaming = node to "Neue Gruppe" }
                // "PDF einfügen": where the pages go (after this page at first), the PDFs taken in lately (PdfPick.kt).
                "pdf" -> openPdfDialog(cur?.node)
                "text" -> m.addSheetAfter(cur?.node, NotebookModel.defaultSpec(FfiBackground.TEXT)) { sid ->
                    view.showPage(sid)
                    drawOnTextPages = false
                    view.post { attachInline(sid, BODY_ID, focus = true) }
                }
            }
            menu = null
        }

        // --- text ---------------------------------------------------------------------------------

        /** The text tool's taps: edit a box, start a new one, or write on a text page. */
        override fun onTextTap(p: Placed, boxId: String?, x: Float, y: Float) {
            if (readOnly) return
            val m = model ?: return
            // A tap elsewhere while editing a box ends it (on another box: edits that one).
            if (inlineOn != null && inlineOn?.second != BODY_ID) {
                finishText()
                if (boxId == null) return
            }
            when {
                p.spec.background == FfiBackground.TEXT -> setDrawOnTextPages(false, focus = true)
                // pkg2 Q: a link card isn't typed into: it opens its link.
                boxId != null && WebCards.of(boxId) != null -> WebCards.of(boxId)?.let { view.openLink(it.info.url) }
                boxId != null -> attachInline(p.sheetId, boxId, focus = true)
                else -> {
                    val w = (p.rect.width() - x - 36f).coerceIn(90f, 340f)
                    m.addTextBox(p.sheetId, x, y, w, 14f) { id -> attachInline(p.sheetId, id, focus = true) }
                }
            }
        }

        /** Puts the inline editor on a text box or a text page's body ([BODY_ID]). */
        fun attachInline(sheetId: String, boxId: String, focus: Boolean) {
            val m = model ?: return
            if (inlineOn != (sheetId to boxId)) {
                detachInline()
                inlineScale = 0f
                inlineOn = sheetId to boxId
                textEdit = TextEdit(sheetId, boxId, boxId == BODY_ID)
                view.editingText = sheetId to boxId
                inline.hint = if (boxId == BODY_ID) "Schreib los …" else "Text"
                inline.show(m.textOf(sheetId, boxId).orEmpty(), keepCursor = false)
                textBlock = "p"
                inline.visibility = View.VISIBLE
                placeInline()
            }
            if (focus) {
                inline.focusAndShowKeyboard(atEnd = true)
                if (boxId != BODY_ID) view.post { view.revealText(sheetId, boxId) }
            }
        }

        /** Takes the inline editor away: writes the text now; an empty new box is removed again. */
        fun detachInline() {
            val on = inlineOn ?: return
            model?.let { m ->
                if (on.second != BODY_ID && inline.text.isNullOrBlank()) m.deleteTextBox(on.first, on.second) else m.commitPendingTexts()
            }
            inline.hideKeyboard()
            inline.visibility = View.GONE
            inlineOn = null
            textEdit = null
            view.editingText = null
        }

        /** Ends editing a box / leaves the keyboard on a text page. */
        fun finishText() {
            val on = inlineOn ?: return
            if (on.second == BODY_ID) { model?.commitPendingTexts(); inline.hideKeyboard() } else detachInline()
            onViewState()
        }

        fun deleteText() {
            val on = inlineOn ?: return
            if (on.second == BODY_ID) { inline.setText(""); return }
            // Emptied, detaching deletes it (deleting it here as well made two undo steps for one).
            inline.setText("")
            detachInline()
        }

        fun resizeText(delta: Float) {
            val on = inlineOn ?: return
            if (on.second == BODY_ID) return
            val m = model ?: return
            val b = m.sheets[on.first]?.texts?.firstOrNull { it.id == on.second } ?: return
            m.placeTextBox(on.first, b.id, b.x, b.y, b.w, (b.size + delta).coerceIn(8f, 72f))
            placeInline()
        }

        /** The switch on text pages: write like in a word processor, or draw on the page. */
        fun setDrawOnTextPages(draw: Boolean, focus: Boolean = false) {
            drawOnTextPages = draw
            if (draw) {
                if (inlineOn?.second == BODY_ID) detachInline()
            } else {
                val cur = view.currentSheet()
                if (cur != null && cur.spec.background == FfiBackground.TEXT) attachInline(cur.sheetId, BODY_ID, focus)
            }
            onViewState()
        }

        /** Keeps the inline editor on its box / page at the current zoom and scroll. */
        /** The zoom the text being typed was last laid out at (0: lay it out anew). */
        private var inlineScale = 0f
        /** The zoom came to rest: the text laid out at its size again (sharp). */
        private val inlineSettle = Runnable { inlineScale = 0f; placeInline() }

        fun placeInline() {
            val (sid, bid) = inlineOn ?: return
            val m = model ?: return
            val p = m.placed.firstOrNull { it.sheetId == sid }
            if (p == null) { inline.visibility = View.INVISIBLE; return }
            val s = view.scale
            val left = view.tx + p.rect.left * s
            val top = view.ty + p.rect.top * s
            val b = if (bid == BODY_ID) null else m.sheets[sid]?.texts?.firstOrNull { it.id == bid } ?: return
            val x = if (b == null) left else left + b.x * s
            val y = if (b == null) top else top + b.y * s
            // Zooming: the text as laid out, scaled; laid out again at the new size once the zoom
            // rests (a new text size every frame laid out the whole page's text each time).
            if (inlineScale > 0f && kotlin.math.abs(s - inlineScale) > 1e-4f && inline.isLaidOut) {
                inline.pivotX = 0f; inline.pivotY = 0f
                inline.scaleX = s / inlineScale; inline.scaleY = s / inlineScale
                inline.translationX = x; inline.translationY = y
                view.removeCallbacks(inlineSettle)
                view.postDelayed(inlineSettle, INLINE_SETTLE_MS)
                if (inline.visibility != View.VISIBLE) inline.visibility = View.VISIBLE
                return
            }
            inline.scaleX = 1f; inline.scaleY = 1f
            if (b == null) {
                inline.place(x, y, p.rect.width(), 12f, p.rect.height(), floatArrayOf(56f, 64f, 56f, 56f), s)
            } else {
                inline.place(x, y, b.w, b.size, b.size * 1.5f, floatArrayOf(0f, 0f, 0f, 0f), s)
            }
            inlineScale = s
            if (inline.visibility != View.VISIBLE) inline.visibility = View.VISIBLE
        }

        /** Word mode follows the page in the middle; a page being typed on stays while visible. */
        fun updateWordMode(cur: Placed?) {
            val on = inlineOn
            if (on != null && on.second != BODY_ID) return // a text box is being edited
            val typingVisible = on != null && inline.hasFocus() && model?.placed?.firstOrNull { it.sheetId == on.first }?.let { p ->
                val top = view.ty + p.rect.top * view.scale; val bottom = view.ty + p.rect.bottom * view.scale
                bottom > 0 && top < view.height
            } == true
            if (typingVisible) return
            val want = if (!drawOnTextPages && !inBoard && cur != null && cur.spec.background == FfiBackground.TEXT) cur.sheetId else null
            if (want == null) { if (on != null) detachInline() }
            else if (on?.first != want) attachInline(want, BODY_ID, focus = false)
        }

        /** With the keyboard open: scrolls so the cursor stays above it. */
        fun keepCursorVisible() {
            if (inlineOn == null || !inline.hasFocus()) return
            val ime = androidx.core.view.ViewCompat.getRootWindowInsets(view)?.getInsets(androidx.core.view.WindowInsetsCompat.Type.ime())?.bottom ?: 0
            if (ime <= 0) return
            val bottom = inline.cursorBottomOnScreen() ?: return
            val d = resources.displayMetrics.density
            // The keyboard's top in this pane (the upper of two panes may end above it).
            val at = IntArray(2).also { view.getLocationInWindow(it) }
            val imeTop = (view.rootView.height - ime - at[1]).toFloat()
            val limit = minOf(view.height.toFloat(), imeTop) - 28 * d
            if (bottom > limit) view.nudge(-(bottom - limit + 72 * d))
            else if (bottom < 150 * d) view.nudge(150 * d - bottom + 40 * d)
        }

        /** Formatting (and on text pages the TEXT / STIFT switch) instead of the pens. */
        @Composable
        fun TextTools() {
            val e = textEdit ?: return
            if (onTextPage) ModeSwitch()
            TBtn("¶", textBlock == "p") { inline.setBlock("p") }
            TBtn("H1", textBlock == "h1") { inline.setBlock("h1") }
            TBtn("H2", textBlock == "h2") { inline.setBlock("h2") }
            TBtn("H3", textBlock == "h3") { inline.setBlock("h3") }
            Divider()
            TBtn("B", "**" in textInline, bold = true) { inline.toggleInline("**") }
            TBtn("I", "*" in textInline, italic = true) { inline.toggleInline("*") }
            TBtn("</>", "`" in textInline, mono = true) { inline.toggleInline("`") }
            TBtn("∑", "$" in textInline) { inline.toggleInline("$") }
            Divider()
            TBtn("•", textBlock == "ul") { inline.setBlock("ul") }
            TBtn("1.", textBlock == "ol") { inline.setBlock("ol") }
            TBtn("☐", textBlock == "todo") { inline.setBlock("todo") }
            TBtn("❝", textBlock == "quote") { inline.setBlock("quote") }
            if (!e.body) {
                Divider()
                TBtn("A−") { resizeText(-2f) }
                TBtn("A+") { resizeText(2f) }
                IconBtn(Glyph.TRASH) { deleteText() }
                IconBtn(Glyph.CHECK, selected = true) { finishText() }
            } else {
                Divider()
                IconBtn(Glyph.DOWN) { finishText() }
            }
        }

        /** TEXT | STIFT on a text page. */
        @Composable
        fun ModeSwitch() {
            Row(Modifier.padding(end = 6.dp).clip(RoundedCornerShape(18.dp)).background(Ui.Chip).padding(3.dp)) {
                for ((label, draw) in listOf("Text" to false, "Stift" to true)) {
                    val on = drawOnTextPages == draw
                    Text(Voice.cased(label), color = if (on) Ui.Black else Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold,
                        modifier = Modifier.clip(RoundedCornerShape(15.dp)).background(if (on) Ui.Chalk else Color.Transparent)
                            .clickable { if (!on) setDrawOnTextPages(draw, focus = !draw) }.padding(horizontal = 10.dp, vertical = 6.dp))
                }
            }
        }

        @Composable
        fun TBtn(label: String, selected: Boolean = false, bold: Boolean = false, italic: Boolean = false, mono: Boolean = false, onClick: () -> Unit) {
            Box(Modifier.size(38.dp).clip(CircleShape).background(if (selected) Ui.Chalk else Color.Transparent).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
                Text(label, color = if (selected) Ui.Black else Ui.Chalk, fontSize = if (label.length > 2) 12.sp else 15.sp,
                    fontWeight = if (bold || label.startsWith("H")) FontWeight.Bold else FontWeight.Medium,
                    fontStyle = if (italic) androidx.compose.ui.text.font.FontStyle.Italic else androidx.compose.ui.text.font.FontStyle.Normal,
                    fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default)
            }
        }

        // --- live with the laptop -----------------------------------------------------------------

        /** Connected to the laptop: a chip (● LAPTOP); tap for open / follow. */
        @Composable
        fun LiveChip() {
            // The laptop goes with the main pane (★).
            if (mainPane !== this) return
            val laptop = SyncHub.laptop ?: return
            val open = menu == "live"
            val text = androidx.compose.ui.text.buildAnnotatedString {
                pushStyle(androidx.compose.ui.text.SpanStyle(color = if (laptop.online) Ui.Red else Ui.Muted))
                append(if (laptop.online) "● " else "○ ")
                pop()
                append(Voice.cased(if (laptopFollows && laptop.online) "Laptop · folgt dir" else "Laptop"))
            }
            Text(text, color = if (open) Ui.Black else if (laptop.online) Ui.Chalk else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont,
                modifier = Modifier.anchor("live").clip(RoundedCornerShape(12.dp)).background(if (open) Ui.Chalk else Ui.Chip)
                    .clickable { menu = if (open) null else "live" }.padding(horizontal = 10.dp, vertical = 5.dp))
        }

        /**
         * The laptop (0.53.0): open this notebook there, who follows whom (one way at a time:
         * "Ich folge" = this screen shows what the laptop shows, "Folgt mir" = the laptop shows
         * this one), its frame. Not there: one muted line.
         */
        @Composable
        fun LiveMenu() {
            // Its switches are settings (not state): read the counter they bump, so a tap redraws.
            @Suppress("UNUSED_VARIABLE") val ticked = tick
            val laptop = SyncHub.laptop
            val id = nbId
            if (laptop == null || !laptop.online) {
                MenuSection("Laptop · nicht verbunden")
                Text("Gerade nicht erreichbar", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp))
                return
            }
            // pkg G: two views together with it: what they do, and apart again.
            Together.pair?.takeIf { it.device == laptop.id }?.let { p ->
                MenuSection("${laptop.name} · " + when (p.role) { Together.PEN -> "hier ist seine Schreibfläche"; Together.SCREEN -> "ist gerade dein Stift"; else -> "ihr folgt einander" })
                MenuRow(Glyph.CLOSE, "Trennen", danger = true) { Together.endPair(tell = true); menu = null }
                MenuSwitch(Glyph.PAGE, "Rahmen des Laptops", Settings.remoteFrame) { on -> Settings.set("remote_frame", on); view.invalidate(); tick++ }
                return
            }
            MenuSection("${laptop.name} · verbunden")
            MenuRow(Glyph.LAPTOP, "Am Laptop öffnen") {
                SyncHub.requestOpen(laptop.id, id)
                view.pushPresence()
                menu = null
                flash("Laptop öffnet das Notizbuch")
            }
            MenuSeg(listOf("Aus", "Ich folge", "Folgt mir"), if (following != null) 1 else if (laptopFollows) 2 else 0) { i ->
                // One way at a time: the other one ends first.
                if (i != 1 && following != null) { following = null; view.followDevice = null }
                if (i != 2 && laptopFollows) {
                    SyncHub.setFollow(laptop.id, false)
                    laptopFollows = false
                    view.pushPresence()
                    if (i == 0) flash("Laptop folgt nicht mehr")
                }
                if (i == 1 && following == null) {
                    // The laptop opens this notebook too and sends where it is.
                    SyncHub.requestOpen(laptop.id, id)
                    following = laptop.id
                    view.followDevice = laptop.id
                    flash("Folgt dem Laptop")
                }
                if (i == 2 && !laptopFollows) {
                    SyncHub.requestOpen(laptop.id, id)
                    SyncHub.setFollow(laptop.id, true)
                    laptopFollows = true
                    view.pushPresence()
                    flash("Der Laptop folgt dir")
                }
            }
            // pkg G: "Ein Heft, zwei Fenster" (whoever moves leads) and this tablet as the laptop's pen.
            MenuRow(Glyph.SWAP, "Einander folgen") { Together.startPair(laptop.id, laptop.name, id, Together.MUTUAL); menu = null }
            MenuRow(Glyph.PEN, "Als Stift für ${laptop.name}") { Together.startPair(laptop.id, laptop.name, id, Together.PEN); menu = null }
            MenuSwitch(Glyph.PAGE, "Rahmen des Laptops", Settings.remoteFrame) { on ->
                Settings.set("remote_frame", on)
                view.invalidate()
                tick++
            }
        }

        override fun onMessage(text: String) = flash(text)

        /**
         * Whether the system clipboard holds a picture, from its description only: reading the clip
         * itself (on every menu shown) made Android tell "n0te hat aus der Zwischenablage eingefügt".
         */
        /** pkg2 Q: whether the system clipboard holds text (from its description only, as [clipHasImage]). */
        fun clipHasText(): Boolean = runCatching {
            (getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClipDescription?.hasMimeType(android.content.ClipDescription.MIMETYPE_TEXT_PLAIN) == true
        }.getOrDefault(false)

        /** pkg2 Q: a web address on the system clipboard as a link card on the page in view. */
        fun pasteLink() {
            val t = runCatching { (getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString() }.getOrNull()
            when (val w = WebDrop.of(t)) {
                is WebDrop.What.Card -> webLinkIn(w.url, null, this)
                else -> flash("Kein Link in der Zwischenablage")
            }
        }

        fun clipHasImage(): Boolean = runCatching {
            val desc = (getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClipDescription ?: return false
            (0 until desc.mimeTypeCount).any { desc.getMimeType(it).startsWith("image/") }
        }.getOrDefault(false)

        /** A picture on the system clipboard (copied in Samsung Gallery, Smart Select, a browser …). */
        fun systemClipImage(): android.net.Uri? = runCatching {
            val cm = getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager
            val clip = cm.primaryClip ?: return null
            val desc = clip.description
            if ((0 until desc.mimeTypeCount).none { desc.getMimeType(it).startsWith("image/") }) return null
            (0 until clip.itemCount).firstNotNullOfOrNull { clip.getItemAt(it).uri }
        }.getOrNull()

        fun pasteSystemImage() {
            val uri = systemClipImage() ?: return flash("Kein Bild in der Zwischenablage")
            insertPictures(listOf(uri), null)
        }

        /**
         * Pictures from elsewhere (drag & drop from Samsung Gallery in split screen, Smart Select,
         * the Edge Panel, the clipboard): stored upright as JPEG and placed at the drop point (or the
         * page in view). A dropped PDF becomes pages after the current one.
         */
        fun insertPictures(uris: List<android.net.Uri>, at: android.graphics.PointF?) {
            val m = model ?: return
            status = if (uris.size == 1) "Bild wird eingefügt …" else "${uris.size} Bilder werden eingefügt …"
            N0te.background({
                uris.mapNotNull { uri ->
                    val type = contentResolver.getType(uri) ?: ""
                    val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@mapNotNull null
                    if (type == "application/pdf" || (bytes.size > 4 && String(bytes, 0, 4, Charsets.ISO_8859_1) == "%PDF")) Pair(bytes, null)
                    else Images.prepare(bytes)?.let { (jpeg, w, h) -> Pair(ByteArray(0), Triple(N0te.library.putBlob(jpeg), w, h)) }
                }
            }) { r ->
                status = null
                r.onSuccess { items ->
                    if (items.isEmpty()) { flash("Nichts Einfügbares dabei"); return@onSuccess }
                    tool = NotebookView.Tool.LASSO; applyTools()
                    items.forEachIndexed { k, (pdf, img) ->
                        if (img != null) {
                            val (blob, w, h) = img
                            val off = k * 24f
                            if (at != null) view.insertImageAt(blob, w, h, at.x + off, at.y + off) else view.insertImage(blob, w, h)
                        } else {
                            m.importPdfAfter(pdf, view.currentSheet()?.node) { res -> flash(res.fold({ "$it PDF-Seiten eingefügt" }, { "PDF-Import fehlgeschlagen: ${it.message}" })) }
                        }
                    }
                }.onFailure { flash("Einfügen fehlgeschlagen: ${it.message}") }
            }
        }

        /** "PDF einfügen" is open, where the pages go ("start", "end", "after:<node>"), the notebook's main pages. */
        var pdfDialog by mutableStateOf(false)
        var pdfPlace by mutableStateOf("end")
        var pdfPages by mutableStateOf<List<PdfPlaces.PageRef>>(emptyList())

        fun openPdfDialog(after: String?) {
            val m = model ?: return
            pdfPlace = after?.let { PdfPlaces.after(it) } ?: "end"
            N0te.background({ PdfPlaces.pages(m.nb.outline(true)) }) { r -> pdfPages = r.getOrDefault(emptyList()) }
            pdfDialog = true
        }

        /** The PDF at [uri] into this notebook where "PDF einfügen" says; it leads the recent ones next time. */
        fun importPdfUri(uri: android.net.Uri) {
            val m = model ?: return
            RecentPdfs.note(this@NotebookActivity, uri)
            val place = pdfPlace
            status = "Importiere PDF …"
            N0te.background({ contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: error("nicht lesbar") }) { r ->
                r.onSuccess { bytes ->
                    m.importPdfAt(bytes, place) { res ->
                        status = res.fold({ "$it Seiten eingefügt" }, { "Import fehlgeschlagen: ${it.message}" })
                        N0te.main.postDelayed({ status = null }, 2500)
                    }
                }.onFailure { status = "PDF nicht lesbar"; N0te.main.postDelayed({ status = null }, 2500) }
            }
        }

        /** What "Teilen → n0te" prepared ("img|blob|w|h", "pdf|path[|place]"): onto the page in view (a PDF where the dialog said). */
        fun placeShared(items: List<String>) {
            val m = model ?: return
            tool = NotebookView.Tool.LASSO; applyTools()
            for (it in items) {
                val f = it.split('|')
                when (f[0]) {
                    "img" -> if (f.size >= 4) view.insertImage(f[1], f[2].toIntOrNull() ?: 800, f[3].toIntOrNull() ?: 600)
                    "pdf" -> N0te.background({ java.io.File(f[1]).let { file -> file.readBytes().also { file.delete() } } }) { r ->
                        r.onSuccess { bytes ->
                            val done = { res: Result<Int> -> flash(res.fold({ n -> "$n PDF-Seiten eingefügt" }, { e -> "PDF-Import fehlgeschlagen: ${e.message}" })) }
                            // A place from "Wohin?" (start, after a page, end); none: after the page it was open at.
                            val place = f.getOrNull(2).orEmpty()
                            if (place.isNotEmpty()) m.importPdfAt(bytes, place, done) else m.importPdfAfter(bytes, view.currentSheet()?.node, done)
                        }
                            .onFailure { flash("Die geteilte PDF ist nicht lesbar") }
                    }
                }
            }
        }

        /** Drag & drop onto the page (multi-window, Smart Select, Edge Panel): accepts pictures and PDFs. */
        var dropHint by mutableStateOf(false)

        fun acceptsDrag(d: android.content.ClipDescription?): Boolean =
            // pkg2 Q: links and text too (from the browser beside: cards and quotes).
            d != null && (0 until d.mimeTypeCount).any { val t = d.getMimeType(it); t.startsWith("image/") || t == "application/pdf" || t == "text/uri-list" || t == android.content.ClipDescription.MIMETYPE_TEXT_URILIST || t.startsWith("text/") }

        val dragListener = android.view.View.OnDragListener { _, e ->
            when (e.action) {
                android.view.DragEvent.ACTION_DRAG_STARTED -> acceptsDrag(e.clipDescription)
                android.view.DragEvent.ACTION_DRAG_ENTERED -> { dropHint = true; true }
                android.view.DragEvent.ACTION_DRAG_EXITED, android.view.DragEvent.ACTION_DRAG_ENDED -> { dropHint = false; true }
                android.view.DragEvent.ACTION_DROP -> {
                    dropHint = false
                    // The other app's content: readable for this drop.
                    runCatching { requestDragAndDropPermissions(e) }
                    val clip = e.clipData
                    val uris = (0 until (clip?.itemCount ?: 0)).mapNotNull { clip?.getItemAt(it)?.uri }
                    // pkg2 Q: a web link becomes a card, text a quote (its source: the page beside).
                    val files = uris.filter { !WebLinks.isWeb(it.toString()) }
                    val at = android.graphics.PointF(e.x, e.y)
                    if (files.isNotEmpty()) { insertPictures(files, at); true }
                    else {
                        val item = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                        val text = uris.firstOrNull()?.toString() ?: item?.text?.toString() ?: item?.htmlText?.let { android.text.Html.fromHtml(it, android.text.Html.FROM_HTML_MODE_COMPACT).toString() }
                        when (val w = WebDrop.of(text)) {
                            is WebDrop.What.Card -> { webLinkIn(w.url, at, this); true }
                            is WebDrop.What.Quote -> { webQuote(w.text, at, this); true }
                            else -> false
                        }
                    }
                }
                else -> true
            }
        }

        override fun onSnipped(ok: Boolean) {
            val then = afterSnip
            afterSnip = null
            if (!ok) return
            canPaste = true
            then?.invoke()
            status = if (then != null) "Ausschnitt eingefügt" else "Ausschnitt kopiert · zum Einfügen den Finger auf die Stelle halten"
            N0te.main.removeCallbacks(clearStatus)
            N0te.main.postDelayed(clearStatus, 3500)
            if (then == null) shareSnip()
            // A cut-out kept on the clipboard can be saved as a picture too (for 8 s).
            if (then == null) { snipBar = true; N0te.main.removeCallbacks(clearSnipBar); N0te.main.postDelayed(clearSnipBar, 8000) }
        }

        /** After a cut-out: "Als Bild speichern" for a moment. */
        var snipBar by mutableStateOf(false)
        val clearSnipBar = Runnable { snipBar = false }

        /** Saves a picture under Pictures/n0te and offers it to the share sheet. */
        fun savePicture(bytes: () -> ByteArray, mime: String) {
            SavePicture.save(this@NotebookActivity, bytes, mime) { r ->
                r.onSuccess { uri -> flash("Als Bild gespeichert: Bilder/n0te"); SavePicture.share(this@NotebookActivity, uri, mime) }
                    .onFailure { flash("Bild nicht gespeichert: ${it.message}") }
            }
        }

        /**
         * Live events for this notebook. The same notebook in both panes shares one model: the
         * first pane reloads it and speaks (messages once), both views show what changed.
         */
        fun onSync(e: uniffi.n0te_ffi.FfiSyncEvent) {
            if (closed) return
            val id = nbId
            when (e) {
                is uniffi.n0te_ffi.FfiSyncEvent.RemoteChanged -> if (e.notebook == id && leads) {
                    val m = model
                    m?.refreshFromDisk(e.index, e.sheets) { ids -> panes.filter { it.model === m }.forEach { it.reloaded(ids) } }
                }
                is uniffi.n0te_ffi.FfiSyncEvent.Presence -> if (e.notebook == id) {
                    // Looking nowhere (e.g. the owner stopped sharing its view): its frame goes.
                    val sheet = e.sheet ?: run { lastViews.remove(e.device); return view.hideRemote(e.device) }
                    val v = e.viewport
                    if (v.size < 4) return
                    lastViews[e.device] = sheet to android.graphics.RectF(v[0], v[1], v[2], v[3])
                    // pkg G: two views together.
                    Together.pair?.takeIf { it.device == e.device && it.notebook == id && presenceOwner(id) === this }?.let { pairGo(it.role, sheet, v) }
                    // Guests' (and, as a guest, the owner's) frames only when wanted; everyone named.
                    val own = SyncHub.devices.any { it.id == e.device }
                    if (SyncHub.isGuest(e.device)) guestPages = guestPages + (e.device to sheet)
                    if (!own && !Settings.guestFrames) {
                        if (view.followDevice == e.device) view.followTo(sheet, android.graphics.RectF(v[0], v[1], v[2], v[3]))
                        return
                    }
                    val name = SyncHub.nameOf(e.device)
                    view.showRemote(e.device, NotebookView.RemoteView(name, sheet, android.graphics.RectF(v[0], v[1], v[2], v[3]), e.laser?.takeIf { it.size >= 2 }?.let { android.graphics.PointF(it[0], it[1]) }, own))
                }
                is uniffi.n0te_ffi.FfiSyncEvent.LiveStroke -> if (e.notebook == id) {
                    view.remoteSamples(e.device, e.stroke.toLong(), e.sheet, e.brush, e.samples, e.done)
                    if (Together.pair?.let { it.role == Together.SCREEN && it.device == e.device && it.notebook == id } == true && presenceOwner(id) === this) pairInk(e.sheet, e.samples)
                }
                is uniffi.n0te_ffi.FfiSyncEvent.RoleChanged -> if (e.notebook == id) {
                    applyReadOnly()
                    if (leads) flash(if (e.write) "Du darfst jetzt mitschreiben" else "Ab jetzt nur noch lesen")
                }
                // A new guest sees where I look right away (it can jump there / follow).
                is uniffi.n0te_ffi.FfiSyncEvent.GuestJoined -> if (e.notebook == id) { if (leads && !e.quiet) flash("${e.name} ist dazugekommen"); view.pushPresence() }
                // The owner brings this view to its own (the main pane's, when the notebook is open twice).
                is uniffi.n0te_ffi.FfiSyncEvent.Summoned -> if (e.notebook == id && presenceOwner(id) === this) summonedTo(e)
                // As a guest: the owner's connection went (the view would only stand still: said),
                // or is back (read afresh: whatever came meanwhile shows).
                is uniffi.n0te_ffi.FfiSyncEvent.HostOnline -> if (e.notebook == id && leads) {
                    val owner = SyncHub.joinedRole(id)?.ownerName ?: "dem Besitzer"
                    if (!e.online && !hostLost) { hostLost = true; flash("Verbindung zu $owner unterbrochen · wird wiederhergestellt …") }
                    else if (e.online && hostLost) {
                        hostLost = false
                        val m = model
                        m?.refreshFromDisk(true, emptyList()) { ids -> panes.filter { it.model === m }.forEach { it.reloaded(ids) } }
                        flash("Wieder verbunden mit $owner")
                    }
                }
                is uniffi.n0te_ffi.FfiSyncEvent.GuestWaiting -> if (e.notebook == id && e.on && leads) flash("${e.name} möchte herein · tippe unten rechts auf „wartet“")
                is uniffi.n0te_ffi.FfiSyncEvent.GuestLeft -> if (e.notebook == id) {
                    guestPages = guestPages - e.device; view.hideRemote(e.device)
                    // Following a guest who left ends.
                    if (following == e.device) { following = null; view.followDevice = ledBy }
                }
                // As a guest: the owner leads this view, or let go.
                is uniffi.n0te_ffi.FfiSyncEvent.Led -> if (e.notebook == id) applyLead(SyncHub.led[id])
                is uniffi.n0te_ffi.FfiSyncEvent.LiveErase -> if (e.notebook == id) view.remoteErase(e.sheet, e.ids)
                // Pointers: own devices', the owner's and guests' (each in its colour).
                is uniffi.n0te_ffi.FfiSyncEvent.LiveCancel -> if (e.notebook == id) view.remoteCancel(e.device, e.stroke.toLong())
                is uniffi.n0te_ffi.FfiSyncEvent.Laser -> if (e.notebook == id) view.remoteLaser(e.who, e.sheet, e.samples.toFloatArray(), e.down, e.guest)
                is uniffi.n0te_ffi.FfiSyncEvent.FollowRequest -> if (Together.pair?.device != e.device) {
                    following = if (e.on) e.device else null
                    view.followDevice = ledBy ?: following
                    // The laptop leads now: it stopped following this view when it asked.
                    if (e.on) laptopFollows = false
                    flash(if (e.on) "Folgt dem Laptop" else "Folgen beendet")
                }
                is uniffi.n0te_ffi.FfiSyncEvent.DeviceOffline -> if (e.id == following || laptopFollows) {
                    // Gone (or restarting): nobody follows anyone any more.
                    following = null
                    view.followDevice = ledBy
                    laptopFollows = false
                }
                is uniffi.n0te_ffi.FfiSyncEvent.AccessRevoked -> if (e.notebook == id && leads) flash("Die Einladung wurde widerrufen")
                else -> {}
            }
        }

        /** Sheets another device changed are in the model again: redraw them, take over text typed there. */
        fun reloaded(ids: List<String>) {
            ids.forEach { view.sheetReloaded(it) }
            // Typed on the laptop into the text being edited here: take it over (keep the cursor).
            inlineOn?.let { (sid, bid) -> if (sid in ids && model?.isTyping(sid, bid) != true) model?.textOf(sid, bid)?.let { inline.show(it, keepCursor = true) } }
        }

        /** Where the finger rested (the hold menu acts there). */
        var holdAt = android.graphics.PointF()
        /** The hold was on ink or a picture (something copied waits): the menu offers "Auswählen". */
        var holdOn = false
        /** A picture picked from the hold menu goes here (null: the page in view). */
        var pickAt: android.graphics.PointF? = null

        override fun onFollowStopped() {
            following = null
            flash("Folgen beendet")
        }

        // --- the writing magnifier ---------------------------------------------------------------

        var loupe by mutableStateOf(false)

        override fun onLoupeClosed() { loupe = false }
        var padTick by mutableIntStateOf(0)
        override fun onLoupePadMoved() { padTick++ }

        fun toggleLoupe() {
            if (loupe) { view.closeLoupe(); loupe = false; return }
            if (view.openLoupe()) {
                loupe = true
                if (!Settings.loupeHintSeen) {
                    Settings.set("loupe_hint_seen2", true)
                    flash("Im Schreibfeld groß schreiben. Rahmen auf der Seite: Finger zieht ihn, die Ecke ändert die Größe. Der Griff oben verschiebt das Schreibfeld.")
                }
            } else flash("Die Schreiblupe gibt es auf normalen Seiten, nicht auf Boards")
        }

        /** On the strip's top edge: frame back, on, new line; close. (Size: the frame's corner or a pinch in the strip.) */
        @Composable
        fun LoupeControls(modifier: Modifier) {
            Row(modifier.bar(21f).padding(horizontal = 4.dp, vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                PadBtn(Glyph.ARROW_LEFT, "Zurück") { view.loupeStep(forward = false) }
                PadBtn(Glyph.ARROW_RIGHT, "Weiter") { view.loupeStep(forward = true) }
                PadBtn(Glyph.RETURN, "Neue Zeile") { view.loupeNewLine() }
                Box(Modifier.padding(horizontal = 4.dp).size(width = 1.dp, height = 20.dp).background(Ui.Border))
                PadBtn(Glyph.CLOSE, "Schließen") { view.closeLoupe(); loupe = false }
            }
        }

        @Composable
        fun PadBtn(g: Glyph, label: String, onClick: () -> Unit) {
            // clickable's label names the button for TalkBack.
            Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) { GlyphIcon(g, Ui.Chalk, 20.dp) }
        }

        /** As a guest: the owner's connection went while this notebook was open. */
        var hostLost = false

        /** A summons whose page isn't laid out here yet (it just arrived): tried again for a while. */
        private var summonWaiting: uniffi.n0te_ffi.FfiSyncEvent.Summoned? = null
        private var summonUntil = 0L
        private val summonRetry = object : Runnable {
            override fun run() {
                val e = summonWaiting ?: return
                if (closed || android.os.SystemClock.uptimeMillis() > summonUntil) { summonWaiting = null; return }
                if (applySummon(e)) summonWaiting = null else N0te.main.postDelayed(this, 300)
            }
        }

        /** Jumps to where the owner (or own laptop) asked; says who brought us here. */
        fun summonedTo(e: uniffi.n0te_ffi.FfiSyncEvent.Summoned) {
            if (e.viewport.size < 4) return
            if (applySummon(e)) { summonWaiting = null; return }
            // The page came with the summons and isn't in the model yet: again until it is.
            summonWaiting = e
            summonUntil = android.os.SystemClock.uptimeMillis() + 15_000
            N0te.main.removeCallbacks(summonRetry)
            N0te.main.postDelayed(summonRetry, 300)
        }

        private fun applySummon(e: uniffi.n0te_ffi.FfiSyncEvent.Summoned): Boolean {
            val v = e.viewport
            if (!view.lookAt(e.sheet, android.graphics.RectF(v[0], v[1], v[2], v[3]))) return false
            flash("${SyncHub.nameOf(e.device)} hat dich zu sich geholt")
            return true
        }

        /**
         * A link in a PDF to a page of this notebook: beside, in the other pane (opening the
         * split with this notebook there), when the setting says so. With another notebook beside,
         * here (it isn't closed for a link).
         */
        /** A web link in a PDF: the page beside, in n0te, when the setting says so (else the browser). */
        override fun onWebLink(url: String): Boolean {
            if (Settings.linksOpen != "beside" || !WebLinks.isWeb(url)) return false
            openWeb(this@Pane, url)
            return true
        }

        override fun onPageLink(sheetId: String): Boolean {
            if (Settings.linksOpen != "beside") return false
            val other = panes.firstOrNull { it !== this@Pane }
            if (other != null && other.nbId != nbId) return false
            openBeside(this@Pane, nbId, sheetId)
            flash("Daneben geöffnet")
            return true
        }

        override fun onInstrumentTap(x: Float, y: Float) {
            if (textEdit != null) return
            anchors["angle"] = pointAnchor(x, y)
            menu = "angle"
        }

        override fun onFingerHold(x: Float, y: Float, onSomething: Boolean) {
            if (textEdit != null) return
            holdAt = android.graphics.PointF(x, y)
            holdOn = onSomething
            // 1.0: only what works here (a guest who only reads: the browser and the laser).
            if (!holdMenuNow().anything) return
            holdMore = false
            holdLit = -1
            anchors["hold"] = pointAnchor(x, y)
            menu = "hold"
        }

        /** 1.0 (pkg M): the ring follows the held finger; let go on a tile and it runs, in the middle the ring stays. */
        override fun onHoldDrag(x: Float, y: Float, up: Boolean) {
            if (menu != "hold" || holdMore || uniffi.n0te_ffi.holdStyle(Settings.holdMenu) != "ring") return
            val ring = holdMenuNow().ring
            val dead = HoldLook.RING_INNER * resources.displayMetrics.density
            val w = uniffi.n0te_ffi.holdRingWedge(x - holdAt.x, y - holdAt.y, ring.size.toUInt(), dead)
            holdLit = w
            if (up && w >= 0) { holdLit = -1; ring.getOrNull(w)?.let { if (it.isEmpty()) holdMore = true else holdTile(it) } }
        }

        /**
         * A small rectangle around (x, y) of this pane's page view, in the window: menus open
         * there (the view's points are its own, the second pane's start at the divider).
         */
        fun pointAnchor(x: Float, y: Float): androidx.compose.ui.geometry.Rect {
            val at = IntArray(2).also { view.getLocationInWindow(it) }
            val cx = x + at[0]
            val cy = y + at[1]
            return androidx.compose.ui.geometry.Rect(cx - 4f, cy - 4f, cx + 4f, cy + 4f)
        }

        /** The hold menu (1.0): "Mehr" shown in its place, the ring's wedge the held finger points at. */
        var holdMore by mutableStateOf(false)
        var holdLit by mutableIntStateOf(-1)

        /** What is about to be pasted at the held spot (null: nothing). */
        fun holdPaste(): HoldPaste? {
            val clip = N0te.clip
            val note = if (N0te.pasteWaiting()) "gerade kopiert" else "kopiert"
            return when {
                N0te.snipping -> HoldPaste("Ausschnitt", "wird noch aufgenommen", null)
                clip?.image != null -> HoldPaste("Ausschnitt", note, null, runCatching {
                    android.graphics.BitmapFactory.decodeFile(N0te.library.blobPath(clip.image.blob), android.graphics.BitmapFactory.Options().apply { inSampleSize = 4 })?.asImageBitmap()
                }.getOrNull())
                clip != null -> HoldPaste("Zeichnung", note, clip)
                clipHasImage() -> HoldPaste("Bild", "aus der Zwischenablage", null)
                else -> null
            }
        }

        /** What the hold menu offers at the held spot (core `hold` over the FFI). */
        fun holdMenuNow(): uniffi.n0te_ffi.FfiHoldMenu {
            val at = holdAt
            val p = view.spotAt(at.x, at.y)?.first
            val spot = uniffi.n0te_ffi.FfiHoldSpot(
                readOnly = readOnly, board = p?.isBoard == true || view.board != null, textPage = p?.spec?.background == FfiBackground.TEXT,
                paste = N0te.snipping || N0te.clip != null || clipHasImage(), link = clipHasText() && !clipHasImage(),
                loupeOpen = loupe, loupe = Settings.toolLoupe, space = Settings.toolLasso, offPage = p == null,
            )
            return uniffi.n0te_ffi.holdMenu(Settings.holdTiles, spot)
        }

        /** A tile of the hold menu at the held spot. */
        fun holdTile(key: String) {
            val at = holdAt
            menu = null
            holdMore = false
            val pp = view.spotAt(at.x, at.y)
            when (key) {
                "select" -> if (holdOn) view.selectAt(at.x, at.y) else {
                    selectMode = if (Settings.selectMode == "rect") "rect" else "free"; Settings.set("select_mode", selectMode); tool = NotebookView.Tool.LASSO; applyTools(); tick++
                    flash("Auswählen: mit dem Stift umkreisen")
                }
                "text" -> pp?.let { (p, pt) -> onTextTap(p, null, pt.x, pt.y) }
                "picture" -> { pickAt = at; pickFor = this@Pane; pickImage.launch("image/*") }
                "graph" -> view.insertPlot(at.x, at.y) { id, plot -> startGraph(id, plot, true) }
                "space" -> {
                    selectDir = 1; selectMode = "space"; Settings.set("select_mode", "space"); tool = NotebookView.Tool.LASSO; applyTools(); tick++
                    flash("Platz einfügen: Stift auf die Stelle, nach unten oder zur Seite ziehen")
                }
                "loupe" -> if (view.openLoupeAt(at.x, at.y)) loupe = true
                "web" -> webAsk = WebPageAsk("", uniffi.n0te_ffi.webDefaultFormat(), null)
                "video" -> { activate(this@Pane); ensurePlayer().asking = true }
                "pdf" -> addPage("pdf")
                "browser" -> startBrowser(this@Pane)
                "link" -> pasteLink()
                "snip" -> {
                    selectMode = "snip"; Settings.set("select_mode", "snip"); tool = NotebookView.Tool.LASSO; applyTools(); tick++
                    flash("Ausschnitt: ein Rechteck aufziehen")
                }
                "ruler" -> pickInstrument(instrument)
                "laser" -> { tool = NotebookView.Tool.LASER; applyTools(); tick++ }
            }
        }

        /** "Einfügen" at the held spot; a cut-out still being taken comes there as soon as it is ready. */
        fun holdPasteNow() {
            val at = holdAt
            menu = null
            holdMore = false
            when {
                N0te.snipping -> {
                    afterSnip = { view.pasteAt(at.x, at.y) }
                    flash("Der Ausschnitt wird noch aufgenommen · er kommt gleich hierhin")
                }
                N0te.clip != null -> view.pasteAt(at.x, at.y)
                else -> systemClipImage()?.let { insertPictures(listOf(it), at) } ?: flash("Kein Bild in der Zwischenablage")
            }
        }

        /** The hold menu's page row: the page's menu, a new page after it, mark it, turn it a quarter. */
        fun holdPage(act: String) {
            val at = holdAt
            val p = view.spotAt(at.x, at.y)?.first ?: return
            when (act) {
                "menu" -> {
                    holdMore = false
                    pageFor = p.node
                    anchors["page"] = anchors["hold"] ?: return
                    menu = "page"
                }
                "new" -> { menu = null; model?.addSheetAfter(p.node, newSpec()) { view.showPage(it) } }
                "mark" -> { model?.setMarked(p.node, p.node !in marks); if (p.node !in marks) Sounds.play("saved"); flash(if (p.node in marks) "Nicht mehr gemerkt" else Ui.look.wordsDe["saved"] ?: "Seite gemerkt"); menu = null }
                "turn" -> { menu = null; turnPages(listOf(p.node), 1) }
            }
        }

        val holdActs = object : HoldActions {
            override fun tile(key: String) = holdTile(key)
            override fun paste() = holdPasteNow()
            override fun page(act: String) = holdPage(act)
            override fun more() { holdMore = true }
        }

        /** The page held on: its name in the hold menu ("Seite 2", "Seite 2 · links", "Board"). */
        fun holdPageName(): String? {
            val p = view.spotAt(holdAt.x, holdAt.y)?.first ?: return null
            return when {
                p.isBoard -> "Board"
                p.side < 0 -> "Seite ${p.label} · links"
                p.side > 0 -> "Seite ${p.label} · rechts"
                else -> "Seite ${p.number}"
            }
        }

        /**
         * A finger held on the page (1.0, pkg M): the card, the bar or the ring (Einstellungen ›
         * Finger halten), with only what works here; "Mehr" in its place.
         */
        @Composable
        fun HoldLayer() {
            @Suppress("UNUSED_VARIABLE") val t = tick
            val m = remember(holdAt, tick, readOnly) { holdMenuNow() }
            val paste = remember(holdAt) { holdPaste() }
            val page = remember(holdAt) { holdPageName() }
            val marked = view.spotAt(holdAt.x, holdAt.y)?.first?.node?.let { it in marks } == true
            val style = uniffi.n0te_ffi.holdStyle(Settings.holdMenu)
            val settings = { menu = null; startActivity(Intent(this@NotebookActivity, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "hold_tiles")) }
            when {
                holdMore -> Dropdown("hold") {
                    val pp = view.pageAt(holdAt.x, holdAt.y)
                    HoldMore(m, holdShown(style, m), page, holdActs, settings, if (Friends.any && pp != null) ({ menu = null; holdMore = false; friendNote(pp.first, pp.second.x, pp.second.y) }) else null)
                }
                style == "ring" -> {
                    val a = anchors["hold"] ?: return
                    androidx.compose.ui.window.Popup(popupPositionProvider = CenteredAt(a.center), onDismissRequest = { menu = null },
                        properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                        N0teType { HoldRing(m, paste, page, marked, holdLit, holdActs) { i -> m.ring.getOrNull(i)?.let { if (it.isEmpty()) holdMore = true else holdTile(it) } } }
                    }
                }
                style == "bar" -> Dropdown("hold", bare = true) { HoldBar(m, paste, page, marked, holdActs) }
                else -> Dropdown("hold", bare = true) { HoldCard(m, paste, page, marked, holdActs) }
            }
        }

        /** The sheet the page menu edits when it was opened by holding on a page (else the one in focus). */
        var pageFor by mutableStateOf<String?>(null)

        override fun onGroupMenu(h: Header, x: Float, y: Float) {
            if (readOnly) return
            anchors["group"] = pointAnchor(x, y)
            groupMenu = h
            menu = "group"
        }

        override fun onAddPage(direction: Int, mainNode: String) {
            val m = model ?: return
            val spec = newSpec()
            when (direction) {
                -1 -> m.addSideSheet(mainNode, false, spec) { view.showPage(it) }
                1 -> m.addSideSheet(mainNode, true, spec) { view.showPage(it) }
                else -> m.addSheetAfter(mainNode, spec) { view.showPage(it) }
            }
        }

        /** Exports all pages, or the current row (main page and its side pages), and shares the PDF. */
        fun exportPdf(all: Boolean, toLaptop: Boolean = false) {
            val m = model ?: return
            val ids = if (all) null else view.currentSheet()?.let { cur -> m.placed.filter { it.mainNode == cur.node }.sortedBy { it.side }.map { it.sheetId } }
            exportIds(ids, if (all) "" else "-Seite-$currentPage", toLaptop)
        }

        /** Pages picked on the map (main pages and side pages each on their own), in the order the PDF list shows. */
        fun exportPicked(ids: List<String>, toLaptop: Boolean) {
            pagePicker = null
            if (ids.isEmpty()) { uploading?.let { uploading = null; it(null) }; return flash("Keine Seite ausgewählt") }
            exportIds(ids, if (ids.size == 1) "-1-Seite" else "-${ids.size}-Seiten", toLaptop, listed = true)
        }

        /** [listed]: the pages exactly in the order of [ids] (else as the notebook has them). */
        fun exportIds(ids: List<String>?, suffix: String, toLaptop: Boolean, listed: Boolean = false) {
            val m = model ?: return
            menu = null
            // For a web page's file field ("Aus n0te", pkg2 T): named after the notebook, handed to it.
            uploading?.let { give ->
                uploading = null
                status = "Exportiere …"
                // For friends: the pages themselves, to write on, as a notebook of their own.
                if (forFriends && ids != null) {
                    val name = title.ifBlank { "n0te" } + " (" + FriendsLogic.count(ids.size, "Seite", "Seiten") + ")"
                    val f = File(File(cacheDir, "share/upload").apply { mkdirs() }, uniffi.n0te_ffi.webUploadName(name, "n0te"))
                    m.flush()
                    N0te.background({ N0te.library.exportPages(nbId, ids, name, f.path) }) { r ->
                        status = null
                        r.onSuccess { sheetsPicked = ids.size; give(f) }.onFailure { flash("Packen ging nicht: ${it.message}"); give(null) }
                    }
                    return
                }
                val f = File(File(cacheDir, "share/upload").apply { mkdirs() }, uniffi.n0te_ffi.webUploadName(title, "pdf"))
                val done = { r: Result<Int> -> status = null; give(if (r.isSuccess) f else null) }
                if (listed && ids != null) m.exportListed(ids, f, null, done) else m.exportPdf(ids, f, Settings.exportSidesAtEnd, then = done)
                return
            }
            val dir = File(cacheDir, "share").apply { mkdirs() }
            val safe = title.ifBlank { "n0te" }.replace(Regex("[^\\p{L}\\p{N} _-]"), "_")
            val f = File(dir, "$safe$suffix.pdf")
            status = "Exportiere …"
            // pkg2 V: a notebook with videos: as the dialog's "Videos" says.
            val videos = if (hasVideos) uniffi.n0te_ffi.FfiVideoExport(true, videoExport >= 1, videoExport >= 2) else null
            val shared = { r: Result<Int> ->
                r.onSuccess { pages ->
                    status = null
                    val uri = FileProvider.getUriForFile(this@NotebookActivity, "$packageName.files", f)
                    val send = Intent(Intent.ACTION_SEND).setType("application/pdf").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    if (toLaptop) {
                        // Straight to n0bridge's share sheet (laptop, AirDrop, …).
                        runCatching { startActivity(Intent(send).setPackage("dev.n0bridge.app")) }
                            .onFailure { startActivity(Intent.createChooser(send, "PDF teilen")) }
                    } else {
                        startActivity(Intent.createChooser(send, "$pages Seiten teilen"))
                    }
                }.onFailure { status = "Export fehlgeschlagen: ${it.message}"; N0te.main.postDelayed({ status = null }, 3000) }
                Unit
            }
            if (listed && ids != null) m.exportListed(ids, f, videos, shared) else m.exportPdf(ids, f, Settings.exportSidesAtEnd, videos, shared)
        }

        /**
         * An invite link to this notebook (guests connect straight to this tablet / the laptop):
         * for everyone with the link, or [person]: for the first one who uses it, with that
         * person's own devices, nobody else.
         */
        fun invite(rw: Boolean, person: Boolean = false, done: () -> Unit = {}) {
            menu = null
            val engine = SyncHub.engine ?: return flash("Sync startet noch …")
            val id = nbId
            val expires = (System.currentTimeMillis() / 1000 + 7 * 86_400).toULong()
            N0te.background({ engine.createInviteWith(id, if (rw) uniffi.n0te_ffi.FfiRole.READ_WRITE else uniffi.n0te_ffi.FfiRole.READ, expires, false, false, null, person) }) { r ->
                r.onSuccess { link ->
                    done()
                    (getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(android.content.ClipData.newPlainText("n0te", link))
                    // A sentence and the link (the web form opens n0te from any chat, or shows how to get it).
                    val text = if (title.isBlank()) "Einladung zu meinem Notizbuch in n0te: $link" else "Einladung zu „$title“ in n0te: $link"
                    startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Einladung teilen"))
                }.onFailure { flash("Einladen fehlgeschlagen: ${it.message}") }
            }
        }

        /** The whole notebook as `.n0te` to the laptop (n0te there merges it with its copy). */
        fun sendNotebookToLaptop() {
            val m = model ?: return
            val id = nbId
            menu = null
            m.flush()
            status = "Packe Notizbuch …"
            val name = title
            N0te.background({ NotebookFile.pack(this@NotebookActivity, id, name) }) { r ->
                status = null
                r.onSuccess { shareToN0bridge(this@NotebookActivity, it, NotebookFile.MIME) }.onFailure { flash("Export fehlgeschlagen: ${it.message}") }
            }
        }

        /** "Als .n0te exportieren": the system's save dialog for this notebook's file (n0te's own format; the library's "Importieren" opens it). */
        fun exportNotebookFile() {
            menu = null
            pickFor = this@Pane
            runCatching { saveBundle.launch(NotebookFile.suggestedName(title)) }
                .onFailure { pickFor = null; flash("Kein Dateidialog verfügbar: ${it.message}") }
        }

        /** "Als .n0te teilen": the notebook's file to any app (mail, a chat, a cloud drive). */
        fun shareNotebookFile() {
            val m = model ?: return
            menu = null
            m.flush()
            status = "Packe Notizbuch …"
            NotebookFile.share(this@NotebookActivity, nbId, title) { r ->
                status = null
                r.onFailure { flash("Teilen fehlgeschlagen: ${it.message}") }
            }
        }

        var latexFound by mutableStateOf<LatexFound?>(null)
        var latexText by mutableStateOf("")
        /** No formula reader (here or on the laptop): the dialog offering the tablet's own. */
        var offerReader by mutableStateOf(false)

        /** The lasso's LaTeX button: the laptop reads the handwriting, a dialog shows the result. */
        fun recognizeSelection() {
            val sel = selection ?: return
            // The formula lands as a text box on one page: the lasso has to stay on it.
            if (sel.multi) { flash("LaTeX: bitte nur auf einer Seite auswählen"); return }
            view.selectionPng { png -> if (png != null) askLatex(sel, png) }
        }

        private fun askLatex(sel: NotebookView.Selection, png: ByteArray) {
            val found = { latex: String, engine: String ->
                latexText = latex
                // "Ersetzen" replaces only the handwriting: pictures, graphs, text and tape the
                // lasso took too stay.
                val strokes = model?.sheets?.get(sel.sheetId)?.strokes?.mapTo(HashSet()) { it.id } ?: emptySet<String>()
                latexFound = LatexFound(sel.sheetId, sel.ids.filterTo(HashSet()) { it in strokes }, android.graphics.RectF(sel.bounds), engine)
            }
            // The tablet's own reader (if loaded) first: offline, no laptop needed.
            if (FormulaReader.installed()) {
                flash("Lese die Formel …")
                FormulaReader.read(png) { r -> r.fold({ found(it, "Pix2Text-MFR 1.5 · Tablet") }, { flash("LaTeX: ${it.message}") }) }
                return
            }
            val asked = SyncHub.requestLatex(png) { latex, engine, error ->
                if (error != null) {
                    // The laptop has no reader either: offer the tablet's own.
                    if (error.startsWith("Kein Formel-Leser")) offerReader = true else flash("LaTeX: $error")
                    return@requestLatex
                }
                found(latex, engine)
            }
            if (asked) flash("Lese die Formel … (auf dem Laptop)") else offerReader = true
        }

        /** No reader here and no laptop that reads: load the tablet's own (one tap, then offline). */
        @Composable
        fun OfferReaderDialog() {
            androidx.compose.ui.window.Dialog(onDismissRequest = { offerReader = false }) {
                Column(Modifier.widthIn(max = 460.dp).clip(RoundedCornerShape(20.dp)).background(Ui.Bar).padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Formel-Leser laden?", color = Ui.Chalk, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
                    Text("Damit liest das Tablet handgeschriebene Formeln selbst – ohne Laptop, ohne Internet, ohne Konto. Einmal ca. ${FormulaReader.sizeMb} MB laden (am besten im WLAN), danach offline.", color = Ui.Muted, fontSize = 14.sp, lineHeight = 19.sp)
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                        Btn("Später", BtnKind.QUIET) { offerReader = false }
                        Btn("Laden", BtnKind.PRIMARY) {
                            offerReader = false
                            flash("Formel-Leser lädt … (Einstellungen › Text & Formeln zeigt, wie weit)")
                            FormulaReader.install { e -> flash(if (e == null) "Formel-Leser bereit: Formel nochmal auswählen und LaTeX tippen" else "Formel-Leser: ${e.message}") }
                        }
                    }
                }
            }
        }

        /** The recognized formula as a text box ($$…$$) below the handwriting, or in its place. */
        fun insertFormula(f: LatexFound, replace: Boolean) {
            val m = model ?: return
            val latex = latexText.trim()
            if (latex.isEmpty()) return
            val y = if (replace) f.bounds.top else f.bounds.bottom + 10f
            m.addTextBox(f.sheetId, f.bounds.left, y, maxOf(f.bounds.width(), 160f), 16f) { id ->
                m.setText(f.sheetId, id, "\$\$" + latex + "\$\$")
                m.commitPendingTexts()
            }
            if (replace) {
                m.deleteStrokes(f.sheetId, f.ids)
                view.clearSelection()
            }
            latexFound = null
            flash(if (replace) "Handschrift durch die Formel ersetzt" else "Formel eingefügt")
        }

        @Composable
        fun LatexDialog() {
            val f = latexFound ?: return
            androidx.compose.ui.window.Dialog(onDismissRequest = { latexFound = null }) {
                Column(Modifier.width(600.dp).panel().padding(22.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Caption("Handschrift → LaTeX")
                    // A tall formula or a long text scrolls; the buttons stay on screen.
                    Column(Modifier.weight(1f, fill = false).verticalScroll(androidx.compose.foundation.rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // The formula as it will look (edits below update it).
                    androidx.compose.ui.viewinterop.AndroidView(
                        factory = { ctx -> android.widget.TextView(ctx).apply { setTextColor(android.graphics.Color.BLACK); textSize = 24f; gravity = android.view.Gravity.CENTER; setPadding(24, 28, 24, 28) } },
                        update = { tv ->
                            val t = latexText.trim()
                            tv.text = if (t.isEmpty()) "" else android.text.SpannableString(t).apply { setSpan(MathSpan(t, true), 0, length, android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
                        },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 90.dp).clip(RoundedCornerShape(14.dp)).background(Color.White))
                    Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(12.dp)) {
                        BasicTextField(latexText, { latexText = it }, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp, fontFamily = FontFamily.Monospace),
                            cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
                    }
                    }
                    Text("Gelesen von: ${f.engine}", color = Ui.Muted, fontSize = 11.sp)
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalAlignment = Alignment.CenterVertically) {
                        DialogPill("Schließen") { latexFound = null }
                        DialogPill(Ui.word("copy", "Kopieren")) {
                            (getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(android.content.ClipData.newPlainText("LaTeX", latexText.trim()))
                            flash("LaTeX kopiert")
                        }
                        DialogPill("Einfügen") { insertFormula(f, replace = false) }
                        DialogPill("Ersetzen", primary = true) { insertFormula(f, replace = true) }
                    }
                }
            }
        }

        @Composable
        fun DialogPill(label: String, primary: Boolean = false, onClick: () -> Unit) = Btn(label, if (primary) BtnKind.PRIMARY else BtnKind.SECONDARY, onClick = onClick)

        /**
         * "Senden an": the selection as a picture onto another device's clipboard, through n0te-sync
         * (Windows and Linux alike), to the own device picked in the menu ([SendTargets]); [d] null
         * (none online): n0bridge's way to the laptop as before.
         */
        fun sendSelection(d: uniffi.n0te_ffi.FfiDevice?) {
            menu = null
            view.selectionPng { png ->
                png ?: return@selectionPng
                if (d != null) sendClip(png, d)
                else {
                    val dir = File(cacheDir, "share").apply { mkdirs() }
                    val f = File(dir, "n0te-auswahl.png")
                    // Written on the I/O thread too.
                    N0te.background({ f.writeBytes(png) }) { r -> if (r.isSuccess) offerToLaptop(f) else flash("Konnte das Bild nicht ablegen") }
                }
            }
        }

        fun sendClip(png: ByteArray, d: uniffi.n0te_ffi.FfiDevice) {
            val e = SyncHub.engine ?: return flash("Sync läuft nicht")
            N0te.background({ e.sendClip(d.id, png) }) { r ->
                r.onSuccess { view.clearSelection(); flash("An ${d.name} gesendet · dort in der Zwischenablage") }
                    .onFailure { flash("Senden an ${d.name} ging nicht: ${it.message}") }
            }
        }

        /** Where "Senden an" sends: the own devices online (the picture lands in their clipboard), else the laptop through n0bridge. */
        @Composable
        fun SendTargets() {
            val online = SyncHub.devices.filter { it.online }
            if (online.isEmpty()) MenuRow(Glyph.LAPTOP, "Laptop (über n0bridge)") { sendSelection(null) }
            else online.forEach { d -> MenuRow(Glyph.LAPTOP, d.name) { sendSelection(d) } }
        }

        private fun offerToLaptop(f: File) {
            val uri = FileProvider.getUriForFile(this@NotebookActivity, "$packageName.files", f)
            val i = Intent("dev.n0bridge.action.N0TE_CLIP")
                .setPackage("dev.n0bridge.app")
                .setDataAndType(uri, "image/png")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            runCatching { startActivity(i) }
                // Sent: the selection bar closes (like after copying).
                .onSuccess { view.clearSelection() }
                .onFailure { Toast.makeText(this@NotebookActivity, "n0bridge 0.14.2+ nötig, um an den Laptop zu senden", Toast.LENGTH_LONG).show() }
        }

        // --- chrome -------------------------------------------------------------------------------

        fun Modifier.anchor(key: String) = this.then(Modifier.onGloballyPositioned { anchors[key] = it.boundsInRoot() })

        @Composable
        /**
         * The pane's own controls (the toolbar is drawn once, for the active pane, by the activity):
         * outline, selection bar, chips, graph editor, menus. [split]: two panes (a head on top);
         * [barSpace]: px of this pane under the shared toolbar.
         */
        fun Overlay(split: Boolean, barSpace: Float) {
            barSpacePx = barSpace
            val dens = androidx.compose.ui.platform.LocalDensity.current
            val barDp = with(dens) { barSpace.toDp() }
            val headUp = split && graph == null
            // A bar at the foot or a side: this pane's controls make room for it.
            val room = paneRects.getOrNull(panes.indexOf(this))?.takeIf { graph == null && slides?.present != true }?.let { r ->
                val root = window.decorView
                with(dens) { PaddingValues(start = (barRoom.first - r.left).coerceIn(0f, r.width() / 2f).toDp(), end = (barRoom.second - (root.width - r.right)).coerceIn(0f, r.width() / 2f).toDp(),
                    bottom = (barRoom.third - (root.height - r.bottom)).coerceIn(0f, r.height() / 2f).toDp()) }
            } ?: PaddingValues()
            // … and so do its pages.
            if (graph == null && slides?.present != true) {
                val head = if (headUp) with(dens) { 48.dp.toPx() } else 0f
                val ltr = androidx.compose.ui.unit.LayoutDirection.Ltr
                val (l, e, f) = with(dens) { Triple(room.calculateLeftPadding(ltr).toPx(), room.calculateRightPadding(ltr).toPx(), room.calculateBottomPadding().toPx()) }
                androidx.compose.runtime.SideEffect { view.barRoom(l, if (barSpace > 0f) barSpace + head else 0f, e, f) }
            }
            Box(Modifier.fillMaxSize().padding(room)) {
                // Slide mode (Slides.kt): presenting shows only its controls.
                slides?.let { s ->
                    @Suppress("UNUSED_VARIABLE") val moved = modelTick
                    @Suppress("UNUSED_VARIABLE") val ticked = tick
                    val list = Slides.list(model?.placed.orEmpty(), Slides.sides)
                    val i = list.indexOf(s.sheet)
                    if (s.present) {
                        val inking = tool == NotebookView.Tool.PEN || tool == NotebookView.Tool.MARKER
                        val pen = Slides.Pen(Tools.inks.toList(), if (inking && freeInk == null) colorIdx else -1, Tools.widths.toList(), if (freeWidth == null) widthIdx else -1)
                        // A colour or width picked while presenting: the pen as in the bar (the editor shows it afterwards).
                        val ink = { if (!inking) tool = NotebookView.Tool.PEN; applyTools(); tick++ }
                        PresentControls(stage, Slides.counter(list, s.sheet), i > 0, i in 0 until list.size - 1,
                            when (tool) { NotebookView.Tool.PEN -> 0; NotebookView.Tool.LASER -> 1; NotebookView.Tool.ERASER -> 2; else -> -1 },
                            pen, Slides.fit, Slides.hide, presentWake, Slides.Actions(
                                turn = { turnSlide(it) },
                                pick = { t -> tool = when (t) { 1 -> NotebookView.Tool.LASER; 2 -> NotebookView.Tool.ERASER; else -> NotebookView.Tool.PEN }; applyTools() },
                                // The pen first (its inks show), then the slot picked.
                                pickInk = { c -> if (!inking) tool = NotebookView.Tool.PEN; colorIdx = c; freeInk = null; ink() },
                                pickWidth = { w -> if (!inking) tool = NotebookView.Tool.PEN; widthIdx = w; freeWidth = null; ink() },
                                setFit = { f -> setSlideFit(f) },
                                setHide = { h -> setSlideHide(h) },
                                laserHold = { view.invalidate() },
                                stop = { stopSlides(true) }))
                        return@Box
                    }
                    SlideBar(Slides.counter(list, s.sheet), i > 0, i in 0 until list.size - 1, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 14.dp), { turnSlide(it) }, { startSlides(true) }, { stopSlides(false) })
                }
                if (headUp) PaneHead(Modifier.align(Alignment.TopCenter).padding(top = barDp + 8.dp))
                val sideTop = maxOf(barDp + 8.dp, 16.dp) + (if (headUp) 48.dp else 0.dp)
                if (sidebar && graph == null) Sidebar(Modifier.align(Alignment.CenterStart).padding(start = 10.dp, top = if (split || barDp > 0.dp) sideTop else 76.dp, bottom = 16.dp))
                if (graph == null) selection?.let { SelectionBar(Modifier.align(Alignment.BottomCenter).padding(bottom = 22.dp)) }
                graph?.let { g ->
                    g.keys.watchHardware()
                    val keysUp = g.keys.shown
                    // A keyboard is plugged in: the small "Tastatur am Bildschirm" button sits bottom right (the hint keeps above it).
                    val pill = g.keys.active != null && !keysUp
                    val below = if (keysUp) GRAPH_KEYS_H + 10.dp else 16.dp
                    val toBig = { bigGraph(!graphBig) }
                    if (graphBig) {
                        // Groß: like GeoGebra — the panel, the bar and the graph beside each other,
                        // nothing floating; the graph fills all the room that is left.
                        // The bar across the whole top, so a narrow pane (split screen) still has room for it.
                        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().background(Ui.Black)) {
                            // In a narrow pane the panel takes at most half the width.
                            val panelMax = maxWidth * 0.5f
                            Column(Modifier.fillMaxSize()) {
                                GraphToolbar(g, graphTick, graphPanel, true, { graphPanel = !graphPanel }, toBig,
                                    { graphPanel = true; g.openSettings(null); g.tab = 1 }, { finishGraph(true) }, { finishGraph(false) }, Modifier.fillMaxWidth(), docked = true)
                                Row(Modifier.weight(1f).fillMaxWidth()) {
                                    if (graphPanel) GraphPanel(g, graphTick, Modifier.fillMaxHeight().widthIn(max = panelMax), docked = true)
                                    Box(Modifier.weight(1f).fillMaxHeight()) {
                                        GraphCanvas(g, graphTick + tick, { graphBox(g) })
                                        GraphHint(g, graphTick, { id -> graphPanel = true; g.openSettings(id) }, Modifier.align(Alignment.BottomCenter).padding(bottom = if (pill) 62.dp else 16.dp, start = 16.dp, end = 16.dp))
                                        if (!keysUp) GraphKeyboard(g.keys, Modifier.align(Alignment.BottomEnd))
                                    }
                                }
                                if (keysUp) GraphKeyboard(g.keys)
                            }
                        }
                        return@let
                    }
                    if (graphPanel) GraphPanel(g, graphTick, Modifier.align(Alignment.TopStart).statusBarsPadding().padding(top = 80.dp, start = 10.dp, bottom = below))
                    GraphHint(g, graphTick, { id -> graphPanel = true; g.openSettings(id) },
                        Modifier.align(Alignment.BottomCenter).padding(bottom = if (keysUp) GRAPH_KEYS_H + 12.dp else if (pill) 66.dp else 22.dp, start = if (graphPanel) (GRAPH_PANEL_W + 20).dp else 16.dp, end = 16.dp))
                    // Centred over the graph's side of the screen.
                    GraphToolbar(g, graphTick, graphPanel, graphBig, { graphPanel = !graphPanel }, toBig,
                        { graphPanel = true; g.openSettings(null); g.tab = 1 }, { finishGraph(true) }, { finishGraph(false) },
                        Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp, start = if (graphPanel) (GRAPH_PANEL_W + 20).dp else 0.dp))
                    GraphKeyboard(g.keys, Modifier.align(Alignment.BottomCenter))
                    // The graph where it is on the page, out from under the panel: when the editor opens and when
                    // the panel or Groß toggles — typing never moves it (the keyboard at most nudges it up).
                    androidx.compose.runtime.LaunchedEffect(g, graphBig, graphPanel) { kotlinx.coroutines.delay(60); fitGraph() }
                    androidx.compose.runtime.LaunchedEffect(g, keysUp) { if (keysUp) { kotlinx.coroutines.delay(60); keepGraphAboveKeys() } }
                }
                // Live web pages: each one's bar; the dialog that makes one or changes it.
                @Suppress("UNUSED_VARIABLE") val viewMoved = zoom + currentPage
                // Friends' notes on the pages, under everything else.
                if (slides == null && graph == null) ZettelLayer(zettel, view.board?.let { b -> model?.placed?.filter { it.sheetId == b.sheetId } } ?: model?.placed?.filter { !it.isBoard }.orEmpty()) { viewTick }
                if (slides == null && graph == null) WebPageBars(livePages, view.webPlaces(), view.board?.takeIf { it.spec.webUrl != null }?.sheetId, readOnly, webActions)
                webAsk?.let { a -> WebPageDialog(a, onDone = { url, format -> webAsk = null; webPageDone(a, url, format) }, onCancel = { webAsk = null }) }
                LatexDialog()
                if (pdfDialog) PdfPickDialog(pdfPages, pdfPlace, { pdfPlace = it },
                    onPick = { pdfDialog = false; pickFor = this@Pane; pickPdf.launch(arrayOf("application/pdf")) },
                    onTake = { uri -> pdfDialog = false; importPdfUri(uri) }, onClose = { pdfDialog = false })
                if (offerReader) OfferReaderDialog()
                // Live: this view's position every 2 s while the laptop is connected (it shows a frame).
                androidx.compose.runtime.LaunchedEffect(Unit) {
                    while (true) {
                        kotlinx.coroutines.delay(2000)
                        // Only while in front: stopped (Home, screen off) the laptop and guests kept seeing a frame.
                        if (SyncHub.sharing(nbId) && lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) view.pushPresence()
                    }
                }
                // The writing magnifier's strip is drawn by the page view; its buttons sit on its top edge.
                @Suppress("UNUSED_VARIABLE") val padMoved = padTick
                val strip = if (loupe) view.loupeStrip() else null
                val loupeTop = strip?.let { with(dens) { (view.height - it.top).toDp() } } ?: 0.dp
                // Never below 0 (a pane dragged very short: Compose throws on negative padding).
                if (strip != null) LoupeControls(Modifier.align(Alignment.BottomStart).padding(start = 30.dp, bottom = (loupeTop - 21.dp).coerceAtLeast(0.dp)))
                // The chips step above the strip while it lies at the bottom, and above the
                // selection's bar (in a narrow pane they lay over its buttons).
                val chipsLift = strip != null && strip.bottom > view.height - with(dens) { 90.dp.toPx() }
                val chipsBottom = when {
                    chipsLift -> (loupeTop + 14.dp).coerceAtLeast(0.dp)
                    selection != null -> 98.dp
                    else -> 18.dp
                }
                // While a graph is edited only its own controls show.
                // (Under the bar's editor they would show at its drawer's edge.)
                if (graph == null && !barEditing) Row(Modifier.align(Alignment.BottomEnd).padding(start = 18.dp, top = 18.dp, end = 18.dp, bottom = chipsBottom),
                    horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    // On a text page: typing or writing on it (was in the tool bar, where it moved the tools).
                    if (onTextPage && textEdit == null) ModeSwitch()
                    if (inBoard || currentIsBoard) BoardChip()
                    TimerChip()
                    // In a split they are in the divider's menu (they covered the pages).
                    if (!divided) {
                        if (slides == null && !side.shown && Friends.any && Friends.chipOn) FriendsChip { side.open(it) }
                        PaneChips()
                    }
                }
                if (dropHint) Box(Modifier.fillMaxSize().padding(24.dp).border(3.dp, Ui.Red, RoundedCornerShape(24.dp)), contentAlignment = Alignment.Center) {
                    Text(Voice.cased("Hier ablegen: Bild oder PDF"), color = Ui.OnAccent, fontSize = 16.sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold,
                        modifier = Modifier.clip(RoundedCornerShape(16.dp)).background(Ui.Red).padding(horizontal = 18.dp, vertical = 10.dp))
                }
                undoLabel?.let { label ->
                    Row(
                        Modifier.align(Alignment.BottomCenter).padding(bottom = 132.dp).bar(16f).padding(start = 18.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, color = Ui.Chalk, fontSize = 14.sp, fontFamily = Type.of(Ui.look.fontBody))
                        Spacer(Modifier.width(14.dp))
                        Btn("Rückgängig", BtnKind.PRIMARY) {
                            undoLabel = null
                            model?.undoDelete { ok -> if (!ok) flash("Nichts zum Rückgängigmachen") else undoSheet?.let { view.showPage(it) } }
                        }
                    }
                }
                if (snipBar) Row(
                    Modifier.align(Alignment.BottomCenter).padding(bottom = 132.dp).bar(16f).padding(start = 18.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Ausschnitt in der Zwischenablage", color = Ui.Chalk, fontSize = 14.sp, fontFamily = Type.of(Ui.look.fontBody))
                    Spacer(Modifier.width(14.dp))
                    Btn("Als Bild speichern", BtnKind.PRIMARY) {
                        snipBar = false
                        val blob = N0te.clip?.image?.blob
                        if (blob == null) flash("Kein Ausschnitt da") else savePicture({ java.io.File(N0te.library.blobPath(blob)).readBytes() }, "image/jpeg")
                    }
                }
                status?.let {
                    // A tap (finger or pen) closes it and never writes on the page under it.
                    Text(it, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont,
                        modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 80.dp).clip(RoundedCornerShape(14.dp)).background(Ui.Bar)
                            .border(1.dp, Ui.Border, RoundedCornerShape(14.dp))
                            .pointerInput(it) { awaitEachGesture { awaitFirstDown(requireUnconsumed = false).consume(); do { val e = awaitPointerEvent(); e.changes.forEach { c -> c.consume() } } while (e.changes.any { c -> c.pressed }); status = null } }
                            .padding(horizontal = 14.dp, vertical = 8.dp))
                }
            }
            when (val m = menu) {
                "add" -> Dropdown("add") { AddMenu() }
                "export" -> Dropdown("export") { ShareMenu() }
                "pen" -> Dropdown("pen") { PenMenu() }
                "instrument" -> Dropdown("instrument") { InstrumentMenu() }
                "angle" -> Dropdown("angle") { AngleControls() }
                "selmore" -> Dropdown("selmore") { SelMoreMenu() }
                "selsend" -> Dropdown("selsend") { MenuSection("Senden an"); SendTargets() }
                "zoom" -> Dropdown("zoom") { ZoomMenu() }
                "present" -> Dropdown("present") { PresentMenu() }
                "page" -> Dropdown("page") { PageMenu() }
                "select" -> Dropdown("select") { SelectMenu() }
                "group" -> Dropdown("group") { GroupMenu() }
                "live" -> Dropdown("live") { LiveMenu() }
                "eraser" -> Dropdown("eraser") { EraserMenu() }
                "tape" -> Dropdown("tape") { TapeMenu() }
                "laser" -> Dropdown("laser") { LaserLookPicker(Modifier.padding(vertical = 4.dp), compact = true) { view.invalidate() } }
                "hold" -> HoldLayer()
                "guests" -> Dropdown("guests") { GuestsMenu() }
                "split" -> BesideDialog()
                null -> {}
                else -> when {
                    // 1.0 (pkg L): a Fach's buttons, a running timer.
                    m.startsWith("fach:") -> Dropdown("bar:" + m.removePrefix("fach:")) { FachMenu(m.removePrefix("fach:")) }
                    m == "timer" -> Dropdown("timer") { TimerMenu() }
                    m.startsWith("width:") -> m.removePrefix("width:").toIntOrNull()?.let { i -> Dropdown("width$i") { WidthMenu(i) } }
                    // 1.0: the colour menu is a small menu like all the others (264 dp).
                    m.startsWith("color:") -> m.removePrefix("color:").toIntOrNull()?.let { i -> Dropdown("color$i") { ColorMenu(i) } }
                }
            }
            barPull?.let { (key, w) ->
                Dropdown(key, bare = true, focusable = false) {
                    Row(Modifier.bar(16f).padding(horizontal = 18.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Box(Modifier.width(46.dp).height((w * 1.6f).coerceIn(1f, 24f).dp).clip(RoundedCornerShape(12.dp)).background(Ui.Chalk))
                        Text(uniffi.n0te_ffi.barsMm(w, false), color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.metaFont)
                    }
                }
            }
            renaming?.let { (node, old) -> RenameDialog(node, old) }
            headingFor?.let { (sheetId, ids) -> HeadingDialog(sheetId, ids) }
            toText?.let { ToTextDialog(it) }
            pagePicker?.let { pk ->
                androidx.compose.runtime.DisposableEffect(pk) { onDispose { dropPreviewPictures() } }
                SharePicker(pk, upload = uploading != null, friends = uploading != null && forFriends,
                    picture = { id, px, key -> sheetImage(id, false, px, key) },
                    onShare = { order, toLaptop -> exportPicked(order, toLaptop) }, onClose = { pickerClosed() })
            }
            // pkg2 Q: the notebook's sources.
            quellen?.let { list ->
                QuellenDialog(list, onOpen = { u -> quellen = null; view.openLink(u) }, onCopy = {
                    val m = model ?: return@QuellenDialog
                    N0te.background({ m.nb.sourcesText() }) { r ->
                        r.getOrNull()?.let { t ->
                            (getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(android.content.ClipData.newPlainText("Quellen", t))
                            flash("Quellen kopiert")
                        }
                    }
                }, onPage = {
                    quellen = null
                    if (readOnly) { flash("Nur lesen: hier kommt nichts dazu"); return@QuellenDialog }
                    model?.addSourcesPage { r -> r.onSuccess { id -> view.showPage(id); flash("Quellen als Seite eingefügt") }.onFailure { flash("Nicht eingefügt: ${it.message}") } }
                }, onClose = { quellen = null })
            }
            sizeWarning?.let { (o, apply) -> SizeWarning(o, apply) }
            boardPages?.let { (node, sheet) ->
                BoardPagesDialog({ w, h, done -> model?.boardPlan(sheet, w, h, done) }, { boardPages = null }) { w, h, bg, spacing -> boardPages = null; convertBoard(node, sheet, w, h, bg, spacing) }
            }
        }

        /** A card below [anchorKey]'s control; a tap outside closes it. */
        @Composable
        fun Dropdown(anchorKey: String, compact: Boolean = false, width: androidx.compose.ui.unit.Dp? = null, bare: Boolean = false, focusable: Boolean = true, content: @Composable () -> Unit) {
            val a = anchors[anchorKey] ?: return
            val density = androidx.compose.ui.platform.LocalDensity.current
            val gap = with(density) { 10.dp.roundToPx() }
            // From a bar at a side: beside the button, not under it.
            val side = toolbarRect?.takeIf { it.contains(a.center) }?.let { Bars.place(barDef, Settings.leftHanded) }?.takeIf { it == "left" || it == "right" }
            val provider = remember(a, side) {
                object : androidx.compose.ui.window.PopupPositionProvider {
                    override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
                        layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
                        if (side != null) return androidx.compose.ui.unit.IntOffset(if (side == "left") a.right.toInt() + gap else a.left.toInt() - gap - popupContentSize.width,
                            (a.top.toInt() - gap).coerceIn(gap, (windowSize.height - popupContentSize.height - gap).coerceAtLeast(gap)))
                        val x = (a.center.x - popupContentSize.width / 2f).toInt().coerceIn(gap, (windowSize.width - popupContentSize.width - gap).coerceAtLeast(gap))
                        val below = a.bottom + gap
                        val y = if (below + popupContentSize.height + gap > windowSize.height && a.top - gap - popupContentSize.height >= 0)
                            (a.top - gap - popupContentSize.height).toInt() // no room below (bottom chips): open upwards
                        else below.toInt().coerceAtMost((windowSize.height - popupContentSize.height - gap).coerceAtLeast(0))
                        return androidx.compose.ui.unit.IntOffset(x, y)
                    }
                }
            }
            androidx.compose.ui.window.Popup(popupPositionProvider = provider, onDismissRequest = { menu = null; pageFor = null },
                properties = androidx.compose.ui.window.PopupProperties(focusable = focusable)) {
                val st = Ui.theme.style
                val shape = RoundedCornerShape(minOf(st.panel, 22f).dp)
                // 0.53.0: one width for the small menus, never more than a little over half the
                // screen high (then they scroll), as the browser's since 0.51.1 (CompactMenu.kt).
                val maxH = (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp * CompactMenu.MAX_SHARE).dp
                // 1.0: the hold menu's card and bar are their own panels.
                if (bare) { N0teType { content() }; return@Popup }
                N0teType {
                    Column(
                        Modifier.then(if (width != null) Modifier.width(width) else if (compact) Modifier else Modifier.width(CompactMenu.WIDTH))
                            .then(if (st.lift) Modifier.shadow(12.dp, shape) else Modifier)
                            .clip(shape).background(Ui.Bar)
                            .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, if (st.fill == Fill.RULE) Ui.Chalk.copy(alpha = 0.4f) else Ui.Border, shape) else Modifier)
                            .heightIn(max = maxH).verticalScroll(androidx.compose.foundation.rememberScrollState())
                            .padding(vertical = 6.dp)
                    ) { content() }
                }
            }
        }

        /** A group label in a menu, in the design's voice (written in sentence case; mono designs shout). */
        @Composable
        fun Section(text: String) = Caption(text, Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 2.dp))

        /**
         * A menu entry, kept light: the icon and a short name on one line (what it does should be
         * clear from the name; [sub] is no longer shown), a state at the end if it has one.
         */
        @Composable
        fun Item(g: Glyph, title: String, @Suppress("UNUSED_PARAMETER") sub: String? = null, trailing: String? = null, onClick: () -> Unit) {
            Row(
                Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                GlyphIcon(g, Ui.Chalk.copy(alpha = 0.85f), 19.dp)
                Text(title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 14.dp))
                if (trailing != null) Text(trailing, color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 10.dp))
            }
        }

        @Composable
        fun MenuDivider() {
            Box(Modifier.padding(vertical = 6.dp, horizontal = 16.dp).fillMaxWidth().height(1.dp).background(Ui.Border))
        }

        /** A square-ish tile: icon over a short label (compact menus). */
        @Composable
        fun Tile(g: Glyph, label: String, modifier: Modifier, enabled: Boolean = true, onClick: () -> Unit) {
            val st = Ui.theme.style
            Column(
                modifier.clip(RoundedCornerShape(minOf(st.button, 12f).dp)).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
                    .clickable(enabled = enabled, onClick = onClick).padding(vertical = 10.dp, horizontal = 4.dp).alpha(if (enabled) 1f else 0.4f),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                GlyphIcon(g, Ui.Chalk, 22.dp)
                Text(label, color = Ui.Chalk, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }

        /** Tiles three to a row. */
        @Composable
        fun TileRows(tiles: List<Triple<Glyph, String, () -> Unit>>) {
            tiles.chunked(3).forEach { row ->
                Row(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { (g, l, f) -> Tile(g, l, Modifier.weight(1f), onClick = f) }
                    repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }

        /**
         * "+" (0.53.0): the most used as icons (a page below, a picture, a PDF, a graph); the other
         * pages and the paper for new pages in a smaller menu in its place ("Neue Seite"); then what
         * can go onto the page — only what can work now (something to paste, a link copied).
         */
        @Composable
        fun AddMenu() {
            var sub by remember { mutableStateOf(false) }
            if (sub) {
                MenuBack(Ui.word("new_page", "Neue Seite")) { sub = false }
                MenuRow(Glyph.DOWN, "Darunter") { addPage("below") }
                if (Settings.sidePages) {
                    MenuRow(Glyph.LEFT, "Links daneben") { addPage("left") }
                    MenuRow(Glyph.RIGHT, "Rechts daneben") { addPage("right") }
                }
                MenuRow(Glyph.TEXT, "Textseite") { addPage("text") }
                if (Settings.boards) MenuRow(Glyph.BOARD, "Board") { addPage("board") }
                if (Settings.groups) MenuRow(Glyph.GROUP, "Gruppe") { addPage("group") }
                MenuLine()
                MenuSection("Papier für neue Seiten")
                // Five 52 dp papers in the 264 dp menu.
                Row(Modifier.fillMaxWidth().padding(horizontal = 2.dp, vertical = 4.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
                    PAPERS.forEach { (b, label) -> PaperChoice(b, label, newPaper == b) { newPaper = b } }
                }
                return
            }
            MenuIconRow(buildList {
                add(MenuIcon(Glyph.PAGE_ADD, "Seite") { addPage("below") })
                add(MenuIcon(Glyph.PICTURE, "Bild") { menu = null; pickFor = this@Pane; pickImage.launch("image/*") })
                add(MenuIcon(Glyph.PDF, "PDF") { addPage("pdf") })
                if (!readOnly) add(MenuIcon(Glyph.PLOT, "Graph") {
                    menu = null
                    view.startPlotBox { id, p -> startGraph(id, p, true) }
                    flash("Koordinatensystem: ein Rechteck aufziehen (antippen: übliche Größe)")
                })
            })
            MenuLine()
            MenuSub(Glyph.PAGE, Ui.word("new_page", "Neue Seite"), note = "Darunter") { sub = true }
            val clipImage = N0te.clip?.image != null
            val sysImage = remember { clipHasImage() }
            val sysText = remember { clipHasText() }
            // A cut-out (being taken, or on n0te's clipboard).
            if (N0te.snipping) MenuRow(Glyph.CROP, "Ausschnitt") { menu = null; afterSnip = { view.paste() }; flash("Der Ausschnitt wird noch aufgenommen · er kommt gleich") }
            else if (clipImage) MenuRow(Glyph.CROP, "Ausschnitt") { menu = null; view.paste() }
            // What was copied in n0te, else a picture copied elsewhere.
            if (N0te.clip != null && !clipImage) MenuRow(Glyph.PASTE, "Einfügen") { menu = null; view.paste() }
            else if (sysImage) MenuRow(Glyph.PASTE, "Einfügen") { menu = null; pasteSystemImage() }
            // pkg2 Q: a web address copied: a link card.
            if (!sysImage && sysText && !readOnly) MenuRow(Glyph.LINK, "Link") { menu = null; pasteLink() }
            // A live web page as a page of the notebook (LivePages).
            if (!readOnly) MenuRow(Glyph.WEB_PAGE, "Webseite") { menu = null; webAsk = WebPageAsk("", uniffi.n0te_ffi.webDefaultFormat(), null) }
            // pkg2 V: a video page (an address or a file).
            if (!readOnly) MenuRow(Glyph.VIDEO, "Video") { menu = null; activate(this@Pane); ensurePlayer().asking = true }
            // A web page beside the notebook, at the search's page, the address bar ready.
            MenuRow(Glyph.GLOBE, "Browser") { startBrowser(this@Pane) }
        }

        @Composable
        fun PaperChoice(bg: FfiBackground, label: String, selected: Boolean, onClick: () -> Unit) {
            Column(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                androidx.compose.foundation.Canvas(
                    Modifier.size(width = 44.dp, height = 58.dp).clip(RoundedCornerShape(6.dp)).background(Ui.Paper)
                        .border(2.dp, if (selected) Ui.Red else Color.Transparent, RoundedCornerShape(6.dp))
                ) {
                    val line = Color(0xFFCBD2DD); val st = 6.dp.toPx()
                    when (bg) {
                        FfiBackground.LINES -> { var y = st * 1.5f; while (y < size.height) { drawLine(line, androidx.compose.ui.geometry.Offset(0f, y), androidx.compose.ui.geometry.Offset(size.width, y), 1f); y += st } }
                        FfiBackground.GRID -> {
                            var x = st; while (x < size.width) { drawLine(line, androidx.compose.ui.geometry.Offset(x, 0f), androidx.compose.ui.geometry.Offset(x, size.height), 1f); x += st }
                            var y = st; while (y < size.height) { drawLine(line, androidx.compose.ui.geometry.Offset(0f, y), androidx.compose.ui.geometry.Offset(size.width, y), 1f); y += st }
                        }
                        FfiBackground.DOTS -> { var x = st; while (x < size.width) { var y = st; while (y < size.height) { drawCircle(line, 1.2f, androidx.compose.ui.geometry.Offset(x, y)); y += st }; x += st } }
                        FfiBackground.CORNELL -> {
                            val red = Color(0x99D71921)
                            drawLine(red, androidx.compose.ui.geometry.Offset(size.width * 0.28f, size.height * 0.1f), androidx.compose.ui.geometry.Offset(size.width * 0.28f, size.height * 0.78f), 1.5f)
                            drawLine(red, androidx.compose.ui.geometry.Offset(0f, size.height * 0.78f), androidx.compose.ui.geometry.Offset(size.width, size.height * 0.78f), 1.5f)
                        }
                        FfiBackground.BLANK, FfiBackground.TEXT -> {}
                    }
                }
                Text(label, color = if (selected) Ui.Chalk else Ui.Muted, fontSize = 10.sp, modifier = Modifier.padding(top = 4.dp))
            }
        }

        /**
         * Teilen & Exportieren (0.53.0: a small menu at the share button, no more dialog): the PDF
         * of everything, of this page or of pages picked (with their preview) as icons, to the
         * laptop when one is online; guests, presenting; the notebook's file and the PDF's
         * options a step further in; the sources.
         */
        @Composable
        fun ShareMenu() {
            var sub by remember { mutableStateOf<String?>(null) }
            var sidesAtEnd by remember { mutableStateOf(Settings.exportSidesAtEnd) }
            // pkg2 V: videos in the PDF (only in a notebook that has videos).
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val nb = model?.nb ?: return@LaunchedEffect
                N0te.background({ nb.videos().isNotEmpty() to nb.videoAttachBytes(null).toLong() }) { r -> r.getOrNull()?.let { (has, bytes) -> hasVideos = has; attachBytes = bytes } }
            }
            val laptop = SyncHub.laptop?.takeIf { it.online } != null
            @Composable fun Picked(title: String, on: Boolean, enabled: Boolean = true, note: String? = null, pick: () -> Unit) =
                MenuRow(null, title, enabled, trailing = { Row(verticalAlignment = Alignment.CenterVertically) { if (note != null) MenuNote(note); if (on) Box(Modifier.padding(start = 8.dp)) { GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) } } }, onClick = pick)
            when (sub) {
                // 1.0 (pkg M): Gäste einladen in the menu's place; the links made so far.
                "invite" -> InviteMenuBody(guestHost, back = { sub = null }, links = rememberLinks(nbId, 0).size, toLinks = { sub = "links" })
                "links" -> LinksBody(guestHost) { sub = "invite" }
                "friends" -> FriendsShareBody(nbId, title, back = { sub = null }, close = { menu = null }) { sub = "invite" }
                "file" -> {
                    MenuBack(".n0te-Datei") { sub = null }
                    MenuRow(Glyph.SHARE, "Teilen …") { shareNotebookFile() }
                    MenuRow(Glyph.DOWN, "Speichern …") { exportNotebookFile() }
                    if (laptop) MenuRow(Glyph.LAPTOP, "An den Laptop schicken") { sendNotebookToLaptop() }
                }
                "pdf" -> {
                    MenuBack("PDF-Optionen") { sub = null }
                    MenuSection("Seitenblätter")
                    Picked("Direkt nach ihrer Seite", !sidesAtEnd) { sidesAtEnd = false; Settings.set("export_sides_at_end", false) }
                    Picked("Am Ende", sidesAtEnd) { sidesAtEnd = true; Settings.set("export_sides_at_end", true) }
                    if (hasVideos) {
                        MenuSection("Videos")
                        Picked("Standbild + Link", videoExport == 0) { videoExport = 0 }
                        // How much bigger the PDF gets (a big video, a big PDF).
                        val mb = if (attachBytes > 0) "${(attachBytes + 999_999) / 1_000_000} MB" else null
                        Picked("+ Video als Anhang", videoExport == 1, enabled = attachBytes > 0, note = mb) { videoExport = 1 }
                        Picked("+ In Acrobat abspielbar", videoExport == 2, enabled = attachBytes > 0) { videoExport = 2 }
                    }
                }
                else -> {
                    MenuIconRow(listOfNotNull(
                        MenuIcon(Glyph.PDF, "Ganzes PDF") { exportPdf(all = true) },
                        MenuIcon(Glyph.PAGE, "Diese Seite") { exportPdf(all = false) },
                        MenuIcon(Glyph.GRID, "Auswählen") { menu = null; openPicker() },
                        if (laptop) MenuIcon(Glyph.LAPTOP, "An Laptop") { exportPdf(all = true, toLaptop = true) } else null,
                    ))
                    MenuLine()
                    // Not in someone else's notebook: only its owner invites.
                    if (SyncHub.joinedRole(nbId) == null) {
                        val here = SyncHub.guests.count { it.notebook == nbId }
                        if (Friends.any) MenuSub(Glyph.PEOPLE, "Mit Freunden teilen") { sub = "friends" }
                        MenuSub(Glyph.SHARE, "Gäste einladen", if (here > 0) "$here da" else null) { sub = "invite" }
                    }
                    if (Friends.any) MenuRow(Glyph.SEND, Ui.word("friends", "Freunde"), trailing = if (Friends.unread > 0) ({ UnreadCount(Friends.unread) }) else null) { menu = null; side.toggle() }
                    MenuRow(Glyph.PLAY, "Präsentieren") { startSlides(true) }
                    MenuLine()
                    MenuSub(Glyph.BOOK, ".n0te-Datei") { sub = "file" }
                    val note = listOfNotNull(if (sidesAtEnd) "Am Ende" else null, if (hasVideos && videoExport == 1) "Anhang" else if (hasVideos && videoExport == 2) "Acrobat" else null)
                    MenuSub(Glyph.PDF, "PDF-Optionen", note.joinToString(" · ").ifEmpty { null }) { sub = "pdf" }
                    // pkg2 Q
                    MenuRow(Glyph.LINK, "Quellen") { menu = null; model?.sources { quellen = it } }
                }
            }
        }

        /**
         * The pen (1.0, pkg M: as wide as every other menu): the four pens as an icon row, each with
         * its line; the four lines (not for pencils); "Füller einstellen" a step in (pressure,
         * tempo, nib, pointed ends, with its sample).
         */
        @Composable
        fun PenMenu() {
            // Tools.pen / Tools.dash aren't state: picking a line bumps tick, which redraws this
            // (without it the line picked showed only when the menu was opened again).
            @Suppress("UNUSED_VARIABLE") val ticked = tick
            var sub by remember { mutableStateOf(false) }
            if (sub) return FountainOptions { sub = false }
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                PenType.entries.forEach { t ->
                    val on = Tools.pen == t && tool == NotebookView.Tool.PEN
                    val st = Ui.theme.style
                    val shape = RoundedCornerShape(minOf(st.button, 12f).dp)
                    Column(
                        Modifier.weight(1f).clip(shape)
                            .background(if (on) (if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated) else Color.Transparent)
                            .then(if (on) Modifier.border(1.5.dp, Ui.Red, shape) else Modifier)
                            .clickable(onClickLabel = t.label) { Tools.choosePen(t); tool = NotebookView.Tool.PEN; applyTools(); tick++; if (t != PenType.FOUNTAIN) menu = null }
                            .padding(vertical = 7.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        StrokePreview(t, Tools.inks[colorIdx], Tools.widths[widthIdx], Modifier.size(width = 50.dp, height = 22.dp).clip(RoundedCornerShape(6.dp)))
                        Text(if (t == PenType.BALLPOINT) "Kugelschr." else t.label, color = Ui.Chalk, fontSize = 10.sp, maxLines = 1, modifier = Modifier.padding(top = 4.dp))
                    }
                }
            }
            if (Tools.pen.kind == 0.toUByte()) {
                // The line itself in each segment, as in the selection's Linie menu.
                val outer = RoundedCornerShape(18.dp)
                Row(Modifier.padding(horizontal = 12.dp, vertical = 6.dp).fillMaxWidth().clip(outer).background(Ui.Black).border(1.dp, Ui.Border, outer).padding(3.dp),
                    horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    for (d in 0..3) {
                        val on = Tools.dash == d
                        Box(Modifier.weight(1f).height(30.dp).clip(RoundedCornerShape(15.dp)).background(if (on) Ui.Chalk else Color.Transparent)
                            .clickable(onClickLabel = LineStyle.NAMES[d]) { Tools.chooseDash(d); tool = NotebookView.Tool.PEN; applyTools(); tick++ },
                            contentAlignment = Alignment.Center) {
                            DashSample(d, Modifier.width(40.dp).height(12.dp), if (on) Ui.Black else Ui.Chalk)
                        }
                    }
                }
            }
            MenuLine()
            MenuSub(Glyph.PEN, "Füller einstellen") { sub = true }
        }

        /** "Füller einstellen": its sample, pressure, tempo, the nib, pointed ends (the pen menu's smaller menu). */
        @Composable
        fun FountainOptions(back: () -> Unit) {
            var ver by remember { mutableIntStateOf(0) }
            var sens by remember { mutableStateOf(Tools.fountainSensitivity) }
            var speed by remember { mutableStateOf(Tools.fountainSpeed) }
            var nib by remember { mutableStateOf(Tools.fountainNib) }
            var taper by remember { mutableStateOf(Tools.fountainTaper) }
            MenuBack("Füller", back)
            PenSample(PenType.FOUNTAIN, Tools.inks[colorIdx], Tools.widths[widthIdx], Modifier.padding(horizontal = 14.dp, vertical = 6.dp).fillMaxWidth().height(48.dp).clip(RoundedCornerShape(10.dp)), version = ver)
            MenuSlider("Druck", sens, 0.2f..0.95f, "${(sens * 100).toInt()} %") { sens = it; Tools.setFountain(sensitivity = it); ver++ }
            MenuSlider("Tempo", speed, 0f..1f, "${(speed * 100).toInt()} %") { speed = it; Tools.setFountain(speed = it); ver++ }
            val nibs = listOf("round" to "Rund", "oblique" to "Schräg", "flat" to "Breit")
            MenuSeg(nibs.map { it.second }, nibs.indexOfFirst { it.first == nib }.coerceAtLeast(0)) { k -> nib = nibs[k].first; Tools.setFountain(nib = nib); ver++ }
            MenuSwitch(null, "Spitze Enden", taper) { taper = it; Tools.setFountain(taper = it); ver++ }
        }

        @Composable
        fun StrokePreview(t: PenType, color: Int, width: Float, modifier: Modifier) = PenSample(t, color, width, modifier, t.inkAlpha())

        /** Width [i] (264 dp, 0.53.0): its line as the pen (or the marker) draws it, and the slider. */
        @Composable
        fun WidthMenu(i: Int) {
            var w by remember { mutableStateOf(Tools.widths[i]) }
            MenuSection("Strichstärke ${i + 1}" + if (Tools.markerShown) " · Marker" else "")
            val sampleAt = Modifier.padding(horizontal = 14.dp, vertical = 6.dp).fillMaxWidth().height(44.dp)
            // The marker's width as the marker draws it (wide, see-through).
            if (Tools.markerShown) PenSample(PenType.BALLPOINT, Tools.inks[colorIdx], w * 5f / PenType.BALLPOINT.widthMul, sampleAt, Ui.HIGHLIGHT_ALPHA)
            else StrokePreview(Tools.pen, Tools.inks[colorIdx], w, sampleAt)
            // Logarithmic (core pens::width_to_slider): the thin widths get as much room as the thick ones.
            val span = kotlin.math.ln(Tools.MAX_W / Tools.MIN_W)
            MenuSlider("", kotlin.math.ln(w / Tools.MIN_W) / span, 0f..1f, penMm(w)) { t ->
                val v = (Tools.MIN_W * kotlin.math.exp(t * span)).coerceIn(Tools.MIN_W, Tools.MAX_W); w = v; Tools.setWidth(i, v); widthIdx = i; applyTools(); tick++
            }
        }

        /**
         * Colour slot [i] of the palette shown (1.0, pkg M: tap and done, 264 dp). On top the palette:
         * its name between ‹ ›, its six slots (a tap edits that one; a swipe switches palettes), ⋯
         * its own menu (reset it, keep the colour as a favourite pen, the palettes by name; pen and
         * marker each have theirs). Then the presets and the colours used last (a tap applies and
         * closes); "Eigene Farbe" a step in (field, hue, hex, pipette: it applies at once, old and
         * new side by side with "Zurück"); "Füllen" (area or hatching, as a favourite). n0te
         * Laptop/Tablet has the same (tablet/toolbar.rs).
         */
        @Composable
        fun ColorMenu(i: Int) {
            @Suppress("UNUSED_VARIABLE") val t = tick
            var sub by remember(i) { mutableStateOf<String?>(null) }
            // The colour when "Eigene Farbe" was opened ("Zurück" goes back to it).
            var from by remember(i) { mutableStateOf<Int?>(null) }
            val now = Tools.inks[i]
            val whose = if (Tools.markerShown) "Marker" else "Stift"
            when (sub) {
                "own" -> {
                    val old = from ?: now
                    val key = Triple(i, Tools.palette, Tools.markerShown)
                    val hsv = remember(key, old) { FloatArray(3).also { android.graphics.Color.colorToHSV(now, it) } }
                    var h by remember(key, old) { mutableStateOf(hsv[0]) }
                    var sat by remember(key, old) { mutableStateOf(hsv[1]) }
                    var v by remember(key, old) { mutableStateOf(hsv[2]) }
                    val cur = android.graphics.Color.HSVToColor(floatArrayOf(h, sat, v))
                    val pure = Color(android.graphics.Color.HSVToColor(floatArrayOf(h, 1f, 1f)))
                    // Applies at once (the bar and the pen), kept when the finger lifts.
                    fun live() { Tools.inks[i] = android.graphics.Color.HSVToColor(floatArrayOf(h, sat, v)); colorIdx = i; applyTools() }
                    fun keep() { Tools.setInk(i, android.graphics.Color.HSVToColor(floatArrayOf(h, sat, v))); tick++ }
                    MenuBack("Eigene Farbe") { sub = null }
                    androidx.compose.foundation.Canvas(
                        Modifier.padding(horizontal = 14.dp, vertical = 6.dp).fillMaxWidth().height(132.dp).clip(RoundedCornerShape(12.dp))
                            .pointerInput(key) {
                                fun set(o: Offset) { sat = (o.x / size.width).coerceIn(0f, 1f); v = 1f - (o.y / size.height).coerceIn(0f, 1f); live() }
                                detectTapGestures { set(it); keep() }
                            }
                            .pointerInput(key) {
                                fun set(o: Offset) { sat = (o.x / size.width).coerceIn(0f, 1f); v = 1f - (o.y / size.height).coerceIn(0f, 1f); live() }
                                detectDragGestures(onDragStart = { set(it) }, onDragEnd = { keep() }, onDragCancel = { keep() }) { c, _ -> set(c.position) }
                            }
                    ) {
                        drawRect(Brush.horizontalGradient(listOf(Color.White, pure)))
                        drawRect(Brush.verticalGradient(listOf(Color.Transparent, Color.Black)))
                        val o = Offset(sat * size.width, (1f - v) * size.height)
                        drawCircle(Color.White, 9.dp.toPx(), o, style = androidx.compose.ui.graphics.drawscope.Stroke(2.5.dp.toPx()))
                    }
                    androidx.compose.foundation.Canvas(
                        Modifier.padding(horizontal = 14.dp, vertical = 4.dp).fillMaxWidth().height(20.dp).clip(RoundedCornerShape(10.dp))
                            .pointerInput(key) { detectTapGestures { h = (it.x / size.width).coerceIn(0f, 1f) * 360f; live(); keep() } }
                            .pointerInput(key) { detectDragGestures(onDragStart = { h = (it.x / size.width).coerceIn(0f, 1f) * 360f; live() }, onDragEnd = { keep() }, onDragCancel = { keep() }) { c, _ -> h = (c.position.x / size.width).coerceIn(0f, 1f) * 360f; live() } }
                    ) {
                        drawRect(Brush.horizontalGradient((0..6).map { Color(android.graphics.Color.HSVToColor(floatArrayOf(it * 60f, 1f, 1f))) }))
                        val x = (h / 360f) * size.width
                        drawCircle(Color(android.graphics.Color.HSVToColor(floatArrayOf(h, 1f, 1f))), size.height / 2 - 2.dp.toPx(), Offset(x.coerceIn(size.height / 2, size.width - size.height / 2), size.height / 2))
                        drawCircle(Color.White, size.height / 2 - 1.dp.toPx(), Offset(x.coerceIn(size.height / 2, size.width - size.height / 2), size.height / 2), style = androidx.compose.ui.graphics.drawscope.Stroke(2.5.dp.toPx()))
                    }
                    // Old | new, the hex, back to the old one, the pipette.
                    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW + 4.dp).padding(start = 14.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Row(Modifier.size(width = 48.dp, height = 26.dp).clip(RoundedCornerShape(13.dp)).border(1.dp, Ui.Border, RoundedCornerShape(13.dp))) {
                            Box(Modifier.weight(1f).fillMaxHeight().background(Color(old)))
                            Box(Modifier.weight(1f).fillMaxHeight().background(Color(cur)))
                        }
                        Text("#%06X".format(cur and 0xFFFFFF), color = Ui.Chalk, fontSize = 14.sp, fontFamily = Type.Mono, modifier = Modifier.padding(start = 10.dp).weight(1f))
                        if (cur != old) Text(Voice.cased("Zurück"), color = Ui.Chalk, fontSize = Voice.labelSize, fontFamily = Voice.labelFont, fontWeight = Voice.labelWeight,
                            modifier = Modifier.clip(RoundedCornerShape(10.dp)).clickable { Tools.setInk(i, old); applyTools(); tick++; sub = null; from = null }.padding(horizontal = 8.dp, vertical = 8.dp))
                        Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = "Farbe aufnehmen") {
                            menu = null
                            status = "Tippe auf die Farbe, die du aufnehmen willst"
                            view.eyedropper = { c -> status = null; pickColor(i, c) }
                        }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.PIPETTE, Ui.Chalk, 20.dp) }
                    }
                    return
                }
                "fill" -> {
                    MenuBack("Füllen") { sub = null }
                    MenuPick("Fläche", !Settings.fillHatch) { Settings.set("fill_hatch", false); tick++ }
                    MenuPick("Schraffur", Settings.fillHatch) { Settings.set("fill_hatch", true); tick++ }
                    MenuLine()
                    MenuRow(Glyph.FAVORITE, "Als Favorit merken") {
                        val f = Tools.Favourite("F", color = Tools.inks[i], mode = if (Settings.fillHatch) "hatch" else "tint")
                        if (Tools.addFavourite(f)) { favDir = 1; favPage = (Tools.favourites.size - 1) / Tools.FAVOURITES_PAGE; tick++; menu = null; flash("Füllen als Favorit gemerkt · halten entfernt") }
                        else flash("Schon gemerkt oder kein Platz mehr")
                    }
                    MenuNoteLine("Eine Farbe aus der Leiste in eine umrandete Fläche ziehen füllt sie.")
                    return
                }
                "palette" -> {
                    MenuBack("Palette · $whose") { sub = null }
                    MenuRow(Glyph.RELOAD, "Palette zurücksetzen") { Tools.resetPalette(); tick++; applyTools(); sub = null; flash("Palette „${Tools.names[Tools.palette]}“ wie neu") }
                    MenuRow(Glyph.FAVORITE, "Als Favoriten-Stift merken") {
                        val f = Tools.Favourite(Tools.markerShown, Tools.pen, Tools.inks[i], Tools.widths[widthIdx], Tools.dash)
                        if (Tools.addFavourite(f)) { favDir = 1; favPage = (Tools.favourites.size - 1) / Tools.FAVOURITES_PAGE; tick++; menu = null; flash("Als Favorit gemerkt · halten entfernt") }
                        else flash("Schon gemerkt oder kein Platz mehr")
                    }
                    MenuLine()
                    MenuSection(if (Tools.markerShown) "Paletten des Markers" else "Paletten des Stifts")
                    Tools.names.forEachIndexed { k, name -> MenuPick(name, k == Tools.palette) { switchPalette(k - Tools.palette) } }
                    return
                }
            }
            // The palette: its name between ‹ ›, its menu, its six slots (the one edited ringed).
            Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).padding(horizontal = 6.dp).paletteSwipe(), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Palette davor") { switchPalette(-1) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.BACK, Ui.Chalk, 16.dp) }
                Text(Tools.names[Tools.palette], color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.weight(1f))
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Palette danach") { switchPalette(1) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.FORWARD, Ui.Chalk, 16.dp) }
                Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClickLabel = "Palette") { sub = "palette" }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MORE, Ui.Chalk, 18.dp) }
            }
            Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().paletteSwipe(), horizontalArrangement = Arrangement.SpaceBetween) {
                Tools.inks.forEachIndexed { j, c ->
                    val on = j == i
                    Box(Modifier.size(36.dp).clip(CircleShape).border(2.dp, if (on) Ui.Chalk else Color.Transparent, CircleShape)
                        .clickable(onClickLabel = "Farbe ${j + 1}") { colorIdx = j; freeInk = null; applyTools(); menu = "color:$j" }, contentAlignment = Alignment.Center) {
                        Box(Modifier.size(if (on) 26.dp else 30.dp).clip(CircleShape).background(Color(c)).border(1.dp, Ui.Border.copy(alpha = 0.5f), CircleShape))
                    }
                }
            }
            MenuLine()
            // The presets, six to a row under the six slots; a tap: this slot gets it (and done).
            PRESETS.chunked(6).forEach { row ->
                Row(Modifier.padding(horizontal = 12.dp, vertical = 3.dp).fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    row.forEach { c -> Box(Modifier.size(36.dp), contentAlignment = Alignment.Center) { Swatch(c, now == c, 28.dp) { pickColor(i, c) } } }
                    repeat(6 - row.size) { Box(Modifier.size(36.dp)) }
                }
            }
            // The colours used last that the palette doesn't hold.
            val recent = Tools.recent.filter { c -> Tools.inks.none { it == c } }.take(6)
            if (recent.isNotEmpty()) {
                MenuSection("Zuletzt benutzt")
                Row(Modifier.padding(horizontal = 12.dp, vertical = 3.dp).fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    recent.forEach { c -> Box(Modifier.size(36.dp), contentAlignment = Alignment.Center) { Swatch(c, false, 28.dp) { pickColor(i, c) } } }
                    repeat(6 - recent.size) { Box(Modifier.size(36.dp)) }
                }
            }
            MenuLine()
            MenuSub(Glyph.DROP, "Eigene Farbe", "#%06X".format(now and 0xFFFFFF)) { from = now; sub = "own" }
            if (Settings.toolFill) MenuSub(Glyph.BUCKET, "Füllen", if (Settings.fillHatch) "Schraffur" else "Fläche") { sub = "fill" }
        }

        /**
         * Dragging a colour out of the bar (down onto a page) fills the closed area where it is let
         * go, see-through or hatched (the colour menu). Instead of a bucket tool in the bar.
         */
        @Composable
        fun Modifier.colorDrag(color: Int, upright: Boolean = false): Modifier {
            if (!Settings.toolFill || readOnly) return this
            val at = remember { arrayOfNulls<androidx.compose.ui.layout.LayoutCoordinates>(1) }
            return this.onGloballyPositioned { at[0] = it }.pointerInput(color, upright) {
                val start = { o: Offset -> at[0]?.takeIf { it.isAttached }?.let { colorDrop = ColorDrop(color, it.localToRoot(o)) }; Unit }
                val drag = { change: androidx.compose.ui.input.pointer.PointerInputChange, _: Float ->
                    change.consume()
                    at[0]?.takeIf { it.isAttached }?.let { c -> colorDrop = colorDrop?.copy(at = c.localToRoot(change.position)) }
                    Unit
                }
                // Out of the bar: down (or up), from a bar at a side sideways.
                if (upright) detectHorizontalDragGestures(start, { dropColor() }, { colorDrop = null }, drag)
                else detectVerticalDragGestures(start, { dropColor() }, { colorDrop = null }, drag)
            }
        }

        /** In a board: leave it; on a board page: open it (its own chip, so the tool bar keeps its tools in place). */
        @Composable
        fun BoardChip() {
            Row(
                Modifier.clip(RoundedCornerShape(12.dp)).background(if (inBoard) Ui.Chalk else Ui.Chip)
                    .toolTap { if (inBoard) view.exitBoard() else view.currentSheet()?.let { view.enterBoard(it) } }
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                GlyphIcon(if (inWebFull) Glyph.RESTORE else Glyph.BOARD, if (inBoard) Ui.Black else Ui.Chalk, 14.dp)
                Text(Voice.cased(if (inWebFull) "Vollbild verlassen" else if (inBoard) "Board verlassen" else "Board öffnen"), color = if (inBoard) Ui.Black else Ui.Chalk, fontSize = 11.sp,
                    fontFamily = Voice.metaFont, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 6.dp))
            }
        }

        /**
         * The instruments (0.53.0): the four as icons on top (the one on the page chosen; the one
         * in use again brings it back into view), its angle (not the compass's), "An Ansicht
         * anpassen", the opacity in a smaller menu. How to use one flashes the first time it is
         * picked (instrumentHint), not in the menu.
         */
        @Composable
        fun InstrumentMenu() {
            @Suppress("UNUSED_VARIABLE") val ticked = tick
            var sub by remember { mutableStateOf<String?>(null) }
            if (sub == "opacity") {
                MenuBack("Deckkraft") { sub = null }
                // How see-through the body is: more to see what is under it, less to see the instrument.
                var op by remember { mutableStateOf(Settings.instrumentOpacity) }
                MenuSlider("", op, 0.25f..0.95f, "${(op * 100).toInt()} %") { op = it; Settings.set("instrument_opacity", it); view.invalidate() }
            } else {
                MenuIconRow(INSTRUMENTS.mapIndexed { k, (g, label) -> MenuIcon(g, label, selected = rulerOn && instrument == k) { pickInstrument(k) } })
                val angled = rulerOn && instrument != 3
                if (angled) { MenuLine(); AngleControls() }
                MenuLine()
                // Its size: whole in the view again (far zoomed in it is larger than the screen).
                if (angled) MenuRow(Glyph.MAXIMIZE, "An Ansicht anpassen", trailing = { MenuNote("${(view.instrumentSize * 100).toInt()} %") }) { view.fitInstrument(); tick++ }
                MenuSub(Glyph.MARKER, "Deckkraft", note = "${(Settings.instrumentOpacity * 100).toInt()} %") { sub = "opacity" }
            }
        }

        /** How instrument [k] is used, flashed the first time it comes onto the page (once per instrument). */
        fun instrumentHint(k: Int) {
            val key = "hint_instrument_$k"
            if (Settings.has(key)) return
            Settings.set(key, true)
            flash(if (k == 3) "Zirkel: Stift aufsetzen setzt die Nadel, ziehen den Radius, dann rundherum zeichnen"
                else "Ein Finger schiebt, zwei drehen und ziehen groß oder klein; der Stift folgt jeder Kante")
        }

        /**
         * The instrument's angle (a tap on it, or its menu): − / the degrees, typed / +, and the
         * usual angles at one tap (180° for the protractor). It turns about its point (the
         * Geodreieck's 0) at once. One menu row and a segmented row, 264 dp wide.
         */
        @Composable
        fun AngleControls() {
            var deg by remember { mutableStateOf(view.instrumentDegrees) }
            var typed by remember { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(deg.toString())) }
            fun set(d: Float) { view.setInstrumentDegrees(d); deg = view.instrumentDegrees; typed = androidx.compose.ui.text.input.TextFieldValue(deg.toString()) }
            @Composable fun Round(label: String, click: () -> Unit) = Box(Modifier.size(34.dp).clip(CircleShape).background(Ui.Elevated).clickable(onClickLabel = label, onClick = click), contentAlignment = Alignment.Center) {
                Text(label, color = Ui.Chalk, fontSize = 18.sp)
            }
            Row(Modifier.fillMaxWidth().height(CompactMenu.ROW + 4.dp).padding(start = 14.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                GlyphIcon(Glyph.PROTRACTOR, Ui.Chalk, 18.dp)
                Text("Winkel", color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.padding(start = 6.dp).weight(1f))
                Round("−") { set(deg - 1f) }
                Row(Modifier.width(70.dp).clip(RoundedCornerShape(10.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(horizontal = 8.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    BasicTextField(typed, { t ->
                        typed = t.copy(text = t.text.take(7))
                        uniffi.n0te_ffi.instrumentParseDegrees(t.text)?.let { view.setInstrumentDegrees(it); deg = view.instrumentDegrees }
                    }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.metaFont, textAlign = androidx.compose.ui.text.style.TextAlign.End),
                        cursorBrush = SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Number, imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { menu = null }),
                        modifier = Modifier.weight(1f))
                    Text("°", color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.metaFont)
                }
                Round("+") { set(deg + 1f) }
            }
            val usual = if (instrument == 2) listOf(0, 30, 45, 60, 90, 180) else listOf(0, 30, 45, 60, 90)
            MenuSeg(usual.map { "$it°" }, usual.indexOf(deg)) { set(usual[it].toFloat()) }
        }

        /**
         * The selection's line (in "Mehr", 0.53.0): the four lines drawn, the selection's ticked;
         * only pen strokes and fills change (a pencil or a marker draws solid), and it says how many
         * did. The menu stays open and ticks the line picked at once.
         */
        @Composable
        fun LineChoices() {
            val info = remember(selection) { view.selectionLine() }
            var picked by remember(selection) { mutableStateOf<Int?>(null) }
            LineStyle.NAMES.forEachIndexed { d, label ->
                Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable {
                    val n = view.setSelectionDash(d)
                    picked = d
                    flash(when {
                        n == 0 -> "Schon ${LineStyle.DONE[d]}"
                        info.others > 0 -> "${if (n == 1) "1 Strich" else "$n Striche"} ${LineStyle.DONE[d]} · Bleistift und Marker bleiben durchgezogen"
                        else -> "${if (n == 1) "1 Strich" else "$n Striche"} ${LineStyle.DONE[d]}"
                    })
                }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    DashSample(d, Modifier.width(44.dp).height(14.dp))
                    Text(label, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.weight(1f).padding(start = 12.dp))
                    if ((picked ?: info.dash) == d) GlyphIcon(Glyph.CHECK, Ui.Red, 18.dp)
                }
            }
        }

        /** Arrowheads for the selected lines (in "Mehr"): each choice with a picture of it. */
        @Composable
        fun ArrowChoices() {
            listOf("Keine" to 0, "Am Ende" to 1, "Am Anfang" to 2, "An beiden Enden" to 3).forEach { (label, mode) ->
                Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable {
                    val n = view.setSelectionArrows(mode)
                    menu = null
                    flash(if (n == 0) "Keine Linie ausgewählt" else if (mode == 0) "Pfeilspitzen entfernt" else if (n == 1) "1 Pfeil" else "$n Pfeile")
                }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    val c = Ui.Chalk
                    androidx.compose.foundation.Canvas(Modifier.width(44.dp).height(16.dp)) {
                        val y = size.height / 2; val w = 2.dp.toPx(); val h = 5.dp.toPx()
                        drawLine(c, androidx.compose.ui.geometry.Offset(h, y), androidx.compose.ui.geometry.Offset(size.width - h, y), w, cap = androidx.compose.ui.graphics.StrokeCap.Round)
                        fun head(x: Float, dir: Float) {
                            drawLine(c, androidx.compose.ui.geometry.Offset(x, y), androidx.compose.ui.geometry.Offset(x - dir * h * 1.4f, y - h), w, cap = androidx.compose.ui.graphics.StrokeCap.Round)
                            drawLine(c, androidx.compose.ui.geometry.Offset(x, y), androidx.compose.ui.geometry.Offset(x - dir * h * 1.4f, y + h), w, cap = androidx.compose.ui.graphics.StrokeCap.Round)
                        }
                        if (mode == 1 || mode == 3) head(size.width - h, 1f)
                        if (mode == 2 || mode == 3) head(h, -1f)
                    }
                    Text(label, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.padding(start = 12.dp))
                }
            }
        }

        /** A line as it looks: solid, dashed, dotted or dash-dot. */
        @Composable
        fun DashSample(dash: Int, modifier: Modifier, c: Color = Ui.Chalk) {
            androidx.compose.foundation.Canvas(modifier) {
                val k = 2.dp.toPx()
                val effect = when (dash) {
                    1 -> androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(6 * k, 4 * k))
                    2 -> androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(0.01f, 3.5f * k))
                    3 -> androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(6 * k, 3 * k, 0.01f, 3 * k))
                    else -> null
                }
                drawLine(c, Offset(k, size.height / 2), Offset(size.width - k, size.height / 2), strokeWidth = 1.2f * k, cap = androidx.compose.ui.graphics.StrokeCap.Round, pathEffect = effect)
            }
        }

        /** The instrument [k] on the page (the one there already: back into view); the compass draws with the pen or marker. */
        fun pickInstrument(k: Int) {
            val again = instrument == k && rulerOn
            if (k == 3 && tool != NotebookView.Tool.PEN && tool != NotebookView.Tool.MARKER) tool = NotebookView.Tool.PEN
            instrument = k
            Settings.set("instrument", k.toFloat())
            rulerOn = true
            applyTools()
            if (again) view.bringInstrument()
            menu = null
            instrumentHint(k)
        }

        @Composable
        fun Swatch(c: Int, selected: Boolean, size: androidx.compose.ui.unit.Dp, onClick: () -> Unit) {
            Box(Modifier.size(size).clip(CircleShape).background(Color(c)).border(2.dp, if (selected) Ui.Chalk else Ui.Border.copy(alpha = 0.4f), CircleShape).clickable(onClick = onClick))
        }

        fun slideDir(dir: Int): androidx.compose.animation.ContentTransform {
            val spec = Move.spec<androidx.compose.ui.unit.IntOffset>(220)
            return (androidx.compose.animation.slideInHorizontally(spec) { w -> w * dir } + androidx.compose.animation.fadeIn(Move.spec(220))) togetherWith
                (androidx.compose.animation.slideOutHorizontally(spec) { w -> -w * dir } + androidx.compose.animation.fadeOut(Move.spec(160)))
        }

        /**
         * The eraser: tap selects it (tap again or hold: its menu); a swipe sideways switches between
         * whole strokes and area, the icon sliding over like the colour palettes.
         */
        fun Modifier.eraserSwipe(): Modifier = this
                    .pointerInput(Unit) {
                        var acc = 0f
                        val step = 28.dp.toPx()
                        detectHorizontalDragGestures(onDragStart = { acc = 0f }) { change, dx ->
                            acc += dx
                            if (kotlin.math.abs(acc) >= step) {
                                change.consume()
                                eraserDir = if (acc < 0) 1 else -1
                                eraserArea = !eraserArea
                                Settings.set("eraser_mode", if (eraserArea) "area" else "stroke")
                                tool = NotebookView.Tool.ERASER; applyTools()
                                status = if (eraserArea) "Radierer: nur Bereich" else "Radierer: ganze Striche"
                                N0te.main.removeCallbacks(clearStatus)
                                N0te.main.postDelayed(clearStatus, 1200)
                                acc = 0f
                            }
                        }
                    }

        @Composable
        fun EraserIcon(tint: Color, size: androidx.compose.ui.unit.Dp) {
                androidx.compose.animation.AnimatedContent(targetState = eraserArea, transitionSpec = { slideDir(eraserDir) }, label = "eraser") { a ->
                    Box(contentAlignment = Alignment.Center) {
                        GlyphIcon(Glyph.ERASER, tint, size)
                        // Area mode: a small dotted patch at the eraser's foot.
                        if (a) Box(Modifier.align(Alignment.BottomEnd).offset(x = 7.dp, y = 2.dp).size(9.dp).clip(CircleShape)
                            .border(1.5.dp, if (tint == Ui.Black) Ui.Black else Ui.Red, CircleShape))
                    }
                }
        }

        /**
         * The selection tool: free lasso, box, or screenshot of a part of the page. Tap selects it
         * (tap again or hold: the mode menu); a swipe sideways steps through the modes, the icon
         * sliding like the eraser's and the palettes.
         */
        fun Modifier.selectSwipe(): Modifier {
            val modes = SELECT_MODES
            val names = mapOf("free" to "Auswahl: Lasso", "rect" to "Auswahl: Rechteck", "snip" to "Ausschnitt: Bereich aufziehen, wird kopiert",
                "space" to "Platz einfügen: an einer Stelle nach unten oder zur Seite ziehen")
            fun set(m: String, dir: Int) {
                selectDir = dir; selectMode = m; Settings.set("select_mode", m)
                tool = NotebookView.Tool.LASSO; applyTools()
                status = names[m]; N0te.main.removeCallbacks(clearStatus); N0te.main.postDelayed(clearStatus, 1500)
            }
            return this
                    .pointerInput(Unit) {
                        var acc = 0f
                        val step = 28.dp.toPx()
                        detectHorizontalDragGestures(onDragStart = { acc = 0f }) { change, dx ->
                            acc += dx
                            if (kotlin.math.abs(acc) >= step) {
                                change.consume()
                                val d = if (acc < 0) 1 else -1
                                set(modes[(modes.indexOf(Settings.selectMode) + d + modes.size) % modes.size], d)
                                acc = 0f
                            }
                        }
                    }
        }

        @Composable
        fun SelectIcon(tint: Color, size: androidx.compose.ui.unit.Dp) {
                androidx.compose.animation.AnimatedContent(targetState = selectMode, transitionSpec = { slideDir(selectDir) }, label = "select") { m ->
                    when (m) {
                        "rect" -> GlyphIcon(Glyph.RECT_SELECT, tint, size)
                        "snip" -> GlyphIcon(Glyph.CROP, tint, size)
                        "space" -> GlyphIcon(Glyph.SPACE, tint, size)
                        else -> GlyphIcon(Glyph.LASSO, tint, size)
                    }
                }
        }

        /** How the selection tool selects (0.53.0): the three ways ticked; "Platz einfügen" below a line. */
        @Composable
        fun SelectMenu() {
            fun pick(m: String) {
                selectDir = if (SELECT_MODES.indexOf(m) >= SELECT_MODES.indexOf(selectMode)) 1 else -1
                selectMode = m; Settings.set("select_mode", m); tool = NotebookView.Tool.LASSO; applyTools(); menu = null; tick++
            }
            val ticked: @Composable () -> Unit = { GlyphIcon(Glyph.CHECK, Ui.Red, 18.dp) }
            @Composable fun Way(m: String, g: Glyph, title: String) = MenuRow(g, title, trailing = ticked.takeIf { Settings.selectMode == m }) { pick(m) }
            Way("free", Glyph.LASSO, "Lasso")
            Way("rect", Glyph.RECT_SELECT, "Rechteck")
            Way("snip", Glyph.CROP, "Ausschnitt")
            MenuLine()
            Way("space", Glyph.SPACE, "Platz einfügen")
        }

        fun switchPalette(d: Int) {
            paletteDir = if (d > 0) 1 else -1
            Tools.choosePalette(Tools.palette + d)
            applyTools()
            tick++
            status = "Palette: ${Tools.names[Tools.palette]}"
            N0te.main.removeCallbacks(clearStatus)
            N0te.main.postDelayed(clearStatus, 1200)
        }

        val clearStatus = Runnable { status = null }

        /**
         * A horizontal swipe switches the colour palette (taps still reach the swatches, a drag
         * down still fills). The swipe takes its moves (the bar doesn't scroll along, no swatch
         * takes it as a tap or a hold), one palette per [step] of it.
         */
        fun Modifier.paletteSwipe(upright: Boolean = false): Modifier = this.pointerInput(upright) {
            var acc = 0f
            val step = 40.dp.toPx()
            val drag = { change: androidx.compose.ui.input.pointer.PointerInputChange, dx: Float ->
                change.consume()
                acc += dx
                if (kotlin.math.abs(acc) >= step) {
                    switchPalette(if (acc < 0) 1 else -1)
                    acc = 0f
                }
            }
            if (upright) detectVerticalDragGestures(onDragStart = { acc = 0f }, onVerticalDrag = drag) else detectHorizontalDragGestures(onDragStart = { acc = 0f }, onHorizontalDrag = drag)
        }

        /** The pane's chips: guests, live, following, zoom, page (at its bottom, or in the divider's menu). */
        @Composable
        fun PaneChips() {
            GuestChip()
            LiveChip()
            // Led by the owner: can't be stopped here. Following: tap stops it (moving the
            // page by hand stops it too).
            Follow.chip(ledBy?.let { SyncHub.nameOf(it) }, following?.let { SyncHub.nameOf(it) })?.let { (label, stoppable) ->
                Text(Voice.cased(label), color = Ui.OnAccent, fontSize = 11.sp, fontFamily = Voice.metaFont, fontWeight = FontWeight.Bold,
                    modifier = Modifier.clip(RoundedCornerShape(12.dp)).background(Ui.Red).then(if (stoppable) Modifier.clickable { following = null; view.followDevice = null } else Modifier).padding(horizontal = 10.dp, vertical = 5.dp))
            }
            if (Settings.showZoom) ZoomChip()
            PageChip(Modifier)
        }

        /** "125 %" — tap: lock on/off (the mode used last), hold: zoom menu with both lock modes. */
        @Composable
        fun ZoomChip() {
            Row(
                Modifier.anchor("zoom").clip(RoundedCornerShape(12.dp)).background(if (zoomLocked) Ui.Chalk else Ui.Chip)
                    .toolTap(onLongClick = { menu = "zoom" }) { toggleZoomLock() }
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (!inBoard) GlyphIcon(if (zoomLocked) Glyph.LOCK else Glyph.UNLOCK, if (zoomLocked) Ui.Black else Ui.Muted, 14.dp)
                Text("$zoom %", color = if (zoomLocked) Ui.Black else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 4.dp))
                if (lock == NotebookView.Lock.PAGE) Text(Voice.cased("Seite"), color = Ui.Black, fontSize = 11.sp, fontFamily = Voice.metaFont, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 6.dp))
            }
        }

        fun toggleZoomLock() {
            if (inBoard) { menu = "zoom"; return }
            applyLock(if (zoomLocked) NotebookView.Lock.NONE else if (Settings.lockMode == "page") NotebookView.Lock.PAGE else NotebookView.Lock.ZOOM)
        }

        fun applyLock(l: NotebookView.Lock) {
            lock = l
            view.lock = l
            if (l != NotebookView.Lock.NONE) Settings.set("lock_mode", if (l == NotebookView.Lock.PAGE) "page" else "zoom")
            flash(when (l) {
                NotebookView.Lock.ZOOM -> "Zoom gesperrt — hoch/runter scrollen, seitlich ziehen wechselt das Blatt"
                NotebookView.Lock.PAGE -> "Auf der Seite — zoomen geht, seitlich ziehen wechselt das Blatt"
                NotebookView.Lock.NONE -> "Frei"
            })
        }

        /**
         * The zoom (0.53.0): − / + through the presets (a tap on the value: 100 %), how it is
         * locked (not in a board, which has no lock), the page whole or as wide as the screen.
         * Slides moved to their own button (PresentMenu); "Zoom beim Öffnen" is in Einstellungen.
         */
        @Composable
        fun ZoomMenu() {
            // − and + step from where the last one went (the zoom shown is still on its way there).
            var target by remember { mutableIntStateOf(zoom) }
            fun go(z: Int) { target = z; view.zoomTo(z) }
            MenuStepper(Glyph.LOUPE, "Zoom", "$zoom %", { go(uniffi.n0te_ffi.zoomStep(target.toFloat(), false).toInt()) },
                { go(uniffi.n0te_ffi.zoomStep(target.toFloat(), true).toInt()) }) { go(100) }
            if (inBoard) return
            MenuSeg(ZOOM_LOCKS.map { it.second }, ZOOM_LOCKS.indexOfFirst { it.first == lock }.coerceAtLeast(0)) { i -> applyLock(ZOOM_LOCKS[i].first) }
            MenuLine()
            MenuRow(Glyph.PAGE, "Ganze Seite") { menu = null; view.currentSheet()?.let { view.fitSheet(it, whole = true) } }
            MenuRow(Glyph.RIGHT, "Seitenbreite") { menu = null; view.currentSheet()?.let { view.fitSheet(it, whole = false) } }
        }

        /**
         * Präsentieren (0.53.0, its own button): presenting, slide mode on or off, then how a
         * slide fills the screen and how one gives way to the next (each a smaller menu in its
         * place), side pages as slides, the controls fading.
         */
        @Composable
        fun PresentMenu() {
            // Its switches are settings (not state): read the counter they bump, so a tap redraws.
            @Suppress("UNUSED_VARIABLE") val ticked = tick
            var sub by remember { mutableStateOf<String?>(null) }
            val check: @Composable () -> Unit = { GlyphIcon(Glyph.CHECK, Ui.Red, 18.dp) }
            fun named(list: List<Pair<String, String>>, key: String) = list.firstOrNull { it.first == key }?.second ?: list.first().second
            when (sub) {
                "fit" -> {
                    MenuBack("Folie anpassen") { sub = null }
                    for ((key, name) in Slides.fits) MenuRow(fitGlyph(key), name, trailing = if (key == Slides.fit) check else null) { setSlideFit(key) }
                }
                "transition" -> {
                    MenuBack("Übergang") { sub = null }
                    for ((key, name) in Slides.transitions) MenuRow(null, name, trailing = if (key == Slides.transition) check else null) { Settings.set("slides_transition", key); tick++ }
                    if (Slides.transition != "none") {
                        MenuSection("Tempo")
                        MenuSeg(Slides.speeds.map { it.second }, Slides.speeds.indexOfFirst { it.first == Slides.transitionMs }) { Settings.set("slides_ms", Slides.speeds[it].first.toString()); tick++ }
                    }
                    MenuSection("Richtung")
                    MenuSeg(listOf("Waagrecht", "Senkrecht"), if (Slides.vertical) 1 else 0) { Settings.set("slides_vertical", if (it == 1) "1" else "0"); tick++ }
                }
                else -> {
                    MenuRow(Glyph.PLAY, "Präsentieren") { startSlides(true) }
                    if (slides != null) MenuRow(Glyph.CLOSE, "Folienmodus beenden") { menu = null; stopSlides(false) }
                    else MenuRow(Glyph.PAGE, "Folienmodus") { startSlides(false) }
                    MenuLine()
                    MenuSub(Glyph.MAXIMIZE, "Folie anpassen", note = named(Slides.fits, Slides.fit)) { sub = "fit" }
                    MenuSub(Glyph.SWAP, "Übergang", note = named(Slides.transitions, Slides.transition)) { sub = "transition" }
                    MenuSwitch(Glyph.RIGHT, "Mit Seitenblättern", Slides.sides) { on ->
                        Settings.set("slides_sides", on); tick++
                        slides?.let { s -> model?.let { m -> if (s.sheet !in Slides.list(m.placed, on)) m.placed.firstOrNull { it.sheetId == s.sheet }?.let { p -> m.placed.firstOrNull { it.node == p.mainNode }?.let { showSlide(it.sheetId) } } } }
                    }
                    MenuSwitch(Glyph.HAND, "Knöpfe ausblenden", Slides.hide) { setSlideHide(it) }
                }
            }
        }

        /** The preview's own pictures go when it closes (the outline keeps its own). */
        fun dropPreviewPictures() {
            thumbs.keys.removeAll { it.startsWith("map:") || it.startsWith("pdf:") }
        }

        @Composable
        fun CheckBox(on: Boolean) {
            Box(Modifier.size(20.dp).clip(RoundedCornerShape(6.dp)).background(if (on) Ui.Red else Color.Transparent).border(1.5.dp, if (on) Ui.Red else Ui.Muted, RoundedCornerShape(6.dp)),
                contentAlignment = Alignment.Center) { if (on) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 14.dp) }
        }

        fun pickColor(i: Int, c: Int) {
            Tools.setInk(i, c)
            colorIdx = i
            if (tool == NotebookView.Tool.ERASER || tool == NotebookView.Tool.LASSO) tool = NotebookView.Tool.PEN
            applyTools()
            tick++
            menu = null
        }

        /**
         * The bar as the user built it (1.0, core bars.rs): by hand or by a rule one of several;
         * docked at an edge, floating (smaller, it gives way to the pen) or folded into one round
         * button. In a row where everything fits (measured, not guessed), else in two, rows too
         * long slide sideways or flow on. [compact] (a web page beside): two rows at once. An empty
         * spot of it held opens the editor.
         */
        @Composable
        fun Toolbar(compact: Boolean = false) {
            val json = Settings.barsJson
            val typing = textEdit != null
            val presents = slides != null
            val folder = remember(title, nbId) { runCatching { model?.nb?.folder() }.getOrNull() ?: "" }
            val divides = divided
            val pick = remember(json, folder, presents, divides, typing) { uniffi.n0te_ffi.barsPick(json, folder, presents, divides, typing) }
            val d = Settings.bars.bars.firstOrNull { it.id == pick.bar } ?: return
            androidx.compose.runtime.SideEffect { shownBar = d.id }
            val place = Bars.place(d, Settings.leftHanded)
            val upright = place == "left" || place == "right"
            val folded = barFold ?: d.folded
            // Over the pages: nothing makes room for it.
            val over = place == "float" || folded || d.folded || slides?.present == true
            val away = d.hideWriting && barAway
            val k = if (place == "float" || pick.small) SMALL_BAR else 1f
            val dens = androidx.compose.ui.platform.LocalDensity.current
            val dodge by androidx.compose.animation.core.animateFloatAsState(if (place == "float") barDodge else 0f, label = "dodge")
            if (away || barEditing) androidx.compose.runtime.SideEffect { toolbarRect = null }
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().statusBarsPadding().padding(8.dp)) {
                val room = (if (upright) maxHeight else maxWidth) / k
                val at = when (place) {
                    "bottom" -> Modifier.align(Alignment.BottomCenter)
                    "left" -> Modifier.align(Alignment.CenterStart)
                    "right" -> Modifier.align(Alignment.CenterEnd)
                    "float" -> Modifier.floatAt(d.atX, d.atY) { dodge }
                    else -> Modifier.align(Alignment.TopCenter)
                }
                androidx.compose.animation.AnimatedVisibility(!away && !barEditing, at.onGloballyPositioned { c ->
                    val b = c.boundsInRoot()
                    if (b.width > 0f && !away && !barEditing) {
                        toolbarRect = b
                        val root = window.decorView
                        toolbarBottom = if (place == "top" && !over) b.bottom else 0f
                        barRoom = if (over) Triple(0f, 0f, 0f) else Triple(if (place == "left") b.right else 0f, if (place == "right") root.width - b.left else 0f, if (place == "bottom") root.height - b.top else 0f)
                    }
                }, enter = androidx.compose.animation.fadeIn(Move.spec(180)), exit = androidx.compose.animation.fadeOut(Move.spec(120))) {
                    androidx.compose.runtime.CompositionLocalProvider(androidx.compose.ui.platform.LocalDensity provides androidx.compose.ui.unit.Density(dens.density * k, dens.fontScale)) {
                        if (folded) Box(barSkin().frame(Modifier, true).size(48.dp).toolTap(onLongClick = { barEditing = true }) { barFold = if (d.folded) false else null }, contentAlignment = Alignment.Center) {
                            GlyphIcon(Glyph.TOOLBAR, barSkin().bare, 22.dp)
                        } else Box(Modifier.animateContentSize(Move.spec(300)), contentAlignment = Alignment.Center) { BarRows(d, json, place, room, compact, typing && pick.textTools, over) }
                    }
                }
            }
        }

        /** The bar's rows: one where it fits, else two (as set). */
        @Composable
        fun BarRows(d: uniffi.n0te_ffi.FfiBarDef, json: String, place: String, room: androidx.compose.ui.unit.Dp, compact: Boolean, texting: Boolean, over: Boolean) {
            val upright = place == "left" || place == "right"
            val left = Settings.leftHanded && !upright
            // A guest who may only read: no tools, a clear note instead.
            val has = if (readOnly) Bars.nav else if (upright) Bars.has - "title" else Bars.has
            fun rows(two: Boolean) = uniffi.n0te_ffi.barsRows(json, d.id, has, two, texting && !readOnly).map { if (left) it.reversed() else it }
            val one = remember(json, d.id, has, texting, left) { rows(false) }
            val two = remember(json, d.id, has, texting, left) { rows(true) }
            val lk = BarLook(d, place, over)
            // The downloads' ring stands at ⚙; without it at the bar's end.
            val ring = d.buttons.none { it.kind == "settings" }
            @Composable fun Frames(list: List<List<String>>, max: androidx.compose.ui.unit.Dp?) {
                val body: @Composable () -> Unit = {
                    list.forEachIndexed { i, r ->
                        BarFrame(lk, max, slides = max != null && !Bars.flows(d), flows = max != null && Bars.flows(d)) {
                            r.forEach { id -> androidx.compose.runtime.key(id) { BarItem(id, lk) } }
                            if (readOnly) { Divider(); ReadOnlyNote() }
                            if (ring && i == list.size - 1) Downloads()
                        }
                    }
                }
                if (upright) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) { body() }
                else Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) { body() }
            }
            when {
                readOnly || two.size < 2 || d.rows == "one" -> Frames(one, room)
                d.rows == "two" -> Frames(two, room)
                else -> OneOrTwoRows(if (compact && !upright) 0.dp else room, upright, { Frames(one, null) }, { Frames(two, room) })
            }
        }

        /** How a bar's buttons are drawn; [fach]: they stand in that Fach's menu (its button's anchor). */
        inner class BarLook(val def: uniffi.n0te_ffi.FfiBarDef, val place: String, val over: Boolean, val fach: String? = null) {
            val upright get() = place == "left" || place == "right"
        }

        /** [one] when its natural length fits [room], else [two] (both measured each layout pass). */
        @Composable
        fun OneOrTwoRows(room: androidx.compose.ui.unit.Dp, upright: Boolean, one: @Composable () -> Unit, two: @Composable () -> Unit) {
            androidx.compose.ui.layout.SubcomposeLayout { c ->
                val limit = room.roundToPx()
                val probe = subcompose("one", one).map { it.measure(androidx.compose.ui.unit.Constraints()) }
                val fits = probe.isNotEmpty() && probe.maxOf { if (upright) it.height else it.width } <= limit
                val shown = if (fits) probe else subcompose("two", two).map { it.measure(c.copy(minWidth = 0, minHeight = 0)) }
                val w = shown.maxOfOrNull { it.width } ?: 0
                val h = shown.maxOfOrNull { it.height } ?: 0
                layout(w, h) { shown.forEach { it.placeRelative((w - it.width) / 2, (h - it.height) / 2) } }
            }
        }

        /** One row of the bar in its frame (BarSkin.kt), at most [max] long: it slides, or its buttons flow on. */
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        @Composable
        fun BarFrame(lk: BarLook, max: androidx.compose.ui.unit.Dp?, slides: Boolean, flows: Boolean, content: @Composable () -> Unit) {
            val sk = barSkin()
            // (The buttons take their own presses: only an empty spot is held here.)
            val hold = Modifier.pointerInput(Unit) { detectTapGestures(onLongPress = { barEditing = true }) }
            val long = if (max == null) Modifier else if (lk.upright) Modifier.heightIn(max = max) else Modifier.widthIn(max = max)
            val m = sk.frame(long, lk.over, lk.upright)
            when {
                lk.upright -> Column((if (slides || flows) m.verticalScroll(androidx.compose.foundation.rememberScrollState()) else m).then(hold).padding(horizontal = sk.padAcross, vertical = sk.padAlong),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(sk.gap)) { content() }
                flows -> androidx.compose.foundation.layout.FlowRow(m.then(hold).padding(horizontal = sk.padAlong, vertical = sk.padAcross),
                    horizontalArrangement = Arrangement.spacedBy(sk.gap, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(4.dp)) { content() }
                // (Mirrored it begins at the right: "Zurück" is in sight first.)
                else -> Row((if (slides) m.horizontalScroll(androidx.compose.runtime.key(Settings.leftHanded) { androidx.compose.foundation.rememberScrollState(if (Settings.leftHanded) Int.MAX_VALUE else 0) }) else m).then(hold).padding(horizontal = sk.padAlong, vertical = sk.padAcross),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(sk.gap)) { content() }
            }
        }

        /** Small things one after the other, along the bar. */
        @Composable
        fun BarLine(upright: Boolean, gap: androidx.compose.ui.unit.Dp, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
            if (upright) Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(gap)) { content() }
            else Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap)) { content() }
        }

        /** 0.52.0: the video downloads' ring (in the browser's bar while that shows; once, in the first notebook's bar). */
        @Composable
        fun Downloads() { if (web == null && panes.firstOrNull() === this@Pane) DownloadRing(canAttach = !readOnly) { j, what -> downloadAction(j, what) } }

        /** One item of the bar by its id, or the text tools. */
        @Composable
        fun BarItem(id: String, lk: BarLook) {
            @Suppress("UNUSED_VARIABLE") val t = tick
            // While a text box is typed in: its formatting where the pens are.
            if (id == "text_tools") return barSkin().Tray { BarLine(lk.upright, barSkin().gap) { TextTools() } }
            val b = lk.def.buttons.firstOrNull { it.id == id } ?: return
            when (b.kind) {
                "divider" -> barSkin().Divider(lk.upright)
                "space" -> Spacer(Modifier.size(barSkin().tool * 0.7f))
                // Always as wide: a long or short title never moves the tools.
                "title" -> barSkin().Tray {
                    Text(title, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.width(132.dp).padding(horizontal = 6.dp))
                }
                "colors" -> barSkin().Tray { Colors(lk.def, lk.upright) }
                "widths" -> barSkin().Tray { BarLine(lk.upright, barSkin().gap) { Widths(lk.def) } }
                "favourites" -> barSkin().Tray { BarLine(lk.upright, barSkin().gap) { Favourites(lk.upright) } }
                "settings" -> { Downloads(); BarButton(b, lk) }
                else -> BarButton(b, lk)
            }
        }

        /** A button's round face with its touches (core bars: tapped, again, twice, held, pulled). */
        @Composable
        fun BarButton(b: uniffi.n0te_ffi.FfiButton, lk: BarLook) {
            val sk = barSkin()
            val s = sk.tool * Bars.scale(b.size)
            val on = barOn(b)
            val enabled = barEnabled(b)
            // A pen of its own keeps its colour in sight: ringed, not filled.
            val ring = b.pen != null
            val fach = b.kind == "fach"
            val shape = sk.faceShape(s, fach)
            val key = lk.fach ?: "bar:${b.id}"
            val tint = sk.tint(on && !ring, enabled)
            val icon = s * 22f / 38f
            val base = if (b.kind == "eraser" || b.kind == "select") s * 44f / 38f else s
            // A newspaper says it in words, a pencil case stands its pens up, blots lie behind.
            val word = sk.word(b.kind, b.name, lk.upright).takeIf { b.pen == null }
            val wide = if (word != null) maxOf(base, (word.length * 7.6f + 16f).dp * Bars.scale(b.size)) else base
            val ink = if (sk.pencils) pencilInk(b) else null
            val index = lk.def.buttons.indexOfFirst { it.id == b.id }.coerceAtLeast(0)
            val turn = when (lk.place) { "bottom" -> 180f; "left" -> -90f; "right" -> 90f; else -> 0f }
            // (A Fach is filled: it keeps clear of its neighbours, open or not.)
            val air = if (fach) (if (lk.upright) Modifier.padding(vertical = 4.dp) else Modifier.padding(horizontal = 4.dp)) else Modifier
            Column(air, horizontalAlignment = Alignment.CenterHorizontally) {
                Box(
                    // (Its kind too: a menu opened another way hangs from it.)
                    Modifier.then(if (lk.fach == null) Modifier.anchor(key).anchor(if (b.kind == "share") "export" else b.kind) else Modifier).size(width = wide, height = s).clip(shape)
                        .background(when { ring && on -> sk.bare.copy(alpha = 0.18f); fach && !on -> if (sk.pencils) Ui.Surface.copy(alpha = 0.14f) else Ui.Elevated; else -> sk.face(on) })
                        .then(if (ring && on) Modifier.border(1.dp, sk.bare, shape) else Modifier)
                        .then(when (b.kind) { "eraser" -> Modifier.eraserSwipe(); "select" -> Modifier.selectSwipe(); else -> Modifier })
                        .barPull(b, lk, key)
                        .toolTap(enabled = enabled, onLongClick = { barTouch(b, "hold", key) }) { barTouch(b, "tap", key) },
                    contentAlignment = Alignment.Center,
                ) {
                    // (A pen of its own keeps off the paint: its colour has to show.)
                    val mark: @Composable () -> Unit = {
                        when {
                            word != null -> Text(word, color = tint, fontSize = 14.sp * Bars.scale(b.size), fontFamily = Voice.labelFont, maxLines = 1, softWrap = false)
                            b.kind == "eraser" -> EraserIcon(tint, icon)
                            b.kind == "select" -> SelectIcon(tint, icon)
                            b.kind == "instrument" -> GlyphIcon(INSTRUMENTS.getOrNull(instrument)?.first ?: Glyph.RULER, tint, icon)
                            else -> BarIcon(b, tint, icon)
                        }
                    }
                    if (ring && sk.form == "blots") mark() else sk.Art(b.id, index, ink, on, wide, s, turn, mark)
                }
                if (b.label || sk.names) Text(b.name, color = sk.muted, fontSize = 10.sp, lineHeight = 12.sp, maxLines = 1, softWrap = false)
            }
        }

        /** The ink of the pencil that stands for [b] in a pencil case (null: not a pen). */
        fun pencilInk(b: uniffi.n0te_ffi.FfiButton): Color? {
            val ink = b.pen?.color?.toInt() ?: if (b.kind == "pen" || b.kind == "marker") freeInk ?: Tools.inks[colorIdx] else return null
            return Color(ink or 0xFF000000.toInt())
        }

        /** Whether button [b] is the tool in use (a pen of its own: with its pen). */
        fun barIsTool(b: uniffi.n0te_ffi.FfiButton): Boolean {
            val own = { barDef.buttons.any { x -> x.id != b.id && x.pen?.let { Bars.writesAs(it, currentFavourite()) } == true } }
            return when (b.kind) {
                "pen" -> b.pen?.let { Bars.writesAs(it, currentFavourite()) } ?: (tool == NotebookView.Tool.PEN && !own())
                "marker" -> tool == NotebookView.Tool.MARKER && !own()
                "tape" -> tool == NotebookView.Tool.TAPE
                "eraser" -> tool == NotebookView.Tool.ERASER
                "select" -> tool == NotebookView.Tool.LASSO
                "laser" -> tool == NotebookView.Tool.LASER
                "text" -> tool == NotebookView.Tool.TEXT
                else -> false
            }
        }

        /** Whether what a button puts on the page (the instrument, the magnifier, the finger) is on. */
        fun barLies(b: uniffi.n0te_ffi.FfiButton): Boolean = when (b.kind) {
            "hand" -> !penOnly
            "loupe" -> loupe
            "instrument" -> rulerOn
            else -> rulerOn && Bars.INSTRUMENTS.indexOf(b.kind) == instrument
        }

        fun barOn(b: uniffi.n0te_ffi.FfiButton): Boolean = barIsTool(b) || barLies(b) || when (b.kind) {
            "outline" -> sidebar
            "split", "add" -> menu == b.kind
            "present" -> menu == "present" || slides != null
            "share" -> menu == "export"
            "fach" -> menu == "fach:${b.id}"
            // (currentPage: Compose follows the page in view.)
            "mark" -> currentPage >= 0 && view.currentSheet()?.node in marks
            else -> false
        }

        fun barEnabled(b: uniffi.n0te_ffi.FfiButton): Boolean = when (b.kind) {
            "undo" -> canUndo
            "redo" -> canRedo
            // Always in its place (greyed in a board, where it doesn't write).
            "loupe" -> !inBoard
            else -> true
        }

        /** Button [b] was touched ("tap", "hold"): what it does then; [key]: the anchor its menus hang from. */
        fun barTouch(b: uniffi.n0te_ffi.FfiButton, touch: String, key: String) {
            var e = touch
            if (e == "tap") {
                val now = android.os.SystemClock.uptimeMillis()
                val tool = barIsTool(b)
                e = Bars.event(b, tool || barLies(b), barTapped, now)
                barTapped = if (e == "double") null else b.id to now
                if (e == "double") menu = null
                // Strokes the laser keeps go first.
                else if (b.kind == "laser" && tool && view.releaseLaser()) return
            }
            barAction(b, Bars.action(b, e), key)
        }

        fun barAction(b: uniffi.n0te_ffi.FfiButton, action: String, key: String) {
            fun hang(at: String) { anchors[key]?.let { anchors[at] = it } }
            when (action) {
                "use" -> barUse(b, key)
                "menu" -> {
                    // The pen's menu is about the pen of this button.
                    b.pen?.let { if (!barIsTool(b)) takePen(it) }
                    val m = if (b.kind in Bars.INSTRUMENTS) "instrument" else b.kind
                    hang(m)
                    menu = m
                }
                "colors" -> { hang("color$colorIdx"); menu = "color:$colorIdx" }
                "last", "undo", "redo" -> gestureAction(action)
                "eraser" -> { tool = NotebookView.Tool.ERASER; applyTools() }
                "edit" -> { menu = null; barEditing = true }
            }
        }

        /** A pen of a button becomes the pen in use (the one before is kept for the plain pen). */
        fun takePen(p: uniffi.n0te_ffi.FfiPen) {
            if (p.kind != "MARKER") {
                val pens = Tools.penSet
                val now = if (Tools.markerShown) Tools.Favourite(false, Tools.pen, pens.ink(), pens.widthNow(), Tools.dash) else Tools.Favourite(false, Tools.pen, freeInk ?: Tools.inks[colorIdx], freeWidth ?: Tools.widths[widthIdx], Tools.dash)
                if (barDef.buttons.none { x -> x.pen?.let { Bars.writesAs(it, now) } == true }) plainPen = now
            }
            useFavourite(Bars.favourite(p))
        }

        /** What a button does when it is tapped (Auswählen, Ausführen, Öffnen …). */
        fun barUse(b: uniffi.n0te_ffi.FfiButton, key: String) {
            // From a Fach: it closes behind the button.
            if (menu?.startsWith("fach:") == true && b.kind != "fach") menu = null
            fun toggle(m: String) { anchors[key]?.let { anchors[m] = it }; menu = if (menu == m) null else m }
            fun pick(t: NotebookView.Tool) { tool = t; applyTools() }
            when (b.kind) {
                "back" -> { model?.flush(); finish() }
                "outline" -> { sidebar = !sidebar; held = null; inlineRename = null; confirmDelete = null }
                "settings" -> openSettings()
                // ⧉: another notebook (or this one again) beside this one; ▷: slide mode and presenting; +; share.
                "split", "present", "add" -> toggle(b.kind)
                "share" -> toggle("export")
                "pen" -> {
                    val own = b.pen
                    if (own != null) return takePen(own)
                    pick(NotebookView.Tool.PEN)
                    // Another button's pen is in: the plain one again.
                    if (!barIsTool(b)) plainPen?.let { useFavourite(it) }
                }
                "marker" -> pick(NotebookView.Tool.MARKER)
                "tape" -> {
                    pick(NotebookView.Tool.TAPE)
                    // 0.53.0: the whole explanation once (it was a paragraph in the tape's menu).
                    if (Settings.tapeHintSeen) flash("Abdeckband: ziehen legt ein Band, antippen deckt auf")
                    else { Settings.set("tape_hint_seen", true); flash("Abdeckband: ziehen legt ein Band in Farbe und Breite des Stifts, antippen deckt auf und wieder ab (auch mit dem Finger). Aufgedeckt bleibt nur bis zum Schließen.") }
                }
                "eraser" -> pick(NotebookView.Tool.ERASER)
                "select" -> pick(NotebookView.Tool.LASSO)
                "laser" -> pick(NotebookView.Tool.LASER)
                "text" -> { pick(NotebookView.Tool.TEXT); flash("Text: tippen schreibt, ziehen verschiebt") }
                "undo" -> model?.undo()
                "redo" -> model?.redo()
                "hand" -> { penOnly = !penOnly; applyTools() }
                "instrument" -> { rulerOn = !rulerOn; applyTools(); if (rulerOn) instrumentHint(instrument) }
                "loupe" -> toggleLoupe()
                "page" -> addPage("below")
                "picture" -> { pickFor = this; pickImage.launch("image/*") }
                "pdf" -> addPage("pdf")
                "graph" -> { view.startPlotBox { id, p -> startGraph(id, p, true) }; flash("Koordinatensystem: ein Rechteck aufziehen (antippen: übliche Größe)") }
                "formula" -> barFormula()
                "browser" -> startBrowser(this)
                "mark" -> view.currentSheet()?.let { p -> val was = p.node in marks; model?.setMarked(p.node, !was); flash(if (was) "Nicht mehr gemerkt" else "Seite gemerkt: oben in der Gliederung") }
                "timer" -> when {
                    BarTimer.rang -> BarTimer.stop()
                    BarTimer.runs -> toggle("timer")
                    else -> startTimer(b.arg.toIntOrNull() ?: 25)
                }
                "friends" -> if (Friends.shipped) side.toggle()
                "design" -> startActivity(Intent(this@NotebookActivity, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "design").also { settingsOpen = true })
                "fach" -> menu = if (menu == "fach:${b.id}") null else "fach:${b.id}"
                "flow" -> runSteps(b.steps, key)
                else -> Bars.INSTRUMENTS.indexOf(b.kind).takeIf { it >= 0 }?.let { i -> if (barLies(b)) { rulerOn = false; applyTools() } else pickInstrument(i) }
            }
        }

        fun startTimer(minutes: Int) { BarTimer.start(this@NotebookActivity, minutes); flash("Timer läuft: $minutes Minuten") }

        /** "Formel": the handwriting selected becomes one; else a text box in the middle of the view, ready for LaTeX between two $. */
        fun barFormula() {
            if (selection != null) return recognizeSelection()
            val (p, pt) = view.pageAt(view.width / 2f, view.height / 2f) ?: return flash("Hier ist keine Seite")
            onTextTap(p, null, (pt.x - 90f).coerceAtLeast(24f), pt.y)
            fun wrap(tries: Int) { if (textEdit != null) inline.toggleInline("$") else if (tries > 0) view.postDelayed({ wrap(tries - 1) }, 60) }
            view.postDelayed({ wrap(15) }, 60)
        }

        /** An Ablauf: its steps one after the other (what follows a new page waits for it). */
        fun runSteps(steps: List<uniffi.n0te_ffi.FfiStep>, key: String, i: Int = 0, sheet: String? = null) {
            val s = steps.getOrNull(i) ?: return
            val m = model
            when (s.kind) {
                "page" -> if (m != null && !readOnly) {
                    val bg = FfiBackground.entries.firstOrNull { it.name.equals(s.arg, ignoreCase = true) } ?: newPaper
                    m.addSheetAfter(view.currentSheet()?.node, newSpec(bg)) { id -> view.showPage(id); runSteps(steps, key, i + 1, id) }
                    return
                }
                "date" -> (sheet ?: view.currentSheet()?.sheetId)?.takeIf { m != null && !readOnly }?.let { id ->
                    val w = m!!.placed.firstOrNull { it.sheetId == id }?.rect?.width() ?: 595f
                    val today = uniffi.n0te_ffi.barsDate(java.time.LocalDate.now().toString(), false)
                    m.addTextBox(id, 40f, 26f, (w - 80f).coerceIn(80f, 480f), 14f) { box -> m.setText(id, box, "# $today"); m.commitPendingTexts() }
                }
                "pen" -> s.pen?.let { takePen(it) }
                "timer" -> startTimer(s.arg.toIntOrNull() ?: 25)
                "bar" -> if (Settings.bars.bars.any { it.id == s.arg }) { Settings.setBars(uniffi.n0te_ffi.barsSetActive(Settings.barsJson, s.arg)); barFold = null }
                // (No sequence in a sequence: it could go round for ever.)
                "tool" -> if (s.arg != "flow" && s.arg != "fach" && s.arg in Bars.has) barUse(Bars.plain(s.arg), key)
            }
            runSteps(steps, key, i + 1, sheet)
        }

        /** Held and drawn out of the bar: "Dicker oder dünner" follows the finger sideways, anything else happens once. */
        fun Modifier.barPull(b: uniffi.n0te_ffi.FfiButton, lk: BarLook, key: String): Modifier {
            if (b.pull == "none" || lk.fach != null) return this
            return pointerInput(b, lk.place) {
                var start = Offset.Zero
                var from = -1f
                val begin = { o: Offset -> start = o; from = -1f }
                val end = { from = -1f; barPull = null }
                val drag = { c: androidx.compose.ui.input.pointer.PointerInputChange, _: Float ->
                    c.consume()
                    val d = c.position - start
                    val out = when (lk.place) { "bottom" -> -d.y; "left" -> d.x; "right" -> -d.x; else -> d.y }
                    if (from < 0f && out > 24.dp.toPx()) {
                        if (b.pull == "width") { if (!barIsTool(b)) barUse(b, key); from = freeWidth ?: Tools.widths[widthIdx] } else { from = 0f; barAction(b, b.pull, key) }
                    }
                    if (from > 0f && b.pull == "width") {
                        val w = Bars.pulled(from, (if (lk.upright) -d.y else d.x) / density)
                        freeWidth = w; applyTools(); barPull = key to w
                    }
                }
                if (lk.upright) detectHorizontalDragGestures(begin, end, end, drag) else detectVerticalDragGestures(begin, end, end, drag)
            }
        }

        /** The open Fach: its buttons in a row (they flow onto more). */
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        @Composable
        fun FachMenu(id: String) {
            val f = barDef.buttons.firstOrNull { it.id == id } ?: return
            val lk = BarLook(barDef, "top", true, "bar:$id")
            val inner = f.inner.filter { it.kind in Bars.has }
            if (inner.isEmpty()) return Text("Noch leer: Leiste halten, Fach antippen, Knöpfe hineinziehen", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp))
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 6.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                inner.forEach { i ->
                    Column(Modifier.width(63.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        BarButton(Bars.button(i), lk)
                        Text(i.name, color = Ui.Muted, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }

        /** The running timer: more time, an end, another one. */
        @Composable
        fun TimerMenu() {
            if (BarTimer.runs) {
                MenuSection("Noch ${BarTimer.text}")
                MenuRow(Glyph.PLUS, "5 Minuten mehr") { BarTimer.more(5) }
                MenuRow(Glyph.CLOSE, "Timer beenden", danger = true) { BarTimer.stop(); menu = null }
                MenuLine()
            }
            uniffi.n0te_ffi.barsMinutes().forEach { m -> MenuRow(Glyph.TIMER, "$m Minuten") { menu = null; startTimer(m.toInt()) } }
        }

        /** A timer runs and the bar has no button for it: its time at the page's corner. */
        @Composable
        fun TimerChip() {
            if (!BarTimer.runs || active !== this || (barDef.buttons.any { it.kind == "timer" } && !(barFold ?: barDef.folded))) return
            Text(BarTimer.text, color = Ui.Red, fontSize = 12.sp, fontFamily = Voice.metaFont, fontWeight = FontWeight.Bold,
                modifier = Modifier.anchor("timer").clip(RoundedCornerShape(12.dp)).background(Ui.Chip).clickable { if (BarTimer.rang) BarTimer.stop() else menu = if (menu == "timer") null else "timer" }.padding(horizontal = 10.dp, vertical = 5.dp))
        }

        /**
         * Colours (as many of the palette's as the bar shows): tap picks, hold changes the colour,
         * swipe sideways switches the palette (the swatches slide over to the next palette), drag
         * one down into a closed area to fill it.
         */
        @Composable
        fun Colors(d: uniffi.n0te_ffi.FfiBarDef, upright: Boolean) {
            // The swipe sits outside the sliding swatches: it lives on through a switch, so one
            // long swipe pages on and on. The palette is Compose state: the swatches follow it.
            Box(Modifier.paletteSwipe(upright)) {
            androidx.compose.animation.AnimatedContent(
                targetState = Tools.palette,
                transitionSpec = { slideDir(paletteDir) },
                label = "palette",
            ) { pal ->
            BarLine(upright, 0.dp, if (upright) Modifier.width(38.dp) else Modifier.height(38.dp)) {
                Tools.inksOf(pal).take(d.colors.toInt()).forEachIndexed { i, c ->
                    Box(Modifier.anchor("color$i").size(30.dp).clip(CircleShape).colorDrag(c, upright)
                        .toolTap(onLongClick = { colorIdx = i; freeInk = null; applyTools(); menu = "color:$i" }) {
                            // Something selected: the colour goes to it, the pen keeps its own.
                            if (view.selection != null) { view.recolorSelection(c); return@toolTap }
                            colorIdx = i; freeInk = null; if (tool == NotebookView.Tool.ERASER || tool == NotebookView.Tool.LASSO) tool = NotebookView.Tool.PEN; applyTools()
                        }, contentAlignment = Alignment.Center) {
                        val on = colorIdx == i && freeInk == null
                        Box(Modifier.size(if (on) 24.dp else 18.dp).clip(CircleShape).background(Color(c))
                            .border(if (on) 2.dp else 1.dp, if (on) Ui.Chalk else if (Bars.lost(c)) Ui.Chalk.copy(alpha = 0.35f) else Color.Transparent, CircleShape))
                    }
                }
            }
            }
            }
        }

        /** Widths (as many as the bar shows): tap picks, hold opens the slider. */
        @Composable
        fun Widths(d: uniffi.n0te_ffi.FfiBarDef) {
            Tools.widths.take(d.widths.toInt()).forEachIndexed { i, w ->
                // Selected size: white disc with a black dot (clear at a glance); others: grey dots.
                val on = widthIdx == i && freeWidth == null
                Box(Modifier.anchor("width$i").size(32.dp).clip(CircleShape).background(if (on) Ui.Chalk else Color.Transparent)
                    .border(1.dp, if (on) Ui.Chalk else Color.Transparent, CircleShape)
                    .toolTap(onLongClick = { widthIdx = i; freeWidth = null; applyTools(); menu = "width:$i" }) { widthIdx = i; freeWidth = null; applyTools() },
                    contentAlignment = Alignment.Center) {
                    Box(Modifier.size((2.5f + w * 1.9f).coerceAtMost(22f).dp).clip(CircleShape).background(if (on) Ui.Black else Ui.Muted))
                }
            }
        }

        /** The tool as it is now, as a favourite (null: the text tool, nothing to keep). */
        fun currentFavourite(): Tools.Favourite? {
            val ink = freeInk ?: Tools.inks[colorIdx]
            val w = freeWidth ?: Tools.widths[widthIdx]
            return when (tool) {
                NotebookView.Tool.PEN, NotebookView.Tool.MARKER -> Tools.Favourite(tool == NotebookView.Tool.MARKER, Tools.pen, ink, w, if (tool == NotebookView.Tool.MARKER) 0 else Tools.dash)
                NotebookView.Tool.ERASER -> Tools.Favourite("E", mode = if (eraserArea) "area" else "stroke", width = if (Settings.eraserAuto) 0f else Settings.eraserSize)
                NotebookView.Tool.LASSO -> Tools.Favourite("S", mode = selectMode)
                NotebookView.Tool.TAPE -> Tools.Favourite("T", color = ink, width = w)
                NotebookView.Tool.FILL -> Tools.Favourite("F", color = ink, mode = if (Settings.fillHatch) "hatch" else "tint")
                NotebookView.Tool.LASER -> Tools.Favourite("L")
                NotebookView.Tool.TEXT -> null
            }
        }

        /** The colour [c] in use: its palette slot when one holds it, else as a free colour. */
        fun useInk(c: Int) {
            val slot = Tools.findInk(c)
            if (slot != null) { if (slot.first != Tools.palette) Tools.choosePalette(slot.first); colorIdx = slot.second; freeInk = null } else freeInk = c
        }

        /** Picks a favourite: its tool and how it was set (a pen's type, colour and width, the eraser's mode and size, …). */
        fun useFavourite(f: Tools.Favourite) {
            when (f.tool) {
                "E" -> {
                    tool = NotebookView.Tool.ERASER
                    eraserArea = f.mode == "area"; Settings.set("eraser_mode", f.mode)
                    if (f.width <= 0f) Settings.set("eraser_auto", true) else { Settings.set("eraser_auto", false); Settings.set("eraser_size", f.width) }
                }
                "S" -> { selectMode = f.mode; Settings.set("select_mode", f.mode); tool = NotebookView.Tool.LASSO }
                "L" -> tool = NotebookView.Tool.LASER
                "F" -> { tool = NotebookView.Tool.FILL; useInk(f.color); Settings.set("fill_hatch", f.mode == "hatch") }
                "T" -> {
                    tool = NotebookView.Tool.TAPE; useInk(f.color)
                    val wi = Tools.widths.indexOfFirst { kotlin.math.abs(it - f.width) < 0.01f }
                    if (wi >= 0) { widthIdx = wi; freeWidth = null } else freeWidth = f.width
                }
                else -> {
                    tool = if (f.marker) NotebookView.Tool.MARKER else NotebookView.Tool.PEN
                    Tools.choosePen(f.pen)
                    if (!f.marker) Tools.chooseDash(f.dash)
                    useInk(f.color)
                    val wi = Tools.widths.indexOfFirst { kotlin.math.abs(it - f.width) < 0.01f }
                    if (wi >= 0) { widthIdx = wi; freeWidth = null } else freeWidth = f.width
                }
            }
            applyTools(); tick++
        }

        /** A favourite's mark: a pen as its stroke (colour, about its width; a marker as a bar), another tool as its icon. */
        @Composable
        fun FavouriteMark(f: Tools.Favourite) {
            when (f.tool) {
                // A pen as the short line it draws (core pens::favourite_line): its colour, about its
                // width, its kind (fountain pen and brush swell, pencil grainy, marker a flat band), its line.
                "M", "P" -> {
                    val look = remember(f) { runCatching { uniffi.n0te_ffi.favouriteLine(f.marker, f.pen.name, f.width, f.dash.toUByte()) }.getOrNull() }
                    androidx.compose.foundation.Canvas(Modifier.size(26.dp)) {
                        val k = size.width / 24f
                        val c = Color(f.color).copy(alpha = look?.alpha ?: 1f)
                        val seg = look?.segments ?: listOf(4f, 12f, 20f, 12f, 3f)
                        for (j in 0 until seg.size / 5) drawLine(c, Offset(seg[j * 5] * k, seg[j * 5 + 1] * k), Offset(seg[j * 5 + 2] * k, seg[j * 5 + 3] * k),
                            strokeWidth = (seg[j * 5 + 4] * k).coerceAtLeast(1f), cap = if (f.marker) androidx.compose.ui.graphics.StrokeCap.Butt else androidx.compose.ui.graphics.StrokeCap.Round)
                    }
                }
                "E" -> Box { GlyphIcon(Glyph.ERASER, Ui.Chalk, 20.dp); if (f.mode == "area") Box(Modifier.align(Alignment.BottomEnd).size(7.dp).border(1.5.dp, Ui.Red, CircleShape)) }
                "S" -> GlyphIcon(when (f.mode) { "snip" -> Glyph.CUT; "rect" -> Glyph.PAGE; "space" -> Glyph.SPACE; else -> Glyph.LASSO }, Ui.Chalk, 20.dp)
                "T" -> GlyphIcon(Glyph.TAPE, Color(f.color), 20.dp)
                "F" -> GlyphIcon(Glyph.BUCKET, Color(f.color).copy(alpha = if (f.mode == "hatch") 0.75f else 1f), 20.dp)
                else -> GlyphIcon(Glyph.LASER, Ui.Chalk, 20.dp)
            }
        }

        /**
         * Favourites: tap picks one, hold removes it, "+" keeps the tool as it is now. Six to a
         * page; a swipe across them pages on (sliding over like the palettes; dots say where).
         */
        @Composable
        fun Favourites(upright: Boolean) {
            @Suppress("UNUSED_VARIABLE") val t = tick
            val now = currentFavourite()
            val pages = ((Tools.favourites.size + Tools.FAVOURITES_PAGE - 1) / Tools.FAVOURITES_PAGE).coerceAtLeast(1)
            val page = favPage.coerceIn(0, pages - 1)
            if (Tools.favourites.isNotEmpty()) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.pointerInput(pages) {
                    var acc = 0f
                    val step = 36.dp.toPx()
                    detectHorizontalDragGestures(onDragStart = { acc = 0f }) { change, dx ->
                        acc += dx
                        if (pages > 1 && kotlin.math.abs(acc) >= step) {
                            change.consume()
                            favDir = if (acc < 0) 1 else -1
                            favPage = (favPage.coerceIn(0, pages - 1) + favDir + pages) % pages
                            acc = 0f
                        }
                    }
                }) {
                    androidx.compose.animation.AnimatedContent(targetState = page, transitionSpec = { slideDir(favDir) }, label = "favourites") { shown ->
                        BarLine(upright, 2.dp) {
                            Tools.favourites.drop(shown * Tools.FAVOURITES_PAGE).take(Tools.FAVOURITES_PAGE).forEach { f ->
                                val on = f == now
                                Box(Modifier.size(32.dp).clip(CircleShape).background(if (on) Ui.Chalk.copy(alpha = 0.18f) else Color.Transparent)
                                    .border(1.dp, if (on) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), CircleShape)
                                    .toolTap(onLongClick = { Tools.removeFavourite(f); tick++; flash("Favorit entfernt") }) { useFavourite(f) },
                                    contentAlignment = Alignment.Center) { FavouriteMark(f) }
                            }
                        }
                    }
                    if (pages > 1) Row(Modifier.padding(top = 1.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        for (k in 0 until pages) Box(Modifier.size(4.dp).clip(CircleShape).background(if (k == page) Ui.Red else Ui.Border))
                    }
                }
            }
            // Always there (greyed when there is nothing to keep), so the tools beside it never move.
            val canAdd = now != null && Tools.favourites.size < Tools.MAX_FAVOURITES && now !in Tools.favourites
            IconBtn(Glyph.FAVORITE, enabled = canAdd) {
                if (now != null && Tools.addFavourite(now)) { favDir = 1; favPage = (Tools.favourites.size - 1) / Tools.FAVOURITES_PAGE; tick++; flash("Als Favorit gemerkt · halten entfernt") }
            }
        }

        /**
         * The outline. Tap: open the page / fold the group. Hold: quick actions (rename, delete,
         * more) and drag to move — up/down between rows, sideways to go into or out of a group,
         * onto a group to put it at its end.
         */
        @Composable
        fun Sidebar(modifier: Modifier) {
            val scroll = androidx.compose.foundation.rememberScrollState()
            val density = androidx.compose.ui.platform.LocalDensity.current
            val indent = with(density) { OUT_INDENT.dp.toPx() }
            val base = with(density) { OUT_BASE.dp.toPx() }
            val dragged = dragNode
            Column(
                modifier.width(312.dp).fillMaxHeight().bar(20f).padding(vertical = 10.dp)
            ) {
                // The notebook, how many pages and groups; as a list or as pictures.
                Row(Modifier.padding(start = 16.dp, end = 10.dp, top = 4.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Caption("Gliederung")
                        Text(title.ifBlank { "Ohne Titel" }, color = Ui.Chalk, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(top = 2.dp))
                        val groups = rows.count { it is FfiOutlineRow.Group }
                        Text(listOfNotNull("$pageCount ${if (pageCount == 1) "Seite" else "Seiten"}", groups.takeIf { it > 0 }?.let { "$it ${if (it == 1) "Gruppe" else "Gruppen"}" },
                            marks.size.takeIf { it > 0 }?.let { "$it gemerkt" }).joinToString(" · "), color = Ui.Muted, fontSize = 11.5.sp, modifier = Modifier.padding(top = 1.dp))
                    }
                    // The bar's ⚙ taken out of it (Leiste anpassen): here instead.
                    if (!Bars.holds(barDef, "settings")) IconBtn(Glyph.SETTINGS, onLongClick = { barEditing = true }) { openSettings() }
                    // List or pictures, as one switch.
                    Row(Modifier.clip(RoundedCornerShape(10.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(2.dp)) {
                        ViewPick(Glyph.LIST, !outlinePics) { outlinePics = false; Settings.set("outline_view", "list") }
                        ViewPick(Glyph.GRID, outlinePics) { outlinePics = true; Settings.set("outline_view", "pics") }
                    }
                }
                SearchField()
                if (query.isNotBlank()) { SearchResults(Modifier.weight(1f)); return@Column }
                // All pages, or only the marked ones.
                if (marks.isNotEmpty()) Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    SmallChoice("Alle", !onlyMarked) { onlyMarked = false }
                    SmallChoice("Gemerkt · ${marks.size}", onlyMarked) { onlyMarked = true }
                }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    when {
                        onlyMarked && marks.isNotEmpty() -> MarkedPages()
                        outlinePics -> PagePictures()
                        else -> {
                            val numbered = rows.map { r -> if (r is FfiOutlineRow.Sheet) r to (model?.numberOf(r.node) ?: 0) else r to 0 }
                            val subtree = remember(rows, dragged) { subtreeOf(dragged) }
                            Column(Modifier.fillMaxWidth().verticalScroll(scroll)) {
                                numbered.forEach { (r, n) ->
                                    androidx.compose.runtime.key(nodeOf(r)) { OutlineRow(r, n, dimmed = dragMoved && nodeOf(r) in subtree && nodeOf(r) != dragged) }
                                    // The page's headings, under it.
                                    // (The first one not again when it already names an untitled page.)
                                    if (r is FfiOutlineRow.Sheet && !(dragMoved && nodeOf(r) in subtree)) heads.filter { it.node == r.node }
                                        .let { hs -> if (r.title.isBlank() && hs.firstOrNull()?.text?.isNotBlank() == true) hs.drop(1) else hs }
                                        .forEach { h -> androidx.compose.runtime.key(h.id) { HeadingRow(h, depthOf(r)) } }
                                }
                                Spacer(Modifier.height(24.dp))
                            }
                            // Where the row lands.
                            (drop as? Drop.Gap)?.takeIf { dragged != null && dragMoved }?.let { g ->
                                Box(
                                    Modifier.offset { androidx.compose.ui.unit.IntOffset((base + g.depth * indent).toInt(), (g.lineY - scroll.value).toInt() - 2) }
                                        .padding(end = 12.dp).fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(Ui.Red)
                                )
                            }
                            // Opened: the page in view is in view here too.
                            androidx.compose.runtime.LaunchedEffect(Unit) {
                                kotlinx.coroutines.delay(60)
                                val cur = rows.filterIsInstance<FfiOutlineRow.Sheet>().firstOrNull { model?.numberOf(it.node) == currentPage } ?: return@LaunchedEffect
                                rowBounds[cur.node]?.let { (top, _) -> scroll.scrollTo((top - with(density) { 120.dp.toPx() }).toInt().coerceAtLeast(0)) }
                            }
                        }
                    }
                }
                // A page or a group more; all groups folded or unfolded.
                if (!readOnly) Box(Modifier.fillMaxWidth().padding(horizontal = 12.dp).height(1.dp).background(Ui.Border))
                if (!readOnly && picking != null) PickBar()
                else if (!readOnly) Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 10.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    FootBtn(Glyph.CHECK, "Auswählen") { picking = emptySet(); pickDelete = false; pickMove = false; pickTurn = false; held = null }
                    FootBtn(Glyph.PLUS, "Seite") { addPage("below") }
                    FootBtn(Glyph.GROUP, "Gruppe") { addPage("group") }
                    Spacer(Modifier.weight(1f))
                    val groups = rows.filterIsInstance<FfiOutlineRow.Group>()
                    if (groups.isNotEmpty()) {
                        val anyOpen = groups.any { !it.collapsed }
                        FootBtn(if (anyOpen) Glyph.UP_ARROW else Glyph.DOWN_ARROW, if (anyOpen) "Zuklappen" else "Aufklappen") {
                            model?.setCollapsedAll(groups.filter { it.collapsed != anyOpen }.map { it.node }, anyOpen)
                        }
                    }
                }
            }
            // Scroll while a row is dragged near the top or bottom edge.
            androidx.compose.runtime.LaunchedEffect(dragged) {
                if (dragged == null) return@LaunchedEffect
                val edge = with(density) { 56.dp.toPx() }
                while (dragNode != null) {
                    val vy = dragY - scroll.value
                    val step = when {
                        vy < edge -> -(edge - vy) / 4f
                        vy > scroll.viewportSize - edge -> (vy - (scroll.viewportSize - edge)) / 4f
                        else -> 0f
                    }
                    if (step != 0f && dragMoved) {
                        val moved = scroll.scrollBy(step)
                        dragY += moved
                        drop = computeDrop(dragged, indent)
                    }
                    kotlinx.coroutines.delay(16)
                }
            }
        }

        @Composable
        fun ViewPick(g: Glyph, on: Boolean, onClick: () -> Unit) {
            Box(Modifier.size(width = 36.dp, height = 30.dp).clip(RoundedCornerShape(8.dp)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
                GlyphIcon(g, if (on) Ui.Chalk else Ui.Muted, 17.dp)
            }
        }

        @Composable
        fun FootBtn(g: Glyph, label: String, onClick: () -> Unit) {
            Row(Modifier.padding(end = 6.dp).clip(RoundedCornerShape(10.dp)).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).clickable(onClick = onClick)
                .padding(horizontal = 10.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(g, Ui.Chalk, 15.dp)
                Text(label, color = Ui.Chalk, fontSize = 12.5.sp, modifier = Modifier.padding(start = 6.dp))
            }
        }

        /**
         * The outline picking pages: turn them (right or left), move them (to the start, the end or
         * into a group), delete them; each one step of the undo timeline. "Alle" picks every page.
         * 0.53.0: one wording, a word with every glyph.
         */
        @Composable
        fun PickBar() {
            val picked = picking ?: return
            val pages = rows.filterIsInstance<FfiOutlineRow.Sheet>()
            val chosen = pages.filter { it.node in picked }.map { it.node }
            fun done() { picking = null; pickDelete = false; pickMove = false; pickTurn = false }
            Text(if (chosen.isEmpty()) "Seiten antippen zum Auswählen" else if (chosen.size == 1) "1 Seite ausgewählt" else "${chosen.size} Seiten ausgewählt",
                color = Ui.Muted, fontSize = 11.5.sp, modifier = Modifier.padding(start = 16.dp, top = 8.dp))
            @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
            androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth().padding(start = 12.dp, end = 10.dp, top = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                FootBtn(Glyph.CHECK, if (chosen.size == pages.size) "Keine" else "Alle") { picking = if (chosen.size == pages.size) emptySet() else pages.map { it.node }.toSet(); pickDelete = false }
                if (chosen.isNotEmpty()) {
                    FootBtn(Glyph.RELOAD, Ui.word("rotate", "Drehen")) { pickTurn = !pickTurn; pickMove = false; pickDelete = false }
                    FootBtn(Glyph.SWAP, Ui.word("move", "Verschieben")) { pickMove = !pickMove; pickTurn = false; pickDelete = false }
                    FootBtn(Glyph.TRASH, if (pickDelete) "Wirklich löschen?" else Ui.word("delete", "Löschen")) {
                        when {
                            chosen.size >= pages.size -> flash("Die letzte Seite eines Notizbuchs bleibt: nicht alle löschen")
                            !pickDelete -> { pickDelete = true; pickMove = false; pickTurn = false }
                            else -> model?.deleteNodes(chosen) { n -> flash(if (n == 1) "1 Seite gelöscht · Rückgängig mit ↶" else "$n Seiten gelöscht · Rückgängig mit ↶"); done() }
                        }
                    }
                }
                FootBtn(Glyph.CLOSE, Ui.word("done", "Fertig")) { done() }
            }
            if (pickTurn && chosen.isNotEmpty()) {
                @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
                androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth().padding(start = 12.dp, end = 10.dp, top = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    FootBtn(Glyph.RELOAD, "Nach rechts drehen") { turnPages(chosen, 1) }
                    FootBtn(Glyph.UNDO, "Nach links drehen") { turnPages(chosen, -1) }
                }
            }
            if (pickMove && chosen.isNotEmpty()) Column(Modifier.padding(start = 12.dp, end = 10.dp, top = 6.dp)) {
                val groups = rows.filterIsInstance<FfiOutlineRow.Group>()
                val places = listOf<Triple<String, String?, Int>>(Triple("An den Anfang", null, 0), Triple("Ans Ende", null, Int.MAX_VALUE)) +
                    groups.map { Triple("In „${it.title.ifBlank { "Gruppe" }}“", it.node, Int.MAX_VALUE) }
                places.forEach { (label, parent, index) ->
                    Text(label, color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable {
                        model?.moveNodes(chosen, parent, index) { n -> flash(if (n == 1) "1 Seite verschoben" else "$n Seiten verschoben"); done() }
                    }.padding(horizontal = 10.dp, vertical = 8.dp))
                }
            }
        }

        /** Turns pages with what is on them; says what happened (boards and split PDF pages stay). */
        fun turnPages(nodes: List<String>, quarters: Int) {
            model?.turnPages(nodes, quarters) { r ->
                when {
                    r == null -> flash("Drehen ging nicht")
                    r.sheets.isEmpty() -> flash(if (nodes.size == 1) "Diese Seite dreht sich nicht (Board, Textseite oder PDF mit eingefügtem Platz)" else "Keine dieser Seiten dreht sich")
                    else -> flash((if (r.sheets.size == 1) "Seite gedreht" else "${r.sheets.size} Seiten gedreht") + (if (r.refused > 0u) " · ${r.refused} nicht (Board, Textseite oder PDF mit eingefügtem Platz)" else ""))
                }
            }
        }

        /** A page's name: its own, else its first heading, a text page's first line, else what kind of page it is. */
        fun pageName(r: FfiOutlineRow.Sheet): String = r.title.ifBlank {
            heads.firstOrNull { it.node == r.node }?.text?.takeIf { it.isNotBlank() }
                ?: (if (r.spec.background == FfiBackground.TEXT) model?.sheets?.get(r.sheetId)?.texts?.firstOrNull()?.text?.lineSequence()
                    ?.map { it.trim().trimStart('#', '-', '*', '>', ' ') }?.firstOrNull { it.isNotBlank() }?.take(60) else null)
                ?: if (r.spec.width <= 0f) "Board" else if (r.spec.pdfBlob != null) "PDF-Seite ${r.spec.pdfPage + 1u}" else if (r.spec.webUrl != null) "Webseite · ${WebPageRules.title(r.spec.webUrl ?: "")}" else if (r.spec.background == FfiBackground.TEXT) "Textseite" else "Seite"
        }

        /** Small pictures of pages, drawn anew when their page changes. */
        val thumbs = HashMap<String, Pair<Int, androidx.compose.ui.graphics.ImageBitmap>>()

        /**
         * The picture of page [sheetId], [px] pixels wide, drawn as time allows (null: a board,
         * a page not laid out, or not drawn yet). Kept under [key]: one size per key, so places
         * showing a page at another size at the same time use their own key ("pdf:…").
         */
        @Composable
        fun sheetImage(sheetId: String, board: Boolean, px: Int, key: String = sheetId): androidx.compose.ui.graphics.ImageBitmap? {
            @Suppress("UNUSED_VARIABLE") val t = tick
            // Read so a page that loaded (or changed) since gets its picture (just this page's).
            @Suppress("UNUSED_VARIABLE") val changes = pageVersions[sheetId]
            @Suppress("UNUSED_VARIABLE") val due = thumbTick
            val version = model?.sheets?.get(sheetId)?.version ?: -1
            return remember(sheetId, version, px, rows, due) {
                val had = thumbs[key]?.takeIf { it.second.width == px && version >= 0 }
                when {
                    had != null && had.first == version -> had.second
                    // Just changed (being written on): the picture it had for a while longer, drawn
                    // anew once the pen rests (drawing a page here takes a while on a full one).
                    had != null && thumbHeldBack(sheetId) -> had.second
                    board -> null
                    // Many to draw at once (the outline opening): a few per frame, the rest next.
                    !thumbTimeLeft() -> { thumbNextFrame(); had?.second }
                    else -> {
                        val t0 = android.os.SystemClock.uptimeMillis()
                        view.pageThumb(sheetId, px)?.asImageBitmap()?.also {
                            val now = android.os.SystemClock.uptimeMillis()
                            thumbSpent += now - t0
                            thumbDrawnAt[sheetId] = now
                            if (model?.sheets?.get(sheetId)?.handle != null && !view.thumbMissed) thumbs[key] = version to it
                        }
                    }
                }
            }
        }

        /** A page as a little picture [w] wide (a board: its icon). */
        @Composable
        fun PageThumb(r: FfiOutlineRow.Sheet, w: androidx.compose.ui.unit.Dp, current: Boolean = false, box: Boolean = false, boxRatio: Float = 1.3f,
                      boxAlign: Alignment = Alignment.Center, overlay: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit = {}) {
            val density = androidx.compose.ui.platform.LocalDensity.current
            val px = with(density) { w.roundToPx() }.coerceAtLeast(8)
            val board = r.spec.width <= 0f
            val aspect = if (board) 0.75f else (r.spec.height / r.spec.width).coerceIn(0.3f, 3f)
            val img = sheetImage(r.sheetId, board, px)
            val shape = RoundedCornerShape(3.dp)
            // In a list: always the same upright box (rows keep one height), the page fitted in.
            val (bw, bh) = if (box) w to w * boxRatio else w to w * aspect
            Box(Modifier.size(bw, bh), contentAlignment = boxAlign) {
                val (iw, ih) = if (box) { if (aspect >= boxRatio) bh / aspect to bh else bw to bw * aspect } else bw to bh
                Box(Modifier.size(iw, ih).clip(shape).background(if (board) Ui.Elevated else Ui.Paper)
                    .border(if (current) 2.dp else 1.dp, if (current) Ui.Red else Ui.Border, shape), contentAlignment = Alignment.Center) {
                    if (img != null) androidx.compose.foundation.Image(img, null, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.FillBounds)
                    else if (board) GlyphIcon(Glyph.BOARD, Ui.Muted, w * 0.4f)
                    overlay()
                }
            }
        }

        /**
         * Whether a changed page's picture waits a little: while the pen or a finger is on the page
         * and for [THUMB_REST_MS] after its last picture. Then a redraw is planned (once).
         */
        fun thumbHeldBack(sheetId: String): Boolean {
            val now = android.os.SystemClock.uptimeMillis()
            val wait = maxOf(if (view.busy) THUMB_REST_MS else 0L, (thumbDrawnAt[sheetId] ?: 0L) + THUMB_REST_MS - now)
            if (wait <= 0L) return false
            if (thumbPlanned.add(sheetId)) view.postDelayed({ thumbPlanned.remove(sheetId); thumbTick++ }, wait)
            return true
        }

        /** When the current frame's picture drawing began (uptime ms) and how long it took so far. */
        private var thumbFrameAt = 0L
        private var thumbSpent = 0L
        private var thumbAgain = false

        /** Whether this frame may still draw a page picture (about [THUMB_FRAME_MS] of them per frame). */
        fun thumbTimeLeft(): Boolean {
            val now = android.os.SystemClock.uptimeMillis()
            if (now - thumbFrameAt > 16) { thumbFrameAt = now; thumbSpent = 0 }
            return thumbSpent < THUMB_FRAME_MS
        }

        /** The pictures left over get the next frame. */
        fun thumbNextFrame() {
            if (thumbAgain) return
            thumbAgain = true
            view.postOnAnimation { thumbAgain = false; thumbTick++ }
        }

        /** The outline as pictures of its pages, two to a row; groups as headings that fold. */
        @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
        @Composable
        fun PagePictures() {
            val grid = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
            androidx.compose.foundation.lazy.grid.LazyVerticalGrid(
                columns = androidx.compose.foundation.lazy.grid.GridCells.Fixed(2), state = grid,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 14.dp, end = 14.dp, top = 6.dp, bottom = 24.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxSize(),
            ) {
                // Groups open as a heading and close with a line (pages after a group are not in it).
                val open = ArrayList<Int>()
                rows.forEachIndexed { i, r ->
                    // (A group right after one at its level: its heading is line enough.)
                    val closed = OutlineDrop.closesBefore(rows, i, open)
                    if (closed >= 0) {
                        item(key = "end-$i", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                            Box(Modifier.fillMaxWidth().padding(start = (closed * 12).dp, top = 2.dp, bottom = 2.dp).height(1.dp).background(Ui.Border))
                        }
                    }
                    when (r) {
                        is FfiOutlineRow.Group -> item(key = r.node, span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                            // A group: a heading across both columns that folds, a line under it.
                            Column(Modifier.fillMaxWidth().padding(start = (r.depth.toInt() * 12).dp, top = 4.dp)) {
                                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable { model?.setCollapsed(r.node, !r.collapsed) }.padding(vertical = 6.dp),
                                    verticalAlignment = Alignment.CenterVertically) {
                                    val turn by androidx.compose.animation.core.animateFloatAsState(if (r.collapsed) 0f else 90f, label = "fold")
                                    Box(Modifier.width(16.dp).graphicsLayer { rotationZ = turn }, contentAlignment = Alignment.Center) { Chevron(Ui.Red, 15.dp) }
                                    Box(Modifier.padding(start = 6.dp, end = 8.dp)) { GlyphIcon(Glyph.FOLDER, Ui.Chalk.copy(alpha = 0.8f), 17.dp) }
                                    Text(r.title.ifBlank { "Gruppe" }, color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                                    Text("${r.count}", color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont,
                                        modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(Ui.Elevated).padding(horizontal = 7.dp, vertical = 2.dp))
                                }
                                Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
                            }
                        }
                        is FfiOutlineRow.Sheet -> item(key = r.node) {
                            val n = model?.numberOf(r.node) ?: 0
                            val slop = androidx.compose.ui.platform.LocalViewConfiguration.current.touchSlop
                            val haptic = androidx.compose.ui.platform.LocalHapticFeedback.current
                            var root by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
                            Box {
                                // Tap: show the page. Hold: its menu; hold and drag: the page beside (onto the other pane).
                                Column(Modifier.onGloballyPositioned { root = it.positionInRoot() }.graphicsLayer { if (ghost?.first?.node == r.node) alpha = 0.4f }.pointerInput(r) {
                                    awaitEachGesture {
                                        val down = awaitFirstDown(requireUnconsumed = false)
                                        val long = awaitLongPressOrCancellation(down.id)
                                        if (long == null) {
                                            val up = currentEvent.changes.firstOrNull { it.id == down.id }
                                            if (up != null && up.changedToUpIgnoreConsumed() && !up.isConsumed && (up.position - down.position).getDistance() < slop) view.jumpTo(r.sheetId)
                                            return@awaitEachGesture
                                        }
                                        if (readOnly) return@awaitEachGesture
                                        haptic.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.LongPress)
                                        var moved = false
                                        val ok = drag(long.id) { ch ->
                                            ch.consume()
                                            val at = root + ch.position
                                            if (!moved && (ch.position - long.position).getDistance() > slop) { moved = true; dragNode = r.node; dragMoved = true }
                                            if (moved) { ghost = r to at; besideSheet = if (inBesideZone(at.x, at.y)) r.sheetId else null }
                                        }
                                        val beside = besideSheet
                                        ghost = null; besideSheet = null; dragNode = null; dragMoved = false
                                        if (!moved) picMenu = r.node
                                        else if (ok && beside != null) openBeside(this@Pane, nbId, beside)
                                    }
                                }) {
                                    // All pictures the same height (wide pages sit in the middle), the number on the picture.
                                    val here = n == currentPage
                                    PageThumb(r, 132.dp, current = here, box = true, boxAlign = Alignment.BottomCenter) {
                                        if (r.node in marks) Box(Modifier.align(Alignment.TopEnd).padding(4.dp)) { GlyphIcon(Glyph.MARK, Ui.Red, 18.dp) }
                                        Text("$n", color = if (here) Ui.OnAccent else Ui.Chalk, fontSize = 11.sp, fontFamily = Voice.metaFont, fontWeight = FontWeight.SemiBold,
                                            modifier = Modifier.align(Alignment.BottomStart).padding(5.dp).clip(RoundedCornerShape(7.dp))
                                                .background(if (here) Ui.Red else Ui.Bar.copy(alpha = 0.88f)).padding(horizontal = 7.dp, vertical = 2.dp))
                                        val sides = r.left.size + r.right.size
                                        if (sides > 0) Text("+$sides", color = Ui.Chalk, fontSize = 10.sp, fontFamily = Voice.metaFont,
                                            modifier = Modifier.align(Alignment.BottomEnd).padding(5.dp).clip(RoundedCornerShape(7.dp)).background(Ui.Bar.copy(alpha = 0.88f)).padding(horizontal = 6.dp, vertical = 2.dp))
                                    }
                                    Text(pageName(r).let { if (it == "Seite") "Seite $n" else it }, color = if (here) Ui.Chalk else Ui.Chalk.copy(alpha = 0.85f), fontSize = 12.5.sp,
                                        fontWeight = if (here) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp, start = 2.dp))
                                }
                                if (picMenu == r.node) RowMenu({ picMenu = null }) {
                                    PageMenuBody(outlineRef(r, n), outline = true, readOnly = readOnly, host = pageHost, rename = { nd, old -> renaming = nd to old }, close = { picMenu = null })
                                }
                            }
                        }
                    }
                }
            }
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val i = rows.indexOfFirst { it is FfiOutlineRow.Sheet && model?.numberOf(it.node) == currentPage }
                // The closing lines are items too: by row index alone it landed too early.
                if (i > 0) grid.scrollToItem(OutlineDrop.gridIndex(rows, i))
            }
        }

        /** The marked pages, wherever they are: picture, number, name, its group; tap shows it. */
        @Composable
        fun MarkedPages() {
            val all = rows.filterIsInstance<FfiOutlineRow.Sheet>()
            val list = model?.let { m -> marks.mapNotNull { node -> all.firstOrNull { it.node == node } }.sortedBy { m.numberOf(it.node) } }.orEmpty()
            Column(Modifier.fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(vertical = 4.dp)) {
                if (list.isEmpty()) Text("Die gemerkten Seiten liegen in zugeklappten Gruppen.", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(16.dp))
                list.forEach { r ->
                    val n = model?.numberOf(r.node) ?: 0
                    Row(Modifier.fillMaxWidth().clickable { view.jumpTo(r.sheetId) }.background(if (n == currentPage) Ui.Elevated else Color.Transparent)
                        .padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                        PageThumb(r, 30.dp, current = n == currentPage, box = true)
                        Text("%02d".format(n), color = if (n == currentPage) Ui.Red else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 12.dp, end = 8.dp))
                        Text(pageName(r), color = Ui.Chalk, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).clickable { model?.setMarked(r.node, false) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MARK, Ui.Red, 16.dp) }
                    }
                }
            }
        }

        /** The outline's search field: typing searches the notebook (handwriting, text, headings, PDFs). */
        @Composable
        fun SearchField() {
            Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Ui.Black)
                .border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(horizontal = 10.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(Glyph.SEARCH, Ui.Muted, 18.dp)
                Spacer(Modifier.width(8.dp))
                Box(Modifier.weight(1f)) {
                    if (query.isEmpty()) Text("Suchen …", color = Ui.Muted, fontSize = 14.sp)
                    BasicTextField(query, { q -> search(q) }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                        modifier = Modifier.fillMaxWidth())
                }
                if (query.isNotEmpty()) Text("✕", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.clickable { search("") }.padding(start = 8.dp))
            }
        }

        fun search(q: String) {
            query = q
            val seq = ++searchSeq
            if (q.isBlank()) { hits = null; videoHits = emptyList(); return }
            // A moment after the last key: search (in the background).
            N0te.main.postDelayed({
                if (seq == searchSeq) {
                    model?.search(q) { r -> if (seq == searchSeq) hits = r }
                    // pkg2 V: the notebook's videos too (titles, chapters, marks, transcripts).
                    model?.nb?.let { nb -> N0te.background({ nb.videoSearch(q) }) { r -> if (seq == searchSeq) videoHits = r.getOrNull().orEmpty() } }
                }
            }, 250)
        }

        /** What the search found, page by page; tapping one shows it on its page. */
        @Composable
        fun SearchResults(modifier: Modifier) {
            @Suppress("UNUSED_VARIABLE") val t = tick
            val found = hits
            Column(modifier.fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState())) {
                if (Settings.handwritingSearch && !Handwriting.ready) {
                    val s = when (Handwriting.state) {
                        Handwriting.State.LOADING -> "Die Handschrift-Erkennung lädt (einmalig, über WLAN) …"
                        Handwriting.State.FAILED -> "Handschrift-Erkennung nicht verfügbar: ${Handwriting.error ?: "Fehler"}"
                        else -> "Handschrift wird erst gefunden, wenn die Erkennung geladen ist (Einstellungen → Handschrift durchsuchbar)"
                    }
                    Text(s, color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                }
                when {
                    found == null -> Text("Sucht …", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(16.dp))
                    found.isEmpty() && videoHits.isEmpty() -> Text("Nichts gefunden", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(16.dp))
                    found.isEmpty() -> {}
                    else -> {
                        Text(if (found.size == 1) "1 Treffer" else "${found.size} Treffer", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                        var lastNode: String? = null
                        for (h in found) {
                            if (h.node != lastNode) {
                                lastNode = h.node
                                val main = rows.filterIsInstance<FfiOutlineRow.Sheet>().firstOrNull { r -> r.node == h.node || r.left.any { it.node == h.node } || r.right.any { it.node == h.node } }
                                // In a folded group the row isn't among the visible ones: numbered from the whole outline.
                                val n = main?.let { model?.numberOf(it.node) } ?: model?.numberOf(h.node) ?: 0
                                val name = main?.title?.ifBlank { null } ?: heads.firstOrNull { it.node == main?.node }?.text ?: "Seite"
                                Text("%02d  %s".format(n, name), color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 2.dp))
                            }
                            Row(Modifier.fillMaxWidth().clickable { showHit(h) }.padding(start = 26.dp, end = 14.dp, top = 6.dp, bottom = 6.dp),
                                verticalAlignment = Alignment.CenterVertically) {
                                val g = when (h.kind) { uniffi.n0te_ffi.FfiHitKind.HEADING -> Glyph.HEADING; uniffi.n0te_ffi.FfiHitKind.PDF -> Glyph.PDF; uniffi.n0te_ffi.FfiHitKind.TEXT -> Glyph.TEXT; uniffi.n0te_ffi.FfiHitKind.PLOT -> Glyph.PLOT; uniffi.n0te_ffi.FfiHitKind.WEB -> Glyph.GLOBE; else -> Glyph.PEN }
                                GlyphIcon(g, Ui.Muted, 15.dp)
                                Spacer(Modifier.width(8.dp))
                                Text(highlighted(h.text, query), color = Ui.Chalk, fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
                // pkg2 V: in the notebook's videos: a tap plays it there.
                if (found != null && videoHits.isNotEmpty()) {
                    Text("Videos", color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 2.dp))
                    for (h in videoHits) {
                        Row(Modifier.fillMaxWidth().clickable { ensurePlayer().jump(nbId, h.video, h.t) }.padding(start = 26.dp, end = 14.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            GlyphIcon(Glyph.VIDEO, Ui.Muted, 15.dp)
                            Spacer(Modifier.width(8.dp))
                            if (h.kind != uniffi.n0te_ffi.FfiVideoHitKind.TITLE) Text(uniffi.n0te_ffi.videoFmtTime(h.t), color = Ui.Red, fontSize = 12.sp, fontFamily = Type.Mono, modifier = Modifier.padding(end = 8.dp))
                            Text(highlighted(h.text, query), color = Ui.Chalk, fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                Spacer(Modifier.height(48.dp))
            }
        }

        /** Goes to a search hit; one in a folded group unfolds it first (it did nothing). */
        fun showHit(h: uniffi.n0te_ffi.FfiSearchHit) {
            val spot = android.graphics.RectF(h.x0, h.y0, h.x1, h.y1)
            val m = model ?: return
            if (m.placed.any { it.sheetId == h.sheetId }) return view.showSpot(h.sheetId, spot)
            m.allRows { all ->
                val groups = OutlineDrop.groupsAround(all, h.node)
                if (groups.isEmpty()) view.showSpot(h.sheetId, spot)
                else m.setCollapsedAll(groups, false) { view.post { view.showSpot(h.sheetId, spot) } }
            }
        }

        /** [text] with the words of [q] in bold where they appear (ignoring case). */
        fun highlighted(text: String, q: String): androidx.compose.ui.text.AnnotatedString = androidx.compose.ui.text.buildAnnotatedString {
            append(text)
            for (w in q.split(' ').filter { it.length >= 2 }) {
                var i = text.indexOf(w, ignoreCase = true)
                while (i >= 0) {
                    addStyle(androidx.compose.ui.text.SpanStyle(fontWeight = FontWeight.Bold, color = Ui.Red), i, i + w.length)
                    i = text.indexOf(w, i + w.length, ignoreCase = true)
                }
            }
        }

        /** A heading under its page in the outline: tap shows it, hold to make it no heading again. */
        @Composable
        fun HeadingRow(h: uniffi.n0te_ffi.FfiPageHeading, depth: Int) {
            Column(Modifier.fillMaxWidth()) {
                // Under its page's name, a little in: what is marked as a heading on it.
                Row(Modifier.fillMaxWidth().treeGuides(depth)
                    .combinedClickable(onLongClick = { if (!readOnly) heldHeading = if (heldHeading == h.id) null else h.id }) {
                        heldHeading = null
                        view.showSpot(h.sheetId, android.graphics.RectF(h.x0, h.y0, h.x1, h.y1))
                    }
                    .padding(start = (OUT_BASE + depth * OUT_INDENT + 44).dp, end = 14.dp, top = 3.dp, bottom = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.padding(end = 8.dp).size(width = 8.dp, height = 1.5.dp).background(Ui.Muted))
                    Text(h.text.ifBlank { "Überschrift" }, color = Ui.Chalk.copy(alpha = 0.8f), fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (heldHeading == h.id) Row(Modifier.padding(start = (OUT_BASE + depth * OUT_INDENT + 44).dp, bottom = 8.dp)) {
                    QuickBtn(Glyph.TRASH, "Keine Überschrift") { heldHeading = null; model?.removeHeading(h.sheetId, h.id) }
                }
            }
        }

        // --- editing a graph (GeoGebra-like) --------------------------------------------------

        /** The graph being edited, and what changes it. */
        var graph by mutableStateOf<GraphSession?>(null)
        var graphTick by mutableStateOf(0)
        var graphPanel by mutableStateOf(true)
        /** The graph fills the room beside the panel (else it stays as on the page). */
        var graphBig by mutableStateOf(Settings.str("graph_big", "1") == "1")
        /** Where the view stood before editing (it goes back there). */
        var graphHome: FloatArray? = null

        /** Shows the edited graph: big in the room beside the panel and bars, or as it was on the page. */
        fun fitGraph() {
            val g = graph ?: return
            if (graphBig) return
            val st = view.storedPlot(g.sheetId, g.draft.id) ?: return
            val box = android.graphics.RectF(st.x, st.y, st.x + st.w, st.y + st.h)
            val d = resources.displayMetrics.density
            val left = if (graphPanel) (GRAPH_PANEL_W + 30) * d else 24 * d
            if (graphBig) {
                val bottom = view.height - (if (g.keys.shown) GRAPH_KEYS_H.value + 76f else 84f) * d
                view.fitBox(g.sheetId, box, android.graphics.RectF(left, 104 * d, view.width - 24 * d, bottom))
            } else graphHome?.let { view.showAt(it, g.sheetId, box, left) }
        }

        /**
         * The graph keyboard came up: the view stays where it is unless the keyboard would cover the
         * whole graph — then the page moves up just so far that the graph's top shows above it.
         */
        fun keepGraphAboveKeys() {
            val g = graph ?: return
            if (graphBig) return
            val box = graphBox(g) ?: return
            val page = (model?.placed?.firstOrNull { it.sheetId == g.sheetId } ?: view.board?.takeIf { it.sheetId == g.sheetId })?.rect ?: return
            val d = resources.displayMetrics.density
            val keysTop = view.height - GRAPH_KEYS_H.value * d
            val c = view.camera()
            val top = (page.top + box.top) * c[0] + c[2]
            val room = keysTop - 56 * d
            if (top > room) view.setCamera(floatArrayOf(c[0], c[1], c[2] - (top - room)))
        }

        /** The graph's box on the page (page points), or null when it is gone. */
        fun graphBox(g: GraphSession): android.graphics.RectF? =
            view.storedPlot(g.sheetId, g.draft.id)?.let { android.graphics.RectF(it.x, it.y, it.x + it.w, it.y + it.h) }

        /** Groß on or off; off, the graph is edited in its box on the page again. */
        fun bigGraph(on: Boolean) {
            val g = graph
            if (!on && g != null) graphBox(g)?.let { g.toPage(it) }
            g?.big = on
            graphBig = on
            Settings.set("graph_big", if (on) "1" else "0")
        }

        /** Starts editing a coordinate system: its tools in the graph, the panel beside it. */
        fun startGraph(sheetId: String, plot: uniffi.n0te_ffi.FfiPlot, fresh: Boolean) {
            if (closed) return
            // Another graph open (a late reading from the laptop, the hold menu): it is kept first, not dropped.
            if (graph != null) finishGraph(true)
            view.clearSelection()
            val s = GraphSession(sheetId, plot, fresh) { graphTick++; graph?.let { view.plotDraft = it.shown() } }
            s.big = graphBig
            // Squared paper: the graph keeps to its squares (in "Groß" they are drawn behind it).
            s.squares = model?.placed?.firstOrNull { it.sheetId == sheetId }?.spec?.takeIf { it.background == uniffi.n0te_ffi.FfiBackground.GRID && it.spacing > 2f }?.spacing ?: 0f
            graph = s
            view.plotDraft = plot
            var downHit: String? = null
            view.graph = object : NotebookView.GraphTouch {
                override fun sheet() = sheetId
                override fun box(): android.graphics.RectF {
                    val d = s.draft
                    val st = view.storedPlot(sheetId, d.id)
                    return if (st != null) android.graphics.RectF(st.x, st.y, st.x + st.w, st.y + st.h) else android.graphics.RectF(d.x, d.y, d.x + d.w, d.y + d.h)
                }
                override fun down(x: Float, y: Float, tol: Float) {
                    downHit = uniffi.n0te_ffi.plotHit(s.draft, x, y, tol)
                    s.down(x, y, downHit, tol)
                }
                override fun move(x: Float, y: Float) = s.move(x, y)
                override fun up(x: Float, y: Float, tap: Boolean) {
                    s.up()
                    if (tap) s.tap(x, y, downHit)
                }
                override fun pinch(k: Float, cx: Float, cy: Float) = s.pinch(k, cx, cy)
                override fun end() = s.settle()
            }
            s.choose(GTool.MOVE)
            graphHome = view.camera()
        }

        /** Done: the edited graph is stored (one step to undo), in its box as it is now. */
        fun finishGraph(keep: Boolean) {
            val s = graph ?: return
            // Back into its box on the page (it may have been edited in the whole room).
            graphBox(s)?.let { s.toPage(it) }
            if (keep) {
                val stored = view.storedPlot(s.sheetId, s.draft.id)
                if (stored != null) {
                    val d = s.draft.copy(x = stored.x, y = stored.y, w = stored.w, h = stored.h)
                    if (d != stored) model?.setPlot(s.sheetId, d)
                }
            }
            s.keys.active = null
            graph = null
            view.graph = null
            view.plotDraft = null
            graphHome?.let { view.setCamera(it) }
            graphHome = null
        }

        /**
         * The selected handwriting read as a function (on the laptop, like LaTeX) and drawn: into a
         * coordinate system next to it, or a new one beside it.
         */
        fun graphFromSelection() {
            val sel = selection ?: return
            if (sel.multi) { flash("Graph: bitte nur auf einer Seite auswählen"); return }
            val bounds = android.graphics.RectF(sel.bounds)
            // A new row of the graph nearest to it (or a new graph beside it); false: it doesn't read as one.
            fun place(expr: String): Boolean {
                val near = nearestPlot(sel.sheetId, bounds)
                if (near != null) {
                    val withIt = runCatching { uniffi.n0te_ffi.plotAdd(near, expr) }.getOrElse { return false }
                    startGraph(sel.sheetId, near, false)
                    graph?.set(withIt)
                } else {
                    if (runCatching { uniffi.n0te_ffi.plotAdd(Plots.fresh(0f, 0f, 0f, 0f, uniffi.n0te_ffi.FfiBackground.BLANK, 0f), expr) }.isFailure) return false
                    view.insertPlotBeside(sel.sheetId, bounds, expr, Plots.nextColor(emptyList())) { id, p -> startGraph(id, p, false) }
                }
                flash("In den Graphen: $expr")
                return true
            }
            // The tablet's own reading of the lines it is in (holding one word of "y = 2x + 1" is enough).
            fun readHere(why: String?) {
                model?.readText(sel.sheetId, sel.ids) { text ->
                    val expr = uniffi.n0te_ffi.plotFromHandwriting(text)
                    when {
                        text.isBlank() -> flash(why ?: if (Handwriting.ready) "Graph: die Schrift ist noch nicht gelesen, gleich noch einmal" else "Graph: Handschrift lesen ist aus (Einstellungen › Handschrift)")
                        !place(expr) -> flash("Graph: „$text“ ist keine Funktion")
                    }
                }
            }
            // The laptop reads formulas best (LaTeX); without it, or when its reading doesn't fit, the tablet's.
            view.selectionPng { png ->
                if (closed) return@selectionPng
                val asked = png != null && SyncHub.requestLatex(png) { latex, _, error ->
                    if (closed) return@requestLatex
                    val expr = if (error == null) runCatching { uniffi.n0te_ffi.plotFromLatex(latex) }.getOrNull() else null
                    if (expr == null || !place(expr)) readHere(error?.let { "Graph: $it" })
                }
                if (asked) flash("Lese die Funktion … (auf dem Laptop)") else readHere(null)
            }
        }

        /** The coordinate system on [sheetId] nearest to [r] (page points), if one is close (beside it or around it). */
        fun nearestPlot(sheetId: String, r: android.graphics.RectF): uniffi.n0te_ffi.FfiPlot? {
            fun gap(p: uniffi.n0te_ffi.FfiPlot): Float {
                val dx = maxOf(p.x - r.right, r.left - (p.x + p.w), 0f)
                val dy = maxOf(p.y - r.bottom, r.top - (p.y + p.h), 0f)
                return kotlin.math.hypot(dx, dy)
            }
            return model?.sheets?.get(sheetId)?.images?.mapNotNull { it.plot }?.filter { gap(it) < 160f }?.minByOrNull { gap(it) }
        }

        /** Reads the selection's handwriting and opens the dialog with it (editable first). */
        fun selectionToText(sel: NotebookView.Selection) {
            if (readOnly) { flash("Nur lesen: hier wird nichts geändert"); return }
            if (!Handwriting.ready) { flash("„In Text“ braucht die Handschrift-Erkennung: Einstellungen › Handschrift durchsuchbar"); return }
            val m = model ?: return
            toTextReading = true
            toTextValue = androidx.compose.ui.text.input.TextFieldValue("")
            toText = ToText(sel.sheetId, android.graphics.RectF(sel.bounds), emptyList(), 0f)
            m.readLines(sel.sheetId, sel.ids) { r ->
                toTextReading = false
                if (toText?.sheetId != sel.sheetId) return@readLines
                if (r.lines.isEmpty()) { toText = null; flash("Keine Schrift erkannt"); return@readLines }
                toText = ToText(sel.sheetId, android.graphics.RectF(sel.bounds), r.read, r.lineHeight)
                val t = r.lines.joinToString("\n")
                toTextValue = androidx.compose.ui.text.input.TextFieldValue(t, androidx.compose.ui.text.TextRange(t.length))
            }
        }

        /** The text read from handwriting: edit it, then a text box where the writing was (and the writing away, if chosen). */
        @Composable
        fun ToTextDialog(t: ToText) {
            fun done() {
                val m = model ?: return
                val text = toTextValue.text.trim()
                toText = null
                if (text.isEmpty()) return
                // About as big as the writing (a line of handwriting is ~1.4× the font size).
                val size = (if (t.lineHeight > 0f) t.lineHeight / 1.4f else 12f).coerceIn(9f, 36f)
                val w = t.bounds.width().coerceAtLeast(160f)
                m.addTextBox(t.sheetId, t.bounds.left, t.bounds.top, w, size) { id -> m.setText(t.sheetId, id, text); m.commitPendingTexts() }
                if (toTextReplace && t.read.isNotEmpty()) m.deleteStrokes(t.sheetId, t.read)
                view.clearSelection()
                flash(if (toTextReplace) "Als Text · die Handschrift ist weg (rückgängig holt sie zurück)" else "Als Text daneben · die Handschrift bleibt")
            }
            Dialog(onDismissRequest = { toText = null }) {
                Column(Modifier.width(460.dp).panel().padding(vertical = 14.dp)) {
                    Section("In Text")
                    Text(if (toTextReading) "Die Handschrift wird gelesen …" else "So wurde es gelesen – hier korrigieren:", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                    Box(Modifier.padding(horizontal = 16.dp, vertical = 4.dp).fillMaxWidth().heightIn(min = 90.dp).clip(RoundedCornerShape(12.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(12.dp)) {
                        BasicTextField(toTextValue, { toTextValue = it }, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp), cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
                    }
                    Row(Modifier.fillMaxWidth().clickable { toTextReplace = !toTextReplace }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        CheckBox(toTextReplace)
                        Text("Handschrift ersetzen", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(start = 10.dp))
                    }
                    Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Spacer(Modifier.weight(1f))
                        Btn("Abbrechen", BtnKind.QUIET) { toText = null }
                        Pill("Als Text", primary = true) { if (!toTextReading) done() }
                    }
                }
            }
        }

        /** Marking the selected strokes as a heading: its words (the recogniser's reading to start with). */
        @Composable
        fun HeadingDialog(sheetId: String, ids: Set<String>) {
            val focus = remember { androidx.compose.ui.focus.FocusRequester() }
            androidx.compose.runtime.LaunchedEffect(sheetId, ids) { focus.requestFocus() }
            val old = headingOld
            fun done() {
                if (old != null) model?.setHeadingText(sheetId, old, headingText.text.trim())
                else { model?.addHeading(sheetId, ids, headingText.text.trim()); flash("Überschrift: steht jetzt in der Gliederung") }
                headingFor = null
                view.clearSelection()
            }
            Dialog(onDismissRequest = { headingFor = null }) {
                Column(Modifier.width(420.dp).panel().padding(vertical = 14.dp)) {
                    Section("Überschrift")
                    Text("So steht sie in der Gliederung (und wird gefunden):", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                    Box(Modifier.padding(horizontal = 16.dp, vertical = 4.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(12.dp)) {
                        if (headingText.text.isEmpty()) Text(if (Handwriting.ready) "Wird gelesen … oder selbst eintippen" else "Wie heißt sie?", color = Ui.Muted, fontSize = 15.sp)
                        BasicTextField(headingText, { headingText = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp), cursorBrush = SolidColor(Ui.Red),
                            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { done() }),
                            modifier = Modifier.fillMaxWidth().focusRequester(focus))
                    }
                    Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (old != null) Pill("Keine Überschrift") { model?.removeHeading(sheetId, old); headingFor = null; view.clearSelection() }
                        Spacer(Modifier.weight(1f))
                        Btn("Abbrechen", BtnKind.QUIET) { headingFor = null }
                        Pill(if (old != null) "OK" else "Als Überschrift", primary = true) { done() }
                    }
                }
            }
        }

        fun nodeOf(r: FfiOutlineRow) = OutlineDrop.nodeOf(r)
        fun depthOf(r: FfiOutlineRow) = OutlineDrop.depthOf(r)
        fun subtreeOf(node: String?): Set<String> = OutlineDrop.subtree(rows, node)

        fun computeDrop(node: String, indent: Float): Drop? =
            when (val d = OutlineDrop.compute(rows, rowBounds, node, dragX - dragStartX, dragY, indent * 1.8f)) {
                is OutlineDrop.Target.Gap -> Drop.Gap(d.parent, d.index, d.depth, d.lineY)
                is OutlineDrop.Target.Into -> Drop.Into(d.group)
                null -> null
            }

        fun finishDrag(commit: Boolean) {
            val node = dragNode ?: return
            val target = drop
            val moved = dragMoved
            val beside = besideSheet
            dragNode = null; dragMoved = false; drop = null; besideSheet = null; ghost = null
            if (!moved || !commit) return // held without moving: the quick actions stay
            held = null
            // Dropped on the other pane (or the right of the screen): opens there.
            if (beside != null) { openBeside(this, nbId, beside); return }
            val m = model ?: return
            when (target) {
                is Drop.Gap -> m.moveNode(node, target.parent, target.index)
                is Drop.Into -> {
                    m.moveNode(node, target.group, Int.MAX_VALUE)
                    val g = rows.firstOrNull { nodeOf(it) == target.group } as? FfiOutlineRow.Group
                    flash("In „${g?.title?.ifBlank { "Gruppe" } ?: "Gruppe"}“ verschoben")
                }
                null -> {}
            }
        }

        @Composable
        fun OutlineRow(r: FfiOutlineRow, n: Int, dimmed: Boolean) {
            val node = nodeOf(r)
            val depth = depthOf(r)
            val haptic = androidx.compose.ui.platform.LocalHapticFeedback.current
            val slop = androidx.compose.ui.platform.LocalViewConfiguration.current.touchSlop
            val isDragged = dragNode == node && dragMoved
            val isInto = (drop as? Drop.Into)?.group == node && dragNode != null && dragMoved
            val isHeld = held == node && !dragMoved
            val title = when (r) { is FfiOutlineRow.Group -> r.title; is FfiOutlineRow.Sheet -> r.title }
            Column(
                Modifier.fillMaxWidth()
                    .onGloballyPositioned { c -> val y = c.positionInParent().y; rowBounds[node] = y to (y + c.size.height); rowRoot[node] = c.positionInRoot() }
                    .pointerInput(r) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val long = awaitLongPressOrCancellation(down.id)
                            if (long == null) {
                                // A plain tap: open the page / fold the group.
                                val up = currentEvent.changes.firstOrNull { it.id == down.id }
                                if (inlineRename != node && up != null && up.changedToUpIgnoreConsumed() && !up.isConsumed && (up.position - down.position).getDistance() < slop) {
                                    held = null
                                    confirmDelete = null
                                    val picked = picking
                                    if (picked != null && r is FfiOutlineRow.Sheet) { picking = if (node in picked) picked - node else picked + node; pickDelete = false; return@awaitEachGesture }
                                    when (r) {
                                        is FfiOutlineRow.Group -> model?.setCollapsed(r.node, !r.collapsed)
                                        is FfiOutlineRow.Sheet -> view.jumpTo(r.sheetId)
                                    }
                                }
                                return@awaitEachGesture
                            }
                            // Read-only guests: no quick actions, no moving pages (nor while picking pages).
                            if (readOnly || picking != null) return@awaitEachGesture
                            haptic.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.LongPress)
                            held = node; confirmDelete = null; inlineRename = null
                            dragNode = node; dragMoved = false
                            dragStartX = long.position.x; dragX = dragStartX
                            dragStartY = (rowBounds[node]?.first ?: 0f) + long.position.y; dragY = dragStartY
                            val ok = drag(long.id) { change ->
                                change.consume()
                                dragX = change.position.x
                                dragY = (rowBounds[node]?.first ?: 0f) + change.position.y
                                if (!dragMoved && (kotlin.math.abs(dragY - dragStartY) > slop || kotlin.math.abs(dragX - dragStartX) > slop * 2)) dragMoved = true
                                // A page pulled far to the right: open it beside instead of moving it.
                                val at = (rowRoot[node] ?: androidx.compose.ui.geometry.Offset.Zero) + change.position
                                besideSheet = if (dragMoved && r is FfiOutlineRow.Sheet && inBesideZone(at.x, at.y)) r.sheetId else null
                                ghost = if (besideSheet != null && r is FfiOutlineRow.Sheet) r to at else null
                                if (dragMoved) drop = if (besideSheet != null) null else computeDrop(node, OUT_INDENT.dp.toPx())
                            }
                            finishDrag(commit = ok)
                        }
                    }
                    .graphicsLayer {
                        if (isDragged) { translationY = dragY - dragStartY; shadowElevation = 12f; alpha = 0.95f }
                        else if (dimmed) alpha = 0.35f
                    }
                    .treeGuides(depth)
                    .padding(horizontal = 6.dp).clip(RoundedCornerShape(10.dp))
                    .background(
                        when {
                            isDragged -> Ui.Elevated
                            isInto -> Ui.Red.copy(alpha = 0.28f)
                            isHeld -> Ui.Elevated
                            picking?.contains(node) == true -> Ui.Red.copy(alpha = 0.22f)
                            r is FfiOutlineRow.Sheet && n == currentPage -> Ui.Elevated
                            else -> Color.Transparent
                        }
                    )
                    // The page in view: a red edge at the start of its row.
                    .drawBehind { if (r is FfiOutlineRow.Sheet && n == currentPage) drawRect(Ui.Red, size = androidx.compose.ui.geometry.Size(3.dp.toPx(), size.height)) }
            ) {
                val here = r is FfiOutlineRow.Sheet && n == currentPage
                Row(Modifier.fillMaxWidth()
                    .padding(start = (OUT_BASE - 6 + depth * OUT_INDENT).dp, end = 8.dp, top = if (r is FfiOutlineRow.Group) 9.dp else 6.dp, bottom = if (r is FfiOutlineRow.Group) 9.dp else 6.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    when (r) {
                        is FfiOutlineRow.Group -> {
                            // The arrow turns when the group folds/unfolds.
                            val turn by androidx.compose.animation.core.animateFloatAsState(if (r.collapsed) 0f else 90f, label = "fold")
                            Box(Modifier.width(16.dp).graphicsLayer { rotationZ = turn }, contentAlignment = Alignment.Center) { Chevron(Ui.Red, 15.dp) }
                            Box(Modifier.padding(start = 6.dp, end = 8.dp)) { GlyphIcon(Glyph.FOLDER, Ui.Chalk.copy(alpha = 0.8f), 17.dp) }
                        }
                        // Upright and wide pages alike fill a near-square box.
                        is FfiOutlineRow.Sheet -> Box(Modifier.padding(end = 10.dp)) { PageThumb(r, 34.dp, current = here, box = true, boxRatio = 1.1f) }
                    }
                    if (inlineRename == node) {
                        InlineTitle(node, title)
                    } else when (r) {
                        is FfiOutlineRow.Group -> {
                            Text(title.ifBlank { "Gruppe" }, color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                            // How many pages, in a small pill.
                            Text("${r.count}", color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont,
                                modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(Ui.Elevated).padding(horizontal = 7.dp, vertical = 2.dp))
                        }
                        is FfiOutlineRow.Sheet -> {
                            // Its name (else "Seite 3"), under it the number and what else it has.
                            val own = pageName(r)
                            val generic = own == "Seite"
                            Column(Modifier.weight(1f)) {
                                Text(if (generic) "Seite $n" else own, color = Ui.Chalk, fontSize = 13.5.sp, fontWeight = if (here) FontWeight.SemiBold else FontWeight.Normal,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val meta = listOfNotNull(if (generic) null else "Seite $n",
                                    r.left.size.takeIf { it > 0 }?.let { "$it links" }, r.right.size.takeIf { it > 0 }?.let { "$it rechts" })
                                if (meta.isNotEmpty()) Text(meta.joinToString(" · "), color = if (here) Ui.Red else Ui.Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (r.node in marks) Box(Modifier.padding(start = 6.dp)) { GlyphIcon(Glyph.MARK, Ui.Red, 15.dp) }
                            // Picking: a ring, ticked when picked.
                            picking?.let { picked ->
                                Box(Modifier.padding(start = 8.dp).size(20.dp).clip(CircleShape).background(if (r.node in picked) Ui.Red else Color.Transparent).border(1.5.dp, if (r.node in picked) Ui.Red else Ui.Muted, CircleShape), contentAlignment = Alignment.Center) {
                                    if (r.node in picked) GlyphIcon(Glyph.CHECK, Ui.Black, 13.dp)
                                }
                            }
                        }
                    }
                }
                // Held and let go without moving it: its menu at the row, the same as the page chip's (PageMenus.kt).
                if (held == node && dragNode == null && inlineRename != node) RowMenu({ held = null }) {
                    when (r) {
                        is FfiOutlineRow.Sheet -> PageMenuBody(outlineRef(r, n), outline = true, readOnly = readOnly, host = pageHost, rename = { nd, _ -> inlineRename = nd }, close = { held = null })
                        is FfiOutlineRow.Group -> GroupMenuBody(MenuGroup(r.node, r.title, r.count.toInt(), r.collapsed), pageHost, rename = { nd, _ -> inlineRename = nd }, close = { held = null })
                    }
                }
            }
        }

        /** An outline row's page as its menu sees it. */
        fun outlineRef(r: FfiOutlineRow.Sheet, n: Int) = MenuPage(r.node, r.sheetId, r.spec, n, "$n", 0, pageName(r))

        @Composable
        fun QuickBtn(g: Glyph, label: String, danger: Boolean = false, onClick: () -> Unit) {
            Row(
                Modifier.clip(RoundedCornerShape(10.dp)).background(if (danger) Ui.Red else Ui.Black).border(1.dp, if (danger) Ui.Red else Ui.Border, RoundedCornerShape(10.dp))
                    .clickable(onClick = onClick).padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                GlyphIcon(g, if (danger) Ui.OnAccent else Ui.Chalk, 14.dp)
                Text(label, color = if (danger) Ui.OnAccent else Ui.Chalk, fontSize = 11.sp, modifier = Modifier.padding(start = 4.dp))
            }
        }

        /** The title as a text field (Enter or ✓ saves). */
        @Composable
        fun androidx.compose.foundation.layout.RowScope.InlineTitle(node: String, title: String) {
            var tf by remember(node) { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(title, androidx.compose.ui.text.TextRange(0, title.length))) }
            val focus = remember { androidx.compose.ui.focus.FocusRequester() }
            val save = { val t = tf.text.trim(); if (t != title) model?.rename(node, t); inlineRename = null; held = null }
            BasicTextField(
                tf, { tf = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { save() }),
                modifier = Modifier.weight(1f).clip(RoundedCornerShape(8.dp)).background(Ui.Black).border(1.dp, Ui.Red, RoundedCornerShape(8.dp))
                    .padding(horizontal = 8.dp, vertical = 6.dp).focusRequester(focus)
            )
            Box(Modifier.padding(start = 6.dp).size(30.dp).clip(CircleShape).background(Ui.Red).clickable { save() }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CHECK, Ui.OnAccent, 16.dp) }
            androidx.compose.runtime.LaunchedEffect(node) { focus.requestFocus() }
        }

        @Composable
        fun SelectionBar(modifier: Modifier) {
            @Suppress("UNUSED_VARIABLE") val t = tick
            Row(
                // In a narrow pane it scrolls sideways (it was cut off at the pane's edge).
                modifier.padding(horizontal = 10.dp).bar(24f).horizontalScroll(androidx.compose.foundation.rememberScrollState()).padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                // A coordinate system: edit it, or away with it.
                view.selectedPlot()?.let { (sheetId, plot) ->
                    LabeledBtn(Glyph.PLOT, "Bearbeiten") { startGraph(sheetId, plot, false) }
                    Box(Modifier.anchor("selsend")) { LabeledBtn(Glyph.SEND, "Senden") { menu = if (menu == "selsend") null else "selsend" } }
                    LabeledBtn(Glyph.TRASH, Ui.word("delete", "Löschen")) { view.deleteSelection() }
                    Divider()
                    IconBtn(Glyph.CHECK) { view.clearSelection() }
                    return@Row
                }
                Tools.inks.forEach { c -> Box(Modifier.size(22.dp).clip(CircleShape).background(Color(c)).clickable { view.recolorSelection(c) }) }
                Divider()
                // Copied: the bar closes; pasting is a finger held on the spot (hold menu).
                LabeledBtn(Glyph.COPY, Ui.word("copy", "Kopieren")) { copySelected(cut = false) { canPaste = true; view.clearSelection(); flash("Kopiert · zum Einfügen den Finger auf die Stelle halten") } }
                LabeledBtn(Glyph.CUT, "Ausschneiden") { copySelected(cut = true) { canPaste = true; flash("Ausgeschnitten · zum Einfügen den Finger auf die Stelle halten") } }
                LabeledBtn(Glyph.TRASH, Ui.word("delete", "Löschen")) { view.deleteSelection() }
                // The selection's area as a picture: Bilder/n0te, then the share sheet.
                LabeledBtn(Glyph.PICTURE, "Als Bild") { view.pictureOfSelection { bmp -> if (bmp == null) flash("Hier ist nichts für ein Bild") else savePicture({ SavePicture.png(bmp) }, "image/png") } }
                Divider()
                // 0.53.0: the rest (send, into text, LaTeX, heading, straighten, line, arrowheads,
                // graph, video) in a small menu at the button: the bar fits without scrolling.
                Box(Modifier.anchor("selmore")) { LabeledBtn(Glyph.MORE, "Mehr") { menu = if (menu == "selmore") null else "selmore" } }
                Divider()
                IconBtn(Glyph.CHECK) { view.clearSelection() }
            }
        }

        /**
         * The selection's "Mehr" (0.53.0): only what applies to this selection ([SelectionMenu]);
         * "Senden an", the line and the arrowheads open smaller menus in its place.
         */
        @Composable
        fun SelMoreMenu() {
            var sub by remember { mutableStateOf("") }
            val sel = selection ?: return
            when (sub) {
                "send" -> { MenuBack("Senden an") { sub = "" }; SendTargets() }
                "line" -> { MenuBack("Linie") { sub = "" }; LineChoices() }
                "arrows" -> { MenuBack("Pfeil") { sub = "" }; ArrowChoices() }
                else -> {
                    val dashable = remember(sel) { view.selectionLine().dashable > 0 }
                    val near = remember(sel) { !sel.multi && nearestPlot(sel.sheetId, android.graphics.RectF(sel.bounds)) != null }
                    // pkg2 V: written while a video ran (or a chip, a still): to that place in the video.
                    val at = remember(sel) { if (sel.multi) null else runCatching { model?.sheets?.get(sel.sheetId)?.handle?.videoTimeOf(sel.ids.toList()) }.getOrNull() }
                    for (key in SelectionMenu.more(single = !sel.multi, dashable = dashable, nearGraph = near, video = at != null)) {
                        val title = SelectionMenu.title(key)
                        val g = SelectionMenu.glyph(key)
                        if (key == "latex" && Friends.any && !sel.multi) MenuRow(Glyph.PEOPLE, "An Freunde schicken") { menu = null; friendSelection(sel) }
                        when (key) {
                            "-" -> MenuLine()
                            "send", "line", "arrows" -> MenuSub(g, title) { sub = key }
                            // Handwriting → text: read line by line, edited in a dialog, a text box in its place.
                            "text" -> MenuRow(g, title) { menu = null; selectionToText(sel) }
                            "latex" -> MenuRow(g, title) { menu = null; recognizeSelection() }
                            "heading" -> MenuRow(g, title) { menu = null; headingFromSelection(sel) }
                            // Slanted lines of handwriting onto the level.
                            "straighten" -> MenuRow(g, title) {
                                menu = null
                                if (readOnly) flash("Nur lesen: hier wird nichts geändert")
                                else model?.straighten(sel.sheetId, sel.ids) { n -> view.clearSelection(); flash(when (n) { 0 -> "Schon gerade"; 1 -> "1 Zeile gerade gerückt"; else -> "$n Zeilen gerade gerückt" }) }
                            }
                            // Handwriting next to a graph (f(x) = x², y = 2x + 1) goes into it as a new row.
                            "into_graph", "graph" -> MenuRow(g, title) { menu = null; graphFromSelection() }
                            "video" -> MenuRow(g, title) { menu = null; at?.let { ensurePlayer().jump(nbId, it.video, it.t) } }
                        }
                    }
                }
            }
        }

        /** "Als Überschrift": already a heading → its words; else the recogniser's reading (selected: typing replaces it). */
        fun headingFromSelection(sel: NotebookView.Selection) {
            headingText = androidx.compose.ui.text.input.TextFieldValue("")
            headingOld = null
            headingFor = sel.sheetId to sel.ids
            fun offer(t: String) { if (headingText.text.isEmpty()) headingText = androidx.compose.ui.text.input.TextFieldValue(t, androidx.compose.ui.text.TextRange(0, t.length)) }
            model?.headingOf(sel.sheetId, sel.ids) { old ->
                if (old != null) { headingOld = old.id; offer(old.text) }
                else model?.readText(sel.sheetId, sel.ids) { t -> offer(t) }
            }
        }

        /** Menu of a group, opened from its title in the page column (PageMenus.kt). */
        @Composable
        fun GroupMenu() {
            val h = groupMenu ?: return
            GroupMenuBody(MenuGroup(h.node, h.title, h.count, h.collapsed), pageHost, rename = { node, old -> renaming = node to old }, close = { menu = null })
        }

        /** "3 / 12": tap for the page menu (paper, rename, move). */
        /** Icon with a small label underneath (selection actions). */
        @Composable
        fun LabeledBtn(g: Glyph, label: String, onClick: () -> Unit) {
            Column(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(horizontal = 6.dp, vertical = 2.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                GlyphIcon(g, Ui.Chalk, 20.dp)
                Text(label, color = Ui.Muted, fontSize = 10.sp, maxLines = 1)
            }
        }

        /** Eraser (264 dp, 0.53.0): whole strokes or an area; its size, or automatic (then the slider rests). */
        @Composable
        fun EraserMenu() {
            var area by this@NotebookActivity::eraserArea
            var auto by remember { mutableStateOf(Settings.eraserAuto) }
            var size by remember { mutableStateOf(Settings.eraserSize) }
            MenuSeg(listOf("Ganze Striche", "Bereich"), if (area) 1 else 0) { i -> area = i == 1; Settings.set("eraser_mode", if (area) "area" else "stroke") }
            // MenuSlider's row, the slider resting while the size is automatic.
            Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).padding(horizontal = 14.dp).alpha(if (auto) 0.4f else 1f), verticalAlignment = Alignment.CenterVertically) {
                Text("Größe", color = Ui.Chalk, fontSize = 13.sp, maxLines = 1, modifier = Modifier.width(66.dp))
                N0Slider(size, { size = it; Settings.set("eraser_size", it) }, 2f..60f, Modifier.weight(1f), enabled = !auto)
                Text("%.1f mm".format(size * 0.3528f), color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1,
                    textAlign = androidx.compose.ui.text.style.TextAlign.End, modifier = Modifier.width(60.dp))
            }
            MenuSwitch(null, "Automatische Größe", auto) { auto = it; Settings.set("eraser_auto", it) }
        }

        /** The masking tape's menu: open or cover every band, take the bands of the page in view off (only when it has some). */
        @Composable
        fun TapeMenu() {
            MenuRow(Glyph.UNLOCK, "Alle aufdecken") { menu = null; view.setAllTapes(true) }
            MenuRow(Glyph.TAPE, "Alle abdecken") { menu = null; view.setAllTapes(false) }
            val p = view.focusedSheet()
            val here = p?.let { model?.sheets?.get(it.sheetId)?.tapes }.orEmpty()
            if (p != null && here.isNotEmpty()) MenuRow(Glyph.TRASH, "Bänder hier entfernen", danger = true, trailing = { MenuNote("${here.size}") }) {
                menu = null
                model?.removeTapes(p.sheetId, here.map { it.id }); flash(if (here.size == 1) "Band entfernt" else "${here.size} Bänder entfernt")
            }
        }

        @Composable
        fun PageChip(modifier: Modifier) {
            if (pageCount == 0) return
            Text("$currentPage / $pageCount", color = if (menu == "page") Ui.Black else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont,
                modifier = modifier.anchor("page").clip(RoundedCornerShape(12.dp)).background(if (menu == "page") Ui.Chalk else Ui.Chip)
                    .clickable { pageFor = null; menu = if (menu == "page") null else "page" }.padding(horizontal = 10.dp, vertical = 5.dp))
        }

        /** The sheet in focus (main page, side sheet or board) or the one held (hold menu › Seite): its menu (PageMenus.kt). */
        @Composable
        fun PageMenu() {
            val p = pageFor?.let { n -> model?.placed?.firstOrNull { it.node == n } } ?: view.focusedSheet() ?: return
            val name = rows.firstNotNullOfOrNull { r -> (r as? FfiOutlineRow.Sheet)?.takeIf { it.node == p.node }?.let { pageName(it) } } ?: ""
            PageMenuBody(MenuPage(p.node, p.sheetId, p.spec, p.number, p.label, p.side, name), outline = false, readOnly = readOnly, host = pageHost,
                rename = { node, old -> renaming = node to old }, close = { menu = null; pageFor = null })
            if (Friends.any) { MenuLine(); MenuRow(Glyph.PEOPLE, "An Freunde schicken") { menu = null; pageFor = null; friendPage(p) } }
        }

        /** What the page and group menus do in this pane (PageMenus.kt). */
        val pageHost = object : PageMenuHost {
            override val outlineRows get() = rows
            override val mainPages get() = model?.placed?.count { it.side == 0 } ?: 0
            // This page beside what the laptop shows (a split there); not in someone else's notebook.
            override val laptopName get() = SyncHub.laptop?.takeIf { it.online && SyncHub.joinedRole(nbId) == null }?.name
            override fun isMarked(node: String) = node in marks
            override fun mark(node: String, on: Boolean) { if (on) Sounds.play("saved"); model?.setMarked(node, on) }
            override fun beside(sheetId: String) = openBeside(this@Pane, nbId, sheetId)
            override fun onLaptop(sheetId: String) {
                val l = SyncHub.laptop ?: return
                SyncHub.requestOpenBeside(l.id, nbId, sheetId)
                flash("${l.name} zeigt die Seite daneben")
            }
            override fun delete(node: String, what: String) = deleteWithUndo(node, what)
            override fun turn(nodes: List<String>, quarters: Int) = turnPages(nodes, quarters)
            override fun move(node: String, how: String) { model?.move(node, how) }
            override fun setPaper(node: String, bg: FfiBackground, spacing: Float) { model?.setPaper(listOf(node), bg, spacing) }
            override fun resize(node: String, w: Float, h: Float, done: () -> Unit) = this@Pane.resize(listOf(node), w, h, done)
            override fun toAll(bg: FfiBackground?, spacing: Float, w: Float, h: Float) {
                val m = model ?: return
                m.allPlainSheetNodes { nodes ->
                    // A text page passes on its format only: its "paper" would turn every page into text.
                    if (bg != null) m.setPaper(nodes, bg, spacing)
                    this@Pane.resize(nodes, w, h) { flash("${if (bg == null) "Format" else "Papier und Format"} für ${nodes.size} Seiten übernommen") }
                }
            }
            override fun toPages(node: String, sheetId: String) { boardPages = node to sheetId }
            override fun fold(group: String, fold: Boolean) { model?.setCollapsed(group, fold) }
            override fun newPageIn(group: String) { model?.addSheetIn(group, newSpec()) { view.showPage(it) } }
            override fun newGroupIn(group: String) { model?.addGroupIn(group, "Neue Gruppe") { node -> renaming = node to "Neue Gruppe" } }
        }

        /** A line width as pens are sold: "0,35 mm", "1,2 mm". */
        fun penMm(pt: Float): String { val mm = pt * 0.3528f; return if (mm < 1f) "%.2f mm".format(mm) else "%.1f mm".format(mm) }

        /** Slide mode (Slides.kt): presenting or editing, the slide shown. */
        var slides by mutableStateOf<Slides.State?>(null)
        /** Presenting: where the view put the slide and its controls (NotebookView.stage). */
        var stage by mutableStateOf<uniffi.n0te_ffi.FfiStage?>(null)
        /** Presenting: finger taps on the slide (they bring faded controls back). */
        var presentWake by mutableIntStateOf(0)

        /** How a presented slide fills the screen (kept in the settings); the slide fits anew. */
        fun setSlideFit(f: String) {
            Settings.set("slides_fit", f); tick++
            panes.forEach { p -> p.view.slideFit = f; if (p.slides?.present == true) p.view.fitSlide() }
        }

        /** "Knöpfe ausblenden" on or off (kept in the settings). */
        fun setSlideHide(h: Boolean) {
            Settings.set("slides_hide", h); tick++
            panes.forEach { p -> p.view.slideHide = h; if (p.slides?.present == true) p.view.fitSlide() }
        }

        /**
         * Presenting started from the normal view (not from slide mode): where the view was and its lock.
         * "Verkleinern" goes back there instead of into slide mode (1.0: it used to stay in slide mode).
         */
        private var beforePresent: Pair<String?, NotebookView.Lock>? = null

        /** Slide mode on, at the page in view; [present]: immersive, without bars. */
        fun startSlides(present: Boolean) {
            val m = model ?: return
            val list = Slides.list(m.placed, Slides.sides)
            val sheet = slides?.sheet ?: view.focusedSheet()?.sheetId?.takeIf { it in list } ?: view.currentSheet()?.sheetId?.takeIf { it in list } ?: list.firstOrNull() ?: return
            val was = slides
            if (was == null) beforePresent = if (present) view.cameraState() to lock else null
            slides = Slides.State(present, sheet)
            menu = null
            if (lock != NotebookView.Lock.NONE) applyLock(NotebookView.Lock.NONE)
            view.onSlideSwipe = { turnSlide(it) }
            view.onPresentTap = { presentWake++ }
            view.onStage = { stage = it }
            view.slideFit = Slides.fit
            view.slideHide = Slides.hide
            showSlide(sheet)
            if (present != (was?.present == true)) presentPane(this, present)
            view.presenting = present
            if (present && was?.present != true) flash("Präsentation: wischen oder links/rechts tippen blättert, ✕ beendet")
        }

        /** From presenting back to editing ([keep]) or slide mode off. */
        fun stopSlides(keep: Boolean) {
            val s = slides ?: return
            if (s.present) presentPane(this, false)
            view.presenting = false
            val back = beforePresent
            beforePresent = null
            if (keep && back == null) { slides = s.copy(present = false); showSlide(s.sheet); return }
            slides = null
            view.slide = null
            if (view.board != null) view.exitBoard()
            // Presenting came from the normal view: back to the same place, zoom and lock.
            if (back != null) view.post {
                if (back.first?.let { view.restoreCamera(it) } != true) view.currentSheet()?.let { view.showPage(it.sheetId) }
                if (back.second != lock) applyLock(back.second)
            }
        }

        fun turnSlide(by: Int) {
            val s = slides ?: return
            val m = model ?: return
            Slides.step(Slides.list(m.placed, Slides.sides), s.sheet, by)?.let { showSlide(it); if (s.present) slideIn(by > 0) }
        }

        /** Presenting: the new slide comes in as the settings' "Übergang" says (core present::looks: moved, scaled, faded). */
        private var slideAnim: android.animation.ValueAnimator? = null
        fun slideIn(forward: Boolean) {
            val tr = Slides.transition
            slideAnim?.cancel()
            if (tr == "none") return
            val vertical = Slides.vertical
            val v = view
            // Strecken draws the view stretched by its own scale: the change runs on top of it and leaves it as it was.
            val bx = v.scaleX; val by = v.scaleY
            slideAnim = android.animation.ValueAnimator.ofFloat(0f, 1f).apply {
                duration = Slides.transitionMs
                interpolator = android.view.animation.LinearInterpolator()
                addUpdateListener { a ->
                    val l = uniffi.n0te_ffi.presentLooks(tr, a.animatedFraction, forward, vertical)
                    v.translationX = l[4] * v.width; v.translationY = l[5] * v.height
                    v.scaleX = bx * l[6]; v.scaleY = by * l[6]; v.alpha = l[7]
                }
                addListener(object : android.animation.AnimatorListenerAdapter() {
                    override fun onAnimationEnd(animation: android.animation.Animator) {
                        v.translationX = 0f; v.translationY = 0f; v.scaleX = bx; v.scaleY = by; v.alpha = 1f
                        v.updateStage() // the fit may have changed meanwhile (turned, another slide shape)
                    }
                })
                start()
            }
        }

        /** Shows slide [sheet] fitted (a board on its own, its content fitted); the view stays on it. */
        fun showSlide(sheet: String) {
            val p = model?.placed?.firstOrNull { it.sheetId == sheet } ?: return
            slides = slides?.copy(sheet = sheet)
            if (p.isBoard) { view.slide = null; view.enterBoard(p); return }
            if (view.board != null) view.exitBoard()
            view.slide = android.graphics.RectF(p.rect)
            view.post { view.fitSlide() }
        }

        /** The slide's place after the pages moved (added, folded); a slide that is gone gives way to the first. */
        fun slidesRelayout() {
            val s = slides ?: return
            val m = model ?: return
            val list = Slides.list(m.placed, Slides.sides)
            val sheet = if (s.sheet in list) s.sheet else list.firstOrNull() ?: return stopSlides(false)
            val p = m.placed.firstOrNull { it.sheetId == sheet } ?: return
            if (!p.isBoard && view.slide != p.rect) { view.slide = android.graphics.RectF(p.rect); if (sheet != s.sheet) showSlide(sheet) }
        }

        /** "In Seiten umwandeln …" open for a board: its node and sheet. */
        var boardPages by mutableStateOf<Pair<String, String>?>(null)

        /** Board [node] becomes pages: the view goes to the first; "Rückgängig" brings the board back. */
        fun convertBoard(node: String, sheet: String, w: Float, h: Float, bg: FfiBackground, spacing: Float) {
            val m = model ?: return
            m.boardToPages(node, sheet, w, h, bg, spacing) { r ->
                r.onSuccess { first ->
                    first?.let { view.showPage(it) }
                    undoSheet = sheet
                    undoLabel = "Board umgewandelt"
                    N0te.main.removeCallbacks(clearUndo)
                    N0te.main.postDelayed(clearUndo, 8000)
                }.onFailure { flash("Nicht umgewandelt: ${it.message}") }
            }
        }

        /** A size change waiting for "Trotzdem ändern": what would stick out, and the change itself. */
        var sizeWarning by mutableStateOf<Pair<uniffi.n0te_ffi.FfiOutside, () -> Unit>?>(null)

        /** Turns or resizes [nodes]; asks first when strokes, images or text would end up past the edge. */
        fun resize(nodes: List<String>, w: Float, h: Float, done: () -> Unit = {}) {
            val m = model ?: return
            m.outside(nodes, w, h) { o ->
                val apply = { m.setSize(nodes, w, h) { done() } }
                if (o == null || o.pages == 0u) apply() else sizeWarning = o to apply
            }
        }

        @Composable
        fun SizeWarning(o: uniffi.n0te_ffi.FfiOutside, apply: () -> Unit) {
            androidx.compose.ui.window.Dialog(onDismissRequest = { sizeWarning = null }) {
                N0teType {
                    Column(Modifier.width(480.dp).panel().verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Heading("Nicht alles passt auf die Seite", 20.sp)
                        val where = if (o.pages > 1u) " (auf ${o.pages} Seiten)" else ""
                        Text("${o.text} ${if (o.strokes + o.images + o.texts == 1u) "ragt" else "ragen"} dann über den Rand$where und " +
                            "${if (o.strokes + o.images + o.texts == 1u) "wird" else "werden"} abgeschnitten, auch im PDF.",
                            color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp)
                        Text("Gelöscht wird nichts: wird die Seite wieder größer, ist alles wieder da.", color = Ui.Muted, fontSize = 13.sp)
                        Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.End) {
                            Btn("Abbrechen", BtnKind.QUIET) { sizeWarning = null }
                            Spacer(Modifier.width(8.dp))
                            Btn("Trotzdem ändern", BtnKind.PRIMARY) { sizeWarning = null; apply() }
                        }
                    }
                }
            }
        }

        /** A paper spacing as you'd measure it: "5,0 mm" (1 pt = 0.3528 mm). */
        fun mmText(pt: Float) = "%.1f mm".format(pt * 0.3528f)

        @Composable
        fun Note(text: String) {
            Text(text, color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 8.dp))
        }

        // --- guests ---------------------------------------------------------------------------

        /** As a guest with read-only rights: nothing here changes the pages. */
        var readOnly by mutableStateOf(false)
        /** Which page each guest looks at (from their presence). */
        var guestPages by mutableStateOf<Map<String, String>>(emptyMap())
        /** pkg2 Q: the "Quellen" dialog with the notebook's sources. */
        var quellen by mutableStateOf<List<uniffi.n0te_ffi.FfiCited>?>(null)

        fun applyReadOnly() {
            val id = nbId
            readOnly = SyncHub.joinedRole(id)?.role == uniffi.n0te_ffi.FfiRole.READ
            view.readOnly = readOnly
            if (readOnly && loupe) { view.closeLoupe(); loupe = false }
        }

        @Composable
        fun ReadOnlyNote() {
            val id = nbId
            val j = SyncHub.joinedRole(id)
            Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(Glyph.LOCK, Ui.Muted, 18.dp)
                Text("Nur lesen · geteilt von ${j?.ownerName ?: "jemandem"}", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(start = 8.dp))
            }
        }

        /** Owner: "● 2 Gäste" (who's in this notebook); guest: whose notebook it is. Tap: the overview. */
        @Composable
        fun GuestChip() {
            // Our rights can arrive after opening (the engine's status) or change: follow them.
            androidx.compose.runtime.LaunchedEffect(SyncHub.joined) { applyReadOnly() }
            val id = nbId
            val here = SyncHub.guests.filter { it.notebook == id }
            val host = SyncHub.joinedRole(id)
            // Someone at the door: the chip says so in the signal colour.
            val knocking = SyncHub.waiting.filter { it.notebook == id }
            if (knocking.isNotEmpty()) {
                Text(Voice.cased(if (knocking.size == 1) "● ${knocking[0].name} wartet" else "● ${knocking.size} warten"), color = Ui.OnAccent, fontSize = 12.sp, fontFamily = Voice.metaFont, fontWeight = FontWeight.Bold,
                    modifier = Modifier.anchor("guests").clip(RoundedCornerShape(12.dp)).background(Ui.Red).clickable { menu = if (menu == "guests") null else "guests" }.padding(horizontal = 10.dp, vertical = 5.dp))
                return
            }
            val text = when {
                host != null -> (if (host.online) "● " else "○ ") + "Gast bei ${host.ownerName}"
                here.size == 1 -> "● ${here[0].name}"
                here.isNotEmpty() -> "● ${here.size} Gäste"
                else -> return
            }
            val open = menu == "guests"
            Text(Voice.cased(text), color = if (open) Ui.Black else if (host == null || host.online) Ui.Chalk else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont,
                modifier = Modifier.anchor("guests").clip(RoundedCornerShape(12.dp)).background(if (open) Ui.Chalk else Ui.Chip).clickable { menu = if (open) null else "guests" }.padding(horizontal = 10.dp, vertical = 5.dp))
        }

        /** Last known view of every device that showed one (jump to a guest / the owner). */
        val lastViews = HashMap<String, Pair<String, android.graphics.RectF>>()

        /** Runs an engine call in the background; failures show as a short message. */
        fun guestCall(fail: String, then: () -> Unit = {}, call: (uniffi.n0te_ffi.SyncEngine) -> Unit) {
            val e = SyncHub.engine ?: return flash("Sync startet noch …")
            N0te.background({ call(e) }) { r ->
                r.onFailure { flash("$fail: ${it.message}") }
                SyncHub.refreshGuests()
                then()
            }
        }

        /** As a guest: the owner leads this view (its device id): followed, the hand can't end it. */
        var ledBy by mutableStateOf<String?>(null)

        /** The owner leads this view ([by]) or let go: followed and locked, or back to what was before. */
        fun applyLead(by: String?) {
            val was = ledBy
            if (was == by) return
            ledBy = by
            view.followLocked = by != null
            view.followDevice = by ?: following?.takeIf { mainPane === this || it == was }
            if (by != null) lastViews[by]?.let { view.followTo(it.first, it.second) }
            if (leads) flash(if (by != null) "${SyncHub.nameOf(by)} führt · deine Ansicht geht mit" else "${SyncHub.nameOf(was ?: "")} führt nicht mehr")
        }

        /** Whom this device leads in this notebook (the engine's; another own device may take over). */
        var leading by mutableStateOf(uniffi.n0te_ffi.FfiLeading(false, emptyList()))

        fun refreshLeading() {
            val e = SyncHub.engine ?: return
            val id = nbId
            N0te.background({ e.leading(id) }) { r -> r.getOrNull()?.let { leading = it } }
        }

        /** One guest (or everyone, [device] null) follows this view and can't end it, or is let go. */
        fun lead(device: String?, on: Boolean) {
            val id = nbId
            leading = if (device == null) leading.copy(all = on) else leading.copy(guests = if (on) leading.guests + device else leading.guests - device)
            guestCall("Folgen lassen fehlgeschlagen", then = { refreshLeading() }) { it.setLead(id, device, on) }
            flash(Follow.told(device?.let { SyncHub.nameOf(it) }, on))
            if (on) view.pushPresence()
        }

        /** Brings one guest (or all, [device] null) to where I look. */
        fun summon(device: String?) {
            val id = nbId
            val (sheet, rect) = view.currentView() ?: return
            menu = null
            guestCall("Holen fehlgeschlagen") { it.summon(id, device, sheet, rect.toList()) }
            flash(if (device == null) "Alle Gäste kommen zu dir" else "${SyncHub.nameOf(device)} kommt zu dir")
        }

        /** One row of the quick menu: title, small line, and an optional button on the right. */
        @Composable
        fun MenuRow(title: String, sub: String?, onClick: (() -> Unit)?, trailing: @Composable (() -> Unit)? = null) {
            Row(
                Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(start = 18.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f)) {
                    Text(title, color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    if (sub != null) Text(sub, color = Ui.Muted, fontSize = 11.sp)
                }
                trailing?.invoke()
            }
        }

        /** A person in the guests menu: the initial in a coloured circle, the name, a note at its end, what follows. */
        @Composable
        fun PersonRow(name: String, note: String?, onClick: (() -> Unit)?, under: Boolean = false, trailing: @Composable (() -> Unit)? = null) {
            Row(Modifier.fillMaxWidth().height(44.dp).then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(start = 12.dp, end = 10.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(28.dp).clip(CircleShape).background(Color(LibraryOrg.tagColor(name))), contentAlignment = Alignment.Center) {
                    Text(Follow.initial(name), color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
                // [under]: the note under the name (buttons at the end need the room).
                if (under) Column(Modifier.padding(start = 10.dp).weight(1f)) {
                    Text(name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (note != null) Text(note, color = Ui.Muted, fontSize = 11.sp, maxLines = 1)
                } else {
                    Text(name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
                    if (note != null) MenuNote(note)
                    Spacer(Modifier.weight(1f))
                }
                trailing?.invoke()
            }
        }

        /** A round icon button in a person's row (✓ in the accent: let in; ✕: not). */
        @Composable
        fun RoundBtn(g: Glyph, label: String, accent: Boolean, onClick: () -> Unit) {
            Box(Modifier.padding(start = 6.dp).size(30.dp).clip(CircleShape).background(if (accent) Ui.Red else Ui.Elevated).clickable(onClickLabel = label, onClick = onClick),
                contentAlignment = Alignment.Center) { GlyphIcon(g, if (accent) Ui.OnAccent else Ui.Chalk, 16.dp) }
        }

        /** Counts up with every move of the view (the notes' layer follows it). */
        var viewTick by mutableIntStateOf(0)

        fun labelOf(p: Placed) = if (p.isBoard) "Board" else "Seite ${p.label}"
        val zettel = ZettelPane(nbId, view, { labelOf(it) }) { chat, m -> side.open(chat); Friends.talk(chat).let { it.editing = null; it.reply = m } }

        /** Page [p] goes to a friend: whom and with which words is asked. */
        fun friendPage(p: Placed) = placeOf(nbId, title, p.sheetId, labelOf(p), emptyList(), view.pagePicture(p, 640)) { side.draft = FriendsDraft(it, FriendsDraft.Kind.PAGE) }

        /** What is selected goes to a friend as a cutting (the notebook keeps it). */
        fun friendSelection(sel: NotebookView.Selection) {
            val p = model?.placed?.firstOrNull { it.sheetId == sel.sheetId } ?: return
            val at = listOf(sel.bounds.left, sel.bounds.top)
            view.pictureOfSelection { bmp -> placeOf(nbId, title, p.sheetId, labelOf(p), at, bmp) { view.clearSelection(); side.draft = FriendsDraft(it, FriendsDraft.Kind.CUTTING) } }
        }

        /** A note for a friend at [x], [y] of page [p]. */
        fun friendNote(p: Placed, x: Float, y: Float, chat: String = "") {
            side.draft = FriendsDraft(uniffi.n0te_ffi.FriendPart.Place(notebook = nbId, sheet = p.sheetId, at = listOf(x, y), title = title, label = labelOf(p), picture = ByteArray(0), here = true), FriendsDraft.Kind.NOTE, chat)
        }

        /** To page [sheet], and the spot asked for lights up (a jump from a conversation). */
        fun friendJump(sheet: String) {
            val s = FriendsSpot.next?.takeIf { it.notebook == nbId }
            FriendsSpot.next = null
            val id = s?.sheet ?: sheet
            if (id.isEmpty()) return
            if (model?.placed?.none { it.sheetId == id } != false) return flash("Die Stelle gibt es nicht mehr")
            view.showPage(id, animate = false)
            if (s != null) view.post { view.showSpot(id, android.graphics.RectF(s.x, s.y, s.x + 150f, s.y + 70f)) }
        }

        /** What the conversation beside this notebook can take from it (FriendsSide.kt). */
        val friendly = object : FriendsBeside {
            override val id get() = nbId
            override val title get() = this@Pane.title
            override val label get() = view.currentSheet()?.let { labelOf(it) } ?: ""
            override fun page(done: (uniffi.n0te_ffi.FriendPart.Place?) -> Unit) {
                val p = view.focusedSheet() ?: return done(null)
                placeOf(nbId, title, p.sheetId, labelOf(p), emptyList(), view.pagePicture(p, 640), done)
            }
            override fun cutting(done: (uniffi.n0te_ffi.FriendPart.Place) -> Unit) {
                val was = Triple(tool, selectMode, Settings.selectMode)
                selectMode = "snip"; Settings.set("select_mode", "snip"); tool = NotebookView.Tool.LASSO; applyTools(); tick++
                flash("Ausschnitt: ein Rechteck aufziehen")
                // On a phone the panel is all there is to see: away until the cutting is there.
                val hidden = resources.configuration.screenWidthDp < 560
                if (hidden) side.close()
                view.cutFor = { p, r, bmp ->
                    tool = was.first; selectMode = was.second; Settings.set("select_mode", was.third); applyTools(); tick++
                    status = null
                    placeOf(nbId, title, p.sheetId, labelOf(p), listOf(r.left, r.top), bmp) { if (hidden && !side.shown) side.toggle(); done(it) }
                }
            }
            override fun pages(done: (uniffi.n0te_ffi.FriendFile) -> Unit) {
                uploading = { f -> if (f != null) done(side.host.given(f, "sheets", sheetsPicked)) }
                forFriends = true
                openPicker()
            }
            override fun note(chat: String) { view.focusedSheet()?.let { p -> friendNote(p, (p.rect.width() - FriendsLogic.NOTE_W - 14f).coerceAtLeast(0f), 60f, chat) } }
            override fun canFollow(f: uniffi.n0te_ffi.FriendInfo) = f.online && friendDevice(f, nbId) != null
            override fun follows(f: uniffi.n0te_ffi.FriendInfo) = following != null && following == friendDevice(f, nbId)
            override fun follow(f: uniffi.n0te_ffi.FriendInfo) {
                val d = friendDevice(f, nbId) ?: return
                if (following == d) { following = null; view.followDevice = null; return }
                following = d; view.followDevice = d
                lastViews[d]?.let { view.followTo(it.first, it.second) } ?: flash("${f.name} zeigt die Ansicht gerade nicht")
            }
        }

        /** What the guests menus (GuestMenus.kt) need from this pane. */
        val guestHost = object : GuestHost {
            override val notebookId get() = nbId
            override val notebookTitle get() = title
            override fun flash(text: String) = this@Pane.flash(text)
            override fun shareText(text: String) {
                startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Einladung teilen"))
            }
            override fun copyText(text: String) {
                (getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(android.content.ClipData.newPlainText("n0te", text))
            }
            override fun closeMenu() { menu = null }
        }

        /**
         * The guests chip's menu (1.0, pkg M: everything about guests in one menu). Owner: who
         * waits (✓ lets in, ✕ not) on top; "Im Notizbuch" (a person: jump there, bring here,
         * following, remove); "Links" (each: share again, revoke, rights, validity, safety, let
         * removed devices in again); everyone follows me, all to me, "Ansicht" (the two frame
         * switches), "Einladen". As a guest: jump to the owner, follow, the owner's frame.
         */
        @Composable
        fun GuestsMenu() {
            // Its switches are settings (not state): read the counter they bump, so a tap redraws.
            @Suppress("UNUSED_VARIABLE") val ticked = tick
            // The person, link or smaller menu shown in place: "p:<device>", "l:<invite>", "view", "invite".
            var sub by remember { mutableStateOf<String?>(null) }
            var linksTick by remember { mutableIntStateOf(0) }
            var sure by remember { mutableStateOf<String?>(null) }
            val id = nbId
            val host = SyncHub.joinedRole(id)
            if (host != null) {
                val name = host.ownerName
                // (What the old window said: whose guest, what one may do.)
                MenuSection("Gast bei $name · " + if (host.role == uniffi.n0te_ffi.FfiRole.READ_WRITE) "darf mitschreiben" else "nur lesen")
                MenuRow(Glyph.ARROW_RIGHT, "Zu $name springen") {
                    menu = null
                    val last = lastViews[host.owner]
                    if (last == null || !view.lookAt(last.first, last.second)) flash(if (host.online) "$name zeigt die Ansicht gerade nicht" else "$name ist gerade nicht verbunden")
                }
                val follows = following == host.owner
                // Led by the owner: on, and only the owner ends it.
                if (ledBy != null) MenuSwitch(Glyph.HAND, "$name führt", on = true, enabled = false) {}
                else MenuSwitch(Glyph.HAND, "$name folgen", follows) {
                    menu = null
                    if (follows) { following = null; view.followDevice = null }
                    else {
                        following = host.owner; view.followDevice = host.owner
                        lastViews[host.owner]?.let { view.lookAt(it.first, it.second) }
                    }
                }
                MenuSwitch(Glyph.PAGE, "Rahmen von $name zeigen", Settings.guestFrames) {
                    Settings.set("guest_frames", !Settings.guestFrames)
                    if (!Settings.guestFrames) view.hideOthers()
                    tick++
                }
                return
            }
            val knocking = SyncHub.waiting.filter { it.notebook == id }
            val here = SyncHub.guests.filter { it.notebook == id }
            val links = rememberLinks(id, linksTick)
            // Whom this device leads here: asked again when the menu opens and guests come and go.
            androidx.compose.runtime.LaunchedEffect(here.size) { refreshLeading() }
            when {
                sub == "invite" -> return InviteMenuBody(guestHost, back = { sub = null; linksTick++ })
                sub == "view" -> {
                    MenuBack("Ansicht") { sub = null }
                    MenuSwitch(null, "Zeigen, wo Gäste hinschauen", Settings.guestFrames) { Settings.set("guest_frames", it); if (!it) view.hideOthers(); tick++ }
                    MenuSwitch(null, "Gäste sehen, wo ich hinschaue", Settings.shareView) { SyncHub.setShareView(it); tick++ }
                    return
                }
                sub?.startsWith("l:") == true -> links.firstOrNull { "l:${it.id}" == sub }?.let { inv ->
                    return LinkMenuBody(inv, guestHost, title, back = { sub = null }) { linksTick++ }
                }
                sub?.startsWith("p:") == true -> here.firstOrNull { "p:${it.device}" == sub }?.let { g ->
                    // One guest's own menu, in place.
                    MenuBack(g.name) { sub = null }
                    MenuRow(Glyph.ARROW_RIGHT, "Zu ${g.name} springen") {
                        menu = null
                        lastViews[g.device]?.let { view.lookAt(it.first, it.second) } ?: flash("${g.name} zeigt die Ansicht gerade nicht")
                    }
                    MenuRow(Glyph.HAND, "Zu mir holen") { summon(g.device) }
                    val follows = following == g.device
                    val led = Follow.leads(leading.all, leading.guests, g.device)
                    MenuSeg(listOf("Frei", "Ich folge", "Folgt mir"), Follow.mode(follows, led)) { pick ->
                        // While everyone follows, each one does (only "Alle folgen mir" ends it).
                        if (pick != 2 && led && !Follow.leadSwitchable(leading.all)) return@MenuSeg flash("Alle folgen dir · erst „Alle folgen mir“ aus")
                        if (pick == 1 && !follows) { following = g.device; view.followDevice = g.device; lastViews[g.device]?.let { view.followTo(it.first, it.second) } }
                        if (pick != 1 && follows) { following = null; view.followDevice = null }
                        if ((pick == 2) != led) lead(g.device, pick == 2)
                    }
                    MenuLine()
                    // Removing asks once: the device can't come back with the link (the link's menu lets it in again).
                    val asking = sure == g.device
                    MenuRow(Glyph.TRASH, if (asking) "Wirklich entfernen?" else "Entfernen", danger = true) {
                        if (!asking) sure = g.device
                        else { sure = null; sub = null; guestCall("Entfernen fehlgeschlagen") { it.removeGuest(g.device) }; flash("${g.name} ist entfernt") }
                    }
                    return
                }
            }
            knocking.forEach { g ->
                PersonRow(g.name, "möchte herein", null, under = true) {
                    RoundBtn(Glyph.CLOSE, "Nein", false) { guestCall("Ablehnen fehlgeschlagen") { it.admit(g.device, false) } }
                    RoundBtn(Glyph.CHECK, "Herein", true) { guestCall("Hereinlassen fehlgeschlagen") { it.admit(g.device, true) } }
                }
            }
            if (here.isNotEmpty()) MenuSection("Im Notizbuch · ${here.size}")
            here.forEach { g ->
                PersonRow(g.name, if (g.write) "schreibt" else "liest", { sub = "p:${g.device}" }) { Box(Modifier.padding(start = 6.dp)) { MenuMore() } }
            }
            if (links.isNotEmpty()) {
                if (knocking.isNotEmpty() || here.isNotEmpty()) MenuLine()
                MenuSection("Links · ${links.size}")
                links.forEach { inv -> LinkRow(inv) { sub = "l:${inv.id}" } }
            }
            if (knocking.isNotEmpty() || here.isNotEmpty() || links.isNotEmpty()) MenuLine()
            if (here.isNotEmpty()) MenuSwitch(Glyph.HAND, "Alle folgen mir", leading.all) { lead(null, !leading.all) }
            if (here.size > 1) MenuRow(Glyph.HAND, "Alle zu mir holen") { summon(null) }
            MenuSub(Glyph.EYE, "Ansicht") { sub = "view" }
            MenuSub(Glyph.PLUS, "Einladen") { sub = "invite" }
        }

        fun setRole(invite: String, write: Boolean, then: () -> Unit) {
            val e = SyncHub.engine ?: return
            N0te.background({ e.setRole(invite, if (write) uniffi.n0te_ffi.FfiRole.READ_WRITE else uniffi.n0te_ffi.FfiRole.READ) }) { r ->
                r.onFailure { flash("Rechte ändern fehlgeschlagen: ${it.message}") }
                    .onSuccess { flash(if (write) "Gäste dürfen jetzt mitschreiben" else "Gäste dürfen jetzt nur lesen") }
                then()
            }
        }

        /** What was just deleted ("Seite gelöscht"), with Rückgängig for a few seconds. */
        var undoLabel by mutableStateOf<String?>(null)
        val clearUndo = Runnable { undoLabel = null }

        /** The page that was deleted last (shown again after Rückgängig). */
        var undoSheet: String? = null

        fun deleteWithUndo(node: String, what: String) {
            val m = model ?: return
            // The whole outline first (folded groups too): the last page stays, from every menu
            // (only the page menu checked it), and a group says "Gruppe gelöscht".
            m.allRows { rows ->
                if (!canDelete(rows, node)) return@allRows flash("Die letzte Seite eines Notizbuchs bleibt.")
                deleteNow(m, node, if (rows.any { it is FfiOutlineRow.Group && it.node == node }) "Gruppe" else what)
            }
        }

        private fun deleteNow(m: NotebookModel, node: String, what: String) {
            // Afterwards: a side page's main page, else the page before (or after) — not the empty spot.
            val gone = m.placed.firstOrNull { it.node == node }
            val mains = m.placed.filter { it.side == 0 }
            val next = when {
                gone == null -> null
                gone.side != 0 -> mains.firstOrNull { it.node == gone.mainNode }
                else -> mains.indexOfFirst { it.node == node }.let { i -> mains.getOrNull(i - 1) ?: mains.getOrNull(i + 1) }
            }
            undoSheet = gone?.sheetId
            m.deleteNode(node) { next?.let { view.showPage(it.sheetId) } }
            undoLabel = "$what gelöscht"
            N0te.main.removeCallbacks(clearUndo)
            N0te.main.postDelayed(clearUndo, 8000)
        }

        fun flash(text: String) {
            status = text
            N0te.main.removeCallbacks(clearStatus)
            N0te.main.postDelayed(clearStatus, flashMs(text))
        }

        /** Umbenennen: just the title (0.53.0: paper, format and moving are in the page's menu). */
        @Composable
        fun RenameDialog(node: String, old: String) {
            var text by remember(node) { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(old, androidx.compose.ui.text.TextRange(0, old.length))) }
            val focus = remember { androidx.compose.ui.focus.FocusRequester() }
            androidx.compose.runtime.LaunchedEffect(node) { focus.requestFocus() }
            val save = { if (text.text.trim() != old) model?.rename(node, text.text.trim()); renaming = null }
            val group = rows.any { it is FfiOutlineRow.Group && it.node == node }
            Dialog(onDismissRequest = { renaming = null }) {
                Column(Modifier.width(400.dp).panel().padding(vertical = 14.dp)) {
                    Section(if (group) "Gruppe umbenennen" else Ui.word("rename", "Umbenennen"))
                    Box(Modifier.padding(horizontal = 16.dp, vertical = 4.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(12.dp)).padding(12.dp)) {
                        if (text.text.isEmpty()) Text("Ohne Titel", color = Ui.Muted, fontSize = 15.sp)
                        BasicTextField(text, { text = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp), cursorBrush = SolidColor(Ui.Red),
                            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { save() }),
                            modifier = Modifier.fillMaxWidth().focusRequester(focus))
                    }
                    Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 10.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                        Btn("Abbrechen", BtnKind.QUIET) { renaming = null }
                        Pill("OK", primary = true) { save() }
                    }
                }
            }
        }

        @Composable
        fun IconBtn(g: Glyph, selected: Boolean = false, enabled: Boolean = true, key: String? = null, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
            Box(
                Modifier.let { if (key != null) it.anchor(key) else it }.size(38.dp).clip(CircleShape).background(if (selected) Ui.Chalk else Color.Transparent)
                    .toolTap(enabled = enabled, onLongClick = onLongClick, onClick = onClick),
                contentAlignment = Alignment.Center
            ) {
                GlyphIcon(g, tint = when { selected -> Ui.Black; enabled -> Ui.Chalk; else -> Ui.Muted.copy(alpha = 0.5f) })
            }
        }

        @Composable
        fun Divider() {
            Box(Modifier.padding(horizontal = 6.dp).width(1.dp).height(22.dp).background(Ui.Border))
        }
    }
}

/** A floating bar: centred at ([x], [y]) (shares of the room), kept inside, moved by [dodge] px out of the pen's way. */
private fun Modifier.floatAt(x: Float, y: Float, dodge: () -> Float): Modifier = this.layout { m, c ->
    val p = m.measure(c.copy(minWidth = 0, minHeight = 0))
    layout(c.maxWidth, c.maxHeight) {
        val o = uniffi.n0te_ffi.barsFloatOrigin(c.maxWidth.toFloat(), c.maxHeight.toFloat(), x, y, p.width.toFloat(), p.height.toFloat(), 0f)
        p.place(o[0].toInt(), (o[1] + dodge()).toInt())
    }
}

/** The zoom menu's lock choices (MenuSeg), in their order. */
private val ZOOM_LOCKS = listOf(NotebookView.Lock.NONE to "Frei", NotebookView.Lock.ZOOM to "Zoom fest", NotebookView.Lock.PAGE to "Seite fest")

/** The instruments by their number (Settings.instrument): icon and name. */
private val INSTRUMENTS = listOf(Glyph.RULER to "Lineal", Glyph.SET_SQUARE to "Geodreieck", Glyph.PROTRACTOR to "Winkelmesser", Glyph.COMPASS to "Zirkel")

/** The outline's rows: where depth 0 starts and how far each level goes in (dp). */
private const val OUT_BASE = 12
private const val OUT_INDENT = 18

/** The outline's tree: a thin line down from each group the row is in (under the group's arrow). */
private fun Modifier.treeGuides(depth: Int): Modifier = if (depth <= 0) this else drawBehind {
    for (d in 0 until depth) {
        val x = (OUT_BASE + d * OUT_INDENT + 8).dp.toPx()
        drawLine(Ui.Border, androidx.compose.ui.geometry.Offset(x, 0f), androidx.compose.ui.geometry.Offset(x, size.height), 1.dp.toPx())
    }
}

/** A small ">" (turned down when its group is open). */
@Composable
private fun Chevron(tint: Color, size: androidx.compose.ui.unit.Dp) {
    androidx.compose.foundation.Canvas(Modifier.size(size)) {
        val k = this.size.minDimension / 24f
        val p = androidx.compose.ui.graphics.Path().apply { moveTo(9f * k, 5f * k); lineTo(16f * k, 12f * k); lineTo(9f * k, 19f * k) }
        drawPath(p, tint, style = androidx.compose.ui.graphics.drawscope.Stroke(2.4f * k, cap = androidx.compose.ui.graphics.StrokeCap.Round, join = androidx.compose.ui.graphics.StrokeJoin.Round))
    }
}

/** Handwriting → text in progress: the page, where the writing is, the strokes read, the writing's height. */
private class ToText(val sheetId: String, val bounds: android.graphics.RectF, val read: List<String>, val lineHeight: Float)
