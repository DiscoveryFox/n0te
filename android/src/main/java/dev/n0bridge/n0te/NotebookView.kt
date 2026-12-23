package dev.n0bridge.n0te

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import android.graphics.RectF
import android.graphics.RenderNode
import android.graphics.Typeface
import android.os.SystemClock
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.widget.OverScroller
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FfiInstrumentShape
import uniffi.n0te_ffi.FfiLaserLook
import uniffi.n0te_ffi.compassArc
import uniffi.n0te_ffi.compassLabel
import uniffi.n0te_ffi.compassSnapRadius
import uniffi.n0te_ffi.instrumentContains
import uniffi.n0te_ffi.instrumentEdgeAt
import uniffi.n0te_ffi.instrumentFitted
import uniffi.n0te_ffi.instrumentGrip
import uniffi.n0te_ffi.instrumentGripDragged
import uniffi.n0te_ffi.instrumentScaledAbout
import uniffi.n0te_ffi.instrumentShape
import uniffi.n0te_ffi.instrumentSnap
import uniffi.n0te_ffi.instrumentTurned
import uniffi.n0te_ffi.instrumentAngleOfDegrees
import uniffi.n0te_ffi.instrumentShownDegrees
import uniffi.n0te_ffi.snapPin
import uniffi.n0te_ffi.FfiScribbleTarget
import uniffi.n0te_ffi.LaserReplay
import uniffi.n0te_ffi.laserColour
import uniffi.n0te_ffi.laserLook
import uniffi.n0te_ffi.laserKeptLook
import uniffi.n0te_ffi.scribbleJudge
import uniffi.n0te_ffi.FfiLineStroke
import uniffi.n0te_ffi.FfiSnapOptions
import uniffi.n0te_ffi.SnapHeld
import uniffi.n0te_ffi.SnapRest
import uniffi.n0te_ffi.snapOnHold
import uniffi.n0te_ffi.snapOnLift
import uniffi.n0te_ffi.snapStill
import uniffi.n0te_ffi.scribbleMoves
import uniffi.n0te_ffi.strokeOutline
import uniffi.n0te_ffi.strokeLayers
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/**
 * The notebook's pages: rendering and all pen/finger input.
 *
 * World coordinates are points; screen = world × [scale] + ([tx], [ty]). Each sheet's ink is one
 * RenderNode (a display list of filled outline paths) recorded once and replayed at any zoom.
 * The stroke being drawn goes to the low-latency [InkOverlay].
 *
 * Input (palm handling as in the n0bridge sketch canvas): the pen always draws (side button =
 * eraser). Pen-only mode: one finger moves, two fingers zoom; fingers never draw. Finger mode:
 * one finger draws, two fingers move and zoom. Fingers are ignored while the pen hovers or
 * touches (and 300 ms after), and when their contact is larger than [PALM_MM].
 */
class NotebookView(context: Context) : View(context) {

    enum class Tool { PEN, MARKER, ERASER, LASSO, LASER, TEXT, FILL, TAPE }

    /** NONE; ZOOM: zoom fixed, only up/down; PAGE: zoom free, sideways stays on the page. In both a sideways pull moves to the next side page. */
    enum class Lock { NONE, ZOOM, PAGE }

    interface Listener {
        fun onViewState()
        fun onSelectionChanged(sel: Selection?)
        /** A "+" handle next to a page was used: -1 left, 1 right, 2 below [mainNode]'s row. */
        fun onAddPage(direction: Int, mainNode: String)
        /** A group title in the page column was tapped (not its fold button): open its menu at (x, y). */
        fun onGroupMenu(h: Header, x: Float, y: Float)
        /** A short message for the user ("3 Striche gelöscht"). */
        fun onMessage(text: String)
        /** A screenshot of part of a page is on the clipboard ([ok]), or taking it failed. */
        fun onSnipped(ok: Boolean) {}
        /** Text tool: a tap on [p] at (x, y) sheet points, on text box [boxId] (null: on empty paper). */
        fun onTextTap(p: Placed, boxId: String?, x: Float, y: Float)
        /**
         * A finger held still on the page (fingers only navigate): a menu at screen (x, y);
         * [onSomething]: on ink or a picture, which the menu can select (something copied waits
         * to be pasted, so the hold didn't pick it up).
         */
        fun onFingerHold(x: Float, y: Float, onSomething: Boolean) {}
        /** 1.0 (pkg M): the finger (or pen) that opened the hold menu moved on to screen (x, y), or lifted there ([up]): the ring picks by it. */
        fun onHoldDrag(x: Float, y: Float, up: Boolean) {}
        /** A link to page [sheetId] of this notebook was followed: true if the pane opened it (beside); else the view jumps there. */
        fun onPageLink(sheetId: String): Boolean = false
        /** A web link was followed: true if the pane shows it beside (in n0te); else the browser opens it. */
        fun onWebLink(url: String): Boolean = false
        /** Following another view ended because the page was moved by hand. */
        fun onFollowStopped() {}
        /** The writing magnifier closed by itself (a board opened). */
        fun onLoupeClosed() {}
        /** The magnifier's strip moved or changed height (its controls follow). */
        fun onLoupePadMoved() {}
        /** A finger tapped the instrument (ruler, Geodreieck, protractor) without moving it: its angle field. */
        fun onInstrumentTap(x: Float, y: Float) {}
    }

    /** Where live strokes and this view's position go (the activity sends them to the laptop). */
    interface LiveSink {
        fun samples(sheetId: String, stroke: Long, seq: Int, brush: FfiBrush, samples: ByteArray, done: Boolean)
        /** Erasing as it happens: strokes just hidden, area-eraser dabs (x, y, r triples). */
        fun erase(sheetId: String, ids: List<String>, dabs: FloatArray)
        fun presence(sheetId: String?, rect: FloatArray, zoom: Float, laser: FloatArray?)
        /** The laser pointer's samples since the last call (x, y in sheet points, t ms); [down] false once it lifts. */
        fun laser(sheetId: String, samples: FloatArray, down: Boolean)
        /** A stroke sent live won't be kept (it scribbled something out): the others drop it. */
        fun cancel(sheetId: String, stroke: Long)
    }

    /** Another device's view (sheet points) and laser pointer. */
    /** Another device's view; [own]: one of my devices (its frame follows "Rahmen des Laptops"). */
    class RemoteView(val name: String, val sheetId: String, val rect: RectF, val laser: PointF?, val own: Boolean = true)

    /** A stroke another device is drawing (shown until the stored one arrives). */
    class RemoteInk(val sheetId: String, val brush: FfiBrush) {
        var samples = FloatArray(0)
        var path = Path()
        var doneAt = 0L
        /** When its last samples came (a stroke whose end never comes goes after a while). */
        var lastAt = 0L
    }

    /** A "+" next to the current page row (world position). */
    class Handle(val dir: Int, val wx: Float, val wy: Float, val mainNode: String, val ghost: RectF)

    /**
     * What the lasso caught on one sheet ([ids], their [bounds] in its points); a lasso across
     * pages adds the other pages' parts in [more]. Moving and scaling act on all parts together.
     */
    class Selection(val sheetId: String, val ids: Set<String>, val bounds: RectF, val more: List<Selection> = emptyList()) {
        val parts: List<Selection> get() = listOf(this) + more
        val multi: Boolean get() = more.isNotEmpty()
        val count: Int get() = parts.sumOf { it.ids.size }
    }

    var model: NotebookModel? = null
        set(v) { if (v !== field) coverAllTapes(); field = v; invalidate() }

    /**
     * Masking tape this view shows open, by id: the view's own state, neither stored nor synced,
     * so every notebook opens with all of its tapes covering (that is how one quizzes oneself).
     * [openTapes] were tapped open; after "Alle aufdecken" ([tapesAllOpen]) every tape is open
     * but [closedTapes] (tapped shut, or laid since: new tapes cover).
     */
    private val openTapes = HashSet<String>()
    private val closedTapes = HashSet<String>()
    private var tapesAllOpen = false

    fun tapeOpen(id: String): Boolean = if (tapesAllOpen) id !in closedTapes else id in openTapes

    private fun coverAllTapes() { tapesAllOpen = false; openTapes.clear(); closedTapes.clear() }

    /** Masking tape being dragged out (sheet points of [target]), and the band it makes (null while it is still a tap). */
    private var tapeX0 = 0f
    private var tapeY0 = 0f
    private var tapeX1 = 0f
    private var tapeY1 = 0f
    private var tapeDraft: uniffi.n0te_ffi.FfiTape? = null
    var live: LiveSink? = null
    val remotes = HashMap<String, RemoteView>()
    val remoteInk = HashMap<String, RemoteInk>()
    /** Follow this device's view (live session). */
    var followDevice: String? = null
    /** Led by the owner: moving by hand doesn't end following, the view goes back when the fingers lift. */
    var followLocked = false
    /** Where [followDevice] looks last (sheet, rect in its points): where a locked view goes back to. */
    private var followAt: Pair<String, RectF>? = null
    private var snapBack = false
    private var liveStrokeId = 0L
    private var liveSent = 0
    private var liveSeq = 0
    private var liveSentAt = 0L
    private var presenceAt = 0L
    /** Shape correction: the stroke snapped to a shape while the pen was held still. */
    private var snapped = false
    /** The hold checks while the pen rests (core snap: from half a second on, again every 0.1 s). */
    private val holdCheck = Runnable { holdDue() }
    /** Where the pen rests while it draws, and when to look at the stroke again (core snap). */
    private var rest: SnapRest? = null
    /** A line or closed shape snapped while the pen is still down: moving the pen changes it (core snap). */
    private var held: SnapHeld? = null
    /**
     * Space going into (or out of) a page while the pen drags: the line at [y] (page points), what
     * lies below it, and the current plan (how far that moves, the page's height and gaps after).
     */
    private class SpaceDrag(val page: Placed, val y: Float, val downY: Float, val below: uniffi.n0te_ffi.FfiBelow, val step: Float,
                            val x: Float, val downX: Float, val right: uniffi.n0te_ffi.FfiBelow, val stepX: Float) {
        /** Which way, from where the pen first goes: null until it has moved a little, then down (false) or sideways (true). */
        var sideways: Boolean? = null
        var plan: uniffi.n0te_ffi.FfiSpacePlan? = null
        var planX: uniffi.n0te_ffi.FfiSpacePlanX? = null
        /** The space asked for (before the plan limits it). */
        var asked = 0f
        val dy get() = if (sideways == false) plan?.dy ?: 0f else 0f
        val dx get() = if (sideways == true) planX?.dx ?: 0f else 0f
        /** How much longer the page gets (shorter when negative). */
        val grow get() = if (sideways == false) (plan?.height ?: page.spec.height) - page.spec.height else 0f
        /** How much wider the page gets. */
        val widen get() = if (sideways == true) (planX?.width ?: page.spec.width) - page.spec.width else 0f
        /**
         * Where the page's left edge goes while it widens (the layout keeps the main page in the
         * middle, a left side page against it, a right side page where it starts).
         */
        val ownShift get() = when { page.side == 0 -> -widen / 2f; page.side < 0 -> -widen; else -> 0f }
        /** How far another page of the same row moves sideways while this one widens. */
        fun rowShift(o: Placed): Float {
            if (sideways != true || widen == 0f || o.mainNode != page.mainNode || o.sheetId == page.sheetId) return 0f
            return when {
                page.side == 0 -> if (o.side < 0) -widen / 2f else widen / 2f
                page.side < 0 -> if (o.side < page.side) -widen else 0f
                else -> if (o.side > page.side) widen else 0f
            }
        }
    }
    private var space: SpaceDrag? = null
    private val spaceFill = Paint().apply { style = Paint.Style.FILL }
    private val spaceLine = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val spaceText = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.MONOSPACE }

    /** No live samples to the laptop while a held line or shape changes (it gets the finished one). */
    private var liveHold = false
    // Live erasing not yet sent (batched, ≤ 20×/s).
    private val eraseIds = ArrayList<String>()
    private val eraseDabs = ArrayList<Float>()
    private var eraseSentAt = 0L
    private var eraseSendSheet: String? = null
    private val remotePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xCCD71921.toInt(); style = Paint.Style.STROKE }
    private val remoteLabel = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt(); typeface = Typeface.MONOSPACE; isFakeBoldText = true }
    private val remoteLaser = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xE6FF3B30.toInt() }
    private val remoteInkPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    var inkLayer: InkOverlay? = null
    var listener: Listener? = null

    // --- pkg2 V: video notes (Video.kt, VideoNotes.kt) -----------------------------------------

    /** What the video player wants of the page view. */
    interface VideoHooks {
        /** A stroke starts at screen point (x, y) (view px): the video and its time it remembers (null: none). */
        fun inkStarts(x: Float, y: Float): Pair<String, Double>?
        /** The pen lifted. */
        fun penUp() {}
        /** A stroke went onto [sheetId] with this box (page points): chips and stills go after it. */
        fun inked(sheetId: String, bounds: RectF) {}
        /** A tap (finger, or the pen) at page point (lx, ly) of [p] (scale: view px per page point): true if it hit a chip, a still's badge or a video's play button (and acted). */
        fun tap(p: Placed, lx: Float, ly: Float, scale: Float): Boolean = false
        /** Whether that point is on one of them (the pen taps there instead of writing). */
        fun hits(p: Placed, lx: Float, ly: Float, scale: Float): Boolean = false
    }
    var videoHooks: VideoHooks? = null
    /** The video and its time the stroke being written remembers. */
    private var inkVideoAt: Pair<String, Double>? = null

    /** pkg2 V: the page at view point (x, y) and the point on it (page points). */
    private fun pageAtScreen(x: Float, y: Float): Triple<Placed, Float, Float>? {
        val wx = toWorldX(x); val wy = toWorldY(y)
        val p = board ?: model?.placed?.firstOrNull { it.rect.contains(wx, wy) } ?: return null
        return Triple(p, wx - p.rect.left, wy - p.rect.top)
    }
    /** This view's PDF zoom level and requests, and the page pictures' (see [PdfTiles.Slot]). */
    private val pdfSlot = PdfTiles.Slot()
    private val thumbSlot = PdfTiles.Slot()

    var tool = Tool.PEN
        set(v) { field = v; if (v != Tool.LASSO && !keepSelection) clearSelection(); invalidate() }
    /** The tool to go back to when the pen lifts: a button or the eraser end lent another one for the stroke (see [PenButtons]). */
    private var lentFrom: Tool? = null
    /** Going back from a lent lasso keeps what it selected. */
    private var keepSelection = false

    /** The tool a pen input's action (PenButtons.action) lends for a stroke, if anything but the eraser (that is [beginAction]'s `erasing`). */
    private fun lendFor(action: String): Tool? = when (action) {
        "mark" -> Tool.MARKER
        "select" -> Tool.LASSO
        "laser" -> Tool.LASER
        else -> null
    }

    /** The pen lifted: the tool the side button lent goes back. */
    private fun giveBackTool() {
        val t = lentFrom ?: return
        lentFrom = null
        keepSelection = true
        tool = t
        keepSelection = false
    }
    var penOnly = true
    var colorIdx = 0
    var widthIdx = 1
    /** A favourite's colour or width that no palette / width slot holds (else null: the slots count). */
    var freeInk: Int? = null
    var freeWidth: Float? = null

    var scale = 1f; private set
    var tx = 0f; private set
    var ty = 0f; private set
    private var fitted = false

    var selection: Selection? = null; private set

    /** Full-screen board (infinite canvas): world = the board's own coordinates, unbounded. Also a
     *  live web page full screen ("Vollbild", LivePages): the page alone, filling the view. */
    var board: Placed? = null; private set

    /**
     * Live web pages as pages (LivePages): each runs behind this view, moved with it; the view
     * leaves its page clear where it shows (ink over it), hands it one finger (a tap clicks, a
     * drag scrolls it; a second finger moves and zooms the notebook again) and the pen writes.
     */
    interface WebLayer {
        /** Web page [sheetId] shows behind the view now (its page is left clear). */
        fun shows(sheetId: String): Boolean
        /** A finger on web page [sheetId]: [action] (MotionEvent's) at page point (x, y). */
        fun touch(sheetId: String, action: Int, x: Float, y: Float, downTime: Long, eventTime: Long)
        /** A finger went down elsewhere: the keyboard is the notebook's again. */
        fun elsewhere() {}
    }
    var webLayer: WebLayer? = null
    /** The finger on a web page (its pointer id, -1: none) and that page. */
    private var webFinger = -1
    private var webSheet: Placed? = null
    private val webClip = RectF()

    /** The web pages that can show now: the one full screen alone, else every one laid out. */
    fun webPlaces(): List<Placed> {
        board?.let { return if (it.spec.webUrl != null) listOf(it) else emptyList() }
        return model?.placed?.filter { it.spec.webUrl != null && !it.isBoard }.orEmpty()
    }

    /** Where page [p] (in this view's coordinates) is on the screen. */
    fun screenRect(p: Placed): RectF = RectF(toScreenX(p.rect.left), toScreenY(p.rect.top), toScreenX(p.rect.right), toScreenY(p.rect.bottom))

    /** What the view shows, in page coordinates. */
    fun worldView(): RectF = RectF(toWorldX(0f), toWorldY(0f), toWorldX(width.toFloat()), toWorldY(height.toFloat()))

    /** Whether web page [p] shows live behind the view (else its picture is drawn). */
    private fun webShown(p: Placed) = p.spec.webUrl != null && webLayer?.shows(p.sheetId) == true

    /** The desk (and the main column's band) leave the live web pages clear. */
    private fun clipOutWebPages(c: Canvas, world: Boolean) {
        for (p in webPlaces()) if (webShown(p)) {
            if (world) c.clipOutRect(p.rect) else { webClip.set(screenRect(p)); c.clipOutRect(webClip) }
        }
    }

    /** A web page's last picture over the whole page (canvas in world coordinates). */
    private fun drawWebSnapshot(c: Canvas, p: Placed, st: SheetState?) {
        val im = st?.webSnap() ?: return
        val bmp = Images.get(im.blob) ?: return
        c.drawBitmap(bmp, null, p.rect, imagePaint)
    }

    /**
     * A finger on a live web page (not the pen, not a palm, nothing else going on): it goes into
     * the page until it lifts; a second finger takes both over to move and zoom the notebook.
     */
    private fun webTouch(ev: MotionEvent): Boolean {
        val wl = webLayer ?: return false
        val sheet = webSheet
        if (webFinger != -1 && sheet != null) {
            val i = ev.findPointerIndex(webFinger)
            fun send(action: Int, idx: Int) {
                val x = toWorldX(ev.getX(idx)) - sheet.rect.left; val y = toWorldY(ev.getY(idx)) - sheet.rect.top
                wl.touch(sheet.sheetId, action, x, y, ev.downTime, ev.eventTime)
            }
            when (ev.actionMasked) {
                MotionEvent.ACTION_MOVE -> if (i >= 0) send(MotionEvent.ACTION_MOVE, i)
                MotionEvent.ACTION_POINTER_DOWN -> {
                    // The pen, or a second finger: the page lets go; two fingers move the notebook.
                    if (i >= 0) send(MotionEvent.ACTION_CANCEL, i)
                    webFinger = -1; webSheet = null
                    if (isStylus(ev.getToolType(ev.actionIndex))) return false
                    if (i >= 0) pointerDown(ev, i)
                    pointerDown(ev, ev.actionIndex)
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> if (ev.getPointerId(ev.actionIndex) == webFinger) {
                    send(MotionEvent.ACTION_UP, ev.actionIndex)
                    webFinger = -1; webSheet = null
                }
                MotionEvent.ACTION_CANCEL -> { if (i >= 0) send(MotionEvent.ACTION_CANCEL, i); webFinger = -1; webSheet = null }
            }
            return true
        }
        if (ev.actionMasked != MotionEvent.ACTION_DOWN || isStylus(ev.getToolType(0))) return false
        if (penNear(ev.eventTime) || isPalm(ev, 0) || fingers.isNotEmpty() || penId != -1 || action != Action.NONE || loupeOpen) return false
        val x = ev.x; val y = ev.y
        val wx = toWorldX(x); val wy = toWorldY(y)
        val p = webPlaces().firstOrNull { it.rect.contains(wx, wy) && webShown(it) }
        if (p == null || handleAt(x, y) != null) { wl.elsewhere(); return false }
        webFinger = ev.getPointerId(0); webSheet = p
        wl.touch(p.sheetId, MotionEvent.ACTION_DOWN, wx - p.rect.left, wy - p.rect.top, ev.downTime, ev.eventTime)
        return true
    }
    private var columnTransform = floatArrayOf(1f, 0f, 0f)

    /**
     * The instrument on the page (ruler, Geodreieck, protractor — core instruments — or the
     * compass): its point (world) and angle (radians). Pen strokes starting at an edge follow it.
     */
    var rulerOn = false
        set(v) { val was = field; field = v; if (v && !was) placeRuler(); if (!v) compassReset(); invalidate() }
    /** 0 ruler, 1 Geodreieck, 2 protractor, 3 compass. */
    var instrumentKind = 0
        set(v) { if (field != v) { field = v; instrumentShapeCache = null; compassReset(); if (rulerOn) placeRuler(); invalidate() } }
    private val isCompass get() = instrumentKind == 3
    private var instrumentShapeCache: FfiInstrumentShape? = null
    private var rulerCx = 0f
    private var rulerCy = 0f
    private var rulerAngle = 0f
    /** Its size (1 true size; its millimetres stay page millimetres), kept per instrument. */
    private var rulerScale = 1f
        set(v) { if (field != v) { field = v; instrumentShapeCache = null } }
    /** Two fingers on it: how far apart they came down and its size then (a pinch resizes). */
    private var rulerPinch = floatArrayOf(1f, 1f)
    /** A finger on its grip: its size then and where the finger went down (world). */
    private var rulerGrip: FloatArray? = null
    private var snapEdge = 0 // -1 top edge, 1 bottom edge, 0 none (for the running stroke)

    // --- input state -------------------------------------------------------------------------
    private class Finger(val id: Int, val downX: Float, val downY: Float, var x: Float, var y: Float, var rejected: Boolean, val downAt: Long)

    private val fingers = LinkedHashMap<Int, Finger>()
    private var penId = -1
    private var penUpAt = 0L
    private var hovering = false
    private var hoverExitAt = 0L
    private var hoverX = Float.NaN
    private var hoverY = Float.NaN
    private var hoverErase = false
    /** The tool the hovering pen's button (or eraser end) would lend for a stroke: its cursor shows. */
    private var hoverLend: Tool? = null

    private enum class Gesture { NONE, PAN_PENDING, PAN, PINCH, RULER }

    private var gesture = Gesture.NONE
    private var panId = -1
    private var lastPanX = 0f
    private var lastPanY = 0f
    private var pinchA = -1
    private var pinchB = -1
    private var lastPinchDist = 0f
    private var lastPinchCx = 0f
    private var lastPinchCy = 0f
    private var afterPinch = false
    private var rulerA = -1
    private var rulerB = -1
    private var lastRulerAngle = 0f
    private var lastRulerX = 0f
    private var lastRulerY = 0f
    private var velocity: VelocityTracker? = null
    /**
     * Fastest fling (px/s), like Android's lists. Without it a burst of touch events (the app
     * busy for a moment) reads as a huge speed and the page shoots off.
     */
    private val maxFling = android.view.ViewConfiguration.get(context).scaledMaximumFlingVelocity.toFloat()
    private val scroller = OverScroller(context)
    private var lastFlingX = 0
    private var lastFlingY = 0

    /** What the active pointer (pen, or the drawing finger) is doing. */
    private enum class Action { NONE, PRE_INK, INK, ERASE, LASSO, MOVE_SEL, SCALE_SEL, END_SEL, GRIP_SEL, TAP, HANDLE, LASER, TEXT, SPACE, PLOT_BOX, COMPASS, TAPE }

    /** The text box being edited (sheet id, box id): the inline editor shows it, the page doesn't. */
    var editingText: Pair<String, String>? = null
        set(v) {
            val old = field
            field = v
            old?.let { model?.sheets?.get(it.first)?.invalidateNode() }
            v?.let { model?.sheets?.get(it.first)?.invalidateNode() }
            invalidate()
        }
    /** Drags handed over by the inline text editor: scroll / zoom only, never draw. */
    var navigateOnly = false
    /** A guest who may only read: the pen pans, nothing changes the pages. */
    var readOnly = false
    /** Text tool: the box under the pen at its down point, where that was, whether it moved. */
    private var textHit: uniffi.n0te_ffi.FfiTextBox? = null
    private var textDownLx = 0f
    private var textDownLy = 0f
    private var textMoved = false
    private val textFrame = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }

    private var action = Action.NONE
    private var actionId = -1 // pointer id driving [action]
    private var actionStylus = false
    private var target: Placed? = null
    private var actionDownX = 0f
    private var actionDownY = 0f

    // The stroke being drawn, sheet coordinates: x, y, pressure, t quads.
    private var samples = FloatArray(4 * 512)
    private var count = 0
    private var strokeStart = 0L
    /** The stroke was replaced by a recognised shape at pen-up. */
    private var shaped = false
    private var lastPressure = 0.5f
    private var liveOutline = FloatArray(0)
    private var liveLayers: List<FloatArray> = emptyList()
    private var liveLayerPaths: List<Path> = emptyList()
    /** Pencil grain size for the current zoom (see [Pencil.texelFor]). */
    private var pencilTexel = 0f
    private var pencilGeneration = -1
    /** Frames drawn, the zoom of the last one and when the zoom last changed (for the ink's tiles). */
    private var frames = 0L
    private var trimAt = 0L
    private var lastScale = 0f
    private var scaleAt = 0L
    private val livePath = Path()
    private var liveColor = Color.BLACK

    private val lasso = ArrayList<Float>()
    private var handle: Handle? = null
    private var handleDrag = 0f
    /** When the "+" was touched; with a hold time the ring around it fills until then + hold. */
    private var handleDownAt = 0L
    private val handleConfirm = Runnable { confirmHandle() }
    private val holdTrack = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }
    private val holdRing = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }
    private var lastTapAt = 0L
    private var lastTapX = 0f
    private var lastTapY = 0f
    private var anim: android.animation.ValueAnimator? = null

    var lock = Lock.NONE
        set(v) { field = v; if (v != Lock.NONE) lockCenterX = (currentRowSheetAtCenter() ?: currentSheet())?.rect?.centerX() ?: 0f; snapLockedX(); changed() }
    /** Slide mode (Slides.kt): the slide the view stays on (world rect; null: off) and what a swipe past it does (1 on, -1 back). */
    var slide: RectF? = null
        set(v) { field = v; updateStage() }
    var onSlideSwipe: ((Int) -> Unit)? = null
    /** Presenting the slide: only it shows (no "+" beside it, no group titles, no neighbours). */
    var presenting = false
        set(v) { if (field != v) { field = v; updateStage(); invalidate() } }
    /** Presenting: how the slide fills the screen (Slides.fits: "fit", "width", "height", "fill", "stretch"). */
    var slideFit = "fit"
        set(v) { if (field != v) { field = v; updateStage() } }
    /** Presenting with "Knöpfe ausblenden": the slide takes the whole screen, the controls float. */
    var slideHide = false
        set(v) { if (field != v) { field = v; updateStage() } }
    /** Presenting: a finger tap on the slide (not at its edges): faded controls come back. */
    var onPresentTap: (() -> Unit)? = null
    /** Presenting: where the slide and its controls are (core present::stage, this view's px; null: not presenting a page). */
    var stage: uniffi.n0te_ffi.FfiStage? = null
        private set
    var onStage: ((uniffi.n0te_ffi.FfiStage?) -> Unit)? = null

    /**
     * The presenting layout anew (the view, the slide, the fit or "Knöpfe ausblenden" changed).
     * Strecken: this view is drawn stretched (its scale about the area's corner): it lays the
     * slide out at its own shape in a part of itself and the stretch makes that part the area,
     * so the pen's ink, the laser and every hit test work in its own coordinates (Android maps
     * the touches through the scale) and strokes are stored undistorted.
     */
    fun updateStage() {
        val r = slide
        val st = if (presenting && r != null && width > 0 && height > 0) {
            val cut = androidx.core.view.ViewCompat.getRootWindowInsets(this)?.getInsets(androidx.core.view.WindowInsetsCompat.Type.displayCutout())
            val safe = RectF((cut?.left ?: 0).toFloat(), (cut?.top ?: 0).toFloat(), width - (cut?.right ?: 0).toFloat(), height - (cut?.bottom ?: 0).toFloat())
            Slides.stage(safe, r.width(), r.height(), slideFit, slideHide, density)
        } else null
        stage = st
        val k = stretchOf(st)
        if (st != null && k != null) { pivotX = st.area[0]; pivotY = st.area[1]; scaleX = k.first; scaleY = k.second }
        else if (scaleX != 1f || scaleY != 1f) { scaleX = 1f; scaleY = 1f }
        onStage?.invoke(st)
    }

    /** Strecken: the factors this view is stretched by (across, down; one of them 1), null when it isn't. */
    private fun stretchOf(st: uniffi.n0te_ffi.FfiStage?): Pair<Float, Float>? {
        if (st == null || abs(st.scaleX - st.scaleY) <= 1e-4f * st.scaleX) return null
        val s = min(st.scaleX, st.scaleY)
        return st.scaleX / s to st.scaleY / s
    }

    /** Drawn stretched (Strecken): the low-latency layer, a surface of its own, can't follow; the live stroke is drawn here then. */
    private val stretched get() = scaleX != 1f || scaleY != 1f

    /**
     * Slide mode: where in this view the slide fits — presenting, the stage's area (stretched:
     * the part of this view the stretch turns into it); editing, between the tool bar and the
     * bar under the slide.
     */
    private fun slideFrame(): RectF {
        val st = stage
        if (st != null) {
            val a = RectF(st.area[0], st.area[1], st.area[2], st.area[3])
            stretchOf(st)?.let { (fx, fy) -> a.right = a.left + a.width() / fx; a.bottom = a.top + a.height() / fy }
            return a
        }
        val nav = androidx.core.view.ViewCompat.getRootWindowInsets(this)?.getInsets(androidx.core.view.WindowInsetsCompat.Type.navigationBars())?.bottom ?: 0
        val side = 20f * density
        val f = RectF(bar.left + side, topRoom(), width - bar.right - side, height - maxOf(nav.toFloat(), bar.bottom) - Slides.BAR_ROOM * density)
        return if (f.width() > 1f && f.height() > 1f) f else RectF(0f, 0f, width.toFloat(), height.toFloat())
    }

    /** Presenting: the part of this view that is the screen (stretched: the part that becomes the slide's area). */
    private fun seen(): RectF = if (stretched) slideFrame() else RectF(0f, 0f, width.toFloat(), height.toFloat())

    /** The scale that fits the slide into its frame (presenting: as chosen; stretched: its even part). */
    fun slideFitScale(r: RectF): Float {
        stage?.let { return min(it.scaleX, it.scaleY) }
        val f = slideFrame()
        return min(f.width() / r.width().coerceAtLeast(1f), f.height() / r.height().coerceAtLeast(1f))
    }

    /** Slide mode: the slide fitted into its frame (centred; one taller than the frame from its top, as core present::placed). */
    fun fitSlide(animate: Boolean = true) {
        val r = slide ?: return
        if (width == 0 || height == 0) return
        val f = slideFrame()
        val s1 = slideFitScale(r)
        val w = r.width() * s1; val h = r.height() * s1
        val x = f.left + (f.width() - w) / 2f
        val y = if (h <= f.height() + 0.5f) f.top + (f.height() - h) / 2f else f.top
        moveTo(s1, x - r.left * s1, y - r.top * s1, animate)
    }

    /** Presenting: a finger in the outer tenth at either side turns the slide (-1 left, 1 right, 0 elsewhere); the pen writes there. */
    private fun edgeAt(x: Float): Int {
        if (!presenting) return 0
        val f = seen()
        val zone = f.width() * Slides.EDGE
        return when { x < f.left + zone -> -1; x > f.right - zone -> 1; else -> 0 }
    }
    /** A pan let go in slide mode: far enough across (or down) at the fitting zoom turns the slide. */
    private fun slideSwipe(dx: Float, dy: Float): Boolean {
        val r = slide ?: return false
        if (scale > slideFitScale(r) * 1.03f) return false
        val dir = when {
            abs(dx) > width * 0.18f && abs(dx) > abs(dy) * 1.5f -> if (dx < 0) 1 else -1
            abs(dy) > height * 0.22f && abs(dy) > abs(dx) * 1.5f -> if (dy < 0) 1 else -1
            else -> return false
        }
        onSlideSwipe?.invoke(dir)
        return true
    }
    private val zoomLocked get() = lock == Lock.ZOOM
    private val pageLocked get() = lock == Lock.PAGE
    private var lockCenterX = 0f
    /** Sideways movement beyond what the lock allows (the rubber-band pull). */
    private var stretch = 0f
    private var panTracking = false
    private var panBaseTx = 0f
    private var freeDx = 0f

    // Laser pointer: screen points (x, y, time) of the trail; fades after the pen lifts.
    /** Laser points: world x, y, time, segment (one segment per pen-down). */
    private val laser = ArrayList<FloatArray>()
    /**
     * Times kept as floats count from when this view was made: a float of the uptime itself
     * (days on a tablet that is never switched off) steps by 64 ms and more, so the laser's
     * trail faded in jumps and a stroke started beside the page got times before its start.
     */
    private val timeBase = SystemClock.uptimeMillis()
    private fun since(t: Long) = (t - timeBase).toFloat()
    private var laserUpAt = 0L
    private var laserSeg = 0
    private val laserEnded = HashMap<Int, Long>()
    /** The laser was last put down by the pen (else a finger: nothing hovers). */
    private var laserByPen = false
    /** "Solange der Stift da ist": the pen left (not just touched down): let go. */
    private val hoverRelease = Runnable { if (!hovering && penId == -1 && action != Action.LASER && Laser.own.trail == "hover") releaseLaser() }
    private val laserFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val laserPath = Path()
    /** The pointer's samples not sent yet (sheet points of [laserOutPage], t), sent ≥ every 33 ms. */
    private val laserOut = ArrayList<Float>()
    private var laserOutPage: Placed? = null
    private var laserOutAt = 0L

    /** Another device's (or a guest's) laser pointer, played back smoothly; [colour] its automatic one (red, or its guest colour). */
    private class RemoteLaser(val sheetId: String, val colour: Int) { val replay = LaserReplay() }
    private val remoteLasers = HashMap<String, RemoteLaser>()

    /** Next tap picks a colour from the page (pipette). */
    var eyedropper: ((Int) -> Unit)? = null
        set(v) { field = v; invalidate() }

    private var patternBuf = FloatArray(8192)
    /** One stroke selected: its start and end (page points), the handles to change length and angle. */
    private var selEnds: FloatArray? = null
    private var selEndsFor: Selection? = null
    /** Dragging an end: which (0 start, 1 end) and where it is now (page points). */
    private var endWhich = 0
    private var endX = 0f
    private var endY = 0f
    /** The line's end pulled sideways: it turns (else only its length changes); the angle step it snapped to. */
    private var endTurning = false
    private var endSnapDeg: Int? = null
    private var selDx = 0f
    private var selDy = 0f
    private var selScale = 1f
    /**
     * A grip of a one-page selection being dragged: 0–3 the corners (top left, top right, bottom
     * right, bottom left; even scaling), 4–7 the sides (top, right, bottom, left; one direction
     * only), 8 turning. The anchor (page points) is the opposite corner or side, or the middle.
     */
    private var selGrip = -1
    private var selKx = 1f
    private var selKy = 1f
    private var selAng = 0f
    private var gripAx = 0f
    private var gripAy = 0f
    private var gripFrom = 0f
    /** The corner taken (page points) of a turned frame ([selFrame]): scaling goes along it. */
    private var gripCx = 0f
    private var gripCy = 0f
    private var selTurnStep: Int? = null

    private var miniUntil = 0L
    private val miniBg = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xE61A1A1A.toInt() }
    private val miniInk = Paint().apply { color = 0xFFE8E8E8.toInt() }
    private val miniView = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt(); style = Paint.Style.STROKE; strokeWidth = 2f }
    // An instrument (core instruments: BODY_RGB, EDGE_LIGHT_ARGB, MARK_ARGB): a dark body as
    // see-through as set, a light rim outside the dark edge, opaque light marks.
    private val rulerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x1E1E22 or (0x9E shl 24) }
    private val rulerEdge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xF21E1E22.toInt(); style = Paint.Style.STROKE }
    private val rulerRim = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xCCFFFFFF.toInt(); style = Paint.Style.STROKE }
    private val rulerTick = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF2F2F4.toInt() }
    private val handleFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xF21E1E22.toInt() }
    private val handleRing = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF3A3A40.toInt(); style = Paint.Style.STROKE; strokeWidth = 1.5f }
    private val handlePlus = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF2F2F4.toInt(); style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }
    private val ghostFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x33FFFFFF }
    private val ghostLine = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt(); style = Paint.Style.STROKE }

    private val tileRequests = ArrayList<uniffi.n0te_ffi.FfiTileRequest>()

    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
    private val palmPx get() = Settings.palmMm / 25.4f * resources.displayMetrics.xdpi
    private val density = resources.displayMetrics.density

    // --- paints ------------------------------------------------------------------------------
    private val bgColor = Ui.theme.bg.toInt()
    private val paperColor = Ui.theme.paper.toInt()
    private val paperPaint = Paint().apply { color = paperColor }
    private val shadowPaint = Paint().apply { color = if (Ui.theme.dark) 0x22FFFFFF else 0x22000000 }
    private val patternPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD6DCE6.toInt(); style = Paint.Style.STROKE }
    private val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFC2C9D4.toInt(); strokeCap = Paint.Cap.ROUND }
    private val marginPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x66D71921; style = Paint.Style.STROKE }
    private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Ui.theme.muted.toInt(); typeface = Typeface.MONOSPACE }
    private val headerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Ui.theme.fg.toInt(); typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD) }
    private val headerLine = Paint().apply { color = Ui.theme.border.toInt() }
    private val foldFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Ui.theme.elevated.toInt() }
    private val foldStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Ui.theme.fg.toInt(); style = Paint.Style.STROKE; strokeWidth = 1.8f; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    private var actionDownAt = 0L
    /** Area eraser: the path so far (x, y, radius in sheet coordinates) and what it hides. */
    private val erasePath = ArrayList<Float>()
    private var eraseClip: Path? = null
    private var eraseSheet: String? = null
    private var eraseR = 0f
    private var lastEraseX = Float.NaN
    private var lastEraseY = 0f
    private var lastEraseT = 0L
    /** The pen's button held, as far as any event reported it (some pens only say so on hover). */
    private var heldButton = PenButtons.Input.TIP
    /** The running stroke continued from another page: no shape or scribble detection at the end. */
    private var splitStroke = false
    private val haloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x88D71921.toInt(); style = Paint.Style.STROKE; strokeJoin = Paint.Join.ROUND }
    private val inkPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val livePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val lassoPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt(); style = Paint.Style.STROKE; pathEffect = DashPathEffect(floatArrayOf(10f, 8f), 0f) }
    private val selPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt(); style = Paint.Style.STROKE }
    private val handlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFD71921.toInt() }
    private val cursorPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 2f }

    init {
        isFocusable = true
        isHapticFeedbackEnabled = false
    }

    // ========================================================================================
    // View state
    // ========================================================================================

    val brush: FfiBrush get() = brushFor(tool)

    /** The brush [t] writes with (the marker's, else the pen's), in the colour and width chosen. */
    private fun brushFor(t: Tool): FfiBrush {
        // The marker writes with its own inks, everything else with the pen's: the bar's when
        // they show there, else as they were left (a side button lends the marker for a stroke).
        val set = if (t == Tool.MARKER) Tools.markerSet else Tools.penSet
        val inBar = set === Tools.shown
        val base = if (inBar) freeInk ?: Tools.inks[colorIdx] else set.ink()
        val w = if (inBar) freeWidth ?: Tools.widths[widthIdx] else set.widthNow()
        return if (t == Tool.MARKER) {
            FfiBrush(w * 5f, 0f, ((base and 0x00FFFFFF) or (Ui.HIGHLIGHT_ALPHA shl 24)).toUInt(), 2u)
        } else {
            val pen = Tools.pen
            val thin = if (pen == PenType.FOUNTAIN) Fountain.thinning() else pen.thinning
            // Pens may dash (bits 4–5 of the kind); pencils stay solid.
            val kind = if (pen.kind == 0.toUByte()) (Tools.dash shl 4).toUByte() else pen.kind
            FfiBrush(w * pen.widthMul, thin, ((base and 0x00FFFFFF) or (pen.inkAlpha() shl 24)).toUInt(), kind)
        }
    }

    /**
     * The page last shown by [scrollTo] (its main node) and the view it was shown in: while the
     * view stays so, that page is the current one.
     */
    private var jumpPin: Pair<String, FloatArray>? = null

    /**
     * The current main sheet: the one just jumped to while the view stays there, else the core's
     * rule (`currentPage`): zoomed in the page in view, zoomed far out the one at the top (the
     * outline marked the page in the middle of the screen, not the one just jumped to).
     */
    fun currentSheet(): Placed? {
        val m = model ?: return null
        val mains = m.placed.filter { it.side == 0 }
        jumpPin?.let { (node, at) ->
            if (at[0] == scale && at[1] == tx && at[2] == ty && at[3] == height.toFloat()) mains.firstOrNull { it.node == node }?.let { return it }
        }
        val i = uniffi.n0te_ffi.currentPage(mains.map { it.rect.top }, mains.map { it.rect.bottom }, toWorldY(0f), toWorldY(height.toFloat()))
        return i?.let { mains.getOrNull(it.toInt()) }
    }

    /**
     * The outline's jump: [sheetId] at the top, zoomed in first when its page would show smaller
     * than the setting asks ([Settings.jumpZoom] of the whole page fitting the screen; 0: the zoom stays).
     */
    fun jumpTo(sheetId: String) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        val want = uniffi.n0te_ffi.jumpZoom(Settings.jumpZoom, width.toFloat(), height.toFloat(), p.rect.width(), p.rect.height(), scale)
        if (want != scale && !p.isBoard && board == null) {
            anim?.cancel()
            scale = want.coerceIn(minScale(), maxScale())
        }
        scrollTo(sheetId)
    }

    /** Shows page [sheetId] whole, centred below [top] px (room above it for the toolbar and its own bar). */
    fun showWhole(sheetId: String, top: Float) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        if (width <= 0 || board != null) { scrollTo(sheetId); return }
        scroller.forceFinished(true)
        anim?.cancel()
        val margin = 16f * density
        val roomH = (height - top - margin).coerceAtLeast(1f)
        scale = min((width - bar.left - bar.right - 2 * margin) / p.rect.width(), roomH / p.rect.height()).coerceIn(minScale(), maxScale())
        tx = midX - p.rect.centerX() * scale
        if (lock != Lock.NONE) lockCenterX = p.rect.centerX()
        ty = top + (roomH - p.rect.height() * scale).coerceAtLeast(0f) / 2f - p.rect.top * scale
        clampTransform()
        changed()
    }

    /** Shows [sheetId] at the top (and its row centred horizontally on side sheets). */
    fun scrollTo(sheetId: String) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        scroller.forceFinished(true)
        if (p.side != 0) tx = midX - p.rect.centerX() * scale
        else tx = midX
        if (lock != Lock.NONE) lockCenterX = if (p.side != 0) p.rect.centerX() else 0f
        ty = 24f * density - p.rect.top * scale
        clampTransform()
        jumpPin = Pair(p.mainNode, floatArrayOf(scale, tx, ty, height.toFloat()))
        changed()
    }

    /**
     * Shows a spot ([r], page points on [sheetId]: a search hit, a heading) in the upper middle
     * of the screen at the current zoom, and lets it light up for a moment.
     */
    fun showSpot(sheetId: String, r: RectF) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        val cx = p.rect.left + r.centerX(); val cy = p.rect.top + r.centerY()
        var tx1 = midX - cx * scale
        if (lock != Lock.NONE) { lockCenterX = p.rect.centerX(); tx1 = pageTx(tx1, scale) }
        moveTo(scale, tx1, height * 0.38f - cy * scale, animate = true)
        flash = Triple(sheetId, RectF(r), SystemClock.uptimeMillis())
        invalidate()
    }

    /** A spot lighting up (page, box in page points, since when). */
    private var flash: Triple<String, RectF, Long>? = null
    private val flashPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

    private fun drawFlash(c: Canvas) {
        val (sheetId, r, at) = flash ?: return
        val age = SystemClock.uptimeMillis() - at
        if (age > 1800) { flash = null; return }
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        val a = if (age < 300) 1f else 1f - (age - 300) / 1500f
        flashPaint.color = (Ui.theme.accent.toInt() and 0x00FFFFFF) or ((0x55 * a).toInt() shl 24)
        val pad = 4f
        c.drawRoundRect(p.rect.left + r.left - pad, p.rect.top + r.top - pad, p.rect.left + r.right + pad, p.rect.top + r.bottom + pad, 4f, 4f, flashPaint)
        postInvalidateOnAnimation()
    }

    /**
     * What the bar takes of this view (px): how far it reaches in from the left, the top, the
     * right and the foot (0: not there, or it only lies over the pages). Pages are fitted and
     * centred in what is left.
     */
    private val bar = RectF(lastBar)

    /** The middle of what the bar leaves. */
    private val midX get() = bar.left + (width - bar.left - bar.right) / 2f

    /** The camera as a page was placed last, when, and how to do it again. */
    private class Home(val scale: Float, val tx: Float, val ty: Float, val at: Long, val again: () -> Unit)
    private var home: Home? = null
    private fun homed(again: () -> Unit) { home = Home(scale, tx, ty, SystemClock.uptimeMillis(), again) }

    /** The bar stands elsewhere (or is known now): a page just placed is placed anew, else what is in the middle stays in the middle. */
    fun barRoom(left: Float, top: Float, right: Float, foot: Float) {
        if (bar.left == left && bar.top == top && bar.right == right && bar.bottom == foot) return
        val was = midX
        bar.set(left, top, right, foot)
        lastBar.set(bar)
        if (width == 0 || board != null || slide != null) return
        val h = home?.takeIf { it.scale == scale && it.tx == tx && it.ty == ty }
        if (h != null && (midX != was || SystemClock.uptimeMillis() - h.at < 2000)) h.again()
        else if (midX != was) { tx += midX - was; clampTransform(); changed() }
    }

    /** Where a page starts, under the bar (or near the top, where that is elsewhere). */
    private fun topRoom(): Float = when {
        bar.top > 0f -> maxOf(104f * density, bar.top + 10f * density)
        bar.left > 0f || bar.right > 0f || bar.bottom > 0f -> 56f * density
        else -> 104f * density
    }

    /** The page's width fills the view, at most what a bar at the side leaves. */
    private fun fitScale(w: Int): Float {
        val s = w / (NotebookModel.A4_W + 2 * MARGIN_PT)
        return if (bar.left + bar.right > 0f) min(s, ((w - bar.left - bar.right - 16f * density) / NotebookModel.A4_W).coerceAtLeast(s * 0.5f)) else s
    }

    fun fitWidth() {
        if (width == 0) return
        scale = fitScale(width)
        tx = midX
        ty = 16f * density
        // (Two rows of a bar reach further down than one.)
        val first = model?.placed?.firstOrNull { it.side == 0 }
        if (first != null && bar.top > 0f) ty = maxOf(ty, bar.top + 10f * density - first.rect.top * scale)
        fitted = true
        homed { fitWidth() }
        changed()
    }

    /** 100 % = the page width fills the screen (in a board: the board frame's width). */
    fun zoomPercent(): Int {
        val ref = if (board != null) width / NotebookModel.BOARD_W else width / (NotebookModel.A4_W + 2 * MARGIN_PT)
        return if (ref > 0f) (scale / ref * 100f).toInt() else 100
    }

    /** The sheet in focus: the board, or the sheet of the current row nearest the screen's middle. */
    fun focusedSheet(): Placed? = board?.let { b -> model?.placed?.firstOrNull { it.sheetId == b.sheetId } } ?: currentRowSheetAtCenter()

    /** The sheet of the current row whose centre is nearest the middle of the screen. */
    private fun currentRowSheetAtCenter(): Placed? {
        val m = model ?: return null
        val cur = currentSheet() ?: return null
        val cx = toWorldX(width / 2f)
        return m.placed.filter { it.mainNode == cur.node }.minByOrNull { abs(it.rect.centerX() - cx) }
    }

    private fun snapLockedX() {
        if (lock == Lock.NONE || board != null) return
        animateTo(scale, if (zoomLocked) midX - lockCenterX * scale else pageTx(tx, scale), ty)
    }

    /** The sheet the lock holds on to. */
    private fun lockSheet(): Placed? {
        val m = model ?: return null
        val cur = currentSheet() ?: return null
        return m.placed.filter { it.mainNode == cur.node }.minByOrNull { abs(it.rect.centerX() - lockCenterX) }
    }

    /** Page lock: [x] limited so the locked sheet fills the width (or is centred when narrower). */
    private fun pageTx(x: Float, s: Float): Float {
        val r = lockSheet()?.rect ?: return x
        val margin = 12f * density
        return if (r.width() * s + 2 * margin <= width - bar.left - bar.right) midX - r.centerX() * s
        else x.coerceIn(width - bar.right - margin - r.right * s, bar.left + margin - r.left * s)
    }

    /**
     * Double tap: the whole page fits the screen; a second double tap fits its width.
     */
    /** Shows the page at the default size (Settings.pageScale): page width, whole page or a zoom. */
    fun showPage(sheetId: String, animate: Boolean = true) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        if (p.isBoard || width == 0) { scrollTo(sheetId); return }
        when (val d = Settings.pageScale) {
            "width" -> fitSheet(p, whole = false, animate = animate)
            "page" -> fitSheet(p, whole = true, animate = animate)
            else -> {
                val ref = width / (NotebookModel.A4_W + 2 * MARGIN_PT)
                val s1 = (ref * (d.toIntOrNull() ?: 100) / 100f).coerceIn(minScale(), maxScale())
                if (lock != Lock.NONE) lockCenterX = p.rect.centerX()
                moveTo(s1, midX - p.rect.centerX() * s1, topRoom() - p.rect.top * s1, animate)
            }
        }
        if (!animate) homed { showPage(sheetId, animate = false) }
    }

    private fun moveTo(s1: Float, tx1: Float, ty1: Float, animate: Boolean) {
        if (animate) { animateTo(s1, tx1, ty1); return }
        scale = s1; tx = tx1; ty = ty1
        clampTransform()
        changed()
    }

    fun fitSheet(p: Placed, whole: Boolean? = null, animate: Boolean = true) {
        val top = topRoom(); val bottom = 20f * density + bar.bottom; val side = 20f * density
        val availW = width - bar.left - bar.right - 2 * side; val availH = height - top - bottom
        if (availW <= 0 || availH <= 0) return
        val sPage = min(availW / p.rect.width(), availH / p.rect.height())
        val sWidth = availW / p.rect.width()
        val wholePage = whole ?: (abs(scale - sPage) / sPage > 0.04f)
        val s1 = if (wholePage) sPage else sWidth
        val tx1 = midX - p.rect.centerX() * s1
        if (lock != Lock.NONE) lockCenterX = p.rect.centerX()
        val ty1 = if (wholePage) top + (availH - p.rect.height() * s1) / 2 - p.rect.top * s1 else top - p.rect.top * s1
        moveTo(s1, tx1, ty1, animate)
    }

    private fun animateTo(s1: Float, tx1: Float, ty1: Float) {
        scroller.forceFinished(true)
        anim?.cancel()
        val s0 = scale; val x0 = tx; val y0 = ty
        anim = android.animation.ValueAnimator.ofFloat(0f, 1f).setDuration(260).apply {
            interpolator = android.view.animation.DecelerateInterpolator(1.6f)
            addUpdateListener {
                val f = it.animatedValue as Float
                scale = s0 + (s1 - s0) * f
                tx = x0 + (tx1 - x0) * f
                ty = y0 + (ty1 - y0) * f
                changed()
            }
            start()
        }
    }

    /** The "+" handles beside the current page row (none while drawing or in board mode). */
    fun handles(): List<Handle> {
        val m = model ?: return emptyList()
        if (!Settings.handles || readOnly || presenting || board != null || (action != Action.NONE && action != Action.HANDLE)) return emptyList()
        val cur = currentSheet() ?: return emptyList()
        if (cur.rect.width() * scale < 160f) return emptyList()
        val row = m.placed.filter { it.mainNode == cur.node }
        val left = row.minByOrNull { it.rect.left } ?: return emptyList()
        val right = row.maxByOrNull { it.rect.right } ?: return emptyList()
        val off = max(NotebookModel.SIDE_GAP / 2, HANDLE_R * density * 1.6f / scale)
        val w = cur.rect.width(); val h = cur.rect.height()
        val rowBottom = row.maxOf { it.rect.bottom }
        val all = listOf(
            Handle(-1, left.rect.left - off, cur.rect.centerY(), cur.node,
                RectF(left.rect.left - NotebookModel.SIDE_GAP - w, cur.rect.top, left.rect.left - NotebookModel.SIDE_GAP, cur.rect.top + h)),
            Handle(1, right.rect.right + off, cur.rect.centerY(), cur.node,
                RectF(right.rect.right + NotebookModel.SIDE_GAP, cur.rect.top, right.rect.right + NotebookModel.SIDE_GAP + w, cur.rect.top + h)),
            Handle(2, cur.rect.centerX(), rowBottom + NotebookModel.ROW_GAP / 2, cur.node,
                RectF(cur.rect.left, rowBottom + NotebookModel.ROW_GAP, cur.rect.right, rowBottom + NotebookModel.ROW_GAP + h)),
        )
        return if (Settings.sidePages) all else all.filter { it.dir == 2 }
    }

    private fun handleAt(x: Float, y: Float): Handle? = handles().firstOrNull { hypot(it.wx * scale + tx - x, it.wy * scale + ty - y) < HANDLE_R * density * 1.6f }

    /** Opens a board full screen (infinite canvas). */
    fun enterBoard(p: Placed) {
        if ((!p.isBoard && p.spec.webUrl == null) || board != null) return
        if (!p.isBoard) { enterWebFull(p); return }
        clearSelection()
        closeLoupe()
        // The instrument's point was in the page column's coordinates: laid down anew in the board.
        post { if (rulerOn) bringInstrument() }
        columnTransform = floatArrayOf(scale, tx, ty)
        board = Placed(p.sheetId, p.node, p.mainNode, p.spec, RectF(0f, 0f, p.rect.width(), p.rect.height()), p.side, p.number)
        // Same picture as before (the frame stays where it was), then grow it to fill the screen.
        tx += p.rect.left * scale
        ty += p.rect.top * scale
        val st = model?.state(p.sheetId)
        st?.invalidateNode()
        // Fit the frame and whatever was drawn outside it.
        val fit = RectF(0f, 0f, p.rect.width(), p.rect.height())
        st?.strokes?.forEach { fit.union(it.bounds) }
        val s1 = (min(width / fit.width(), height / fit.height()) * 0.9f).coerceIn(minScale(), maxScale())
        animateTo(s1, width / 2f - fit.centerX() * s1, height / 2f - fit.centerY() * s1)
        changed()
    }

    /** A web page full screen ("Vollbild"): the page alone, filling the view below the room for its bar. */
    private fun enterWebFull(p: Placed) {
        clearSelection()
        closeLoupe()
        columnTransform = floatArrayOf(scale, tx, ty)
        board = Placed(p.sheetId, p.node, p.mainNode, p.spec, RectF(0f, 0f, p.rect.width(), p.rect.height()), p.side, p.number)
        tx += p.rect.left * scale
        ty += p.rect.top * scale
        val top = WEB_BAR_DP * density
        val s1 = min((width - 16f * density) / p.rect.width(), (height - top - 8f * density) / p.rect.height()).coerceIn(minScale(), maxScale())
        animateTo(s1, width / 2f - p.rect.width() / 2f * s1, top + ((height - top - 8f * density) - p.rect.height() * s1).coerceAtLeast(0f) / 2f)
        changed()
    }

    /** Zooms to [percent] (see [zoomPercent]) around the middle of the screen. */
    fun zoomTo(percent: Int) {
        val ref = if (board != null) width / NotebookModel.BOARD_W else width / (NotebookModel.A4_W + 2 * MARGIN_PT)
        val s1 = (ref * percent / 100f).coerceIn(minScale(), maxScale())
        val cx = width / 2f; val cy = height / 2f
        val wx = (cx - tx) / scale; val wy = (cy - ty) / scale
        val tx1 = when {
            board != null -> cx - wx * s1
            zoomLocked -> midX - lockCenterX * s1
            pageLocked -> pageTx(cx - wx * s1, s1)
            else -> cx - wx * s1
        }
        animateTo(s1, tx1, cy - wy * s1)
    }

    fun exitBoard() {
        val b = board ?: return
        clearSelection()
        board = null
        post { if (rulerOn) bringInstrument() }
        // Back to the column: start from the frame where the board view is now, then return.
        val p = model?.placed?.firstOrNull { it.sheetId == b.sheetId }
        if (p != null) { tx -= p.rect.left * scale; ty -= p.rect.top * scale }
        model?.state(b.sheetId)?.invalidateNode()
        animateTo(columnTransform[0], columnTransform[1], columnTransform[2])
        changed()
    }

    /** The board's minimap for a moment (after a pan or zoom; the frame-time bench too). */
    fun showMinimap() {
        miniUntil = SystemClock.uptimeMillis() + 900
        postInvalidateDelayed(950)
    }

    private fun placeRuler() {
        rulerCx = toWorldX(width / 2f); rulerCy = toWorldY(height / 2f)
        rulerAngle = 0f
        rulerScale = if (isCompass) 1f else Settings.instrumentScale(instrumentKind)
    }

    /** Keeps the instrument's size for next time. */
    private fun keepRulerScale() { if (!isCompass) Settings.set("instrument_scale_$instrumentKind", rulerScale) }

    /** "An Ansicht anpassen": the instrument sized and placed to lie whole in the middle of the view. */
    fun fitInstrument() {
        if (!rulerOn || isCompass) return
        val f = instrumentFitted(instrumentKind.toUByte(), toWorldX(0f), toWorldY(0f), toWorldX(width.toFloat()), toWorldY(height.toFloat()))
        rulerCx = f[0]; rulerCy = f[1]; rulerAngle = f[2]; rulerScale = f[3]
        keepRulerScale()
        invalidate()
    }

    /** The instrument's size now (for its menu). */
    val instrumentSize get() = rulerScale

    /** Its angle as it reads on it (whole degrees 0–359, counter-clockwise as on paper). */
    val instrumentDegrees get() = instrumentShownDegrees(rulerAngle)

    /** Turned to [deg] as it reads (its angle field), about its point (the Geodreieck's 0). */
    fun setInstrumentDegrees(deg: Float) {
        if (!rulerOn || isCompass) return
        rulerAngle = instrumentAngleOfDegrees(deg)
        invalidate()
    }

    /** A single finger on the instrument that hasn't moved, lifted soon: a tap (its angle field). */
    private var rulerTap = false

    /** Whether a finger at screen (sx, sy) is on the instrument's grip. */
    private fun onRulerGrip(sx: Float, sy: Float): Boolean {
        if (!rulerOn || isCompass) return false
        val g = instrumentGrip(instrumentKind.toUByte(), rulerScale)
        val c = kotlin.math.cos(rulerAngle); val sn = kotlin.math.sin(rulerAngle)
        val gx = rulerCx + g[0] * c - g[1] * sn; val gy = rulerCy + g[0] * sn + g[1] * c
        return hypot(toWorldX(sx) - gx, toWorldY(sy) - gy) * scale <= 20f * density
    }

    /**
     * The instrument back where it can be used: the ruler, Geodreieck or protractor in the middle
     * of the view, the compass without its needle (set it again). Picking the instrument in use
     * again does this (it did nothing, so one moved out of sight couldn't be brought back).
     */
    fun bringInstrument() {
        if (isCompass) compassReset() else placeRuler()
        invalidate()
    }

    // --- the compass ---------------------------------------------------------------------
    // Pen down sets the needle (snapping to stroke ends and crossings), dragging sets the radius
    // (half centimetres, or whole squares on squared paper); then the pen draws round the needle.
    // Starting on the needle moves it.

    private var compassStage = 0 // 0 no needle, 1 setting the radius, 2 ready to draw
    private var compassX = 0f
    private var compassY = 0f
    private var compassR = 0f
    private var compassPage: Placed? = null
    private var compassMovingNeedle = false
    /** The needle was only tapped (not moved): the compass starts over (needle and radius anew). */
    private var compassNeedleMoved = false
    private var compassA0 = 0f
    private var compassSweep = 0f
    private var compassLast = 0f
    private var compassStart = 0L
    private var compassPreview: Path? = null

    private fun compassReset() { compassStage = 0; compassPreview = null; compassMovingNeedle = false }

    /** Fills the closed area at (lx, ly) of [p] (sheet points) with the colour in use: a tint, or hatching. */
    private fun fillAt(m: NotebookModel, p: Placed, lx: Float, ly: Float, base: Int = freeInk ?: Tools.inks[colorIdx], hatch: Boolean = Settings.fillHatch) {
        if (m.sheets[p.sheetId] == null) return
        // A board has no edge: a window round the tap.
        val area = if (p.isBoard) listOf(lx - 600f, ly - 600f, lx + 600f, ly + 600f) else listOf(0f, 0f, p.rect.width(), p.rect.height())
        val b = FfiBrush(0.8f, 0f, ((base and 0x00FFFFFF) or ((if (hatch) 0xFF else 0x59) shl 24)).toUInt(), (KIND_FILL or (if (hatch) 1 shl 4 else 0)).toUByte())
        // The core reads the page's strokes itself: drawn solid, the gaps at their ends bridged.
        m.fillRegion(p.sheetId, lx, ly, area) { bytes ->
            if (bytes.isEmpty()) { listener?.onMessage("Die Fläche ist nicht geschlossen"); return@fillRegion }
            m.addStroke(p.sheetId, b, bytes, floatsOf(strokeOutline(b, bytes)))
            invalidate()
        }
    }

    /**
     * A colour dragged out of the tool bar and let go at screen (sx, sy) of this view: the closed
     * area there fills with it (see-through, or hatched). False when that isn't on a page.
     */
    fun dropFill(sx: Float, sy: Float, color: Int, hatch: Boolean): Boolean {
        val m = model ?: return false
        if (readOnly) return false
        val wx = toWorldX(sx); val wy = toWorldY(sy)
        // In a board on its own the points are the board's (as for pasting).
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return false
        fillAt(m, p, wx - p.rect.left, wy - p.rect.top, color, hatch)
        return true
    }

    /** Where a pin snaps near (wx, wy): ends and crossings of the page's strokes (world). */
    private fun pinAt(p: Placed, wx: Float, wy: Float): FloatArray {
        val st = model?.sheets?.get(p.sheetId) ?: return floatArrayOf(wx, wy)
        val ends = ArrayList<Float>()
        for (s in st.strokes) if (s.ends.size >= 9) {
            ends += s.ends[0] + p.rect.left; ends += s.ends[1] + p.rect.top
            ends += s.ends[4] + p.rect.left; ends += s.ends[5] + p.rect.top
            ends += s.ends[8]
        }
        val hit = snapPin(ends, wx, wy, 10f * density / scale)
        return if (hit.size == 2) floatArrayOf(hit[0], hit[1]) else floatArrayOf(wx, wy)
    }

    private fun compassDown(p: Placed, wx: Float, wy: Float, now: Long) {
        action = Action.COMPASS
        compassStart = now
        when {
            compassStage != 2 -> {
                val pin = pinAt(p, wx, wy)
                compassX = pin[0]; compassY = pin[1]; compassR = 0f; compassPage = p; compassStage = 1
            }
            hypot(wx - compassX, wy - compassY) < 16f * density / scale -> { compassMovingNeedle = true; compassNeedleMoved = false }
            // The grip on the circle (right of the needle): the radius changes, the needle stays.
            hypot(wx - (compassX + compassR), wy - compassY) < 16f * density / scale -> compassStage = 1
            else -> {
                compassA0 = kotlin.math.atan2(wy - compassY, wx - compassX); compassLast = compassA0; compassSweep = 0f
            }
        }
        invalidate()
    }

    private fun compassMove(wx: Float, wy: Float) {
        val p = compassPage ?: return
        when {
            compassStage == 1 -> {
                val square = if (p.spec.background == FfiBackground.GRID) p.spec.spacing else 0f
                compassR = compassSnapRadius(hypot(wx - compassX, wy - compassY), square)
            }
            compassMovingNeedle -> {
                val pin = pinAt(p, wx, wy); compassX = pin[0]; compassY = pin[1]; compassNeedleMoved = true
                // The arcs go on the page the needle is on now (they went to the first one).
                model?.let { m -> (board ?: m.placed.firstOrNull { it.rect.contains(compassX, compassY) })?.let { compassPage = it } }
            }
            else -> {
                val a = kotlin.math.atan2(wy - compassY, wx - compassX)
                var d = a - compassLast
                while (d > Math.PI) d -= (2 * Math.PI).toFloat()
                while (d < -Math.PI) d += (2 * Math.PI).toFloat()
                compassSweep = (compassSweep + d).coerceIn(-(2 * Math.PI).toFloat(), (2 * Math.PI).toFloat())
                compassLast = a
                val samples = compassArc(compassX, compassY, compassR, compassA0, compassSweep, 0.5f, 0u, 1u)
                compassPreview = InkStroke.pathOf(floatsOf(strokeOutline(brush, samples)))
            }
        }
        invalidate()
    }

    private fun compassUp(m: NotebookModel, now: Long) {
        val p = compassPage
        when {
            compassStage == 1 -> compassStage = if (compassR > 2f) 2 else 0
            compassMovingNeedle -> { compassMovingNeedle = false; if (!compassNeedleMoved) compassReset() }
            p != null && abs(compassSweep) > 0.05f -> {
                // Nearly round: the whole circle.
                val sweep = if (abs(compassSweep) > 2 * Math.PI - 0.15) (if (compassSweep > 0) 1 else -1) * (2 * Math.PI).toFloat() else compassSweep
                val world = floatsOf(compassArc(compassX, compassY, compassR, compassA0, sweep, 0.5f, 0u, (now - compassStart).toUInt()))
                for (i in 0 until world.size / 4) { world[i * 4] -= p.rect.left; world[i * 4 + 1] -= p.rect.top }
                val bytes = bytesOf(world)
                val b = brush
                m.addStroke(p.sheetId, b, bytes, floatsOf(strokeOutline(b, bytes)))
            }
        }
        compassPreview = null
        action = Action.NONE
        invalidate()
    }

    private fun drawCompass(c: Canvas) {
        if (compassStage == 0) return
        rulerEdge.strokeWidth = 1.5f / scale
        c.drawCircle(compassX, compassY, 3f / scale, rulerEdge)
        c.drawLine(compassX - 6f / scale, compassY, compassX + 6f / scale, compassY, rulerEdge)
        c.drawLine(compassX, compassY - 6f / scale, compassX, compassY + 6f / scale, rulerEdge)
        if (compassR > 0f) {
            rulerEdge.alpha = 90; c.drawCircle(compassX, compassY, compassR, rulerEdge); rulerEdge.alpha = 0xF2
            // The radius grip: dragged, the circle grows or shrinks round the needle.
            if (compassStage == 2) { c.drawCircle(compassX + compassR, compassY, 5f / scale, rulerEdge); c.drawCircle(compassX + compassR, compassY, 2f / scale, rulerEdge) }
            labelPaint.textSize = 11f / scale
            labelPaint.color = 0xFF1E1E22.toInt()
            c.drawText(compassLabel(compassR), compassX + 8f / scale, compassY - 8f / scale, labelPaint)
            labelPaint.color = 0xFF787880.toInt()
        }
        compassPreview?.let { remoteInkPaint.color = brush.color.toInt(); c.drawPath(it, remoteInkPaint) }
    }

    /** World point in ruler coordinates (along, across). */
    private fun rulerLocal(wx: Float, wy: Float): FloatArray {
        val dx = wx - rulerCx; val dy = wy - rulerCy
        val c = kotlin.math.cos(-rulerAngle); val sn = kotlin.math.sin(-rulerAngle)
        return floatArrayOf(dx * c - dy * sn, dx * sn + dy * c)
    }

    private fun rulerContains(wx: Float, wy: Float): Boolean =
        rulerOn && !isCompass && instrumentContains(instrumentKind.toUByte(), rulerCx, rulerCy, rulerAngle, rulerScale, wx, wy)

    /** Which instrument edge a pen at (wx, wy) is touching: its index + 1, 0 none. */
    private fun rulerEdgeAt(wx: Float, wy: Float): Int {
        if (!rulerOn || isCompass) return 0
        return instrumentEdgeAt(instrumentKind.toUByte(), rulerCx, rulerCy, rulerAngle, rulerScale, wx, wy, 18f * density / scale) + 1
    }

    /** Projects a world point onto the chosen edge (ink lies along the outside of it). */
    private fun snapToRuler(wx: Float, wy: Float, edge: Int): FloatArray =
        instrumentSnap(instrumentKind.toUByte(), rulerCx, rulerCy, rulerAngle, rulerScale, wx, wy, (edge - 1).coerceAtLeast(0).toUInt(), brush.width).toFloatArray()

    /**
     * Where the view is, relative to the page in focus: "sheet|scale|x|y|width" (x, y: the
     * screen's top-left corner in page coordinates). Saved when the notebook closes.
     */
    fun cameraState(): String? {
        if (board != null || width == 0) return null
        val p = focusedSheet() ?: return null
        // (From where the left edge would be without a bar at a side.)
        return "${p.sheetId}|$scale|${toWorldX(midX - width / 2f) - p.rect.left}|${toWorldY(0f) - p.rect.top}|$width"
    }

    /** Back to a [cameraState]; false when that page is gone (then the caller opens as usual). */
    fun restoreCamera(state: String): Boolean {
        val f = state.split('|')
        if (f.size < 5 || width == 0) return false
        val p = model?.placed?.firstOrNull { it.sheetId == f[0] } ?: return false
        if (p.isBoard) return false
        val w0 = f[4].toFloatOrNull() ?: return false
        var s1 = f[1].toFloatOrNull() ?: return false
        val x = f[2].toFloatOrNull() ?: return false
        val y = f[3].toFloatOrNull() ?: return false
        if (w0 > 0f && w0 != width.toFloat()) s1 *= width / w0 // turned since: same part of the page across
        s1 = s1.coerceIn(minScale(), maxScale())
        if (lock != Lock.NONE) lockCenterX = p.rect.centerX()
        moveTo(s1, midX - width / 2f - (p.rect.left + x) * s1, -(p.rect.top + y) * s1, animate = false)
        return true
    }

    private fun minScale(): Float = if (board != null) 0.08f * width / NotebookModel.BOARD_W else width / ((model?.bounds?.width() ?: NotebookModel.A4_W) + 600f)
    private fun maxScale(): Float = if (board != null) 10f * width / NotebookModel.BOARD_W else width / NotebookModel.A4_W * 8f

    private fun clampTransform() {
        if (board != null) return // infinite
        // Slide mode: never smaller than the slide fitting, never past its edges (presenting:
        // the slide covers its area; editing, zoomed in, it may go under the bars).
        slide?.let { r ->
            val fit = slideFitScale(r)
            if (scale < fit) scale = fit
            val f = slideFrame()
            val m = 20f * density
            val o = if (stage != null) f else RectF(m, m, width - m, height - m)
            tx = if (r.width() * scale <= f.width() + 0.5f) f.centerX() - r.centerX() * scale else tx.coerceIn(o.right - r.right * scale, o.left - r.left * scale)
            ty = if (r.height() * scale <= f.height() + 0.5f) f.centerY() - r.centerY() * scale else ty.coerceIn(o.bottom - r.bottom * scale, o.top - r.top * scale)
            return
        }
        val m = model ?: return
        val b = m.bounds
        if (b.isEmpty) return
        // Keep some of the content on screen.
        val slack = 0.5f
        tx = tx.coerceIn(width * slack - b.right * scale, width * (1 - slack) - b.left * scale)
        ty = ty.coerceIn(height * slack - b.bottom * scale, height * (1 - slack) - b.top * scale)
    }

    private fun changed() {
        invalidate()
        listener?.onViewState()
        sendPresence(false)
    }

    /** The text box at (lx, ly) on [p]'s sheet (a little slack around it), topmost first. */
    private fun textAt(p: Placed, lx: Float, ly: Float): uniffi.n0te_ffi.FfiTextBox? {
        val st = model?.sheets?.get(p.sheetId) ?: return null
        val slack = 6f / scale
        return st.texts.lastOrNull { TextBoxes.contains(it, lx, ly, slack) }
    }

    /** With the text tool: dashed frames around the text boxes; the one being edited in red. */
    private fun drawTextFrames(c: Canvas, m: NotebookModel) {
        val editing = editingText
        if (tool != Tool.TEXT && editing == null) return
        for (p in m.placed) {
            if (tool != Tool.TEXT && p.sheetId != editing?.first) continue
            val st = m.sheets[p.sheetId] ?: continue
            for (b in st.texts) {
                if (b.id == BODY_ID) continue
                val on = editing?.first == p.sheetId && editing.second == b.id
                if (!on && tool != Tool.TEXT) continue
                val r = TextBoxes.bounds(b).apply { offset(p.rect.left, p.rect.top); inset(-4f / scale, -4f / scale) }
                textFrame.strokeWidth = (if (on) 2f else 1f) / scale
                textFrame.color = if (on) 0xFFD71921.toInt() else 0x80D71921.toInt()
                textFrame.pathEffect = if (on) null else DashPathEffect(floatArrayOf(5f / scale, 4f / scale), 0f)
                c.drawRect(r, textFrame)
            }
        }
    }

    /** Scrolls so the text box is in the upper part of the screen (above the keyboard). */
    fun revealText(sheetId: String, boxId: String) {
        val m = model ?: return
        val p = m.placed.firstOrNull { it.sheetId == sheetId } ?: return
        val b = m.sheets[sheetId]?.texts?.firstOrNull { it.id == boxId }
        val top = p.rect.top + (b?.y ?: 64f)
        val sy = ty + top * scale
        if (sy > height * 0.42f || sy < height * 0.08f) animateTo(scale, tx, ty - (sy - height * 0.2f))
    }

    /** Moves the pages by [dy] screen pixels (keeps the text cursor above the keyboard). */
    fun nudge(dy: Float) = animateTo(scale, tx, ty + dy)

    /** Sends this view's position now (live heartbeat, after opening). */
    fun pushPresence() = sendPresence(true)

    /** This view's position for the laptop (sheet points of the sheet in focus), ≤ 10×/s. */
    private fun sendPresence(force: Boolean, laserScreen: PointF? = null) {
        val sink = live ?: return
        val now = SystemClock.uptimeMillis()
        if (!force && now - presenceAt < 100) return
        presenceAt = now
        val p = focusedSheet() ?: return
        val v = seen()
        val r = floatArrayOf(toWorldX(v.left) - p.rect.left, toWorldY(v.top) - p.rect.top, toWorldX(v.right) - p.rect.left, toWorldY(v.bottom) - p.rect.top)
        val laser = laserScreen?.let { floatArrayOf(toWorldX(it.x) - p.rect.left, toWorldY(it.y) - p.rect.top) }
        sink.presence(p.sheetId, r, scale, laser)
    }

    /** New samples of the stroke being drawn go to the laptop (batched, ≤ 20×/s). */
    private fun sendLiveSamples(done: Boolean) {
        val sink = live ?: return
        val p = target ?: return
        val now = SystemClock.uptimeMillis()
        if (!done && liveHold) return
        if (!done && (count - liveSent < 4 || now - liveSentAt < 50)) return
        val from = liveSent.coerceAtMost(count)
        if (from == count && !done) return
        sink.samples(p.sheetId, liveStrokeId, liveSeq++, brush, bytesOf(samples.copyOfRange(from * 4, count * 4)), done)
        liveSent = count
        liveSentAt = now
    }

    /** A finger resting without moving: after [HOLD_MS] the hold menu (paste here, …). */
    private var holdId = -1
    private val fingerHold = Runnable {
        val f = fingers[holdId] ?: return@Runnable
        if (f.rejected || gesture != Gesture.PAN_PENDING || panId != holdId || activeFingers().size != 1 || penId != -1) return@Runnable
        if (hypot(f.x - f.downX, f.y - f.downY) >= touchSlop) return@Runnable
        // Taken: no pan, no tap when it lifts.
        gesture = Gesture.NONE
        panId = -1
        performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
        // On something (a picture, a graph, a written word, a drawn line): it is selected and
        // the finger carries it on. On an empty spot: the menu (paste here, text here, …).
        // Something copied waiting to be pasted: the menu also on something (pasting onto
        // writing used to pick the writing up instead), with "Auswählen" in it.
        if (N0te.pasteWaiting() && holdPick(f.x, f.y) != null) { holdFinger = f.id; listener?.onFingerHold(f.x, f.y, onSomething = true) }
        else if (!holdSelect(f)) { holdFinger = f.id; listener?.onFingerHold(f.x, f.y, onSomething = false) }
    }

    /** 1.0 (pkg M): the pointer that opened the hold menu (its moves go to [Listener.onHoldDrag]), or -1. */
    private var holdFinger = -1

    /** Tells the hold menu where its finger is now; never takes the event (the view's own handling goes on). */
    private fun reportHoldDrag(ev: MotionEvent) {
        val i = ev.findPointerIndex(holdFinger)
        if (i < 0) { holdFinger = -1; return }
        when (ev.actionMasked) {
            MotionEvent.ACTION_MOVE -> listener?.onHoldDrag(ev.getX(i), ev.getY(i), up = false)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> if (ev.getPointerId(ev.actionIndex) == holdFinger) {
                listener?.onHoldDrag(ev.getX(i), ev.getY(i), up = true)
                holdFinger = -1
            }
            MotionEvent.ACTION_CANCEL -> holdFinger = -1
        }
    }

    /** 1.0 (pkg M, "Auch mit dem Stift halten"): the pen resting where it came down opens the hold menu. */
    private var penHoldId = -1
    private var penHoldX = 0f
    private var penHoldY = 0f
    private val penHold = Runnable {
        if (penHoldId == -1 || penId != penHoldId || action != Action.INK) return@Runnable
        val (x, y) = penHoldX to penHoldY
        cancelInk()
        performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
        holdFinger = penHoldId
        penHoldId = -1
        listener?.onFingerHold(x, y, onSomething = false)
    }

    /** What a held finger picks up: [strokes] (a word, or a straight line on its own), [image] (a picture, a graph) or [text] (a typed text box) on [p]. */
    private class HoldPick(val p: Placed, val strokes: List<InkStroke>?, val image: uniffi.n0te_ffi.FfiImage?, val text: uniffi.n0te_ffi.FfiTextBox? = null)

    /** What lies under screen (x, y) for a held finger; null on empty paper (or read only). */
    private fun holdPick(sx: Float, sy: Float): HoldPick? {
        val m = model ?: return null
        if (readOnly) return null
        val wx = toWorldX(sx); val wy = toWorldY(sy)
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return null
        val st = m.sheets[p.sheetId] ?: return null
        val tx = wx - p.rect.left; val ty = wy - p.rect.top
        val r = 12f * density / scale
        // Ink lies on top: a stroke under the finger first (its whole word), else the box there.
        val s = st.strokes.lastOrNull { it.id !in st.hidden && RectF(it.bounds).apply { inset(-r, -r) }.contains(tx, ty) && polygonNear(it.outline, tx, ty, r) }
        if (s != null && LineGrip.straight(s.ends, LineGrip.HOLD_MIN)) {
            // A straight line on its own (even right by the writing): its ends get the grips
            // that make it longer or shorter.
            return HoldPick(p, listOf(s), null)
        }
        if (s != null) {
            val boxes = st.strokes.filter { it.id !in st.hidden && it.kind != 2 }.map { InkLines.Box(it.id, it.bounds.left, it.bounds.top, it.bounds.right, it.bounds.bottom) }
            val ids = InkLines.word(boxes, s.id).toSet()
            return HoldPick(p, st.strokes.filter { it.id in ids }.ifEmpty { listOf(s) }, null)
        }
        val im = st.images.lastOrNull { onImage(it, tx, ty) }
        if (im != null) return HoldPick(p, null, im)
        // Typed text: held, the box is selected and the finger carries it (a tap still edits it).
        val t = st.texts.lastOrNull { TextBoxes.contains(it, tx, ty, 4f) } ?: return null
        return HoldPick(p, null, null, t)
    }

    private fun selectPick(h: HoldPick) {
        val im = h.image
        val t = h.text
        if (h.strokes != null) selectStrokes(h.p.sheetId, h.strokes)
        else if (im != null) {
            selection = Selection(h.p.sheetId, setOf(im.id), turnedBox(im))
            listener?.onSelectionChanged(selection)
        } else if (t != null) {
            selection = Selection(h.p.sheetId, setOf(t.id), TextBoxes.bounds(t))
            listener?.onSelectionChanged(selection)
        }
    }

    /** The hold menu's "Auswählen": selects what lies at screen (x, y), as a held finger would. */
    fun selectAt(x: Float, y: Float) {
        val h = holdPick(x, y) ?: return
        selectPick(h)
        selDx = 0f; selDy = 0f; selScale = 1f
        invalidate()
    }

    /** Selects what lies under the held finger [f] and lets the finger move it; false if nothing does. */
    private fun holdSelect(f: Finger): Boolean {
        val h = holdPick(f.x, f.y) ?: return false
        selectPick(h)
        // The finger carries it on (lifted without moving, it just stays selected).
        selDx = 0f; selDy = 0f; selScale = 1f
        action = Action.MOVE_SEL
        actionId = f.id
        actionStylus = false
        actionDownX = f.x; actionDownY = f.y
        actionDownAt = SystemClock.uptimeMillis()
        startSelDrag()
        invalidate()
        return true
    }

    /** Pastes the clipboard centred at screen (x, y) on the page there (the hold menu). */
    fun pasteAt(x: Float, y: Float) {
        val clip = N0te.clip ?: return
        val m = model ?: return
        N0te.clipPasted = true
        val wx = toWorldX(x); val wy = toWorldY(y)
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: focusedSheet() ?: return
        val cx = (if (p.isBoard) wx else wx.coerceIn(p.rect.left, p.rect.right)) - p.rect.left
        val cy = (if (p.isBoard) wy else wy.coerceIn(p.rect.top, p.rect.bottom)) - p.rect.top
        val img = clip.image
        if (img != null) {
            placeImage(p, img.blob, img.w, img.h, cx, cy)
            return
        }
        // Whole on the page where it fits (a selection from several pages is taller than it looks).
        val hw = clip.bounds.width() / 2f; val hh = clip.bounds.height() / 2f
        val px = if (board != null) cx else cx.coerceIn(min(hw, p.rect.width() / 2f), max(p.rect.width() - hw, p.rect.width() / 2f))
        val py = if (board != null) cy else cy.coerceIn(min(hh, p.rect.height() / 2f), max(p.rect.height() - hh, p.rect.height() / 2f))
        m.pasteStrokes(p.sheetId, clip.data, px - clip.bounds.centerX(), py - clip.bounds.centerY()) { added -> selectStrokes(p.sheetId, added) }
    }

    /** The page under screen (x, y) and the point there in sheet points (the hold menu's "Text hier"). */
    fun pageAt(x: Float, y: Float): Pair<Placed, android.graphics.PointF>? {
        val m = model ?: return null
        val wx = toWorldX(x); val wy = toWorldY(y)
        val p = m.placed.firstOrNull { it.rect.contains(wx, wy) && !it.isBoard } ?: return null
        return p to android.graphics.PointF(wx - p.rect.left, wy - p.rect.top)
    }

    /** As [pageAt], boards too (the board shown alone is everywhere): where a finger is held. */
    fun spotAt(x: Float, y: Float): Pair<Placed, android.graphics.PointF>? {
        val m = model ?: return null
        val wx = toWorldX(x); val wy = toWorldY(y)
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return null
        return p to android.graphics.PointF(wx - p.rect.left, wy - p.rect.top)
    }

    /** A device left: its frame goes. */
    fun hideRemote(device: String) {
        // Followed and looking nowhere: nothing to go back to meanwhile.
        if (device == followDevice) followAt = null
        // Its strokes being drawn go with it (a device that left never finishes them).
        val ink = remoteInk.keys.removeAll { it.startsWith("$device/") }
        if (remotes.remove(device) != null || ink) invalidate()
    }

    /** "Ansicht der Gäste zeigen" turned off: guests' (and the owner's) frames go at once. */
    fun hideOthers() {
        if (remotes.values.removeAll { !it.own }) invalidate()
    }

    /** Another device's view: shown as a frame; followed if it is the one to follow. */
    fun showRemote(device: String, view: RemoteView) {
        remotes[device] = view
        if (followDevice == device) followTo(view.sheetId, view.rect)
        invalidate()
    }

    /**
     * The followed device looks at [rect] of [sheetId]: this view eases there (core `follow`),
     * and back there after a locked hand move. Updates come up to ten times a second: a new one
     * on the way changes where it goes (each one started a jump of its own before). While the
     * hand moves the view, it waits (no tug of war).
     */
    fun followTo(sheetId: String, rect: RectF) {
        followAt = sheetId to RectF(rect)
        if (board != null || fingers.isNotEmpty()) return
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return
        if (rect.width() <= 1f) return
        val s1 = (width / rect.width()).coerceIn(minScale(), maxScale())
        followTarget = floatArrayOf(p.rect.left + rect.centerX(), p.rect.top + rect.centerY(), s1)
        if (!followRunning) {
            followRunning = true
            followLast = SystemClock.uptimeMillis()
            postOnAnimation(followFrame)
        }
    }

    /** Where following goes (middle x, y in content points, scale), the last frame, whether it runs. */
    private var followTarget: FloatArray? = null
    private var followLast = 0L
    private var followRunning = false
    private val followFrame = object : Runnable {
        override fun run() {
            val to = followTarget
            // Arrived, or the hand took over: it stops (the next update starts it again).
            if (to == null || fingers.isNotEmpty() || width == 0) { followRunning = false; return }
            // The pen is writing (or erasing, selecting …): the page holds still under it; on afterwards.
            if (action != Action.NONE && action != Action.TAP) { followLast = SystemClock.uptimeMillis(); postOnAnimation(this); return }
            val now = SystemClock.uptimeMillis()
            val dt = (now - followLast) / 1000f
            followLast = now
            val cur = listOf((width / 2f - tx) / scale, (height / 2f - ty) / scale, scale)
            val r = uniffi.n0te_ffi.followStep(cur, to.toList(), dt, width.toFloat(), height.toFloat())
            anim?.cancel()
            scroller.forceFinished(true)
            scale = r[2]
            tx = width / 2f - r[0] * r[2]
            ty = height / 2f - r[1] * r[2]
            changed()
            if (r[3] >= 1f) { followTarget = null; followRunning = false } else postOnAnimation(this)
        }
    }

    /** Last known view of another device (null: it hasn't shown where it looks). */
    fun remoteView(device: String): RemoteView? = remotes[device]

    /** Moves this view to show [rect] (sheet points) of [sheetId], animated (jump / summon / follow). */
    fun lookAt(sheetId: String, rect: RectF): Boolean {
        if (board != null) return false
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: return false
        if (rect.width() <= 1f) return false
        val s1 = (width / rect.width()).coerceIn(minScale(), maxScale())
        val cx = p.rect.left + rect.centerX(); val cy = p.rect.top + rect.centerY()
        animateTo(s1, width / 2f - cx * s1, height / 2f - cy * s1)
        return true
    }

    /** Where this view looks: the sheet in focus and the screen in its points (to summon guests here). */
    fun currentView(): Pair<String, FloatArray>? {
        val p = focusedSheet() ?: return null
        return p.sheetId to floatArrayOf(toWorldX(0f) - p.rect.left, toWorldY(0f) - p.rect.top, toWorldX(width.toFloat()) - p.rect.left, toWorldY(height.toFloat()) - p.rect.top)
    }

    /** When a finger last moved the page (unix ms): in a pair this view leads then (pkg G). */
    var handAt = 0L
        private set

    /** Moving the page by hand ends following (it would snap back with the next update). */
    private fun breakFollow() {
        handAt = System.currentTimeMillis()
        if (followDevice == null) return
        // Led: it can't end here; the view goes back when the fingers lift.
        if (followLocked) { snapBack = true; return }
        followDevice = null
        listener?.onFollowStopped()
    }

    /** Samples of a stroke another device is drawing. */
    fun remoteSamples(device: String, stroke: Long, sheetId: String, brush: FfiBrush, bytes: ByteArray, done: Boolean) {
        val key = "$device/$stroke"
        if (key in remoteCancelled) return
        val ri = remoteInk.getOrPut(key) { RemoteInk(sheetId, brush) }
        ri.samples += floatsOf(bytes)
        ri.path = InkStroke.pathOf(floatsOf(strokeOutline(brush, bytesOf(ri.samples))))
        val now = SystemClock.uptimeMillis()
        ri.lastAt = now
        if (done) ri.doneAt = now
        // Unfinished ones too once nothing came for a while (the other device dropped off, its
        // last packet got lost): they stayed on screen for good.
        remoteInk.entries.removeAll { (it.value.doneAt > 0 && now - it.value.doneAt > REMOTE_DONE_MS) || (it.value.doneAt == 0L && now - it.value.lastAt > 15_000) }
        invalidate()
    }

    /**
     * A sheet was reloaded: finished remote strokes that it now holds go (same colour, about
     * the same extent). One drawn after the save that triggered this stays, or it would blink.
     */
    fun sheetReloaded(sheetId: String) {
        val stored = model?.sheets?.get(sheetId)?.strokes ?: return
        remoteInk.entries.removeAll { (_, ri) ->
            if (ri.sheetId != sheetId || ri.doneAt == 0L || ri.samples.size < 4) return@removeAll false
            var x0 = Float.MAX_VALUE; var y0 = Float.MAX_VALUE; var x1 = -Float.MAX_VALUE; var y1 = -Float.MAX_VALUE
            for (i in 0 until ri.samples.size / 4) {
                val x = ri.samples[4 * i]; val y = ri.samples[4 * i + 1]
                if (x < x0) x0 = x; if (y < y0) y0 = y; if (x > x1) x1 = x; if (y > y1) y1 = y
            }
            val tol = 2f + ri.brush.width * 2f + 0.2f * maxOf(x1 - x0, y1 - y0)
            stored.any { s ->
                s.color == ri.brush.color.toInt() && kotlin.math.abs(s.bounds.left - x0) <= tol && kotlin.math.abs(s.bounds.top - y0) <= tol &&
                    kotlin.math.abs(s.bounds.right - x1) <= tol && kotlin.math.abs(s.bounds.bottom - y1) <= tol
            }
        }
        invalidate()
    }

    /** Strokes from elsewhere that were dropped, so a late piece doesn't bring one back (live messages may arrive out of order). */
    private val remoteCancelled = HashMap<String, Long>()

    /** A stroke another device sent live won't be kept (it scribbled something out). */
    fun remoteCancel(device: String, stroke: Long) {
        val now = SystemClock.uptimeMillis()
        remoteCancelled.entries.removeAll { now - it.value > 10_000 }
        remoteCancelled["$device/$stroke"] = now
        if (remoteInk.remove("$device/$stroke") != null) invalidate()
    }

    private fun drawRemote(c: Canvas, m: NotebookModel) {
        // Finished ones whose stored stroke never came (scribbled away, a message lost) go after
        // a few seconds, also when nobody draws on.
        val now = SystemClock.uptimeMillis()
        if (remoteInk.entries.removeAll { it.value.doneAt > 0 && now - it.value.doneAt > REMOTE_DONE_MS }) invalidate()
        if (remoteInk.values.any { it.doneAt > 0 }) postInvalidateDelayed(REMOTE_DONE_MS + 100)
        for (ri in remoteInk.values) {
            val p = m.placed.firstOrNull { it.sheetId == ri.sheetId } ?: continue
            c.save(); c.translate(p.rect.left, p.rect.top)
            remoteInkPaint.color = ri.brush.color.toInt()
            c.drawPath(ri.path, remoteInkPaint)
            c.restore()
        }
        for ((device, rv) in remotes) {
            val p = m.placed.firstOrNull { it.sheetId == rv.sheetId } ?: continue
            val r = RectF(rv.rect).apply { offset(p.rect.left, p.rect.top) }
            // Guests and owners: shown or not when they arrive (Settings.guestFrames).
            if (!rv.own || Settings.remoteFrame) {
                remotePaint.strokeWidth = 2f / scale
                c.drawRoundRect(r, 4f / scale, 4f / scale, remotePaint)
                remoteLabel.textSize = 10f / scale
                c.drawText(rv.name.uppercase(), r.left + 5f / scale, r.top + 13f / scale, remoteLabel)
            }
            rv.laser?.let {
                remoteLaser.color = Laser.shown(device, LASER_RED).colour; remoteLaser.alpha = 0xE6
                c.drawCircle(p.rect.left + it.x, p.rect.top + it.y, 6f / scale, remoteLaser)
            }
        }
    }

    private fun transformed() {
        clampTransform()
        if (board != null) showMinimap()
        changed()
    }

    fun clearSelection() {
        if (selection == null) return
        val sel = selection!!
        for (part in sel.parts) model?.state(part.sheetId)?.let { it.floating = emptySet(); it.invalidateNode() }
        selection = null
        for (e in selInk.values) e.node.discardDisplayList()
        selInk.clear()
        listener?.onSelectionChanged(null)
        invalidate()
    }

    /** Copies the selection to the ink clipboard; [cut] also removes it. */
    fun copySelection(cut: Boolean, then: () -> Unit = {}) {
        val sel = selection ?: return
        val m = model ?: return
        if (!sel.multi) {
            m.copyStrokes(sel.sheetId, sel.ids) { data ->
                N0te.clip = Clip(data, RectF(sel.bounds))
                if (cut) cutCopied(sel)
                then()
            }
            return
        }
        // Several pages: every part shifted into one frame (the box's top-left at 0, 0).
        val u = selUnion(sel)
        val all = ArrayList<uniffi.n0te_ffi.FfiStrokeData>()
        var left = sel.parts.size
        for (part in sel.parts) {
            val p = placedFor(part.sheetId)
            if (p == null) { left--; continue }
            m.copyStrokes(part.sheetId, part.ids) { data ->
                all += data.map { shifted(it, p.rect.left - u.left, p.rect.top - u.top) }
                if (--left == 0) {
                    N0te.clip = Clip(all, RectF(0f, 0f, u.width(), u.height()))
                    if (cut) cutCopied(sel)
                    then()
                }
            }
        }
    }

    /** The pen (or a finger drawing) is at work on the page. */
    val penBusy: Boolean get() = action != Action.NONE && action != Action.TAP

    fun moved(d: uniffi.n0te_ffi.FfiStrokeData, dx: Float, dy: Float) = shifted(d, dx, dy)

    /** Stroke data moved by (dx, dy) (samples: little-endian x, y, pressure, time). */
    private fun shifted(d: uniffi.n0te_ffi.FfiStrokeData, dx: Float, dy: Float): uniffi.n0te_ffi.FfiStrokeData {
        val b = java.nio.ByteBuffer.wrap(d.samples.copyOf()).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        var i = 0
        while (i + 16 <= d.samples.size) { b.putFloat(i, b.getFloat(i) + dx); b.putFloat(i + 4, b.getFloat(i + 4) + dy); i += 16 }
        return uniffi.n0te_ffi.FfiStrokeData(d.brush, b.array())
    }

    /** Pastes the clipboard in the middle of the screen on the sheet in focus, selected. */
    fun paste() {
        val clip = N0te.clip ?: return
        val m = model ?: return
        N0te.clipPasted = true
        val p = focusedSheet() ?: return
        val cx = (if (board != null) toWorldX(width / 2f) else toWorldX(width / 2f).coerceIn(p.rect.left, p.rect.right)) - p.rect.left
        val cy = (if (board != null) toWorldY(height / 2f) else toWorldY(height / 2f).coerceIn(p.rect.top, p.rect.bottom)) - p.rect.top
        val img = clip.image
        if (img != null) {
            placeImage(p, img.blob, img.w, img.h, cx, cy)
            return
        }
        m.pasteStrokes(p.sheetId, clip.data, cx - clip.bounds.centerX(), cy - clip.bounds.centerY()) { added -> selectStrokes(p.sheetId, added) }
    }

    /** Puts a stored picture on [p] centred at (cx, cy) (page points), at most 90 % of the page, and selects it. */
    private fun placeImage(p: Placed, blob: String, w0: Float, h0: Float, cx: Float, cy: Float, maxFrac: Float = 0.9f) {
        val m = model ?: return
        val k = minOf(1f, p.rect.width() * maxFrac / w0, if (p.isBoard) 1f else p.rect.height() * maxFrac / h0)
        val w = w0 * k; val h = h0 * k
        val x = if (p.isBoard) cx - w / 2 else (cx - w / 2).coerceIn(0f, (p.rect.width() - w).coerceAtLeast(0f))
        val y = if (p.isBoard) cy - h / 2 else (cy - h / 2).coerceIn(0f, (p.rect.height() - h).coerceAtLeast(0f))
        m.addImage(p.sheetId, blob, x, y, w, h) { id ->
            selection = Selection(p.sheetId, setOf(id), RectF(x, y, x + w, y + h))
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
        }
    }

    /** A dropped picture: onto the page under the screen point (sx, sy), centred there. */
    fun insertImageAt(blob: String, pxW: Int, pxH: Int, sx: Float, sy: Float) {
        val m = model ?: return
        val wx = toWorldX(sx); val wy = toWorldY(sy)
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: focusedSheet() ?: return
        placeImage(p, blob, pxW / 2f, pxH / 2f, wx.coerceIn(p.rect.left, p.rect.right) - p.rect.left, wy.coerceIn(p.rect.top, p.rect.bottom) - p.rect.top, maxFrac = 0.6f)
    }

    /**
     * [text] as a text box on the page in view, in its middle (a link from the web page beside);
     * false if no page is in view.
     */
    fun insertText(text: String): Boolean {
        val m = model ?: return false
        val p = focusedSheet() ?: return false
        if (p.spec.background == uniffi.n0te_ffi.FfiBackground.TEXT) return false
        val w = 300f
        val x = (toWorldX(width / 2f) - p.rect.left - w / 2).coerceIn(0f, (p.rect.width() - w).coerceAtLeast(0f))
        val y = (toWorldY(height / 2f) - p.rect.top).coerceIn(0f, (p.rect.height() - 40f).coerceAtLeast(0f))
        m.addTextBox(p.sheetId, x, y, w, 12f) { id -> m.setText(p.sheetId, id, text); m.commitPendingTexts(); invalidate() }
        return true
    }

    // --- pkg2 Q: from the web, with its source (WebSources.kt) ------------------------------------

    /** Where something [w] points wide goes: under screen point ([sx], [sy]) (a drop), else in the middle of the view; null on a text page or without a page. */
    private fun webSpot(w: Float, sx: Float?, sy: Float?): Triple<Placed, Float, Float>? {
        val m = model ?: return null
        val drop = sx != null && sy != null
        val wx = if (drop) toWorldX(sx!!) else toWorldX(width / 2f)
        val wy = if (drop) toWorldY(sy!!) else toWorldY(height / 2f)
        val p = (if (drop) board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } else null) ?: focusedSheet() ?: return null
        if (p.spec.background == uniffi.n0te_ffi.FfiBackground.TEXT) return null
        var x = wx - p.rect.left - if (drop) 0f else w / 2
        var y = wy - p.rect.top
        if (!p.isBoard) {
            x = x.coerceIn(0f, (p.rect.width() - w).coerceAtLeast(0f))
            y = y.coerceIn(0f, (p.rect.height() - 40f).coerceAtLeast(0f))
        }
        return Triple(p, x, y)
    }

    /** A quote from a web page as a text box with its source; false without a page for it. */
    fun insertQuote(text: String, src: uniffi.n0te_ffi.FfiSource, sx: Float? = null, sy: Float? = null): Boolean {
        val m = model ?: return false
        val w = 300f
        val (p, x, y) = webSpot(w, sx, sy) ?: return false
        m.addFromWeb(p.sheetId, { h -> h.addQuote(x, y, w, 12f, text, src) }) { invalidate() }
        return true
    }

    /** On a text page in view: the quote at the end of its text, its source under it (core
     *  `quote_into_body`); false when the page in view isn't a text page. */
    fun insertQuoteOnTextPage(text: String, src: uniffi.n0te_ffi.FfiSource): Boolean {
        val m = model ?: return false
        val p = focusedSheet() ?: return false
        if (p.spec.background != uniffi.n0te_ffi.FfiBackground.TEXT || p.isBoard) return false
        m.addFromWeb(p.sheetId, { h -> h.quoteIntoBody(text, src); BODY_ID }) { invalidate() }
        return true
    }

    /** A link card with its source; false without a page for it. */
    fun insertCard(info: uniffi.n0te_ffi.FfiCardInfo, src: uniffi.n0te_ffi.FfiSource, sx: Float? = null, sy: Float? = null): Boolean {
        val m = model ?: return false
        val w = uniffi.n0te_ffi.linkCardWidth()
        val (p, x, y) = webSpot(w, sx, sy) ?: return false
        m.addFromWeb(p.sheetId, { h -> h.addCard(x, y, w, uniffi.n0te_ffi.linkCardSize(), info, src) }) { invalidate() }
        return true
    }

    /** A link as plain text (cards off) with its source (no line under it); false without a page. */
    fun insertLinkText(text: String, src: uniffi.n0te_ffi.FfiSource, sx: Float? = null, sy: Float? = null): Boolean {
        val m = model ?: return false
        val w = 300f
        val (p, x, y) = webSpot(w, sx, sy) ?: return false
        m.addFromWeb(p.sheetId, { h -> h.addLinkText(x, y, w, 12f, text, src) }) { invalidate() }
        return true
    }

    /** A picture from the web (stored blob, pixel size) with its source, at most 60 % of the page, selected (ready to move). */
    fun insertWebImage(blob: String, pxW: Int, pxH: Int, src: uniffi.n0te_ffi.FfiSource, sx: Float? = null, sy: Float? = null): Boolean {
        val m = model ?: return false
        val drop = sx != null && sy != null
        val p = (if (drop) { val wx = toWorldX(sx!!); val wy = toWorldY(sy!!); board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } } else null) ?: focusedSheet() ?: return false
        if (p.spec.background == uniffi.n0te_ffi.FfiBackground.TEXT) return false
        val w0 = pxW / 2f; val h0 = pxH / 2f
        val k = minOf(1f, p.rect.width() * 0.6f / w0, if (p.isBoard) 1f else p.rect.height() * 0.6f / h0)
        val w = w0 * k; val h = h0 * k
        val cx = (if (drop) toWorldX(sx!!) else toWorldX(width / 2f)).coerceIn(p.rect.left, p.rect.right) - p.rect.left
        val cy = (if (drop) toWorldY(sy!!) else toWorldY(height / 2f)).coerceIn(p.rect.top, p.rect.bottom) - p.rect.top
        val x = if (p.isBoard) cx - w / 2 else (cx - w / 2).coerceIn(0f, (p.rect.width() - w).coerceAtLeast(0f))
        val y = if (p.isBoard) cy - h / 2 else (cy - h / 2).coerceIn(0f, (p.rect.height() - h).coerceAtLeast(0f))
        m.addImageFrom(p.sheetId, blob, x, y, w, h, src) { id ->
            selection = Selection(p.sheetId, setOf(id), RectF(x, y, x + w, y + h))
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
        }
        return true
    }

    /** A picked picture (stored blob, pixel size): onto the page in view, about 2 px per point. */
    fun insertImage(blob: String, pxW: Int, pxH: Int) {
        val p = focusedSheet() ?: return
        val w = pxW / 2f; val h = pxH / 2f
        val cx = toWorldX(width / 2f).coerceIn(p.rect.left, p.rect.right) - p.rect.left
        val cy = toWorldY(height / 2f).coerceIn(p.rect.top, p.rect.bottom) - p.rect.top
        placeImage(p, blob, w, h, cx, cy, maxFrac = 0.6f)
    }

    /**
     * A screenshot of [r] (page points) on [p]: rendered fresh at up to 8 px per point — the
     * PDF straight from the PDF engine at that resolution, then images, text and ink on top —
     * whatever the zoom; stored as a JPEG and put on the clipboard to paste anywhere.
     */
    private fun snip(m: NotebookModel, p: Placed, st: SheetState, r: RectF, toPicture: ((android.graphics.Bitmap?) -> Unit)? = null) {
        val s = minOf(8f, 4096f / maxOf(r.width(), r.height()), kotlin.math.sqrt(14_000_000f / (r.width() * r.height()))).coerceAtLeast(1f)
        val wPx = (r.width() * s).toInt().coerceAtLeast(1); val hPx = (r.height() * s).toInt().coerceAtLeast(1)
        listener?.onMessage(if (toPicture == null) "Ausschnitt wird aufgenommen …" else "Bild wird erstellt …")
        // Until it is on the clipboard, "Einfügen" waits for it (not the clipboard from before).
        if (toPicture == null) N0te.snipping = true
        /** One rendered piece of the PDF: [q] its region in the PDF as printed, lying [shift] lower on the page. */
        class Piece(val q: RectF, val shift: Float, var bmp: android.graphics.Bitmap? = null)
        fun compose(pieces: List<Piece>) {
            val bmp = android.graphics.Bitmap.createBitmap(wPx, hPx, android.graphics.Bitmap.Config.ARGB_8888)
            val c = Canvas(bmp)
            c.drawColor(Color.WHITE)
            // The page's paper under it, as the settings say ("Ausschnitt" and "Als Bild" each).
            if (p.spec.pdfBlob == null && (if (toPicture == null) Settings.snipPaper else Settings.picturePaper)) drawPaper(c, p, r, s)
            for (pc in pieces) {
                val pdf = pc.bmp ?: continue
                // The tile starts at the whole pixel at or before the piece's corner.
                val ox = (pc.q.left * s).toInt().toFloat() - r.left * s
                val oy = (pc.q.top * s).toInt().toFloat() + (pc.shift - r.top) * s
                c.save()
                c.clipRect(0f, (pc.q.top + pc.shift - r.top) * s, wPx.toFloat(), (pc.q.bottom + pc.shift - r.top) * s)
                c.drawBitmap(pdf, ox, oy, android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG))
                c.restore()
            }
            c.scale(s, s)
            c.translate(-r.left, -r.top)
            WebCards.draw(c, st.cards())
            for (im in st.images) drawBox(c, im)
            SourceLines.draw(c, st)
            for (stroke in st.strokes) if (RectF.intersects(stroke.bounds, r)) drawStroke(c, stroke)
            TextBoxes.draw(c, st.texts)
            // "Als Bild": the picture goes to the caller, not to the clipboard.
            if (toPicture != null) return toPicture(bmp)
            N0te.background({
                val bytes = Images.jpeg(bmp, 93)
                N0te.library.putBlob(bytes)
            }) { res ->
                N0te.snipping = false
                res.onSuccess { blob ->
                    N0te.clip = Clip(emptyList(), RectF(0f, 0f, r.width(), r.height()), ClipImage(blob, r.width(), r.height()))
                    snipped = p.sheetId to RectF(r)
                    listener?.onSnipped(true)
                }.onFailure {
                    listener?.onMessage("Ausschnitt fehlgeschlagen: ${it.message}")
                    listener?.onSnipped(false)
                }
            }
        }
        val blob = p.spec.pdfBlob ?: return compose(emptyList())
        // Space inserted splits the PDF: each band the region shows is rendered on its own.
        val gaps = p.spec.gaps
        val base = p.spec.height - (1 until gaps.size step 2).sumOf { gaps[it].toDouble() }.toFloat()
        val pieces = PdfTiles.bands(gaps, base).mapNotNull { (src, len, dst) ->
            val top = max(r.top, dst); val bottom = min(r.bottom, dst + len)
            if (bottom <= top) null else Piece(RectF(r.left, top - dst + src, r.right, bottom - dst + src), dst - src)
        }
        if (pieces.isEmpty()) return compose(emptyList())
        var left = pieces.size
        for (pc in pieces) PdfTiles.snip(blob, p.spec.pdfPage, p.spec.width, base, s, pc.q, p.spec.turns) { b -> pc.bmp = b; if (--left == 0) compose(pieces) }
    }

    /** The paper ruling of [p] in [r] (page points) onto [c] at [s] px per point (core `paper::ruling`). */
    private fun drawPaper(c: Canvas, p: Placed, r: RectF, s: Float) {
        val ru = uniffi.n0te_ffi.paperRuling(p.spec.background, p.spec.spacing, p.rect.width(), p.rect.height(), p.isBoard, r.left, r.top, r.right, r.bottom)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
        c.save()
        c.scale(s, s)
        c.translate(-r.left, -r.top)
        fun lines(v: List<Float>, argb: Long, w: Float) {
            if (v.isEmpty()) return
            paint.color = argb.toInt(); paint.strokeWidth = max(w, 1f / s)
            c.drawLines(v.toFloatArray(), paint)
        }
        lines(ru.lines, 0xFFD6DCE6, 0.5f)
        lines(ru.margins, 0xFFEF999C, 0.8f)
        if (ru.dots.isNotEmpty()) {
            paint.style = Paint.Style.FILL; paint.color = 0xFFC2C9D4.toInt()
            val rad = max(0.65f, 0.6f / s)
            var i = 0
            while (i + 1 < ru.dots.size) { c.drawCircle(ru.dots[i], ru.dots[i + 1], rad, paint); i += 2 }
        }
        c.restore()
    }

    /**
     * "Als Bild": the selection's area of its page (everything there, as a cut-out would take it),
     * rendered at up to 8 px per point; [then] gets the picture (null: nothing to take).
     */
    fun pictureOfSelection(then: (android.graphics.Bitmap?) -> Unit) {
        val m = model ?: return then(null)
        val sel = selection ?: return then(null)
        val p = placedFor(sel.sheetId) ?: return then(null)
        val st = m.sheets[sel.sheetId] ?: return then(null)
        val r = RectF(sel.bounds).apply { inset(-6f, -6f) }
        if (!p.isBoard) r.intersect(0f, 0f, p.rect.width(), p.rect.height())
        if (r.width() < 2f || r.height() < 2f) return then(null)
        snip(m, p, st, r, then)
    }

    private fun polyExtent(poly: FloatArray): Float {
        var x0 = Float.MAX_VALUE; var x1 = -Float.MAX_VALUE; var y0 = Float.MAX_VALUE; var y1 = -Float.MAX_VALUE
        for (i in 0 until poly.size / 2) { x0 = minOf(x0, poly[2 * i]); x1 = maxOf(x1, poly[2 * i]); y0 = minOf(y0, poly[2 * i + 1]); y1 = maxOf(y1, poly[2 * i + 1]) }
        return maxOf(x1 - x0, y1 - y0)
    }

    private val imagePaint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    /** The place of a picture not read yet (theme::PAPER_MUTED at 16 %, as on the desktop). */
    private val waitingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x298A8A92 }

    /** A page's images (under the ink); ones being moved are drawn with the selection. */
    private fun drawImages(c: Canvas, p: Placed, st: SheetState) {
        drawFromWeb(c, p, st)
        if (st.images.isEmpty()) return
        c.save()
        c.translate(p.rect.left, p.rect.top)
        for (im in st.images) {
            if (im.id in st.floating) continue
            if (im.plot != null) { drawBox(c, im); continue }
            val dst = RectF(im.x, im.y, im.x + im.w, im.y + im.h)
            val bmp = Images.get(im.blob)
            // Turned about its middle (core turn).
            if (im.angle != 0f) { c.save(); c.rotate(Math.toDegrees(im.angle.toDouble()).toFloat(), dst.centerX(), dst.centerY()) }
            if (bmp != null) c.drawBitmap(bmp, null, dst, imagePaint)
            else c.drawRect(dst, shadowPaint) // still arriving (sync)
            if (im.angle != 0f) c.restore()
        }
        c.restore()
    }

    /** pkg2 Q: a page's link cards and the lines under things from the web (under the ink, as pictures; WebSources.kt). */
    private fun drawFromWeb(c: Canvas, p: Placed, st: SheetState) {
        val cards = st.cards()
        if (cards.isEmpty() && st.sourceLines().isEmpty()) return
        c.save()
        c.translate(p.rect.left, p.rect.top)
        WebCards.draw(c, cards, st.floating)
        SourceLines.draw(c, st, st.floating)
        c.restore()
    }

    /** The box around an image or a coordinate system as it lies (turned about its middle). */
    private fun turnedBox(im: uniffi.n0te_ffi.FfiImage): RectF {
        if (im.angle == 0f) return RectF(im.x, im.y, im.x + im.w, im.y + im.h)
        val q = uniffi.n0te_ffi.turnedCorners(im.x, im.y, im.w, im.h, im.angle, true)
        return RectF(minOf(q[0], q[2], q[4], q[6]), minOf(q[1], q[3], q[5], q[7]), maxOf(q[0], q[2], q[4], q[6]), maxOf(q[1], q[3], q[5], q[7]))
    }

    /** Whether page point (x, y) is on an image or a coordinate system (turned as it is). */
    private fun onImage(im: uniffi.n0te_ffi.FfiImage, x: Float, y: Float): Boolean {
        val cx = im.x + im.w / 2; val cy = im.y + im.h / 2
        val c = kotlin.math.cos(im.angle); val s = kotlin.math.sin(im.angle)
        val lx = c * (x - cx) + s * (y - cy); val ly = -s * (x - cx) + c * (y - cy)
        return abs(lx) <= im.w / 2 && abs(ly) <= im.h / 2
    }

    /** The box around everything [ids] names on [st] as it lies: strokes, turned pictures, text boxes, tapes. */
    private fun boundsOf(st: SheetState, ids: Set<String>): RectF {
        val b = RectF()
        fun add(r: RectF) { if (b.isEmpty) b.set(r) else b.union(r) }
        for (s in st.strokes) if (s.id in ids) add(RectF(s.bounds))
        for (im in st.images) if (im.id in ids) add(turnedBox(im))
        for (t in st.texts) if (t.id in ids) add(TextBoxes.bounds(t))
        for (t in st.tapes) if (t.id in ids) add(RectF(minOf(t.x0, t.x1) - t.w / 2, minOf(t.y0, t.y1) - t.w / 2, maxOf(t.x0, t.x1) + t.w / 2, maxOf(t.y0, t.y1) + t.w / 2))
        return b
    }

    /** A coordinate system being edited: drawn as in the editor (in its stored box), not as stored. */
    var plotDraft: uniffi.n0te_ffi.FfiPlot? = null
        set(v) { field = v; invalidate() }

    /** An image or a coordinate system (canvas in page points). */
    private fun drawBox(c: Canvas, im: uniffi.n0te_ffi.FfiImage) {
        val plot = plotDraft?.takeIf { it.id == im.id }?.copy(x = im.x, y = im.y, w = im.w, h = im.h) ?: im.plot
        if (plot != null) { Plots.strokes(plot)?.forEach { drawStroke(c, it) }; return }
        val b = Images.get(im.blob)
        // On the screen its place shows until it is read (or its file has come from the other
        // device); a page drawn into a file or a thumbnail leaves it out.
        if (b == null && !c.isHardwareAccelerated) return
        if (im.angle != 0f) { c.save(); c.rotate(Math.toDegrees(im.angle.toDouble()).toFloat(), im.x + im.w / 2, im.y + im.h / 2) }
        val box = RectF(im.x, im.y, im.x + im.w, im.y + im.h)
        if (b != null) c.drawBitmap(b, null, box, imagePaint) else c.drawRect(box, waitingPaint)
        if (im.angle != 0f) c.restore()
    }

    // --- coordinate systems ------------------------------------------------------------------

    /** A coordinate system being put down: the box the pen draws (page points), what to do with it. */
    private class PlotBox(val then: (String, uniffi.n0te_ffi.FfiPlot) -> Unit) {
        var page: Placed? = null
        var x0 = 0f; var y0 = 0f; var x1 = 0f; var y1 = 0f
    }
    private var plotBox: PlotBox? = null
    private val plotBoxPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val plotBoxText = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 13f * resources.displayMetrics.scaledDensity }

    /** The next stroke of the pen (or a drawing finger) draws a coordinate system's box; [then] gets it to edit. */
    fun startPlotBox(then: (String, uniffi.n0te_ffi.FfiPlot) -> Unit) {
        clearSelection()
        plotBox = PlotBox(then)
        invalidate()
    }

    fun cancelPlotBox() { plotBox = null; invalidate() }
    val placingPlot: Boolean get() = plotBox != null

    /**
     * The plot the drawn box makes: on squared paper snapped to the squares, a square to the
     * unit and the origin on the line nearest the middle; else 20 pt to the unit, origin in
     * the middle. A tap (or a tiny box) puts a plot of the usual size there.
     */
    private fun plotOfBox(pb: PlotBox): uniffi.n0te_ffi.FfiPlot? {
        val p = pb.page ?: return null
        val squares = p.spec.background == FfiBackground.GRID && p.spec.spacing > 2f
        val u = if (squares) p.spec.spacing else 20f
        fun snap(v: Float) = if (squares) Math.round(v / u) * u else v
        val l = snap(min(pb.x0, pb.x1)); val r = snap(max(pb.x0, pb.x1)); val t = snap(min(pb.y0, pb.y1)); val b = snap(max(pb.y0, pb.y1))
        if (r - l < 4 * u || b - t < 3 * u) {
            return Plots.fresh(pb.x0, pb.y0, if (p.isBoard) 0f else p.rect.width(), if (p.isBoard) 0f else p.rect.height(), p.spec.background, p.spec.spacing)
        }
        val ox = snap((l + r) / 2); val oy = snap((t + b) / 2)
        return uniffi.n0te_ffi.FfiPlot("", l, t, r - l, b - t, ((l - ox) / u).toDouble(), ((r - ox) / u).toDouble(), ((oy - b) / u).toDouble(), ((oy - t) / u).toDouble(),
            axes = true, grid = !squares, minor = false, clean = false, color = Plots.AXES.toUInt(), width = 1.2f, pi = false, xName = "", yName = "", snap = 0u, align = squares, interactive = false, objs = emptyList())
    }

    private fun finishPlotBox(commit: Boolean) {
        val pb = plotBox ?: return
        val p = pb.page ?: return
        plotBox = null
        invalidate()
        if (!commit) return
        val plot = plotOfBox(pb) ?: return
        model?.addPlot(p.sheetId, plot) { id ->
            selection = Selection(p.sheetId, setOf(id), RectF(plot.x, plot.y, plot.x + plot.w, plot.y + plot.h))
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
            pb.then(p.sheetId, plot.copy(id = id))
        }
    }

    /** The box being drawn: its frame, where the axes will cross, its size in squares/units. */
    private fun drawPlotBox(c: Canvas) {
        val pb = plotBox ?: return
        val p = pb.page ?: return
        if (action != Action.PLOT_BOX) return
        val plot = plotOfBox(pb) ?: return
        val l = p.rect.left + plot.x; val t = p.rect.top + plot.y
        plotBoxPaint.color = Ui.theme.accent.toInt()
        plotBoxPaint.strokeWidth = 1.5f / scale
        plotBoxPaint.pathEffect = DashPathEffect(floatArrayOf(6f / scale, 4f / scale), 0f)
        c.drawRect(l, t, l + plot.w, t + plot.h, plotBoxPaint)
        plotBoxPaint.pathEffect = null
        val ox = l + ((0 - plot.xMin) / (plot.xMax - plot.xMin) * plot.w).toFloat()
        val oy = t + ((plot.yMax - 0) / (plot.yMax - plot.yMin) * plot.h).toFloat()
        if (ox in l..(l + plot.w)) c.drawLine(ox, t, ox, t + plot.h, plotBoxPaint)
        if (oy in t..(t + plot.h)) c.drawLine(l, oy, l + plot.w, oy, plotBoxPaint)
        val squares = p.spec.background == FfiBackground.GRID && p.spec.spacing > 2f
        val label = if (squares) "${Math.round(plot.w / p.spec.spacing)} × ${Math.round(plot.h / p.spec.spacing)} Kästchen"
            else "x ${Plots.format(plot.xMin)} … ${Plots.format(plot.xMax)} · y ${Plots.format(plot.yMin)} … ${Plots.format(plot.yMax)}"
        plotBoxText.color = Ui.theme.accent.toInt()
        c.save()
        c.translate(l, t - 6f / scale)
        c.scale(1f / scale, 1f / scale)
        c.drawText(label, 0f, 0f, plotBoxText)
        c.restore()
        postInvalidateOnAnimation()
    }

    /** A coordinate system as stored now (its box may have moved since an editor opened). */
    fun storedPlot(sheetId: String, id: String): uniffi.n0te_ffi.FfiPlot? = model?.sheets?.get(sheetId)?.images?.firstOrNull { it.id == id }?.plot

    /** A coordinate system on [sheetId] next to [r] (page points; handwriting beside or in it). */
    fun plotNear(sheetId: String, r: RectF): uniffi.n0te_ffi.FfiPlot? {
        val near = RectF(r).apply { inset(-40f, -40f) }
        return model?.sheets?.get(sheetId)?.images?.mapNotNull { it.plot }?.firstOrNull { RectF.intersects(RectF(it.x, it.y, it.x + it.w, it.y + it.h), near) }
    }

    /** A new coordinate system with [expr] beside [r] on [sheetId] (right of it if there is room, else below); [then] gets it to edit. */
    fun insertPlotBeside(sheetId: String, r: RectF, expr: String, color: Int, then: (String, uniffi.n0te_ffi.FfiPlot) -> Unit) {
        val m = model ?: return
        val p = m.placed.firstOrNull { it.sheetId == sheetId } ?: board?.takeIf { it.sheetId == sheetId } ?: return
        val pw = if (p.isBoard) 0f else p.rect.width(); val ph = if (p.isBoard) 0f else p.rect.height()
        val probe = Plots.fresh(0f, 0f, pw, ph, p.spec.background, p.spec.spacing)
        val right = pw <= 0f || r.right + 20f + probe.w <= pw
        val cx = if (right) r.right + 20f + probe.w / 2 else r.left + probe.w / 2
        val cy = if (right) r.centerY() else r.bottom + 20f + probe.h / 2
        val empty = Plots.fresh(cx, cy, pw, ph, p.spec.background, p.spec.spacing)
        val plot = runCatching { uniffi.n0te_ffi.plotAdd(empty, expr) }.getOrElse { listener?.onMessage("Graph: ${GraphSession.errText(it)}"); return }
        m.addPlot(sheetId, plot) { id ->
            selection = Selection(sheetId, setOf(id), RectF(plot.x, plot.y, plot.x + plot.w, plot.y + plot.h))
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
            then(sheetId, plot.copy(id = id))
        }
    }

    /**
     * Brings [r] (page points on [sheetId]) into view left of a panel [rightPx] wide, in the
     * upper part of the screen (the keyboard takes the lower), smaller if it doesn't fit.
     */
    fun showLeftOf(sheetId: String, r: RectF, rightPx: Float) = showBeside(sheetId, r, 0f, rightPx)

    /** Brings [r] into view between a panel [leftPx] wide on the left and one [rightPx] wide on the right. */
    fun showBeside(sheetId: String, r: RectF, leftPx: Float, rightPx: Float) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: board?.takeIf { it.sheetId == sheetId } ?: return
        val room = (width - rightPx - leftPx).coerceAtLeast(width * 0.3f)
        val roomH = height * 0.5f
        val k = minOf(scale, room * 0.85f / (r.width() + 40f), roomH * 0.9f / (r.height() + 40f)).coerceAtLeast(minScale())
        val cx = p.rect.left + r.centerX(); val cy = p.rect.top + r.centerY()
        val onScreen = RectF(toScreenX(p.rect.left + r.left), toScreenY(p.rect.top + r.top), toScreenX(p.rect.left + r.right), toScreenY(p.rect.top + r.bottom))
        // Already in view beside the panels at this size: leave it.
        if (k == scale && onScreen.left >= leftPx && onScreen.right <= leftPx + room && onScreen.top >= 0f && onScreen.bottom <= height * 0.55f) return
        moveTo(k, leftPx + room / 2f - cx * k, height * 0.3f - cy * k, animate = true)
    }

    /** Where the view stands (zoom, shift), to come back to. */
    fun camera(): FloatArray = floatArrayOf(scale, tx, ty)

    fun setCamera(c: FloatArray, animate: Boolean = true) = moveTo(c[0], c[1], c[2], animate)

    /** Zoomed so the box [r] of a page fills [area] (screen pixels), centred in it. */
    fun fitBox(sheetId: String, r: RectF, area: RectF) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: board?.takeIf { it.sheetId == sheetId } ?: return
        if (area.width() <= 0f || area.height() <= 0f || r.width() <= 0f || r.height() <= 0f) return
        val k = minOf(area.width() / r.width(), area.height() / r.height()).coerceIn(minScale(), maxScale())
        val cx = p.rect.left + r.centerX(); val cy = p.rect.top + r.centerY()
        moveTo(k, area.centerX() - cx * k, area.centerY() - cy * k, animate = true)
    }

    /** The view [c] (as it was), moved sideways only as far as the box [r] needs to clear [left] px. */
    fun showAt(c: FloatArray, sheetId: String, r: RectF, left: Float) {
        val p = model?.placed?.firstOrNull { it.sheetId == sheetId } ?: board?.takeIf { it.sheetId == sheetId } ?: return
        var tx1 = c[1]
        val sx = (p.rect.left + r.left) * c[0] + tx1
        if (sx < left) tx1 += left - sx
        moveTo(c[0], tx1, c[2], animate = true)
    }

    /** The coordinate system that is selected (alone), with its page. */
    fun selectedPlot(): Pair<String, uniffi.n0te_ffi.FfiPlot>? {
        val sel = selection?.takeIf { !it.multi && it.ids.size == 1 } ?: return null
        val plot = model?.sheets?.get(sel.sheetId)?.images?.firstOrNull { it.id in sel.ids }?.plot ?: return null
        return sel.sheetId to plot
    }

    /**
     * Puts a new coordinate system on the page under screen (sx, sy) (null: the page in view,
     * in the middle of the screen) and selects it; [then] gets its page and the plot to edit.
     */
    fun insertPlot(sx: Float?, sy: Float?, then: (String, uniffi.n0te_ffi.FfiPlot) -> Unit) {
        val m = model ?: return
        val wx = toWorldX(sx ?: (width / 2f)); val wy = toWorldY(sy ?: (height / 2f))
        val p = board ?: (if (sx != null) m.placed.firstOrNull { it.rect.contains(wx, wy) } else null) ?: focusedSheet() ?: return
        val cx = (if (p.isBoard) wx else wx.coerceIn(p.rect.left, p.rect.right)) - p.rect.left
        val cy = (if (p.isBoard) wy else wy.coerceIn(p.rect.top, p.rect.bottom)) - p.rect.top
        val plot = Plots.fresh(cx, cy, if (p.isBoard) 0f else p.rect.width(), if (p.isBoard) 0f else p.rect.height(), p.spec.background, p.spec.spacing)
        m.addPlot(p.sheetId, plot) { id ->
            selection = Selection(p.sheetId, setOf(id), RectF(plot.x, plot.y, plot.x + plot.w, plot.y + plot.h))
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
            then(p.sheetId, plot.copy(id = id))
        }
    }

    private fun selectStrokes(sheetId: String, strokes: List<InkStroke>) {
        if (strokes.isEmpty()) { clearSelection(); return }
        val b = RectF(strokes[0].bounds)
        strokes.forEach { b.union(it.bounds) }
        selection = Selection(sheetId, strokes.map { it.id }.toSet(), b)
        selDx = 0f; selDy = 0f; selScale = 1f
        listener?.onSelectionChanged(selection)
        invalidate()
    }

    /**
     * Deletes [sel] (the selection now, or the one a cut copied: a lasso drawn while the copy was
     * on its way is not deleted instead of it).
     */
    fun deleteSelection(sel: Selection? = selection) {
        sel ?: return
        if (selection === sel) clearSelection()
        for (part in sel.parts) model?.deleteStrokes(part.sheetId, part.ids)
    }

    /**
     * "Ausschneiden": only what was copied (the strokes) goes; pictures, text boxes and tapes the
     * lasso took stay where they are (the clipboard holds strokes only).
     */
    private fun cutCopied(sel: Selection) {
        if (selection === sel) clearSelection()
        val m = model ?: return
        for (part in sel.parts) {
            val strokes = m.sheets[part.sheetId]?.strokes?.mapNotNullTo(HashSet()) { s -> s.id.takeIf { it in part.ids } } ?: continue
            if (strokes.isNotEmpty()) m.deleteStrokes(part.sheetId, strokes)
        }
    }

    fun recolorSelection(color: Int) {
        val sel = selection ?: return
        for (part in sel.parts) model?.recolor(part.sheetId, part.ids, color)
    }

    /**
     * The selection's line: how many of its strokes can have one (pen strokes and fills; a pencil
     * or a marker only draws solid), their line if they share one (0 solid … 3 dash-dot; null:
     * mixed, or none), and how many can't.
     */
    class SelectionLine(val dashable: Int, val dash: Int?, val others: Int)

    fun selectionLine(): SelectionLine {
        val sel = selection ?: return SelectionLine(0, null, 0)
        val m = model ?: return SelectionLine(0, null, 0)
        var n = 0; var others = 0
        val dashes = HashSet<Int>()
        for (part in sel.parts) {
            val st = m.sheets[part.sheetId] ?: continue
            for (s in st.strokes) if (s.id in part.ids) {
                if (LineStyle.dashable(s.kind)) { n++; dashes += LineStyle.dashOf(s.kind) } else others++
            }
        }
        return SelectionLine(n, dashes.singleOrNull()?.takeIf { n > 0 }, others)
    }

    /** The selected strokes that can have a line get [dash]; returns how many changed (none: no undo step). */
    /**
     * Arrowheads for the selection's lines ([mode]: 0 none, 1 at the end, 2 at the start, 3 at
     * both): heads already at those ends (short strokes touching them) go, new ones are drawn —
     * a clean V in the line's colour and width, along the way the line runs there. The number
     * of lines that got heads (or lost them).
     */
    fun setSelectionArrows(mode: Int): Int {
        val sel = selection ?: return 0
        val m = model ?: return 0
        var lines = 0
        for (part in sel.parts) {
            val st = m.sheets[part.sheetId] ?: continue
            val picked = st.strokes.filter { it.id in part.ids }
            fun len(s: InkStroke) = if (s.ends.size >= 9) s.ends[8] else 0f
            // A head: short, touching an end of a clearly longer stroke among them; lines: the
            // long ones that aren't heads.
            val heads = picked.filter { h ->
                val diag = hypot(h.bounds.width(), h.bounds.height())
                val near = { x: Float, y: Float -> RectF(h.bounds).apply { inset(-4f, -4f) }.contains(x, y) }
                picked.any { s -> s !== h && len(s) >= 30f && len(s) > len(h) * 1.5f && diag <= maxOf(40f, len(s) * 0.35f) && (near(s.ends[0], s.ends[1]) || near(s.ends[4], s.ends[5])) }
            }
            val shafts = picked.filter { len(it) >= 30f && it !in heads }
            if (shafts.isEmpty()) continue
            if (heads.isNotEmpty()) m.deleteStrokes(part.sheetId, heads.map { it.id })
            for (s in shafts) {
                lines++
                val e = s.ends
                val atEnd = mode == 1 || mode == 3
                val atStart = mode == 2 || mode == 3
                // Out of the line at each end (ends gives the way into the stroke at both).
                if (atEnd) arrowHead(part.sheetId, s, e[4], e[5], -e[6], -e[7])
                if (atStart) arrowHead(part.sheetId, s, e[0], e[1], -e[2], -e[3])
            }
        }
        if (lines > 0) clearSelection()
        return lines
    }

    /** A V at (tx, ty) pointing out along (ox, oy), in [line]'s colour and width (solid). */
    private fun arrowHead(sheetId: String, line: InkStroke, tx: Float, ty: Float, ox: Float, oy: Float) {
        val m = model ?: return
        val l = hypot(ox, oy).takeIf { it > 1e-4f } ?: return
        val bx = -ox / l; val by = -oy / l
        val len = (line.ends[8] * 0.14f).coerceIn(9f, 26f) + line.width * 1.5f
        val a = Math.toRadians(28.0)
        fun leg(sign: Int): Pair<Float, Float> {
            val c = kotlin.math.cos(a * sign).toFloat(); val s = kotlin.math.sin(a * sign).toFloat()
            return (tx + (bx * c - by * s) * len) to (ty + (bx * s + by * c) * len)
        }
        val (ax, ay) = leg(1); val (cx, cy) = leg(-1)
        // Leg, point, leg; points close together so the round pen keeps the point sharp.
        val pts = ArrayList<Float>()
        var t = 0f
        fun run(x0: Float, y0: Float, x1: Float, y1: Float) {
            for (i in 0..6) { val f = i / 6f; pts += x0 + (x1 - x0) * f; pts += y0 + (y1 - y0) * f; pts += 0.6f; pts += t; t += 8f }
        }
        run(ax, ay, tx, ty); run(tx, ty, cx, cy)
        val samples = pts.toFloatArray()
        m.addStroke(sheetId, uniffi.n0te_ffi.FfiBrush(line.width, 0.5f, line.color.toUInt(), (line.kind and 0x0F).toUByte()), bytesOf(samples), FloatArray(0))
    }

    fun setSelectionDash(dash: Int): Int {
        val sel = selection ?: return 0
        val m = model ?: return 0
        var changed = 0
        for (part in sel.parts) {
            val st = m.sheets[part.sheetId] ?: continue
            val ids = st.strokes.filter { it.id in part.ids && LineStyle.dashable(it.kind) && LineStyle.dashOf(it.kind) != dash }.map { it.id }
            if (ids.isNotEmpty()) { m.setDash(part.sheetId, ids, dash); changed += ids.size }
        }
        return changed
    }

    /**
     * The selection rendered as a PNG (white background), for the laptop clipboard: all of it,
     * scaled down to fit when it is big ([SelectionPicture]).
     */
    fun selectionPng(done: (ByteArray?) -> Unit) {
        val bmp = selectionBitmap() ?: return done(null)
        // Compressed on the I/O thread: PNG at full quality of up to 16 MP held the main thread for long.
        N0te.background({
            val out = java.io.ByteArrayOutputStream()
            bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
            bmp.recycle()
            out.toByteArray()
        }) { r -> done(r.getOrNull()) }
    }

    /** Where the last cut-out was taken: its page and region (sheet points). */
    var snipped: Pair<String, RectF>? = null
        private set

    /** The selection drawn on white (drawn here: it reads the page's state). */
    private fun selectionBitmap(): android.graphics.Bitmap? {
        val sel = selection ?: return null
        val m = model ?: return null
        // What is there now (the selection's box can lag behind a move or resize), in world points.
        val b = RectF()
        var widest = 0f
        for (part in sel.parts) {
            val p = placedFor(part.sheetId) ?: continue
            val st = m.sheets[part.sheetId] ?: continue
            val r = RectF()
            for (s in st.strokes) if (s.id in part.ids) { if (r.isEmpty) r.set(s.bounds) else r.union(s.bounds); widest = max(widest, s.width) }
            for (im in st.images) if (im.id in part.ids) { if (r.isEmpty) r.set(turnedBox(im)) else r.union(turnedBox(im)) }
            if (r.isEmpty) r.set(part.bounds)
            r.offset(p.rect.left, p.rect.top)
            if (b.isEmpty) b.set(r) else b.union(r)
        }
        if (b.isEmpty) b.set(selUnion(sel))
        val pad = SelectionPicture.margin(widest)
        b.inset(-pad, -pad)
        var size = SelectionPicture.size(b.width(), b.height())
        val bmp = try {
            android.graphics.Bitmap.createBitmap(size.width, size.height, android.graphics.Bitmap.Config.ARGB_8888)
        } catch (_: OutOfMemoryError) {
            size = SelectionPicture.size(b.width(), b.height(), maxPixels = SelectionPicture.MAX_PIXELS / 4)
            android.graphics.Bitmap.createBitmap(size.width, size.height, android.graphics.Bitmap.Config.ARGB_8888)
        }
        val k = size.scale
        val c = Canvas(bmp)
        c.drawColor(Color.WHITE) // the laptop gets a white background whatever the theme
        c.scale(k, k)
        c.translate(-b.left, -b.top)
        for (part in sel.parts) {
            val p = placedFor(part.sheetId) ?: continue
            val st = m.sheets[part.sheetId] ?: continue
            c.save(); c.translate(p.rect.left, p.rect.top)
            // Graphs and pictures in the selection too (under the ink, as on the page).
            for (im in st.images) if (im.id in part.ids) drawBox(c, im)
            for (s in st.strokes) if (s.id in part.ids) drawStroke(c, s)
            c.restore()
        }
        return bmp
    }

    /** The first page as a small picture (library preview), [w] pixels wide; null if empty. */
    fun renderThumbnail(w: Int): android.graphics.Bitmap? {
        val m = model ?: return null
        val p = m.placed.firstOrNull { it.side == 0 } ?: return null
        // Its ink not held (never in view, or let go long out of view): no picture rather than
        // blank paper over the cover kept from before.
        val st = m.sheets[p.sheetId]
        if (st?.handle == null || st.trimmed || st.loading) return null
        return renderPage(m, p, w)
    }

    /** Set: the next cut-out goes there (a cutting for a friend) instead of to the clipboard. */
    var cutFor: ((Placed, RectF, android.graphics.Bitmap?) -> Unit)? = null

    /** Page [p] as a picture for a friend, boards too. */
    fun pagePicture(p: Placed, w: Int): android.graphics.Bitmap? {
        val m = model ?: return null
        m.ensureLoaded(p.sheetId, p.rect.width())
        return runCatching { renderPage(m, p, w) }.getOrNull()
    }

    /**
     * A page of the outline as a small picture, [w] pixels wide (its strokes are loaded if they
     * aren't yet: the picture fills in once they are). Null for a page that isn't laid out (in a
     * folded group) and for boards.
     */
    fun pageThumb(sheetId: String, w: Int): android.graphics.Bitmap? {
        val m = model ?: return null
        val p = m.placed.firstOrNull { it.sheetId == sheetId && !it.isBoard } ?: return null
        m.ensureLoaded(sheetId, p.rect.width())
        return renderPage(m, p, w)
    }

    /** The last page picture lacked a picture still being decoded (keep it only until that is there). */
    var thumbMissed = false; private set

    /** A page as a picture [w] pixels wide: paper, PDF, pictures and graphs, text, ink (a board: its first screen). */
    private fun renderPage(m: NotebookModel, p: Placed, w: Int): android.graphics.Bitmap {
        thumbMissed = false
        val r = if (p.isBoard) RectF(0f, 0f, NotebookModel.BOARD_W, NotebookModel.BOARD_H).apply { offset(p.rect.left, p.rect.top) } else p.rect
        val k = w / r.width()
        val bmp = android.graphics.Bitmap.createBitmap(w, (r.height() * k).toInt().coerceIn(1, w * 6), android.graphics.Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        val keep = scale
        scale = k // the paper pattern and grain choose their detail for this size
        try {
            c.scale(k, k)
            c.translate(-r.left, -r.top)
            c.clipRect(r)
            c.drawColor(paperColor)
            drawPaper(c, p, r)
            if (p.spec.pdfBlob != null) PdfTiles.draw(c, p, k, r, ArrayList(), thumbSlot)
            m.sheets[p.sheetId]?.let { st ->
                // Ink and boxes lie in the page's own coordinates.
                c.save()
                c.translate(p.rect.left, p.rect.top)
                // A picture not decoded yet: this one is drawn again once it is ([thumbMissed]).
                st.webSnap()?.let { if (Images.get(it.blob) == null) thumbMissed = true; drawBox(c, it) }
                // pkg2 Q: link cards and source lines too.
                for (k in st.cards()) if (k.info.blob.isNotEmpty() && Images.get(k.info.blob) == null) thumbMissed = true
                WebCards.draw(c, st.cards())
                for (im in st.images) { if (im.plot == null && Images.get(im.blob) == null) thumbMissed = true; drawBox(c, im) }
                SourceLines.draw(c, st)
                drawStrokes(c, st, picture = true)
                c.restore()
            }
        } finally {
            scale = keep
        }
        return bmp
    }

    /** Where a sheet is drawn now: the board itself in board mode, else its place in the column. */
    private fun placedFor(sheetId: String): Placed? = board?.takeIf { it.sheetId == sheetId } ?: model?.placed?.firstOrNull { it.sheetId == sheetId }

    fun toWorldX(sx: Float) = (sx - tx) / scale
    fun toWorldY(sy: Float) = (sy - ty) / scale
    fun toScreenX(wx: Float) = wx * scale + tx
    fun toScreenY(wy: Float) = wy * scale + ty

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (!fitted || oldw == 0) fitWidth()
        else {
            // Turned, or the panes resized: a page that filled the width fills the new width
            // (narrower or wider: it grew back only by hand before); one zoomed by hand keeps its
            // zoom, shrinking only to fit. What was in the middle stays there, what was near the
            // top stays near the top.
            val anchor = 80f * density
            val taken = bar.left + bar.right
            val wx = (bar.left + (oldw - taken) / 2f - tx) / scale
            val wy = (anchor - ty) / scale
            val column = NotebookModel.A4_W + 2 * MARGIN_PT
            val fittedWidth = fitScale(oldw)
            if (board == null && abs(scale - fittedWidth) <= fittedWidth * 0.02f) scale = fitScale(w)
            else if (board == null && scale <= fittedWidth * 1.02f) scale = minOf(scale, fitScale(w))
            scale = scale.coerceIn(minScale(), maxScale())
            // On the main column and it fits: centred (the old middle could leave the page cut
            // off at the pane's edge); a side page or a zoomed-in page keeps its middle.
            tx = if (board == null && abs(wx) <= column / 2f && column * scale <= w + 0.5f) midX else midX - wx * scale
            ty = anchor - wy * scale
            clampTransform()
        }
        // Slide mode: the slide fits the new size (and presenting, its controls move with it).
        if (slide != null) { updateStage(); fitSlide(animate = false) }
        // The zoom shown and the text editor over the page follow (rotated, or the panes resized).
        post { listener?.onViewState() }
    }

    // ========================================================================================
    // Drawing
    // ========================================================================================

    /**
     * While a selection is carried (nothing else on the screen moves): everything but it as one
     * picture at screen resolution, recorded as the drag starts, so a frame is that picture and
     * the selection's own (see [SelInk]) however much ink lies around.
     */
    private var still: RenderNode? = null
    private var stillAt = FloatArray(0)
    private var recordingStill = false

    /** Draws a frame of a selection being carried from [still]; false when this frame is drawn as usual. */
    private fun drawCarried(c: Canvas, m: NotebookModel): Boolean {
        if (action != Action.MOVE_SEL || board != null || !c.isHardwareAccelerated || recordingStill) {
            if (!recordingStill) still?.takeIf { it.hasDisplayList() }?.discardDisplayList()
            return false
        }
        val n = still ?: RenderNode("carried").also { still = it }
        val at = floatArrayOf(tx, ty, scale, width.toFloat(), height.toFloat())
        if (!n.hasDisplayList() || !at.contentEquals(stillAt)) {
            n.setPosition(0, 0, width, height)
            n.setUseCompositingLayer(true, null)
            val rc = n.beginRecording(width, height)
            recordingStill = true
            try { onDraw(rc) } finally { recordingStill = false }
            n.endRecording()
            stillAt = at
        }
        c.drawRenderNode(n)
        c.save()
        c.translate(tx, ty)
        c.scale(scale, scale)
        drawLassoAndSelection(c, m)
        c.restore()
        return true
    }

    override fun onDraw(c: Canvas) {
        if (!PerfBench.on) { drawFrame(c); coverAroundSlide(c); return }
        val t = System.nanoTime()
        drawFrame(c)
        coverAroundSlide(c)
        PerfBench.drawNs += System.nanoTime() - t
    }

    private val slideCover = Paint()

    /** Presenting: what lies around the slide (the pages before and after it) stays dark. */
    private fun coverAroundSlide(c: Canvas) {
        val r = slide ?: return
        if (!presenting) return
        val l = toScreenX(r.left); val t = toScreenY(r.top); val rr = toScreenX(r.right); val b = toScreenY(r.bottom)
        val p = slideCover.apply { color = bgColor }
        val w = width.toFloat(); val h = height.toFloat()
        if (t > 0f) c.drawRect(0f, 0f, w, t, p)
        if (b < h) c.drawRect(0f, b, w, h, p)
        if (l > 0f) c.drawRect(0f, t.coerceAtLeast(0f), l, b.coerceAtMost(h), p)
        if (rr < w) c.drawRect(rr, t.coerceAtLeast(0f), w, b.coerceAtMost(h), p)
    }

    private fun drawFrame(c: Canvas) {
        val m = model
        if (m != null && drawCarried(c, m)) return
        // (Live web pages show through their pages: the desk leaves them clear.)
        c.save(); clipOutWebPages(c, world = false)
        c.drawColor(bgColor)
        c.restore()
        if (m == null) return
        val texel = Pencil.texelFor(scale)
        if (texel != pencilTexel || Pencil.generation != pencilGeneration) {
            // The pencil grain is baked into the recorded ink: its chunks with pencil strokes are
            // recorded anew as they show (InkChunks compares the grain they were recorded with).
            pencilTexel = texel
            pencilGeneration = Pencil.generation
        }
        frames++
        val now = SystemClock.uptimeMillis()
        if (now - trimAt > 2000) {
            // Pages long out of view let go of their strokes once very many are held.
            trimAt = now
            val keep = HashSet<String>()
            selection?.parts?.forEach { keep += it.sheetId }
            editingText?.let { keep += it.first }
            board?.let { keep += it.sheetId }
            m.trim(keep, now)
        }
        if (scale != lastScale) {
            // Zooming: ink tiles at steps of zoom meanwhile; once it rests, drawn at the zoom itself.
            lastScale = scale
            scaleAt = SystemClock.uptimeMillis()
            postInvalidateDelayed(ZOOM_REST_MS + 20)
        }
        val vis = RectF(toWorldX(0f), toWorldY(0f), toWorldX(width.toFloat()), toWorldY(height.toFloat()))
        val prefetch = RectF(vis).apply { inset(0f, -vis.height()) }
        val b = board
        if (b != null) {
            drawBoard(c, m, b, vis)
            if (cursorLayer == null) drawCursor(c)
            return
        }
        c.save()
        c.translate(tx, ty)
        c.scale(scale, scale)
        // Right after a structural change (fold, unfold, move, add, delete) pages glide from
        // where they were; new ones fade in from their group's title, gone ones fade into it.
        val af = ((SystemClock.uptimeMillis() - m.layoutAt) / LAYOUT_ANIM_MS).coerceIn(0f, 1f)
        val animating = af < 1f
        val e = 1f - (1f - af) * (1f - af) * (1f - af)
        fun lerp(a: RectF, b: RectF) = RectF(a.left + (b.left - a.left) * e, a.top + (b.top - a.top) * e, a.right + (b.right - a.right) * e, a.bottom + (b.bottom - a.bottom) * e)
        fun headerAbove(r: RectF, hs: Collection<RectF>) = hs.filter { it.top <= r.top }.maxByOrNull { it.top }
        if (Settings.mainColumn && !animating) { c.save(); clipOutWebPages(c, world = true); drawMainColumn(c, m, vis); c.restore() }
        val sd = space
        /** While space goes into a page, everything further down moves with its bottom. */
        fun spaceShift(r: RectF) = if (sd != null && sd.grow != 0f && r.top >= sd.page.rect.bottom - 0.5f) sd.grow else 0f
        /** While space goes into a page sideways, the other pages of its row move with its edges. */
        fun spaceShiftX(p: Placed) = sd?.rowShift(p) ?: 0f
        if (!presenting) for (h in m.headers) {
            val r0 = if (animating) m.prevHeaders[h.node]?.let { lerp(it, h.rect) } ?: h.rect else h.rect
            val r = spaceShift(r0).let { if (it != 0f) RectF(r0).apply { offset(0f, it) } else r0 }
            if (RectF.intersects(r, vis)) drawHeader(c, if (r === h.rect) h else Header(h.node, h.title, h.depth, h.collapsed, h.count, r))
        }
        tileRequests.clear()
        for (p0 in m.placed) {
            if (!RectF.intersects(p0.rect, prefetch)) continue
            m.ensureLoaded(p0.sheetId, p0.rect.width())
            var alpha = 1f
            val p = if (!animating) p0 else {
                val from = m.prevRects[p0.sheetId]
                if (from != null) p0.at(lerp(from, p0.rect)) else {
                    // New: slides down out of the title above it.
                    alpha = e
                    val h = headerAbove(p0.rect, m.headers.map { it.rect })
                    val start = RectF(p0.rect).apply { offsetTo(left, (h?.bottom ?: top) - height() * 0.15f) }
                    p0.at(lerp(start, p0.rect))
                }
            }
            if (sd != null && p0.sheetId == sd.page.sheetId) { if (sd.sideways == true) drawSpacedX(c, p, vis, sd) else drawSpaced(c, p, vis, sd); continue }
            val off = spaceShift(p.rect)
            val offX = spaceShiftX(p0)
            val v = if (off != 0f || offX != 0f) RectF(vis).apply { offset(-offX, -off) } else vis
            if (!RectF.intersects(p.rect, v)) continue
            c.save()
            if (off != 0f || offX != 0f) c.translate(offX, off)
            if (alpha < 1f) c.saveLayerAlpha(p.rect.left - 2f, p.rect.top - 2f, p.rect.right + 2f, p.rect.bottom + 2f, (alpha * 255).toInt())
            // A live web page: clear (it shows behind); one not running here: its last picture.
            val webLive = !animating && webShown(p)
            drawPaper(c, p, v, clear = webLive)
            if (p.spec.pdfBlob != null) PdfTiles.draw(c, p, scale, v, tileRequests, pdfSlot)
            if (p.spec.webUrl != null && !webLive) drawWebSnapshot(c, p, m.sheets[p.sheetId])
            // (pkg2 V: chips known before the text is drawn; the stills' badges and the videos' buttons over the ink.)
            m.sheets[p.sheetId]?.let { VideoNotes.refs(it); drawImages(c, p, it); drawInk(c, p, it, v); VideoNotes.overlays(c, p, it, scale, density) }
            if (alpha < 1f) c.restore()
            c.restore()
        }
        if (animating) {
            for (g in m.vanished) {
                // Folded away / deleted: slides up into the title above it and fades.
                val h = headerAbove(g.rect, m.prevHeaders.values)
                val end = RectF(g.rect).apply { offsetTo(left, (h?.bottom ?: top) - height() * 0.15f) }
                val p = g.at(lerp(g.rect, end))
                if (!RectF.intersects(p.rect, vis)) continue
                c.saveLayerAlpha(p.rect.left - 2f, p.rect.top - 2f, p.rect.right + 2f, p.rect.bottom + 2f, ((1f - e) * 255).toInt())
                drawPaper(c, p, vis)
                m.sheets[p.sheetId]?.let { drawInk(c, p, it, vis) }
                c.restore()
            }
            postInvalidateOnAnimation()
        }
        PdfTiles.flush(tileRequests.toList())
        // Live stroke when the low-latency layer is unavailable.
        if (action == Action.INK && inkLayer?.active != true) {
            target?.let { t ->
                c.save(); c.translate(t.rect.left, t.rect.top)
                drawLive(c)
                c.restore()
            }
        }
        drawTapeDraft(c)
        // Carried, the selection is drawn over the still picture of the rest.
        if (!recordingStill) drawLassoAndSelection(c, m)
        drawFlash(c)
        drawPlotBox(c)
        drawTextFrames(c, m)
        drawRemote(c, m)
        drawRuler(c)
        handle?.let { h ->
            // Preview of the page a dragged "+" creates (while holding: it firms up with the ring).
            val hold = Settings.handleHoldMs
            val a = if (hold > 0) ((SystemClock.uptimeMillis() - handleDownAt) / hold).coerceIn(0.15f, 1f) else (handleDrag / (60f * density)).coerceIn(0.25f, 1f)
            ghostFill.alpha = (0x33 * a).toInt(); ghostLine.alpha = (255 * a).toInt()
            ghostLine.strokeWidth = 1.5f / scale
            ghostLine.pathEffect = DashPathEffect(floatArrayOf(10f / scale, 7f / scale), 0f)
            c.drawRect(h.ghost, ghostFill)
            c.drawRect(h.ghost, ghostLine)
        }
        drawLoupeFrame(c)
        c.restore()
        drawFlowBand(c)
        drawHandles(c)
        drawLoupe(c, m)
        drawLaser(c)
        if (cursorLayer == null) drawCursor(c)
    }

    private val columnPaint = Paint()

    /**
     * A page while space goes in or out: above the line as it is, below it moved by the space
     * (paper and PDF with it), the page as long as it will be, the new strip tinted with its
     * size beside it.
     */
    private fun drawSpaced(c: Canvas, p: Placed, vis: RectF, sd: SpaceDrag) {
        val m = model ?: return
        val r = p.rect
        if (sd.sideways == null) {
            // Not yet clear which way: the page as it is, a small cross where the pen is.
            drawPaper(c, p, vis)
            m.sheets[p.sheetId]?.let { st -> if (p.spec.pdfBlob != null) PdfTiles.draw(c, p, scale, vis, tileRequests, pdfSlot); drawImages(c, p, st); drawInk(c, p, st, vis) }
            spaceLine.color = Ui.theme.accent.toInt()
            spaceLine.strokeWidth = 1.5f / scale
            spaceLine.pathEffect = DashPathEffect(floatArrayOf(6f / scale, 5f / scale), 0f)
            val arm = 26f * density / scale
            val cx = r.left + sd.x; val cy = r.top + sd.y
            c.drawLine(cx - arm, cy, cx + arm, cy, spaceLine)
            c.drawLine(cx, cy - arm, cx, cy + arm, spaceLine)
            return
        }
        val dy = sd.dy
        val bottom = r.top + (sd.plan?.height ?: p.spec.height)
        val line = r.top + sd.y
        drawPaper(c, p.at(RectF(r.left, r.top, r.right, bottom)), vis)
        val st = m.sheets[p.sheetId]
        fun content(v: RectF) {
            if (p.spec.pdfBlob != null) PdfTiles.draw(c, p, scale, v, tileRequests, pdfSlot)
            st?.let { drawImages(c, p, it); drawInk(c, p, it, v) }
        }
        c.save(); c.clipRect(r.left, r.top, r.right, line); content(vis); c.restore()
        c.save(); c.clipRect(r.left, line + max(dy, 0f), r.right, bottom); c.translate(0f, dy); content(RectF(vis).apply { offset(0f, -dy) }); c.restore()
        val accent = Ui.theme.accent.toInt()
        if (dy > 0f) { spaceFill.color = (accent and 0x00FFFFFF) or 0x1A000000; c.drawRect(r.left, line, r.right, line + dy, spaceFill) }
        spaceLine.color = accent
        spaceLine.strokeWidth = 1.5f / scale
        spaceLine.pathEffect = DashPathEffect(floatArrayOf(8f / scale, 6f / scale), 0f)
        val reach = 14f / scale
        c.drawLine(r.left - reach, line, r.right + reach, line, spaceLine)
        if (dy > 0f) c.drawLine(r.left - reach, line + dy, r.right + reach, line + dy, spaceLine)
        val text = spaceLabel(sd)
        if (text.isNotEmpty()) {
            spaceText.textSize = 13f * density / scale
            val pad = 6f * density / scale
            val tw = spaceText.measureText(text)
            val mid = if (dy > 0f) line + dy / 2f else line - spaceText.textSize
            val box = RectF(r.right - tw - 3 * pad, mid - spaceText.textSize * 0.75f, r.right - pad, mid + spaceText.textSize * 0.75f)
            spaceFill.color = accent
            c.drawRoundRect(box, pad, pad, spaceFill)
            spaceText.color = 0xFFFFFFFF.toInt()
            c.drawText(text, box.left + pad, mid + spaceText.textSize * 0.35f, spaceText)
        }
    }

    /**
     * A page while space goes in or out sideways: left of the line as it is, right of it moved by
     * the space, the page as wide as it will be (and where the layout will put it), the new strip
     * tinted with its size above it.
     */
    private fun drawSpacedX(c: Canvas, p: Placed, vis: RectF, sd: SpaceDrag) {
        val m = model ?: return
        val r = p.rect
        val dx = sd.dx
        val own = sd.ownShift
        val left = r.left + own
        val right = left + (sd.planX?.width ?: p.spec.width)
        val line = left + sd.x
        drawPaper(c, p.at(RectF(left, r.top, right, r.bottom)), vis)
        val st = m.sheets[p.sheetId]
        fun content(shift: Float) {
            c.translate(shift, 0f)
            st?.let { drawImages(c, p, it); drawInk(c, p, it, RectF(vis).apply { offset(-shift, 0f) }) }
        }
        c.save(); c.clipRect(left, r.top, line, r.bottom); content(own); c.restore()
        c.save(); c.clipRect(line + max(dx, 0f), r.top, right, r.bottom); content(own + dx); c.restore()
        val accent = Ui.theme.accent.toInt()
        if (dx > 0f) { spaceFill.color = (accent and 0x00FFFFFF) or 0x1A000000; c.drawRect(line, r.top, line + dx, r.bottom, spaceFill) }
        spaceLine.color = accent
        spaceLine.strokeWidth = 1.5f / scale
        spaceLine.pathEffect = DashPathEffect(floatArrayOf(8f / scale, 6f / scale), 0f)
        val reach = 14f / scale
        c.drawLine(line, r.top - reach, line, r.bottom + reach, spaceLine)
        if (dx > 0f) c.drawLine(line + dx, r.top - reach, line + dx, r.bottom + reach, spaceLine)
        val text = spaceLabel(sd)
        if (text.isNotEmpty()) {
            spaceText.textSize = 13f * density / scale
            val pad = 6f * density / scale
            val tw = spaceText.measureText(text)
            // Over the new strip (or the line), a little above where the pen is.
            val mid = if (dx > 0f) line + dx / 2f else line
            val h = spaceText.textSize * 1.5f
            val top = clampTo(r.top + sd.y - 40f * density / scale - h, r.top + pad, r.bottom - h - pad)
            val box = RectF(mid - tw / 2f - pad, top, mid + tw / 2f + pad, top + h)
            spaceFill.color = accent
            c.drawRoundRect(box, pad, pad, spaceFill)
            spaceText.color = 0xFFFFFFFF.toInt()
            c.drawText(text, box.left + pad, box.centerY() + spaceText.textSize * 0.35f, spaceText)
        }
    }

    /** "+3 Zeilen · Seite +12 mm", "−8 mm", "nichts zu entfernen"; sideways "+2 Kästchen · Seite +10 mm breiter". */
    private fun spaceLabel(sd: SpaceDrag): String {
        if (sd.sideways == true) {
            val dx = sd.dx
            if (dx == 0f) return if (sd.asked < 0f) "nichts zu entfernen" else ""
            val sign = if (dx > 0f) "+" else "−"
            val amount = if (sd.stepX != MM) {
                val n = Math.round(abs(dx) / sd.stepX)
                if (sd.page.spec.background == FfiBackground.GRID) "$n Kästchen" else if (n == 1) "1 Spalte" else "$n Spalten"
            } else "%.0f mm".format(abs(dx) / MM)
            val w = sd.widen
            return "$sign$amount" + if (w > 0.5f) " · Seite +%.0f mm breiter".format(w / MM) else ""
        }
        val dy = sd.dy
        if (dy == 0f) return if (sd.asked < 0f) "nichts zu entfernen" else ""
        val sign = if (dy > 0f) "+" else "−"
        val amount = if (sd.step != MM) {
            val n = Math.round(abs(dy) / sd.step)
            when (sd.page.spec.background) {
                FfiBackground.GRID -> "$n Kästchen"
                FfiBackground.DOTS -> if (n == 1) "1 Reihe" else "$n Reihen"
                else -> if (n == 1) "1 Zeile" else "$n Zeilen"
            }
        } else "%.0f mm".format(abs(dy) / MM)
        val grow = sd.grow
        val page = when { grow > 0.5f -> " · Seite +%.0f mm".format(grow / MM); grow < -0.5f -> " · Seite −%.0f mm".format(-grow / MM); else -> "" }
        return "$sign$amount$page"
    }

    /** The pen lifted after dragging space: it goes in (or out) for good, as one undo step. */
    private fun finishSpace(m: NotebookModel?, commit: Boolean) {
        val sd = space ?: return
        if (sd.sideways != false) { finishSpaceX(m, commit, sd); return }
        val plan = sd.plan
        if (m == null || !commit || plan == null || (plan.dy == 0f && sd.grow == 0f)) {
            if (commit && plan != null && sd.asked < 0f && plan.dy == 0f)
                listener?.onMessage(if (sd.page.spec.pdfBlob != null) "Hier ist kein eingefügter Platz zum Entfernen" else "Darunter ist nichts, das hochrutschen könnte")
            space = null
            invalidate()
            return
        }
        val text = spaceLabel(sd)
        m.insertSpace(sd.page, sd.y, plan) { changed ->
            if (space === sd) space = null
            if (changed) listener?.onMessage((if (plan.dy > 0f) "Platz eingefügt: " else "Platz entfernt: ") + text.drop(1))
            invalidate()
        }
    }

    /** The pen lifted after dragging space sideways (or before it was clear which way). */
    private fun finishSpaceX(m: NotebookModel?, commit: Boolean, sd: SpaceDrag) {
        val plan = sd.planX
        if (m == null || !commit || sd.sideways != true || plan == null || (plan.dx == 0f && sd.widen == 0f)) {
            if (commit && sd.sideways == true && plan != null && sd.asked < 0f && plan.dx == 0f) listener?.onMessage("Rechts davon ist nichts, das herüberrutschen könnte")
            space = null
            invalidate()
            return
        }
        val text = spaceLabel(sd)
        m.insertSpaceX(sd.page, sd.x, plan) { changed ->
            if (space === sd) space = null
            if (changed) listener?.onMessage((if (plan.dx > 0f) "Platz eingefügt: " else "Platz entfernt: ") + text.drop(1))
            invalidate()
        }
    }

    /**
     * The main column, clearly: a soft band behind the main pages (only in notebooks with side
     * pages), so the pages beside it read as side pages.
     */
    private fun drawMainColumn(c: Canvas, m: NotebookModel, vis: RectF) {
        if (m.placed.none { it.side != 0 }) return
        val mains = m.placed.filter { it.side == 0 && !it.isBoard }
        if (mains.isEmpty()) return
        columnPaint.color = Ui.theme.fg.toInt()
        columnPaint.alpha = if (Ui.theme.dark) 0x10 else 0x0B
        val pad = NotebookModel.SIDE_GAP * 0.45f
        val gap = NotebookModel.ROW_GAP / 2f
        for (p in mains) {
            val band = RectF(p.rect.left - pad, p.rect.top - gap, p.rect.right + pad, p.rect.bottom + gap)
            if (RectF.intersects(band, vis)) c.drawRect(band, columnPaint)
        }
    }

    /**
     * The laser trail (kept in page coordinates, so it stays on the content while scrolling):
     * short — the last moment of the pen's path; long — seconds; keep — all of it while the pen
     * is down; dot — only the dot. Each pen-down is a segment that fades after the pen lifts. The
     * look comes from the core (the same on every device): this tablet's in its colour and size
     * (Laser.own), other devices' and guests' as they told (Laser.shown).
     */
    private fun drawLaser(c: Canvas) {
        if (laser.isEmpty() && remoteLasers.isEmpty()) return
        val now = since(SystemClock.uptimeMillis())
        val px = scale / density
        val active = if (action == Action.LASER) laserSeg else -1
        val segs = laser.map { it[3].toInt() }.distinct()
        val own = Laser.own
        val stays = Laser.stays(own.trail)
        var moving = remoteLasers.isNotEmpty()
        for (seg in segs) {
            val pts = laser.filter { it[3].toInt() == seg }
            val samples = ArrayList<Float>(pts.size * 3)
            for (q in pts) { samples += q[0]; samples += q[1]; samples += q[2] }
            val ended = laserEnded[seg]
            // Strokes that stay: whole, without the dot, until let go (then they fade).
            val look = if (stays && seg != active) laserKeptLook(samples, now, ended?.let { since(it) } ?: -1f, own.trail, own.size, px)
                else laserLook(samples, now, if (seg == active) -1f else since(ended ?: laserUpAt), own.trail, own.size, px)
            if (look.gone) { laser.removeAll { it[3].toInt() == seg }; laserEnded.remove(seg); continue }
            if (seg == active || ended != null || !stays) moving = true
            drawLook(c, look, 0f, 0f, own)
        }
        val m = model
        val gone = ArrayList<String>()
        for ((who, rl) in remoteLasers) {
            val p = m?.placed?.firstOrNull { it.sheetId == rl.sheetId }
            val shown = Laser.shown(who, rl.colour)
            val looks = rl.replay.looks(now, shown.trail, shown.size, px)
            if (looks.lastOrNull()?.gone == true) { gone += who; continue }
            if (p != null) looks.forEach { drawLook(c, it, p.rect.left, p.rect.top, shown) }
        }
        gone.forEach { remoteLasers.remove(it) }
        if (moving) postInvalidateOnAnimation()
    }

    /** One pointer's look (page points offset by [ox], [oy]) in its colour and size: the glow, the trail, the dot. */
    private fun drawLook(c: Canvas, l: FfiLaserLook, ox: Float, oy: Float, shown: Laser.Look) =
        Laser.draw(c, l, scale, ox * scale + tx, oy * scale + ty, shown.colour, LASER_DOT * density * shown.size, laserFill, laserPath)

    /** The pointer to the other devices: samples relative to the page in focus at pen-down. */
    private fun laserSend(wx: Float, wy: Float, t: Float) {
        val sink = live ?: return
        val p = laserOutPage ?: focusedSheet()?.also { laserOutPage = it } ?: return
        laserOut += wx - p.rect.left; laserOut += wy - p.rect.top; laserOut += t
        val now = SystemClock.uptimeMillis()
        if (now - laserOutAt >= 33) { sink.laser(p.sheetId, laserOut.toFloatArray(), true); laserOut.clear(); laserOutAt = now }
    }

    private fun laserLift() {
        val sink = live ?: return
        val p = laserOutPage ?: return
        sink.laser(p.sheetId, laserOut.toFloatArray(), false)
        laserOut.clear(); laserOutPage = null
    }

    /**
     * Lets go of this tablet's laser strokes that stay (trails "hover", "hold"): they fade, here
     * and at the others (told a few times over: a laser message may be lost). Whether there were any.
     */
    fun releaseLaser(): Boolean {
        if (!laserHeld()) return false
        val active = if (action == Action.LASER) laserSeg else -1
        val now = SystemClock.uptimeMillis()
        laser.map { it[3].toInt() }.distinct().filter { it != active && it !in laserEnded }.forEach { laserEnded[it] = now }
        for (k in 0 until 3) postDelayed({ live?.laser("", FloatArray(0), false) }, k * 150L)
        postInvalidateOnAnimation()
        return true
    }

    /** Whether strokes of this tablet's laser stay on screen (a trail that stays, not let go yet). */
    fun laserHeld(): Boolean {
        if (!Laser.stays(Laser.own.trail)) return false
        val active = if (action == Action.LASER) laserSeg else -1
        return laser.any { it[3].toInt().let { s -> s != active && s !in laserEnded } }
    }

    /** Another device's (or a guest's) laser pointer on [sheetId]: samples x, y (sheet points), t on its clock. */
    fun remoteLaser(who: String, sheetId: String, samples: FloatArray, down: Boolean, guest: Boolean) {
        // On no sheet: that pointer lets go of its strokes that stay.
        if (sheetId.isEmpty() && !down && samples.isEmpty()) { remoteLasers[who]?.replay?.release(since(SystemClock.uptimeMillis())); postInvalidateOnAnimation(); return }
        val rl = remoteLasers[who]?.takeIf { it.sheetId == sheetId } ?: RemoteLaser(sheetId, laserColour(who, guest).toInt()).also { remoteLasers[who] = it }
        // A trail that stays keeps the stroke before (also when two come between two frames).
        rl.replay.stays(Laser.stays(Laser.shown(who, rl.colour).trail))
        rl.replay.add(samples.toList(), down, since(SystemClock.uptimeMillis()))
        postInvalidateOnAnimation()
    }

    /** The ring around a held "+" closed: add the page now (pen still down), with a tick. */
    private fun confirmHandle() {
        val h = handle ?: return
        if (action != Action.HANDLE) return
        handle = null
        performHapticFeedback(if (android.os.Build.VERSION.SDK_INT >= 30) android.view.HapticFeedbackConstants.CONFIRM else android.view.HapticFeedbackConstants.LONG_PRESS)
        listener?.onAddPage(h.dir, h.mainNode)
        invalidate()
    }

    private fun drawHandles(c: Canvas) {
        val r = HANDLE_R * density
        handlePlus.strokeWidth = 2f * density
        // Quiet, in the design's colours: they are there when needed, not a black dot on every page.
        handleFill.color = Ui.theme.surface.toInt()
        handleRing.color = Ui.theme.border.toInt()
        handlePlus.color = Ui.theme.muted.toInt()
        val hold = Settings.handleHoldMs
        for (h in handles()) {
            val sx = h.wx * scale + tx; val sy = h.wy * scale + ty
            if (sx < -r || sx > width + r || sy < -r || sy > height + r) continue
            val active = handle?.dir == h.dir
            if (active && hold > 0) {
                // The confirmation ring: fills clockwise while held.
                val p = ((SystemClock.uptimeMillis() - handleDownAt) / hold).coerceIn(0f, 1f)
                val rr = r + 6f * density
                holdTrack.strokeWidth = 4f * density; holdTrack.color = Ui.theme.accent.toInt(); holdTrack.alpha = 0x40
                holdRing.strokeWidth = 4f * density; holdRing.color = Ui.theme.accent.toInt()
                c.drawCircle(sx, sy, rr, holdTrack)
                c.drawArc(sx - rr, sy - rr, sx + rr, sy + rr, -90f, 360f * p, false, holdRing)
                if (p < 1f) postInvalidateOnAnimation()
            }
            c.drawCircle(sx, sy, r, if (active && hold <= 0) handlePaint else handleFill)
            c.drawCircle(sx, sy, r, handleRing)
            val k = r * 0.42f
            c.drawLine(sx - k, sy, sx + k, sy, handlePlus)
            c.drawLine(sx, sy - k, sx, sy + k, handlePlus)
        }
    }

    /** Full-screen board: white paper everywhere, dots in view, ink unclipped, minimap. */
    private fun drawBoard(c: Canvas, m: NotebookModel, b: Placed, vis: RectF) {
        if (b.spec.webUrl != null) { drawWebFull(c, m, b, vis); return }
        c.drawColor(paperColor)
        c.save()
        c.translate(tx, ty)
        c.scale(scale, scale)
        val step = b.spec.spacing.takeIf { it >= 4f } ?: 24f
        drawPattern(c, FfiBackground.DOTS, RectF(0f, 0f, 0f, 0f), vis, step)
        m.ensureLoaded(b.sheetId)
        // Pictures and graphs under the ink, as in the column (a board shown alone had none: they
        // showed only while selected, and touches on the invisible graphs were taken).
        m.sheets[b.sheetId]?.let { VideoNotes.refs(it); drawImages(c, b, it); drawInk(c, b, it, vis); VideoNotes.overlays(c, b, it, scale, density) }
        if (action == Action.INK && inkLayer?.active != true) {
            drawLive(c)
        }
        drawTapeDraft(c)
        drawLassoAndSelection(c, m)
        drawPlotBox(c)
        drawRuler(c)
        c.restore()
        drawLaser(c)
        if (Settings.minimap && SystemClock.uptimeMillis() < miniUntil) m.sheets[b.sheetId]?.let { drawMinimap(c, it, vis) }
    }

    /** A web page full screen: the desk around it, the page clear (live) or its picture, the ink over it. */
    private fun drawWebFull(c: Canvas, m: NotebookModel, b: Placed, vis: RectF) {
        val webLive = webShown(b)
        c.save(); clipOutWebPages(c, world = false)
        c.drawColor(bgColor)
        c.restore()
        c.save()
        c.translate(tx, ty)
        c.scale(scale, scale)
        m.ensureLoaded(b.sheetId)
        if (!webLive) { c.drawRect(b.rect, paperPaint); drawWebSnapshot(c, b, m.sheets[b.sheetId]) }
        m.sheets[b.sheetId]?.let { drawImages(c, b, it); drawInk(c, b, it, vis) }
        if (action == Action.INK && inkLayer?.active != true) drawLive(c)
        drawTapeDraft(c)
        drawLassoAndSelection(c, m)
        drawRuler(c)
        c.restore()
        drawLaser(c)
    }

    /** The board's ink as the minimap shows it (recorded once while the minimap stays the same), its bounds. */
    private val miniNode = RenderNode("minimap").apply { setClipToBounds(false) }
    /** The minimap's scale when its rectangles were recorded (0: not yet). */
    private var miniK = 0f
    private val miniContent = RectF()
    private var miniOf: SheetState? = null
    private var miniVersion = -1

    private fun drawMinimap(c: Canvas, st: SheetState, vis: RectF) {
        if (miniOf !== st || miniVersion != st.version) {
            miniContent.setEmpty()
            for (s in st.strokes) if (miniContent.isEmpty) miniContent.set(s.bounds) else miniContent.union(s.bounds)
            miniOf = st; miniVersion = st.version; miniK = 0f
        }
        val content = miniContent
        val all = RectF(vis).apply { if (!content.isEmpty) union(content) }
        val mw = 200f * density; val mh = 140f * density
        val k = min(mw / all.width(), mh / all.height())
        val ox = width - mw - 16f * density; val oy = 16f * density + 64f * density
        c.drawRoundRect(ox - 8f, oy - 8f, ox + mw + 8f, oy + mh + 8f, 14f, 14f, miniBg)
        // Page points to minimap pixels: mx(x) = x · k + dx.
        val dx = ox + (mw - all.width() * k) / 2 - all.left * k
        val dy = oy + (mh - all.height() * k) / 2 - all.top * k
        fun mx(x: Float) = x * k + dx
        fun my(y: Float) = y * k + dy
        // A rectangle per stroke, at least 1.5 px a side; recorded in page points once and then
        // only moved and scaled (again when the scale changed by a tenth or the ink changed), not
        // drawn stroke by stroke on every frame of a pan or zoom.
        if (c.isHardwareAccelerated) {
            if (!miniNode.hasDisplayList() || miniK == 0f || abs(k / miniK - 1f) > 0.1f) {
                val rc = miniNode.beginRecording()
                val m = 1.5f / k
                for (s in st.strokes) rc.drawRect(s.bounds.left, s.bounds.top, max(s.bounds.right, s.bounds.left + m), max(s.bounds.bottom, s.bounds.top + m), miniInk)
                miniNode.endRecording()
                miniK = k
            }
            c.save()
            c.translate(dx, dy)
            c.scale(k, k)
            c.drawRenderNode(miniNode)
            c.restore()
        } else {
            for (s in st.strokes) c.drawRect(mx(s.bounds.left), my(s.bounds.top), max(mx(s.bounds.right), mx(s.bounds.left) + 1.5f), max(my(s.bounds.bottom), my(s.bounds.top) + 1.5f), miniInk)
        }
        c.drawRect(mx(vis.left), my(vis.top), mx(vis.right), my(vis.bottom), miniView)
    }

    private fun drawRuler(c: Canvas) {
        if (!rulerOn) return
        if (isCompass) { drawCompass(c); return }
        val shape = instrumentShapeCache ?: instrumentShape(instrumentKind.toUByte(), rulerScale).also { instrumentShapeCache = it }
        c.save()
        c.translate(rulerCx, rulerCy)
        c.rotate(Math.toDegrees(rulerAngle.toDouble()).toFloat())
        val o = shape.outline
        val path = Path()
        for (i in 0 until o.size / 2) if (i == 0) path.moveTo(o[0], o[1]) else path.lineTo(o[2 * i], o[2 * i + 1])
        path.close()
        rulerPaint.alpha = (Settings.instrumentOpacity * 255f).toInt()
        c.drawPath(path, rulerPaint)
        rulerRim.strokeWidth = 3f / scale
        c.drawPath(path, rulerRim)
        rulerEdge.strokeWidth = 1.5f / scale
        c.drawPath(path, rulerEdge)
        // The scale: millimetres and degrees (small marks only when there is room for them).
        val mk = shape.marks
        val small = (72f / 25.4f) * scale >= 3f
        var i = 0
        while (i + 4 < mk.size) {
            val level = mk[i + 4].toInt()
            if (level > 0 || small) {
                rulerTick.strokeWidth = max(0.5f, (if (level == 2) 1.4f else 1f) / scale)
                c.drawLine(mk[i], mk[i + 1], mk[i + 2], mk[i + 3], rulerTick)
            }
            i += 5
        }
        labelPaint.color = 0xFFF2F2F4.toInt()
        for (l in shape.labels) {
            labelPaint.textSize = l.size
            c.save(); c.translate(l.x, l.y); c.rotate(Math.toDegrees(l.turn.toDouble()).toFloat())
            c.drawText(l.text, -labelPaint.measureText(l.text) / 2, l.size / 3, labelPaint)
            c.restore()
        }
        // The grip: a dot with arrows out and in (drag it to make the instrument larger or smaller).
        val g = instrumentGrip(instrumentKind.toUByte(), rulerScale)
        val gr = 9f * density / scale
        rulerTick.strokeWidth = 1.5f * density / scale
        c.drawCircle(g[0], g[1], gr, labelPaint.apply { color = 0xD9F2F2F4.toInt() })
        rulerEdge.strokeWidth = 1.5f * density / scale
        val a6 = 6f * density / scale; val a3 = 3f * density / scale
        for (sgn in listOf(-1f, 1f)) {
            val tip = g[0] + sgn * a6
            c.drawLine(g[0] - sgn * a3 * 0.7f, g[1], tip, g[1], rulerEdge)
            c.drawLine(tip - sgn * a3, g[1] - a3, tip, g[1], rulerEdge)
            c.drawLine(tip - sgn * a3, g[1] + a3, tip, g[1], rulerEdge)
        }
        labelPaint.color = 0xFFF2F2F4.toInt()
        labelPaint.textSize = 9f * rulerScale
        val deg = "${instrumentShownDegrees(rulerAngle)}°"
        val dy = if (instrumentKind == 0) 4f * rulerScale else -60f * rulerScale
        c.drawText(deg, -labelPaint.measureText(deg) / 2, dy, labelPaint)
        labelPaint.color = 0xFF787880.toInt()
        c.restore()
    }

    /** Group title: fold button (left), title and page count, "⋯" for the group menu (right). */
    private fun drawHeader(c: Canvas, h: Header) {
        val cy = h.rect.centerY()
        val bx = h.rect.left + FOLD_W / 2
        c.drawCircle(bx, cy, 11f, foldFill)
        // Chevron: right when folded, down when open.
        val k = 4f
        val chevron = Path().apply {
            if (h.collapsed) { moveTo(bx - k * 0.6f, cy - k); lineTo(bx + k * 0.6f, cy); lineTo(bx - k * 0.6f, cy + k) }
            else { moveTo(bx - k, cy - k * 0.5f); lineTo(bx, cy + k * 0.6f); lineTo(bx + k, cy - k * 0.5f) }
        }
        c.drawPath(chevron, foldStroke)
        headerPaint.textSize = 15f
        labelPaint.textSize = 11f
        val title = h.title.ifBlank { "Gruppe" }
        val tx0 = h.rect.left + FOLD_W + 6f
        c.drawText(title, tx0, cy + 5f, headerPaint)
        c.drawText("${h.count}", tx0 + headerPaint.measureText(title) + 10f, cy + 4f, labelPaint)
        for (i in -1..1) c.drawCircle(h.rect.right - 14f + i * 6f, cy, 1.8f, labelPaint)
        c.drawRect(h.rect.left, h.rect.bottom - 1f, h.rect.right, h.rect.bottom, headerLine)
    }

    /** Fold button folds; anywhere else on the title opens the group menu. */
    private fun headerTap(h: Header, wx: Float, sx: Float, sy: Float) {
        if (readOnly) return
        if (wx < h.rect.left + FOLD_W + 4f) model?.setCollapsed(h.node, !h.collapsed)
        else listener?.onGroupMenu(h, sx, sy)
    }

    /**
     * A paper ruling inside [area] (world), aligned to [page]. Batched into one drawLines /
     * drawPoints call, with fewer dots when zoomed out, so it stays cheap at any zoom.
     */
    private fun drawPattern(c: Canvas, kind: FfiBackground, page: RectF, area: RectF, step0: Float) {
        // In the magnifier: hairlines at its own scale (the page view's would be drawn several px wide).
        val k = if (loupeDrawScale > 0f) loupeDrawScale else scale
        val lw = if (loupeDrawScale > 0f) 1.2f / k else max(0.5f, 1f / scale)
        patternPaint.strokeWidth = lw
        fun need(n: Int) { if (patternBuf.size < n) patternBuf = FloatArray(n + n / 2) }
        when (kind) {
            FfiBackground.LINES, FfiBackground.CORNELL -> {
                if (step0 * k < 4f) return
                val first = if (kind == FfiBackground.CORNELL) page.top + 90f else page.top + step0 * 2
                val last = if (kind == FfiBackground.CORNELL) page.bottom - 150f else page.bottom
                var y = first + kotlin.math.ceil(((area.top - first) / step0).coerceAtLeast(0f)) * step0
                var n = 0
                need(((area.height() / step0).toInt() + 2) * 4)
                while (y <= area.bottom && y < last) { patternBuf[n++] = area.left; patternBuf[n++] = y; patternBuf[n++] = area.right; patternBuf[n++] = y; y += step0 }
                c.drawLines(patternBuf, 0, n, patternPaint)
                if (kind == FfiBackground.CORNELL) {
                    marginPaint.strokeWidth = lw * 1.5f
                    c.drawLine(page.left + 150f, page.top + 70f, page.left + 150f, page.bottom - 150f, marginPaint)
                    c.drawLine(page.left, page.bottom - 150f, page.right, page.bottom - 150f, marginPaint)
                    c.drawLine(page.left, page.top + 70f, page.right, page.top + 70f, marginPaint)
                }
            }
            FfiBackground.GRID -> {
                if (step0 * k < 4f) return
                var n = 0
                need(((area.width() / step0).toInt() + (area.height() / step0).toInt() + 4) * 4)
                var x = page.left + kotlin.math.ceil(((area.left - page.left) / step0).coerceAtLeast(0f)) * step0
                if (x <= page.left) x += step0
                while (x <= area.right) { patternBuf[n++] = x; patternBuf[n++] = area.top; patternBuf[n++] = x; patternBuf[n++] = area.bottom; x += step0 }
                var y = page.top + kotlin.math.ceil(((area.top - page.top) / step0).coerceAtLeast(0f)) * step0
                if (y <= page.top) y += step0
                while (y <= area.bottom) { patternBuf[n++] = area.left; patternBuf[n++] = y; patternBuf[n++] = area.right; patternBuf[n++] = y; y += step0 }
                c.drawLines(patternBuf, 0, n, patternPaint)
            }
            FfiBackground.DOTS -> {
                var step = step0
                while (step * scale < 16f) step *= 2f // zoomed out: every 2nd/4th… dot
                dotPaint.strokeWidth = max(1.8f, 2.6f / scale)
                val ox = if (page.left.isInfinite()) 0f else page.left
                val oy = if (page.top.isInfinite()) 0f else page.top
                val x0 = ox + kotlin.math.floor((area.left - ox) / step) * step
                val y0 = oy + kotlin.math.floor((area.top - oy) / step) * step
                val nx = ((area.right - x0) / step).toInt() + 2
                val ny = ((area.bottom - y0) / step).toInt() + 2
                need(nx * ny * 2)
                var n = 0
                for (i in 0 until nx) {
                    val x = x0 + i * step
                    if (x < area.left || x > area.right) continue
                    for (j in 0 until ny) {
                        val y = y0 + j * step
                        if (y < area.top || y > area.bottom) continue
                        patternBuf[n++] = x; patternBuf[n++] = y
                    }
                }
                c.drawPoints(patternBuf, 0, n, dotPaint)
            }
            FfiBackground.BLANK, FfiBackground.TEXT -> {}
        }
    }

    private fun drawPaper(c: Canvas, p: Placed, vis: RectF, clear: Boolean = false) {
        val r = p.rect
        if (!clear) {
            c.drawRect(r.left - 1f, r.top - 1f, r.right + 1f, r.bottom + 1f, shadowPaint)
            c.drawRect(r, paperPaint)
            val step = p.spec.spacing.takeIf { it >= 4f } ?: 20f
            val kind = if (p.isBoard) FfiBackground.DOTS else if (p.spec.pdfBlob != null) FfiBackground.BLANK else p.spec.background
            val area = RectF(max(r.left, vis.left), max(r.top, vis.top), min(r.right, vis.right), min(r.bottom, vis.bottom))
            if (area.width() > 0 && area.height() > 0) drawPattern(c, kind, r, area, step)
        }
        labelPaint.textSize = 10f
        if (Settings.pageNumbers) {
            // Main pages: number left of the page; side pages: "3 L1" above their corner.
            if (p.side == 0) c.drawText(p.label, r.left - 6f - labelPaint.measureText(p.label), r.top + 10f, labelPaint)
            else c.drawText(p.label, if (p.side < 0) r.left else r.right - labelPaint.measureText(p.label), r.top - 5f, labelPaint)
            if (p.isBoard) c.drawText("BOARD", r.right - 6f - labelPaint.measureText("BOARD"), r.top - 5f, labelPaint)
        }
    }

    /**
     * A page's text boxes and ink (canvas in world coordinates). With [vis] (world) only the ink
     * in view is drawn, with [tiles] (the page view itself, not the magnifier) from tiles when
     * very much is in view: see [InkChunks].
     */
    private fun drawInk(c: Canvas, p: Placed, st: SheetState, vis: RectF? = null, tiles: Boolean = true) {
        val w = p.rect.width()
        val h = p.rect.height()
        val unbounded = board?.sheetId == p.sheetId
        c.save()
        c.translate(p.rect.left, p.rect.top)
        if (!unbounded) c.clipRect(0f, 0f, w, h)
        // Area eraser: hide what it has covered so far until the core has cut the strokes.
        eraseClip?.let { if (eraseSheet == st.id) c.clipOutPath(it) }
        val local = vis?.let { v ->
            RectF(v).apply { offset(-p.rect.left, -p.rect.top); if (!unbounded && !intersect(0f, 0f, w, h)) setEmpty() }
        }
        if (c.isHardwareAccelerated) {
            val t0 = if (PerfBench.on) System.nanoTime() else 0L
            val texel = pencilTexel.takeIf { it > 0f } ?: Pencil.texelFor(scale)
            st.seenAt = SystemClock.uptimeMillis()
            val ink = st.inkFor(this)
            val zooming = SystemClock.uptimeMillis() - scaleAt < ZOOM_REST_MS
            val more = ink.draw(c, st, local, texel, Pencil.generation, editingText?.takeIf { it.first == st.id }?.second, tiles, frames, zooming) { rc, s -> drawStroke(rc, s) }
            if (more) postInvalidateOnAnimation()
            if (PerfBench.on && ink.recorded > 0) { PerfBench.recordNs += System.nanoTime() - t0; PerfBench.recorded += ink.recorded }
        } else {
            drawStrokes(c, st, local)
        }
        c.restore()
        // Masking tape over everything on the page (not under the area eraser's clip: a band it
        // touches goes whole); drawn as it is now, so a tap shows at once.
        if (st.tapes.isNotEmpty()) drawTapes(c, p, st, unbounded)
    }

    /** A page's masking tape (open or covering, as this view has it), clipped to the page like its ink. */
    private fun drawTapes(c: Canvas, p: Placed, st: SheetState, unbounded: Boolean) {
        c.save()
        c.translate(p.rect.left, p.rect.top)
        if (!unbounded) c.clipRect(0f, 0f, p.rect.width(), p.rect.height())
        for (t in st.tapes) if (t.id !in st.hidden && t.id !in st.floating) Tapes.draw(c, t, tapeOpen(t.id))
        c.restore()
    }

    /** The band being dragged out, on its page (canvas in world coordinates). */
    private fun drawTapeDraft(c: Canvas) {
        val d = tapeDraft ?: return
        val t = target ?: return
        if (action != Action.TAPE) return
        c.save()
        c.translate(t.rect.left, t.rect.top)
        Tapes.draw(c, d, open = false)
        c.restore()
    }

    // --- masking tape ----------------------------------------------------------------------------

    /** The band the drag so far lays (the pen's width and colour make the tape's); null while it is a tap. */
    private fun tapeBand(): uniffi.n0te_ffi.FfiTape? {
        // A drag shorter than a touch's wobble on screen is a tap at any zoom.
        if (hypot(tapeX1 - tapeX0, tapeY1 - tapeY0) * scale < touchSlop) return null
        return runCatching { uniffi.n0te_ffi.tapePreview(tapeX0, tapeY0, tapeX1, tapeY1, tapeWidth(), tapeColour().toUInt()) }.getOrNull()
    }

    private fun tapeWidth(): Float = runCatching { uniffi.n0te_ffi.tapeWidth(freeWidth ?: Tools.widths[widthIdx]) }.getOrDefault(20f)
    private fun tapeColour(): Int = runCatching { uniffi.n0te_ffi.tapeColor((freeInk ?: Tools.inks[colorIdx]).toUInt()).toInt() }.getOrDefault(0xFFB8C4D6.toInt())

    /** The tape tool lifted: the band is laid, or (a tap) the band there opens or covers. */
    private fun finishTape(m: NotebookModel, p: Placed, commit: Boolean) {
        val band = tapeBand()
        tapeDraft = null
        if (!commit) return
        if (band != null) {
            // A new band covers, also after "Alle aufdecken" (first as the drag's band, then as stored).
            val tmp = m.addTape(p.sheetId, band, tapeX0, tapeY0, tapeX1, tapeY1, tapeWidth(), tapeColour()) { id -> if (tapesAllOpen) closedTapes += id; invalidate() }
            if (tapesAllOpen) closedTapes += tmp
        } else toggleTape(p, tapeX0, tapeY0)
    }

    /** Opens (or covers again) the topmost masking tape at (lx, ly) on [p] ([coveringOnly]: only if it covers): true if there was one. */
    private fun toggleTape(p: Placed, lx: Float, ly: Float, coveringOnly: Boolean = false): Boolean {
        val st = model?.sheets?.get(p.sheetId) ?: return false
        val id = Tapes.topAt(st.tapes, lx, ly, 6f * density / scale, st.hidden) ?: return false
        if (coveringOnly && tapeOpen(id)) return false
        val set = if (tapesAllOpen) closedTapes else openTapes
        if (!set.remove(id)) set += id
        invalidate()
        return true
    }

    /** Opens (true) or covers every masking tape of the notebook, also on pages not loaded yet. */
    fun setAllTapes(open: Boolean) {
        coverAllTapes()
        tapesAllOpen = open
        invalidate()
    }

    /**
     * Text boxes and ink straight onto [c] (pictures of pages); with [vis] (page points) only what
     * is in it. On screen the text being typed is the editor's; a [picture] of the page has it too
     * (a text page being written showed blank in the outline and the export's preview).
     */
    private fun drawStrokes(c: Canvas, st: SheetState, vis: RectF? = null, picture: Boolean = false) {
        if (st.texts.isNotEmpty()) TextBoxes.draw(c, st.texts, skip = if (picture) null else editingText?.takeIf { it.first == st.id }?.second, skipAll = st.floating)
        for (s in st.strokes) {
            if (s.id in st.hidden || s.id in st.floating || s.id in st.replayHidden) continue
            if (vis != null && !RectF.intersects(s.bounds, vis)) continue
            drawStroke(c, s)
        }
    }

    private fun drawStroke(c: Canvas, s: InkStroke) {
        if (s.kind == KIND_PENCIL) {
            Pencil.draw(c, Pencil.paints(pencilTexel.takeIf { it > 0f } ?: Pencil.texelFor(scale)), s.path, s.layerPaths, s.color)
        } else {
            inkPaint.color = s.color
            c.drawPath(s.path, inkPaint)
        }
    }

    /** The live stroke without the low-latency layer (canvas in sheet coordinates). */
    private fun drawLive(c: Canvas) {
        if (brush.kind == KIND_PENCIL.toUByte()) {
            Pencil.draw(c, Pencil.paints(Pencil.texelFor(scale)), livePath, liveLayerPaths, liveColor)
        } else {
            livePaint.color = liveColor
            c.drawPath(livePath, livePaint)
        }
    }

    private fun drawLassoAndSelection(c: Canvas, m: NotebookModel) {
        if (action == Action.LASSO && lasso.size >= 4) {
            val path = Path()
            path.moveTo(lasso[0], lasso[1])
            var i = 2
            while (i + 1 < lasso.size) { path.lineTo(lasso[i], lasso[i + 1]); i += 2 }
            if (Settings.selectMode != "free") path.close()
            lassoPaint.strokeWidth = (if (Settings.selectMode == "snip") 2f else 1.5f) / scale
            lassoPaint.pathEffect = DashPathEffect(floatArrayOf(8f / scale, 6f / scale), 0f)
            c.drawPath(path, lassoPaint)
        }
        val sel = selection ?: return
        if (sel.multi) { drawMultiSelection(c, m, sel); return }
        val p = placedFor(sel.sheetId) ?: return
        val st = m.sheets[sel.sheetId]
        // One stroke: fetch its ends once (the handles to change length and angle).
        if (sel.ids.size == 1 && selEndsFor !== sel) {
            selEndsFor = sel; selEnds = null
            // Only a straight line gets handles at its ends (length and angle); anything else,
            // a character say, is resized at its box and moved from inside it.
            val len = st?.strokes?.firstOrNull { it.id == sel.ids.first() }?.ends?.getOrNull(8)
            m.strokeEnds(sel.sheetId, sel.ids.first()) { e ->
                val chord = e?.let { hypot(it[2] - it[0], it[3] - it[1]) } ?: 0f
                if (selection === sel && e != null && LineGrip.straight(chord, len)) { selEnds = e; invalidate() }
            }
        }
        if (sel.ids.size != 1) selEnds = null
        if (action == Action.END_SEL && st != null) {
            val e = selEnds
            if (e != null) {
                // Preview: the stroke turned and stretched about the other end.
                val ax = if (endWhich == 0) e[2] else e[0]; val ay = if (endWhich == 0) e[3] else e[1]
                val ox = (if (endWhich == 0) e[0] else e[2]) - ax; val oy = (if (endWhich == 0) e[1] else e[3]) - ay
                val nx = endX - ax; val ny = endY - ay
                val k = hypot(nx, ny) / hypot(ox, oy).coerceAtLeast(0.01f)
                val deg = Math.toDegrees((kotlin.math.atan2(ny, nx) - kotlin.math.atan2(oy, ox)).toDouble()).toFloat()
                c.save()
                c.translate(p.rect.left + ax, p.rect.top + ay)
                c.rotate(deg); c.scale(k, k)
                c.translate(-ax, -ay)
                for (s in st.strokes) if (s.id in sel.ids) drawStroke(c, s)
                c.restore()
                c.drawCircle(p.rect.left + ax, p.rect.top + ay, HANDLE_PX / scale, handlePaint)
                c.drawCircle(p.rect.left + endX, p.rect.top + endY, HANDLE_PX * 1.3f / scale, handlePaint)
                return
            }
        }
        // One text box's side grip: it gets wider or narrower, its text wraps anew (the letters
        // keep their size), shown as it will be rather than stretched.
        val widening = if (st != null && action == Action.GRIP_SEL && (selGrip == 5 || selGrip == 7) && sel.ids.size == 1) st.texts.firstOrNull { it.id in sel.ids } else null
        if (widening != null) {
            val nw = (widening.w * selKx).coerceAtLeast(20f)
            val nx = if (selGrip == 7) widening.x + widening.w - nw else widening.x
            c.save()
            c.translate(p.rect.left, p.rect.top)
            TextBoxes.draw(c, listOf(widening.copy(x = nx, w = nw)))
            c.restore()
        } else if (st != null) {
            // Exactly the selected strokes get a red outline; while moving they are drawn here,
            // unclipped, so they can be carried over to another page.
            c.save()
            c.translate(p.rect.left, p.rect.top)
            c.concat(selMatrix(sel))
            drawSelectedInk(c, st, sel.ids, 4.5f / scale / selScale)
            c.restore()
        }
        selPaint.strokeWidth = 1f / scale
        selPaint.alpha = 0x70
        selPaint.pathEffect = DashPathEffect(floatArrayOf(6f / scale, 6f / scale), 0f)
        val frame = selFrame(sel)
        if (action == Action.GRIP_SEL) {
            // The box as it turns or stretches.
            val r = RectF(sel.bounds).apply { inset(-selPad(), -selPad()) }
            val q = frame?.grown(selPad())?.corners() ?: floatArrayOf(r.left, r.top, r.right, r.top, r.right, r.bottom, r.left, r.bottom)
            selMatrix(sel).mapPoints(q)
            val path = Path().apply { moveTo(q[0], q[1]); lineTo(q[2], q[3]); lineTo(q[4], q[5]); lineTo(q[6], q[7]); close(); offset(p.rect.left, p.rect.top) }
            c.drawPath(path, selPaint)
            selPaint.alpha = 0xFF
            if (selGrip == 8) c.drawCircle(p.rect.left + gripAx, p.rect.top + gripAy, HANDLE_PX * 0.5f / scale, handlePaint)
            return
        }
        val b = selectionRectWorld(sel)
        // One turned thing: its own box as it lies (the knob on the side that was its top).
        val turned = frame?.grown(selPad())
        if (turned != null) {
            val q = turned.corners()
            c.drawPath(Path().apply { moveTo(q[0], q[1]); lineTo(q[2], q[3]); lineTo(q[4], q[5]); lineTo(q[6], q[7]); close(); offset(p.rect.left + selDx, p.rect.top + selDy) }, selPaint)
        } else c.drawRect(b, selPaint)
        selPaint.alpha = 0xFF
        if (selEnds == null && action != Action.MOVE_SEL) {
            // Corners scale evenly, sides stretch one way, the knob above turns.
            val gs = grips(sel, p)
            gs[8]?.let { g ->
                val top = turned?.topMiddle()?.let { PointF(p.rect.left + it[0], p.rect.top + it[1]) } ?: PointF(b.centerX(), b.top)
                c.drawLine(top.x, top.y, g.x, g.y, selPaint)
            }
            for ((i, g) in gs.withIndex()) {
                if (g == null) continue
                if (i == 8) { c.drawCircle(g.x, g.y, HANDLE_PX * 1.05f / scale, endRing); c.drawCircle(g.x, g.y, HANDLE_PX * 0.55f / scale, handlePaint) }
                else c.drawCircle(g.x, g.y, (if (i < 4) HANDLE_PX else HANDLE_PX * 0.75f) / scale, handlePaint)
            }
        }
        // Start and end of a single stroke: drag one to change length and angle.
        val e = selEnds
        if (e != null && action != Action.MOVE_SEL && action != Action.SCALE_SEL) {
            for (i in 0..1) {
                val hx = p.rect.left + e[2 * i]; val hy = p.rect.top + e[2 * i + 1]
                c.drawCircle(hx, hy, HANDLE_PX * 1.15f / scale, endRing)
                c.drawCircle(hx, hy, HANDLE_PX * 0.55f / scale, handlePaint)
            }
        }
    }

    private val endRing = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFFFFFFF.toInt(); style = Paint.Style.FILL; setShadowLayer(3f, 0f, 1f, 0x55000000) }

    /**
     * A selection's look on one page: the red outline of what is selected and, while it moves,
     * the strokes and pictures themselves. Recorded once (per selection, zoom and change of the
     * page) at screen resolution into a layer of its own, which a frame then only moves, scales
     * or turns: thousands of selected strokes cost a frame what one picture does.
     */
    private class SelInk(val node: RenderNode) {
        var version = -1
        var ids: Set<String>? = null
        var floating: Set<String>? = null
        var halo = 0f
        var zoom = 0f
        var texel = 0f
    }
    private val selInk = HashMap<String, SelInk>()

    /** [ids] of [st] drawn as selected (canvas in page points, the selection's move applied). */
    private fun drawSelectedInk(c: Canvas, st: SheetState, ids: Set<String>, halo: Float) {
        if (!c.isHardwareAccelerated) { recordSelectedInk(c, st, ids, halo); return }
        val e = selInk.getOrPut(st.id) { SelInk(RenderNode("selection-${st.id}")) }
        // Recorded in screen pixels (a layer drawn at the page's zoom stays sharp).
        val z = scale
        if (!e.node.hasDisplayList() || e.version != st.version || e.ids !== ids || e.floating !== st.floating || e.halo != halo || e.zoom != z || e.texel != pencilTexel) {
            val b = boundsOf(st, ids)
            b.inset(-halo - 2f, -halo - 2f)
            val l = kotlin.math.floor(b.left * z).toInt(); val t = kotlin.math.floor(b.top * z).toInt()
            val r = kotlin.math.ceil(b.right * z).toInt(); val bt = kotlin.math.ceil(b.bottom * z).toInt()
            e.node.setPosition(l, t, r, bt)
            // A layer only up to a size the GPU takes easily (else the strokes are drawn each frame).
            e.node.setUseCompositingLayer(r - l <= SEL_LAYER_MAX && bt - t <= SEL_LAYER_MAX && (r - l).toLong() * (bt - t) <= SEL_LAYER_PIXELS, null)
            val rc = e.node.beginRecording()
            rc.translate(-l.toFloat(), -t.toFloat())
            rc.scale(z, z)
            recordSelectedInk(rc, st, ids, halo)
            e.node.endRecording()
            e.version = st.version; e.ids = ids; e.floating = st.floating; e.halo = halo; e.zoom = z; e.texel = pencilTexel
        }
        c.save()
        c.scale(1f / z, 1f / z)
        c.drawRenderNode(e.node)
        c.restore()
    }

    private fun recordSelectedInk(c: Canvas, st: SheetState, ids: Set<String>, halo: Float) {
        haloPaint.strokeWidth = halo
        for (im in st.images) if (im.id in st.floating) drawBox(c, im)
        // Turned pictures, text boxes and tapes: their outline as they lie.
        fun outline(q: List<Float>) = c.drawPath(Path().apply { moveTo(q[0], q[1]); lineTo(q[2], q[3]); lineTo(q[4], q[5]); lineTo(q[6], q[7]); close() }, haloPaint)
        for (im in st.images) if (im.id in ids) outline(uniffi.n0te_ffi.turnedCorners(im.x, im.y, im.w, im.h, im.angle, true))
        for (t in st.texts) if (t.id in ids) TextBoxes.upright(t).let { r -> outline(uniffi.n0te_ffi.turnedCorners(r.left, r.top, r.width(), r.height(), t.angle, false)) }
        for (s in st.strokes) if (s.id in ids) c.drawPath(s.path, haloPaint)
        if (st.floating.isNotEmpty()) {
            WebCards.draw(c, st.cards().filter { it.id in st.floating })
            TextBoxes.draw(c, st.texts.filter { it.id in st.floating })
            for (t in st.tapes) if (t.id in st.floating) Tapes.draw(c, t, tapeOpen(t.id))
            for (s in st.strokes) if (s.id in st.floating) drawStroke(c, s)
        }
    }

    /** The selected parts' bounds together (world coordinates, without a running move). */
    private fun selUnion(sel: Selection): RectF {
        val u = RectF()
        for (part in sel.parts) {
            val p = placedFor(part.sheetId) ?: continue
            val r = RectF(part.bounds).apply { offset(p.rect.left, p.rect.top) }
            if (u.isEmpty) u.set(r) else u.union(r)
        }
        return u
    }

    /** A selection over several pages: each part outlined (and drawn while moving), one box around all. */
    private fun drawMultiSelection(c: Canvas, m: NotebookModel, sel: Selection) {
        val u = selUnion(sel)
        for (part in sel.parts) {
            val p = placedFor(part.sheetId) ?: continue
            val st = m.sheets[part.sheetId] ?: continue
            c.save()
            c.translate(p.rect.left + selDx, p.rect.top + selDy)
            // Scaled about the box's top-left, the same point for every page.
            c.scale(selScale, selScale, u.left - p.rect.left, u.top - p.rect.top)
            drawSelectedInk(c, st, part.ids, 4.5f / scale / selScale)
            c.restore()
        }
        val b = selectionRectWorld(sel)
        selPaint.strokeWidth = 1f / scale
        selPaint.alpha = 0x70
        selPaint.pathEffect = DashPathEffect(floatArrayOf(6f / scale, 6f / scale), 0f)
        c.drawRect(b, selPaint)
        selPaint.alpha = 0xFF
        c.drawCircle(b.right, b.bottom, HANDLE_PX / scale, handlePaint)
    }

    /**
     * The grips of a one-page selection (world coordinates): corners, sides, and above the top a
     * knob to turn it (strokes, pictures, graphs, text boxes and tapes all turn). Null where none is.
     */
    private fun grips(sel: Selection, p: Placed): List<PointF?> {
        val b = RectF(sel.bounds).apply { inset(-selPad(), -selPad()); offset(p.rect.left, p.rect.top) }
        val turns = !readOnly
        selFrame(sel)?.grown(selPad())?.let { f ->
            // One turned thing: the corners of its own box scale it, the knob beyond the side
            // that was its top turns it (no sides: it can't be sheared).
            val q = f.corners()
            val k = f.knob(30f * density / scale)
            return List(4) { i -> PointF(p.rect.left + q[2 * i], p.rect.top + q[2 * i + 1]) } + listOf(null, null, null, null) +
                listOf(if (turns) PointF(p.rect.left + k[0], p.rect.top + k[1]) else null)
        }
        // Sides only where the box is big enough on screen to grab them apart from the corners.
        val wide = b.width() * scale > 70f * density; val tall = b.height() * scale > 70f * density
        return listOf(
            PointF(b.left, b.top), PointF(b.right, b.top), PointF(b.right, b.bottom), PointF(b.left, b.bottom),
            if (wide) PointF(b.centerX(), b.top) else null, if (tall) PointF(b.right, b.centerY()) else null,
            if (wide) PointF(b.centerX(), b.bottom) else null, if (tall) PointF(b.left, b.centerY()) else null,
            if (turns) PointF(b.centerX(), b.top - 30f * density / scale) else null,
        )
    }

    /** A grip taken: what stays where it is while it moves. */
    private fun startGrip(sel: Selection, p: Placed, g: Int) {
        val b = sel.bounds
        selGrip = g; selKx = 1f; selKy = 1f; selAng = 0f; selTurnStep = 0
        val f = selFrame(sel)
        if (f != null) {
            // A turned frame: its opposite corner stays; the knob turns about its middle.
            val q = f.corners()
            if (g in 0..3) {
                val o = (g + 2) % 4
                gripAx = q[2 * o]; gripAy = q[2 * o + 1]; gripCx = q[2 * g]; gripCy = q[2 * g + 1]
            } else {
                gripAx = f.cx; gripAy = f.cy
                val k = f.grown(selPad()).knob(30f * density / scale)
                gripFrom = kotlin.math.atan2(k[1] - gripAy, k[0] - gripAx)
            }
            return
        }
        when (g) {
            0 -> { gripAx = b.right; gripAy = b.bottom }
            1 -> { gripAx = b.left; gripAy = b.bottom }
            2 -> { gripAx = b.left; gripAy = b.top }
            3 -> { gripAx = b.right; gripAy = b.top }
            4 -> { gripAx = b.centerX(); gripAy = b.bottom }
            5 -> { gripAx = b.left; gripAy = b.centerY() }
            6 -> { gripAx = b.centerX(); gripAy = b.top }
            7 -> { gripAx = b.right; gripAy = b.centerY() }
            else -> {
                gripAx = b.centerX(); gripAy = b.centerY()
                val top = b.top - selPad() - 30f * density / scale
                gripFrom = kotlin.math.atan2(top - gripAy, 0f)
            }
        }
    }

    /** The grip at (px, py) on the page: the stretch, scale or turn it makes. */
    private fun moveGrip(sel: Selection, px: Float, py: Float) {
        val b = sel.bounds
        val w = b.width().coerceAtLeast(1f); val h = b.height().coerceAtLeast(1f)
        when (selGrip) {
            in 0..3 -> {
                val turned = selFrame(sel) != null
                val cx = if (turned) gripCx else if (selGrip == 0 || selGrip == 3) b.left else b.right
                val cy = if (turned) gripCy else if (selGrip < 2) b.top else b.bottom
                val vx = cx - gripAx; val vy = cy - gripAy
                val k = (((px - gripAx) * vx + (py - gripAy) * vy) / (vx * vx + vy * vy).coerceAtLeast(1f)).coerceIn(0.1f, 8f)
                selKx = k; selKy = k
            }
            4 -> selKy = ((gripAy - py) / h).coerceIn(0.05f, 20f)
            5 -> selKx = ((px - gripAx) / w).coerceIn(0.05f, 20f)
            6 -> selKy = ((py - gripAy) / h).coerceIn(0.05f, 20f)
            7 -> selKx = ((gripAx - px) / w).coerceIn(0.05f, 20f)
            8 -> {
                var deg = Math.toDegrees((kotlin.math.atan2(py - gripAy, px - gripAx) - gripFrom).toDouble())
                while (deg > 180) deg -= 360.0
                while (deg < -180) deg += 360.0
                // Close to a multiple of 15°: snaps (with a tick), so level and square are easy.
                val near = Math.round(deg / 15.0) * 15.0
                val step = if (abs(deg - near) < 3.0) (near / 15.0).toInt() else null
                if (step != null) deg = near
                if (step != selTurnStep) { if (step != null) performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK); selTurnStep = step }
                selAng = deg.toFloat()
            }
        }
    }

    /** The running move, scale, stretch or turn of a selection (page coordinates). */
    private fun selMatrix(sel: Selection): android.graphics.Matrix = android.graphics.Matrix().apply {
        if (action == Action.GRIP_SEL && selGrip >= 0) {
            if (selGrip == 8) setRotate(selAng, gripAx, gripAy) else setScale(selKx, selKy, gripAx, gripAy)
        } else {
            setScale(selScale, selScale, sel.bounds.left, sel.bounds.top)
            postTranslate(selDx, selDy)
        }
    }

    /** A grip let go: the selection turns, scales or stretches for good (one undo step). */
    private fun finishGrip() {
        val sel = selection ?: return
        val m = model ?: return
        val g = selGrip
        selGrip = -1
        val after = {
            val st = m.state(sel.sheetId)
            st.floating = emptySet(); st.invalidateNode()
            // The selection follows: its new box from what it now covers.
            val b = boundsOf(st, sel.ids)
            if (selection === sel) {
                selection = Selection(sel.sheetId, sel.ids, if (b.isEmpty) sel.bounds else b)
                listener?.onSelectionChanged(selection)
            }
            invalidate()
        }
        val unchanged = when (g) { 8 -> abs(selAng) < 0.5f; else -> abs(selKx - 1f) < 0.005f && abs(selKy - 1f) < 0.005f }
        if (g < 0 || unchanged) { after(); return }
        when (g) {
            8 -> { val r = Math.toRadians(selAng.toDouble()); m.spin(sel.sheetId, sel.ids, gripAx, gripAy, kotlin.math.cos(r).toFloat(), kotlin.math.sin(r).toFloat()) { after() } }
            in 0..3 -> m.transform(sel.sheetId, sel.ids, 0f, 0f, selKx, gripAx, gripAy) { after() }
            else -> m.stretch(sel.sheetId, sel.ids, gripAx, gripAy, selKx, selKy) { after() }
        }
    }

    /** The selection's box in world coordinates (all its pages), including a running move/scale. */
    private fun selectionRectWorld(sel: Selection): RectF {
        val b = selUnion(sel)
        val l = b.left + selDx
        val t = b.top + selDy
        return RectF(l, t, l + b.width() * selScale, t + b.height() * selScale).apply { inset(-selPad(), -selPad()) }
    }

    /** Room around a selection's box (page points): at least 12 dp on screen, so the grips sit outside even a small one. */
    private fun selPad() = max(6f, 12f * density / scale)

    /**
     * A selection that is one turned picture, graph or text box: that thing's own box as it lies
     * (page points of its sheet), which the frame, its corners and its knob follow. Null otherwise.
     */
    private fun selFrame(sel: Selection): TurnedFrame? {
        if (sel.multi || sel.ids.size != 1) return null
        val st = model?.sheets?.get(sel.sheetId) ?: return null
        val id = sel.ids.first()
        st.images.firstOrNull { it.id == id }?.let { im ->
            if (im.angle == 0f) return null
            return TurnedFrame.of(uniffi.n0te_ffi.turnedCorners(im.x, im.y, im.w, im.h, im.angle, true), im.angle)
        }
        st.texts.firstOrNull { it.id == id }?.let { t ->
            if (t.angle == 0f) return null
            val r = TextBoxes.upright(t)
            return TurnedFrame.of(uniffi.n0te_ffi.turnedCorners(r.left, r.top, r.width(), r.height(), t.angle, false), t.angle)
        }
        return null
    }

    /**
     * A view over this one that draws the pen's hover cursor ([drawCursorLayer]): a hovering pen
     * moves it at the display's rate, and redrawing only that layer spares this view's whole
     * frame each time (all its pages, their ink, PDF tiles and marks). Null: drawn here.
     */
    var cursorLayer: View? = null

    /** The hover cursor changed (moved, appeared, went). */
    private fun cursorChanged() {
        val l = cursorLayer
        if (l != null) l.invalidate() else invalidate()
    }

    /** A pen or finger is at work on the pages (writing, erasing, moving, panning). */
    val busy: Boolean get() = action != Action.NONE || penId != -1 || gesture != Gesture.NONE

    /** Draws the hover cursor on [cursorLayer] (screen coordinates, as this view's). */
    fun drawCursorLayer(c: Canvas) {
        // Stretched (Strecken): the layer beside this view isn't; the cursor goes where the pen is.
        if (stretched) c.concat(matrix)
        drawCursor(c)
    }

    private fun drawCursor(c: Canvas) {
        if (hoverX.isNaN() || action != Action.NONE || !Settings.hoverCursor) return
        val tool = hoverLend ?: tool
        if (hoverErase || tool == Tool.ERASER) {
            cursorPaint.color = 0xAA787880.toInt()
            c.drawCircle(hoverX, hoverY, max(3f, eraserBaseRadius() * scale), cursorPaint)
        } else if (tool == Tool.LASER) {
            // Hovering: the dot as it will look, a little fainter.
            val own = Laser.own
            laserFill.color = own.colour
            laserFill.alpha = 40; c.drawCircle(hoverX, hoverY, LASER_DOT * density * own.size * 1.8f, laserFill)
            laserFill.alpha = 200; c.drawCircle(hoverX, hoverY, LASER_DOT * density * own.size, laserFill)
        } else if (tool == Tool.PEN || tool == Tool.MARKER) {
            cursorPaint.color = freeInk ?: Tools.inks[colorIdx]
            val k = if (loupeOpen && loupeStrip().contains(hoverX, hoverY)) loupeScale() else scale
            c.drawCircle(hoverX, hoverY, max(2f, brushFor(tool).width * k / 2f), cursorPaint)
        }
    }

    override fun computeScroll() {
        if (scroller.computeScrollOffset()) {
            tx += scroller.currX - lastFlingX
            ty += scroller.currY - lastFlingY
            lastFlingX = scroller.currX
            lastFlingY = scroller.currY
            transformed()
            postInvalidateOnAnimation()
        }
    }

    // ========================================================================================
    // Input
    // ========================================================================================

    private fun isStylus(tool: Int) = tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER
    private fun isPalm(ev: MotionEvent, idx: Int) = ev.getTouchMajor(idx) > palmPx
    private fun penNear(now: Long) = penId != -1 || hovering || now - hoverExitAt < HOVER_GRACE_MS || now - penUpAt < HOVER_GRACE_MS

    override fun onHoverEvent(ev: MotionEvent): Boolean {
        if (!isStylus(ev.getToolType(0))) return super.onHoverEvent(ev)
        when (ev.actionMasked) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> {
                if (!hovering) { hovering = true; rejectAllFingers() }
                hoverX = ev.x; hoverY = ev.y
                heldButton = PenButtons.input(MotionEvent.TOOL_TYPE_STYLUS, ev.buttonState)
                hoverShows(PenButtons.action(penInput(ev, 0)))
                cursorChanged()
            }
            MotionEvent.ACTION_HOVER_EXIT -> {
                if (hovering) hoverExitAt = SystemClock.uptimeMillis()
                hovering = false
                hoverX = Float.NaN
                cursorChanged()
                // Out of reach (not touching down: that leaves hovering too): the laser lets go.
                if (Laser.own.trail == "hover") { removeCallbacks(hoverRelease); postDelayed(hoverRelease, 300) }
            }
        }
        return true
    }

    /** Pen button press/release while hovering arrives here on some devices. */
    override fun onGenericMotionEvent(ev: MotionEvent): Boolean {
        if (isStylus(ev.getToolType(0)) && (ev.actionMasked == MotionEvent.ACTION_BUTTON_PRESS || ev.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE)) {
            heldButton = PenButtons.input(MotionEvent.TOOL_TYPE_STYLUS, ev.buttonState)
            hoverShows(PenButtons.action(penInput(ev, 0)))
            cursorChanged()
            return true
        }
        return super.onGenericMotionEvent(ev)
    }

    /**
     * Which of the pen's inputs pointer [idx] of [ev] uses: its eraser end, a button (pens report
     * them differently, see [PenButtons]; one this event doesn't report may have been reported
     * while hovering), or the tip.
     */
    private fun penInput(ev: MotionEvent, idx: Int): PenButtons.Input {
        val i = PenButtons.input(ev.getToolType(idx), ev.buttonState)
        return if (i != PenButtons.Input.TIP) i else heldButton
    }

    /** The hover cursor for a pen input's [action]: the eraser's circle, or the cursor of the tool it lends. */
    private fun hoverShows(action: String) {
        hoverErase = action == "erase"
        hoverLend = lendFor(action)
    }

    @SuppressLint("ClickableViewAccessibility")
    // --- a graph being edited: touches in its box go to its tools -----------------------------

    /** The graph being edited (its sheet, box, and what to do with touches in it). */
    interface GraphTouch {
        fun sheet(): String
        fun box(): RectF
        fun down(x: Float, y: Float, tol: Float)
        fun move(x: Float, y: Float)
        fun up(x: Float, y: Float, tap: Boolean)
        fun pinch(k: Float, cx: Float, cy: Float)
        /** All fingers let go (a moved view may snap to the squares). */
        fun end() {}
    }
    var graph: GraphTouch? = null
    private var graphCapture = false
    private var graphPinch = 0f
    private var graphDownX = 0f
    private var graphDownY = 0f
    private var graphDownAt = 0L
    private var graphMoved = false

    /** Touches for the graph being edited (true: taken). Outside its box the page acts as usual. */
    private fun graphTouch(ev: MotionEvent): Boolean {
        val g = graph ?: return false
        val p = model?.placed?.firstOrNull { it.sheetId == g.sheet() } ?: board?.takeIf { it.sheetId == g.sheet() } ?: return false
        fun page(i: Int) = (toWorldX(ev.getX(i)) - p.rect.left) to (toWorldY(ev.getY(i)) - p.rect.top)
        val tol = 14f * density / scale
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val (x, y) = page(0)
                val b = RectF(g.box()).apply { inset(-tol, -tol) }
                if (!b.contains(x, y)) return false
                graphCapture = true; graphPinch = 0f; graphMoved = false
                graphDownX = ev.getX(0); graphDownY = ev.getY(0); graphDownAt = ev.eventTime
                g.down(x, y, tol)
                return true
            }
            MotionEvent.ACTION_POINTER_DOWN -> if (graphCapture && ev.pointerCount == 2) {
                graphPinch = hypot(ev.getX(0) - ev.getX(1), ev.getY(0) - ev.getY(1))
                graphMoved = true
                val (x, y) = page(0)
                g.up(x, y, false)
            }
            MotionEvent.ACTION_MOVE -> if (graphCapture) {
                if (ev.pointerCount >= 2 && graphPinch > 0f) {
                    val d = hypot(ev.getX(0) - ev.getX(1), ev.getY(0) - ev.getY(1))
                    val cx = (toWorldX((ev.getX(0) + ev.getX(1)) / 2f) - p.rect.left); val cy = (toWorldY((ev.getY(0) + ev.getY(1)) / 2f) - p.rect.top)
                    if (d > 1f) g.pinch(d / graphPinch, cx, cy)
                    graphPinch = d
                } else if (graphPinch == 0f) {
                    if (hypot(ev.getX(0) - graphDownX, ev.getY(0) - graphDownY) > touchSlop) graphMoved = true
                    val (x, y) = page(0)
                    g.move(x, y)
                }
                return true
            }
            MotionEvent.ACTION_POINTER_UP -> if (graphCapture) return true
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (graphCapture) {
                graphCapture = false
                val (x, y) = page(0)
                if (graphPinch == 0f) g.up(x, y, !graphMoved && ev.eventTime - graphDownAt < 500 && ev.actionMasked == MotionEvent.ACTION_UP)
                g.end()
                graphPinch = 0f
                return true
            }
        }
        return graphCapture
    }

    /** A point or slider of an interactive graph being dragged on the page: its sheet, the plot as it is now, the object. */
    private var liveDrag: Triple<String, uniffi.n0te_ffi.FfiPlot, String>? = null

    /**
     * An axis of an interactive graph being stretched on the page: its sheet, the plot when the
     * drag began, which axis (1 x, 2 y), where it was grabbed (page points), the page's squares
     * (0: none), the plot as it is now.
     */
    /**
     * An axis held on a page graph: [axis] 1 x, 2 y, [CROSS] where they cross (the picture moves
     * with the pen). [grip]: 0 not decided yet, 1 stretching (along the axis), 2 moving (across).
     */
    private class AxisDrag(val sheet: String, val start: uniffi.n0te_ffi.FfiPlot, val axis: Int, val downX: Float, val downY: Float, val squares: Float, val pointer: Int, val slop: Float) {
        var now = start
        var grip = 0
    }
    private var axisDrag: AxisDrag? = null

    /**
     * Interactive graphs (switched on per graph): a touch on one of their points or sliders drags
     * it right on the page; on an axis (the pen, or a finger where fingers write) it stretches
     * only that axis, as in the editor. Letting go stores it (one step to undo). Elsewhere
     * nothing changes.
     */
    private fun interactiveTouch(ev: MotionEvent): Boolean {
        if (graph != null || readOnly) return false
        val m = model ?: return false
        if (axisDrag != null) return axisTouch(ev, m)
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val wx = toWorldX(ev.getX(0)); val wy = toWorldY(ev.getY(0))
                val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return false
                val x = wx - p.rect.left; val y = wy - p.rect.top
                val st = m.sheets[p.sheetId] ?: return false
                val tol = 14f * density / scale
                val stylus = isStylus(ev.getToolType(0))
                val erasing = stylus && PenButtons.action(penInput(ev, 0)) == "erase"
                val axes = eyedropper == null && plotBox == null &&
                    PageAxis.allowed(stylus, erasing, tool, penOnly, navigateOnly, palm = !stylus && isPalm(ev, 0), penNear = !stylus && penNear(ev.eventTime))
                val axisTol = PageAxis.tolerance(stylus, density, scale)
                for (im in st.images.reversed()) {
                    val plot = im.plot ?: continue
                    if (!plot.interactive || im.angle != 0f || !RectF(im.x, im.y, im.x + im.w, im.y + im.h).apply { inset(-tol, -tol) }.contains(x, y)) continue
                    val id = uniffi.n0te_ffi.plotHit(plot, x, y, tol)
                    val info = id?.let { h -> uniffi.n0te_ffi.plotInfo(plot).firstOrNull { it.id == h } }
                    if (id != null && info != null && (info.draggable || info.sliderValue != null)) {
                        liveDrag = Triple(p.sheetId, plot, id)
                        return true
                    }
                    // Not on a point or slider: an axis grabbed stretches alone (pulled along
                    // itself) or moves (pulled across); where the axes cross the picture moves.
                    var axis = if (axes && info == null) uniffi.n0te_ffi.plotAxisAt(plot, x, y, axisTol).toInt() else 0
                    if (axis == 0 && axes && info == null && uniffi.n0te_ffi.plotCrossAt(plot, x, y, axisTol)) axis = CROSS
                    if (axis != 0) {
                        axisDrag = AxisDrag(p.sheetId, plot, axis, x, y, if (p.isBoard) 0f else PageAxis.squares(p.spec), ev.getPointerId(0), PageAxis.slop(density, scale))
                        if (stylus) { requestUnbufferedDispatch(ev); parent?.requestDisallowInterceptTouchEvent(true) }
                        return true
                    }
                }
                return false
            }
            MotionEvent.ACTION_MOVE -> {
                val (sheet, plot, id) = liveDrag ?: return false
                val p = board ?: m.placed.firstOrNull { it.sheetId == sheet } ?: return true
                val x = toWorldX(ev.getX(0)) - p.rect.left; val y = toWorldY(ev.getY(0)) - p.rect.top
                val slider = plot.objs.firstOrNull { it.id == id }?.style?.slider
                val next = if (slider != null) {
                    val track = uniffi.n0te_ffi.plotSliderTrack(plot, id)
                    if (track.size == 3) uniffi.n0te_ffi.plotSetSlider(plot, id, slider.min + (slider.max - slider.min) * ((x - track[0]) / (track[1] - track[0])).coerceIn(0f, 1f)) else null
                } else {
                    val q = uniffi.n0te_ffi.plotToPlot(plot, x, y)
                    uniffi.n0te_ffi.plotDrag(plot, id, q[0], q[1])
                }
                if (next != null) { liveDrag = Triple(sheet, next, id); plotDraft = next }
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val (sheet, plot, _) = liveDrag ?: return false
                liveDrag = null
                // Stored in its box as it is now (one step to undo), then drawn from the page again.
                val stored = m.sheets[sheet]?.images?.firstOrNull { it.id == plot.id }?.plot
                if (ev.actionMasked == MotionEvent.ACTION_UP && stored != null) {
                    val d = plot.copy(x = stored.x, y = stored.y, w = stored.w, h = stored.h)
                    if (d != stored) m.setPlot(sheet, d)
                }
                plotDraft = null
                return true
            }
        }
        return liveDrag != null
    }

    /** The touch that grabbed an axis: stretches it while it moves, stores it (snapped to the squares) when it lifts. */
    private fun axisTouch(ev: MotionEvent, m: NotebookModel): Boolean {
        val d = axisDrag ?: return false
        val i = ev.findPointerIndex(d.pointer)
        fun pagePoint(): Pair<Float, Float>? {
            val p = board?.takeIf { it.sheetId == d.sheet } ?: m.placed.firstOrNull { it.sheetId == d.sheet } ?: return null
            if (i < 0) return null
            return (toWorldX(ev.getX(i)) - p.rect.left) to (toWorldY(ev.getY(i)) - p.rect.top)
        }
        // Another finger coming or going changes nothing; the one that grabbed lifting ends it.
        val action = if (ev.actionMasked == MotionEvent.ACTION_POINTER_UP && ev.actionIndex == i) MotionEvent.ACTION_UP else ev.actionMasked
        /**
         * To where the pen is, always from the plot as it was when grabbed: stretched (the number
         * grabbed stays under the pen) or moved (the axis, or the crossing, stays under it).
         */
        fun follow() {
            val (x, y) = pagePoint() ?: return
            if (d.axis != CROSS && d.grip == 0) d.grip = uniffi.n0te_ffi.plotAxisGrip(d.axis.toUByte(), x - d.downX, y - d.downY, d.slop).toInt()
            val s = when {
                d.axis == CROSS -> uniffi.n0te_ffi.plotPanned(d.start, x - d.downX, y - d.downY)
                d.grip == 2 -> uniffi.n0te_ffi.plotAxisMoved(d.start, d.axis.toUByte(), d.downX, d.downY, x, y)
                d.grip == 1 && d.axis == 1 -> uniffi.n0te_ffi.plotAxisDragged(d.start, 1.toUByte(), d.downX, x)
                d.grip == 1 -> uniffi.n0te_ffi.plotAxisDragged(d.start, 2.toUByte(), d.downY, y)
                else -> d.start
            }
            d.now = s.copy(x = d.start.x, y = d.start.y, w = d.start.w, h = d.start.h)
        }
        when (action) {
            MotionEvent.ACTION_MOVE -> {
                follow()
                plotDraft = d.now
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                axisDrag = null
                // Where it was let go (the last move can lie a little before it).
                if (action == MotionEvent.ACTION_UP) follow()
                val stored = m.sheets[d.sheet]?.images?.firstOrNull { it.id == d.start.id }?.plot
                if (action == MotionEvent.ACTION_UP && stored != null && d.now != d.start) {
                    // In its box as stored now; one step to undo.
                    val put = PageAxis.settled(d.now.copy(x = stored.x, y = stored.y, w = stored.w, h = stored.h), d.squares)
                    if (put != stored) {
                        // Shown as put down until the page has it.
                        plotDraft = put
                        m.setPlot(d.sheet, put) { if (plotDraft === put) plotDraft = null }
                        return true
                    }
                }
                plotDraft = null
            }
        }
        return true
    }

    override fun onTouchEvent(ev: MotionEvent): Boolean {
        if (holdFinger != -1) reportHoldDrag(ev)
        if (graphTouch(ev)) return true
        if (interactiveTouch(ev)) return true
        if (webTouch(ev)) return true
        if (ev.actionMasked == MotionEvent.ACTION_BUTTON_PRESS || ev.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE) {
            if (isStylus(ev.getToolType(0))) heldButton = PenButtons.input(MotionEvent.TOOL_TYPE_STYLUS, ev.buttonState)
            return true
        }
        if (ev.actionMasked == MotionEvent.ACTION_DOWN && (fingers.isNotEmpty() || penId != -1)) cancelAll()
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> pointerDown(ev, ev.actionIndex)
            MotionEvent.ACTION_MOVE -> move(ev)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP ->
                pointerUp(ev, ev.actionIndex, canceled = (ev.flags and MotionEvent.FLAG_CANCELED) != 0)
            MotionEvent.ACTION_CANCEL -> cancelAll()
        }
        return true
    }

    private fun pointerDown(ev: MotionEvent, idx: Int) {
        val id = ev.getPointerId(idx)
        val now = ev.eventTime
        scroller.forceFinished(true)
        anim?.cancel()
        if (isStylus(ev.getToolType(idx)) && !navigateOnly && !readOnly) {
            rejectAllFingers()
            if (penId != -1) return
            // pkg2 V: the pen on a timestamp chip, a still's badge or a video's play button taps it.
            pageAtScreen(ev.getX(idx), ev.getY(idx))?.let { (p, lx, ly) ->
                if (videoHooks?.hits(p, lx, ly, scale) == true) { penId = id; videoHooks?.tap(p, lx, ly, scale); return }
            }
            // The pen on the frame's corner resizes it (and doesn't write).
            if (loupeOpen && grabLoupe(id, ev.getX(idx), ev.getY(idx), pen = true)) { penId = id; return }
            penId = id
            hovering = false
            requestUnbufferedDispatch(ev)
            parent?.requestDisallowInterceptTouchEvent(true)
            // What the button held (or the eraser end) does: erase, or lend the marker, the lasso
            // or the laser for this stroke only, or nothing (the pen writes as with its tip).
            val act = PenButtons.action(penInput(ev, idx))
            val erasing = tool == Tool.ERASER || act == "erase"
            if (!erasing) lendFor(act)?.takeIf { it != tool }?.let { lend -> lentFrom = tool; tool = lend }
            beginAction(id, stylus = true, ev.getX(idx), ev.getY(idx), ev.getPressure(idx), now, erasing)
            removeCallbacks(penHold)
            if (Settings.holdPen && action == Action.INK && lentFrom == null) {
                penHoldId = id; penHoldX = ev.getX(idx); penHoldY = ev.getY(idx)
                postDelayed(penHold, HOLD_MS + 300)
            }
            return
        }
        if (loupeOpen && !penNear(now) && !isPalm(ev, idx) && (padGrip().contains(ev.getX(idx), ev.getY(idx)) || padSizer().contains(ev.getX(idx), ev.getY(idx))) &&
            grabLoupe(id, ev.getX(idx), ev.getY(idx), pen = false)) return
        if (loupeOpen && loupeGrabId == -1 && !penNear(now) && !isPalm(ev, idx)) {
            val s = loupeStrip()
            val bar = when { barTouchH(s).contains(ev.getX(idx), ev.getY(idx)) -> Grab.BAR_H; barTouchV(s).contains(ev.getX(idx), ev.getY(idx)) -> Grab.BAR_V; else -> null }
            if (bar != null) {
                removeCallbacks(loupeAdvance)
                loupeGrabId = id; loupeGrab = bar; loupeGrabX = ev.getX(idx); loupeGrabY = ev.getY(idx); loupeGrabDy = 0f
                scrubTo(ev.getX(idx), ev.getY(idx))
                return
            }
        }
        if (loupeOpen && loupeStrip().contains(ev.getX(idx), ev.getY(idx))) {
            // A finger in the magnifier slides its frame, two pinch it (a resting palm while writing doesn't).
            if (!penNear(now) && !isPalm(ev, idx)) {
                if (loupeGrabId == -1) {
                    loupeGrabId = id; loupeGrab = Grab.PAD; loupeGrabX = ev.getX(idx); loupeGrabY = ev.getY(idx); loupeGrabDy = 0f
                    loupeGrabAt = now; loupeGrabDownX = ev.getX(idx); loupeGrabMoved = 0f
                }
                else if (loupeGrab == Grab.PAD && loupePinchId == -1) {
                    loupePinchId = id
                    val i = ev.findPointerIndex(loupeGrabId)
                    loupePinchDist = if (i >= 0) hypot(ev.getX(idx) - ev.getX(i), ev.getY(idx) - ev.getY(i)).coerceAtLeast(1f) else 1f
                }
            }
            return
        }
        // A finger on the frame moves it, on its corner resizes it.
        if (loupeOpen && !penNear(now) && !isPalm(ev, idx) && grabLoupe(id, ev.getX(idx), ev.getY(idx), pen = false)) return
        val f = Finger(id, ev.getX(idx), ev.getY(idx), ev.getX(idx), ev.getY(idx), rejected = !navigateOnly && !readOnly && (penNear(now) || isPalm(ev, idx)), downAt = now)
        fingers[id] = f
        if (velocity == null) velocity = VelocityTracker.obtain()
        velocity?.addMovement(ev)
        if (!f.rejected) activeFingersChanged(now)
    }

    private fun activeFingers() = fingers.values.filter { !it.rejected }

    private fun activeFingersChanged(now: Long) {
        val active = activeFingers()
        when {
            active.isEmpty() -> gesture = Gesture.NONE
            active.size == 1 && rulerOn && action == Action.NONE && (rulerContains(toWorldX(active[0].x), toWorldY(active[0].y)) || onRulerGrip(active[0].x, active[0].y)) -> {
                val f = active[0]
                gesture = Gesture.RULER
                rulerA = f.id; rulerB = -1
                lastRulerX = f.x; lastRulerY = f.y
                rulerGrip = if (onRulerGrip(f.x, f.y)) floatArrayOf(rulerScale, toWorldX(f.x), toWorldY(f.y)) else null
                rulerTap = rulerGrip == null && !isCompass
            }
            active.size == 2 && gesture == Gesture.RULER && active.any { it.id == rulerA } -> {
                val a = active.first { it.id == rulerA }
                val b = active.first { it.id != rulerA }
                rulerB = b.id
                lastRulerAngle = kotlin.math.atan2(b.y - a.y, b.x - a.x)
                lastRulerX = (a.x + b.x) / 2; lastRulerY = (a.y + b.y) / 2
                rulerPinch = floatArrayOf(hypot(b.x - a.x, b.y - a.y).coerceAtLeast(1f), rulerScale)
                rulerGrip = null
                rulerTap = false
            }
            active.size == 1 -> {
                val f = active[0]
                val onSelection = selection != null && hitSelection(f.x, f.y) != Action.NONE
                val onHandle = handleAt(f.x, f.y) != null
                // Presenting: a finger at the slide's edges turns it (a tap) or moves it, never writes.
                if (!navigateOnly && !readOnly && (!penOnly || onSelection || onHandle) && !afterPinch && action == Action.NONE && gesture == Gesture.NONE && edgeAt(f.downX) == 0) {
                    beginAction(f.id, stylus = false, f.x, f.y, 0.5f, now, erasing = tool == Tool.ERASER)
                } else if (action == Action.NONE) {
                    gesture = if (afterPinch) Gesture.PAN else Gesture.PAN_PENDING
                    panId = f.id
                    lastPanX = f.x; lastPanY = f.y
                    removeCallbacks(fingerHold)
                    if (gesture == Gesture.PAN_PENDING && !navigateOnly) { holdId = f.id; postDelayed(fingerHold, HOLD_MS) }
                }
            }
            else -> {
                // Two fingers zoom/move. A finger stroke that just began was the first finger.
                if (action != Action.NONE && !actionStylus) {
                    if (action == Action.INK && (SystemClock.uptimeMillis() - strokeStart < 300 || count < 6)) cancelInk() else endAction(now, commit = true)
                }
                val a = active[0]; val b = active[1]
                pinchA = a.id; pinchB = b.id
                lastPinchDist = hypot(a.x - b.x, a.y - b.y).coerceAtLeast(1f)
                lastPinchCx = (a.x + b.x) / 2; lastPinchCy = (a.y + b.y) / 2
                gesture = Gesture.PINCH
                afterPinch = true
                breakFollow()
            }
        }
    }

    /** Pen or drawing finger went down at screen (x, y). */
    private fun beginAction(id: Int, stylus: Boolean, x: Float, y: Float, pressure: Float, now: Long, erasing: Boolean) {
        val m = model ?: return
        actionId = id
        actionStylus = stylus
        actionDownX = x; actionDownY = y
        actionDownAt = SystemClock.uptimeMillis()
        // The pen in the magnifier's strip writes into its frame.
        mapLoupe = loupeOpen && stylus && eyedropper == null && loupeStrip().contains(x, y)
        if (mapLoupe) { beginLoupeAction(x, y, pressure, now, erasing); return }
        val wx = toWorldX(x); val wy = toWorldY(y)
        eyedropper?.let { pick ->
            eyedropper = null
            action = Action.TAP; target = null
            pickColorAt(x.toInt(), y.toInt())?.let(pick)
            return
        }
        // The paint bucket: a tap fills the closed area there (bounded by the page's ink).
        if (tool == Tool.FILL && !erasing && !readOnly) {
            action = Action.TAP; target = null
            (board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) })?.let { fillAt(m, it, wx - it.rect.left, wy - it.rect.top) }
            return
        }
        // The laser's strokes that stay: the pen's button (or its eraser end) lets go of them.
        if (tool == Tool.LASER && erasing && laserHeld()) {
            action = Action.TAP; target = null
            releaseLaser()
            return
        }
        if (tool == Tool.LASER && !erasing) {
            // Laser pointer: anywhere, doesn't touch the selection or the pages.
            action = Action.LASER; target = null
            laserByPen = stylus
            removeCallbacks(hoverRelease)
            laserSeg++
            if (Laser.own.trail.let { it == "short" || it == "dot" }) { laser.clear(); laserEnded.clear() }
            val t0 = since(SystemClock.uptimeMillis())
            laser += floatArrayOf(wx, wy, t0, laserSeg.toFloat())
            laserOut.clear(); laserOutPage = null
            laserSend(wx, wy, t0)
            invalidate()
            return
        }
        // A coordinate system to put down: the pen draws its box.
        plotBox?.let { pb ->
            val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) }
            action = Action.TAP; target = null
            if (p == null || p.spec.background == FfiBackground.TEXT) { listener?.onMessage(if (p == null) "Das Koordinatensystem auf einer Seite aufziehen" else "Auf Textseiten geht kein Koordinatensystem"); return }
            clearSelection()
            pb.page = p
            pb.x0 = wx - p.rect.left; pb.y0 = wy - p.rect.top; pb.x1 = pb.x0; pb.y1 = pb.y0
            action = Action.PLOT_BOX
            invalidate(); return
        }
        handleAt(x, y)?.let { h ->
            action = Action.HANDLE; handle = h; handleDrag = 0f; target = null
            handleDownAt = SystemClock.uptimeMillis()
            removeCallbacks(handleConfirm)
            // Held long enough (the ring closes): the page is added while the pen is still down.
            val hold = Settings.handleHoldMs.toLong()
            if (hold > 0) postDelayed(handleConfirm, hold)
            invalidate(); return
        }
        // A tap on a group title: fold button or group menu (decided at pen-up, short taps only).
        m.headers.firstOrNull { it.rect.contains(wx, wy) }?.let { action = Action.TAP; target = null; return }
        val sel = selection
        if (sel != null) {
            when (hitSelection(x, y)) {
                Action.MOVE_SEL -> { action = Action.MOVE_SEL; startSelDrag(); return }
                Action.SCALE_SEL -> { action = Action.SCALE_SEL; startSelDrag(); return }
                Action.GRIP_SEL -> { action = Action.GRIP_SEL; startSelDrag(); return }
                Action.END_SEL -> { action = Action.END_SEL; model?.state(sel.sheetId)?.let { it.floating = sel.ids; it.invalidateNode() }; invalidate(); return }
                else -> clearSelection()
            }
        }
        if (tool == Tool.TAPE && !erasing && !readOnly) {
            // Masking tape: a drag lays a band on the page it starts on, a tap opens or covers one.
            val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) }
            target = p
            if (p == null) { action = Action.NONE; return }
            action = Action.TAPE
            tapeX0 = wx - p.rect.left; tapeY0 = wy - p.rect.top; tapeX1 = tapeX0; tapeY1 = tapeY0
            tapeDraft = null
            return
        }
        if (tool == Tool.LASSO && !erasing && Settings.selectMode == "space" && !readOnly) {
            // Space: a line across the page here; dragging down pushes what is below further down.
            val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) }
            target = null
            if (p == null || p.isBoard || p.spec.background == FfiBackground.TEXT) {
                action = Action.NONE
                if (p != null) listener?.onMessage(if (p.isBoard) "Auf dem Board ist überall Platz" else "Auf Textseiten fließt der Text: dort Leerzeilen tippen")
                return
            }
            val y = wy - p.rect.top
            val x = wx - p.rect.left
            val st = m.state(p.sheetId)
            val below = runCatching { st.handle?.below(y) }.getOrNull() ?: uniffi.n0te_ffi.FfiBelow(null, null)
            val right = runCatching { st.handle?.rightOf(x) }.getOrNull() ?: uniffi.n0te_ffi.FfiBelow(null, null)
            // On lined, squared or dotted paper whole steps, so writing stays on the lines (sideways:
            // whole boxes on squared and dotted paper, else millimetres).
            val ruled = p.spec.pdfBlob == null && !p.isBoard && p.spec.background in listOf(FfiBackground.LINES, FfiBackground.GRID, FfiBackground.DOTS, FfiBackground.CORNELL)
            val step = if (ruled) p.spec.spacing.takeIf { it >= 4f } ?: 20f else MM
            val columns = p.spec.pdfBlob == null && p.spec.background in listOf(FfiBackground.GRID, FfiBackground.DOTS)
            val stepX = if (columns) p.spec.spacing.takeIf { it >= 4f } ?: 20f else MM
            space = SpaceDrag(p, y, wy, below, step, x, wx, right, stepX)
            action = Action.SPACE
            invalidate()
            return
        }
        if (tool == Tool.LASSO && !erasing) {
            // The lasso goes anywhere, also between pages and across several (world coordinates).
            action = Action.LASSO
            target = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) }
            lasso.clear(); lasso += wx; lasso += wy
            return
        }
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) }
        target = p
        if (p == null) {
            // Off the pages: a stroke (or the eraser) may start out here; it belongs to the page it reaches.
            if (!readOnly && (erasing || tool == Tool.PEN || tool == Tool.MARKER)) {
                action = Action.PRE_INK
                preErase = erasing
                preInk.clear(); preInk += floatArrayOf(wx, wy, pressure, since(now))
            } else action = Action.NONE
            return
        }
        var lx = wx - p.rect.left; var ly = wy - p.rect.top
        if (tool == Tool.TEXT && !erasing) {
            // Text tool: a tap edits / creates, a drag on a box moves it (decided while moving).
            action = Action.TEXT
            textHit = textAt(p, lx, ly)
            textDownLx = lx; textDownLy = ly; textMoved = false
            return
        }
        // The compass: the pen sets the needle and the radius, then draws round it.
        if (rulerOn && isCompass && (tool == Tool.PEN || tool == Tool.MARKER) && !erasing && (stylus || !penOnly)) {
            compassDown(p, wx, wy, now)
            return
        }
        snapEdge = if (stylus || !penOnly) rulerEdgeAt(wx, wy) else 0
        if (snapEdge != 0 && !erasing && tool != Tool.LASSO) {
            val q = snapToRuler(wx, wy, snapEdge); lx = q[0] - p.rect.left; ly = q[1] - p.rect.top
        }
        when {
            erasing -> { action = Action.ERASE; beginErase(p, lx, ly, now) }
            else -> startInk(lx, ly, pressure, now, stylus)
        }
    }

    /** A stroke that began off the pages, so far (world x, y, raw pressure, time). */
    private val preInk = ArrayList<FloatArray>()
    private var preErase = false

    /**
     * The pen moving after it went down off the pages: once it reaches one, the stroke begins
     * on that page's edge where the pen crossed it, so a line can start outside and run from
     * the very edge. The eraser starts erasing there.
     */
    private fun preInkMove(wx: Float, wy: Float, pressure: Float, t: Long, batch: Boolean) {
        preInk += floatArrayOf(wx, wy, pressure, since(t))
        val q = model?.placed?.firstOrNull { it.rect.contains(wx, wy) } ?: return
        target = q
        if (preErase) { preInk.clear(); action = Action.ERASE; beginErase(q, wx - q.rect.left, wy - q.rect.top, t); return }
        // It begins right on the page's edge, where the pen crossed it (the way out there is no ink).
        val out = preInk[preInk.size - 2]; val cur = preInk.last()
        var lo = 0f; var hi = 1f
        repeat(14) { val mid = (lo + hi) / 2; if (q.rect.contains(out[0] + (cur[0] - out[0]) * mid, out[1] + (cur[1] - out[1]) * mid)) hi = mid else lo = mid }
        val ex = (out[0] + (cur[0] - out[0]) * hi).coerceIn(q.rect.left, q.rect.right)
        val ey = (out[1] + (cur[1] - out[1]) * hi).coerceIn(q.rect.top, q.rect.bottom)
        startInk(ex - q.rect.left, ey - q.rect.top, cur[2], preInk[0][3].toLong() + timeBase, actionStylus)
        appendInk(cur[0] - q.rect.left, cur[1] - q.rect.top, lastPressure, t)
        preInk.clear()
        rest = SnapRest(wx - q.rect.left, wy - q.rect.top, (t - strokeStart).coerceAtLeast(0L).toUInt())
        if (!batch) updateLive()
    }

    /** A stroke begins at (lx, ly) on [target]. */
    private fun startInk(lx: Float, ly: Float, pressure: Float, now: Long, stylus: Boolean) {
        // pkg2 V: the video's time now (the stroke remembers it); the video may pause.
        inkVideoAt = target?.let { t -> videoHooks?.inkStarts(toScreenX(t.rect.left + lx), toScreenY(t.rect.top + ly)) }
        action = Action.INK
        count = 0
        snapped = false
        liveHold = false
        held = null
        removeCallbacks(holdCheck)
        liveSent = 0; liveSeq = 0; liveStrokeId = System.nanoTime()
        liveChunks.clear(); liveChunkedTo = 0; liveTail = false
        splitStroke = false
        strokeStart = now
        lastPressure = normPressure(pressure, stylus)
        rest = SnapRest(lx, ly, 0u)
        liveColor = brush.color.toInt()
        removeCallbacks(flowCheck)
        removeCallbacks(loupeAdvance)
        fountainOn = tool == Tool.PEN && Tools.pen == PenType.FOUNTAIN
        if (fountainOn) { fountainState = Fountain.State(); fountainOpts = Fountain.options() }
        appendInk(lx, ly, lastPressure, now)
        updateLive()
    }

    private fun move(ev: MotionEvent) {
        val now = ev.eventTime
        velocity?.addMovement(ev)
        if (penHoldId != -1) ev.findPointerIndex(penHoldId).takeIf { it >= 0 }?.let { i ->
            if (hypot(ev.getX(i) - penHoldX, ev.getY(i) - penHoldY) >= touchSlop) { removeCallbacks(penHold); penHoldId = -1 }
        }
        // The active action's pointer.
        if (action != Action.NONE && actionId != -1) {
            val idx = ev.findPointerIndex(actionId)
            if (idx >= 0) {
                for (h in 0 until ev.historySize) actionMove(ev.getHistoricalX(idx, h), ev.getHistoricalY(idx, h), ev.getHistoricalPressure(idx, h), ev.getHistoricalEventTime(h), batch = true)
                actionMove(ev.getX(idx), ev.getY(idx), ev.getPressure(idx), now, batch = false)
            }
        }
        if (loupeGrabId != -1) moveLoupeGrab(ev)
        // Fingers: positions and late palm detection.
        var activeChanged = false
        for (i in 0 until ev.pointerCount) {
            val f = fingers[ev.getPointerId(i)] ?: continue
            f.x = ev.getX(i); f.y = ev.getY(i)
            if (!f.rejected && isPalm(ev, i)) {
                f.rejected = true
                activeChanged = true
                if (f.id == actionId && !actionStylus) {
                    if (action == Action.INK) cancelInk() else endAction(now, commit = false)
                }
            }
        }
        if (activeChanged) { gesture = Gesture.NONE; activeFingersChanged(now) }
        when (gesture) {
            Gesture.PAN_PENDING -> {
                val f = fingers[panId]
                if (f == null || f.rejected) gesture = Gesture.NONE
                else if (hypot(f.x - f.downX, f.y - f.downY) > touchSlop) {
                    gesture = Gesture.PAN
                    lastPanX = f.x; lastPanY = f.y
                    breakFollow()
                }
            }
            Gesture.PAN -> {
                val f = fingers[panId]
                if (f == null || f.rejected) gesture = Gesture.NONE
                else {
                    if (lock != Lock.NONE && board == null) {
                        // Locked: sideways only as far as the lock allows, beyond that a rubber-band pull.
                        if (!panTracking) { panTracking = true; panBaseTx = tx; freeDx = 0f }
                        ty += f.y - lastPanY
                        freeDx += f.x - lastPanX
                        val free = panBaseTx + freeDx
                        val base = if (zoomLocked) midX - lockCenterX * scale else pageTx(free, scale)
                        stretch = free - base
                        tx = base + stretch * 0.35f
                    } else {
                        tx += f.x - lastPanX; ty += f.y - lastPanY
                    }
                    lastPanX = f.x; lastPanY = f.y
                    transformed()
                }
            }
            Gesture.PINCH -> {
                val a = fingers[pinchA]; val b = fingers[pinchB]
                if (a == null || b == null || a.rejected || b.rejected) gesture = Gesture.NONE
                else if (zoomLocked && board == null) {
                    // Zoom locked: two fingers only scroll vertically.
                    val cy = (a.y + b.y) / 2
                    ty += cy - lastPinchCy
                    lastPinchCy = cy
                    transformed()
                } else {
                    val dist = hypot(a.x - b.x, a.y - b.y).coerceAtLeast(1f)
                    val cx = (a.x + b.x) / 2; val cy = (a.y + b.y) / 2
                    val newScale = (scale * dist / lastPinchDist).coerceIn(minScale(), maxScale())
                    val k = newScale / scale
                    tx = cx - (lastPinchCx - tx) * k
                    ty = cy - (lastPinchCy - ty) * k
                    scale = newScale
                    if (pageLocked && board == null) tx = pageTx(tx, scale)
                    lastPinchDist = dist; lastPinchCx = cx; lastPinchCy = cy
                    panTracking = false
                    transformed()
                }
            }
            Gesture.RULER -> {
                val a = fingers[rulerA]
                val b = if (rulerB != -1) fingers[rulerB] else null
                if (a == null || a.rejected) gesture = Gesture.NONE
                else if (b != null && !b.rejected) {
                    val ang = kotlin.math.atan2(b.y - a.y, b.x - a.x)
                    val cx = (a.x + b.x) / 2; val cy = (a.y + b.y) / 2
                    rulerAngle += ang - lastRulerAngle
                    // Snap within 2° (ruler 45°, the others 15°).
                    val shown = instrumentTurned(instrumentKind.toUByte(), rulerAngle)
                    rulerCx += (cx - lastRulerX) / scale; rulerCy += (cy - lastRulerY) / scale
                    lastRulerAngle = ang; lastRulerX = cx; lastRulerY = cy
                    if (shown != rulerAngle) { rulerAngle = shown; lastRulerAngle = ang }
                    // Pinched apart or together: larger or smaller about the fingers' middle (after
                    // a little, so turning it doesn't resize it by the way).
                    val r = hypot(b.x - a.x, b.y - a.y) / rulerPinch[0]
                    val k = if (r > 1.06f) r / 1.06f else if (r < 0.94f) r / 0.94f else 1f
                    val s = instrumentScaledAbout(instrumentKind.toUByte(), rulerCx, rulerCy, rulerAngle, rulerScale, rulerPinch[1] * k, toWorldX(cx), toWorldY(cy))
                    if (s[2] != rulerScale) { rulerCx = s[0]; rulerCy = s[1]; rulerScale = s[2]; keepRulerScale() }
                    invalidate()
                } else if (rulerGrip != null) {
                    // On the grip: larger or smaller as the finger goes out or in.
                    val g = rulerGrip!!
                    rulerScale = instrumentGripDragged(instrumentKind.toUByte(), rulerCx, rulerCy, g[0], g[1], g[2], toWorldX(a.x), toWorldY(a.y))
                    keepRulerScale()
                    invalidate()
                } else {
                    rulerCx += (a.x - lastRulerX) / scale; rulerCy += (a.y - lastRulerY) / scale
                    lastRulerX = a.x; lastRulerY = a.y
                    invalidate()
                }
            }
            Gesture.NONE -> {}
        }
    }

    private fun actionMove(x: Float, y: Float, pressure: Float, t: Long, batch: Boolean) {
        val wx = aWorldX(x); val wy = aWorldY(y)
        when (action) {
            Action.PRE_INK -> preInkMove(wx, wy, pressure, t, batch)
            Action.INK -> {
                if (snapped) {
                    // A held line's end or a held shape's corner follows the pen; an arrow stays.
                    held?.let { h -> target?.let { p -> moveHeld(h, wx - p.rect.left, wy - p.rect.top, t, batch) } }
                    return
                }
                var p = target ?: return
                // Crossing onto another page: the stroke ends here and continues there.
                if (board == null && !mapLoupe && snapEdge == 0 && count >= 2 && !p.rect.contains(wx, wy)) {
                    model?.placed?.firstOrNull { it.rect.contains(wx, wy) && it.sheetId != p.sheetId }?.let { q -> splitInk(p, q, t); p = q }
                }
                var lx = wx - p.rect.left; var ly = wy - p.rect.top
                if (snapEdge != 0) { val q = snapToRuler(wx, wy, snapEdge); lx = q[0] - p.rect.left; ly = q[1] - p.rect.top }
                val pr = lastPressure * 0.6f + normPressure(pressure, actionStylus) * 0.4f
                lastPressure = pr
                // Held still from here: the stroke snaps to a shape (while drawing).
                if (rest?.moved(lx, ly, (t - strokeStart).coerceAtLeast(0L).toUInt(), stillPts()) == true && Settings.shapes) holdLater()
                val bx = samples[(count - 1) * 4]; val by = samples[(count - 1) * 4 + 1]
                if (hypot(lx - bx, ly - by) >= 0.4f / aScale) appendInk(lx, ly, pr, t)
                // Only when a sample came (a resting pen sends events too, hundreds a second).
                if (!batch && liveStale) updateLive()
            }
            Action.ERASE -> target?.let { eraseMove(it, wx - it.rect.left, wy - it.rect.top, t) }
            Action.TEXT -> {
                val p = target ?: return
                val hit = textHit?.takeIf { it.id != BODY_ID } ?: return
                val lx = wx - p.rect.left; val ly = wy - p.rect.top
                if (!textMoved && hypot((lx - textDownLx) * scale, (ly - textDownLy) * scale) < touchSlop) return
                textMoved = true
                val st = model?.sheets?.get(p.sheetId) ?: return
                // The texts' recording follows st.texts itself; no version bump per move (that
                // re-planned the page's ink and redrew its outline picture on every pen sample;
                // placing the box at the end counts as the change).
                st.texts = st.texts.map { if (it.id == hit.id) it.copy(x = hit.x + lx - textDownLx, y = hit.y + ly - textDownLy) else it }
                if (!batch) invalidate()
            }
            Action.COMPASS -> compassMove(wx, wy)
            Action.TAPE -> {
                val p = target ?: return
                tapeX1 = wx - p.rect.left; tapeY1 = wy - p.rect.top
                if (!batch) { tapeDraft = tapeBand(); invalidate() }
            }
            Action.LASER -> {
                val t = since(SystemClock.uptimeMillis())
                laser += floatArrayOf(wx, wy, t, laserSeg.toFloat())
                laserSend(wx, wy, t)
                if (!batch) { invalidate(); sendPresence(false) }
            }
            Action.SPACE -> space?.let { sd ->
                // Which way: from where the pen first goes (a PDF page only gets space downwards).
                if (sd.sideways == null) {
                    val mx = (wx - sd.downX) * scale
                    val my = (wy - sd.downY) * scale
                    if (hypot(mx, my) >= 12f * density) {
                        val across = abs(mx) > abs(my)
                        if (across && sd.page.spec.pdfBlob != null) listener?.onMessage("Auf PDF-Seiten geht Platz nur nach unten")
                        sd.sideways = across && sd.page.spec.pdfBlob == null
                    }
                }
                when (sd.sideways) {
                    true -> {
                        val dx = Math.round((wx - sd.downX) / sd.stepX) * sd.stepX
                        if (dx != sd.asked || sd.planX == null) {
                            sd.asked = dx
                            sd.planX = runCatching { uniffi.n0te_ffi.planSpaceX(sd.page.spec, sd.x, dx, sd.right) }.getOrNull()
                            if (!batch) invalidate()
                        }
                    }
                    false -> {
                        val dy = Math.round((wy - sd.downY) / sd.step) * sd.step
                        if (dy != sd.asked || sd.plan == null) {
                            sd.asked = dy
                            sd.plan = runCatching { uniffi.n0te_ffi.planSpace(sd.page.spec, sd.y, dy, sd.below) }.getOrNull()
                            if (!batch) invalidate()
                        }
                    }
                    null -> {}
                }
            }
            Action.LASSO -> {
                val n = lasso.size
                if (Settings.selectMode != "free" && n >= 2) {
                    // Box and screenshot: a rectangle from where the pen went down.
                    val x0 = lasso[0]; val y0 = lasso[1]
                    lasso.clear(); lasso.addAll(listOf(x0, y0, wx, y0, wx, wy, x0, wy))
                    if (!batch) invalidate()
                } else if (n < 2 || hypot(wx - lasso[n - 2], wy - lasso[n - 1]) > 3f / scale) { lasso += wx; lasso += wy; if (!batch) invalidate() }
            }
            Action.MOVE_SEL -> {
                selDx = (x - actionDownX) / scale
                selDy = (y - actionDownY) / scale
                if (!batch) invalidate()
            }
            Action.PLOT_BOX -> {
                val pb = plotBox ?: return
                val p = pb.page ?: return
                pb.x1 = if (p.isBoard) wx - p.rect.left else (wx - p.rect.left).coerceIn(0f, p.rect.width())
                pb.y1 = if (p.isBoard) wy - p.rect.top else (wy - p.rect.top).coerceIn(0f, p.rect.height())
                if (!batch) invalidate()
            }
            Action.END_SEL -> {
                val sel = selection ?: return
                val p = placedFor(sel.sheetId) ?: return
                val e = selEnds ?: return
                // Along the line only its length changes; pulled clearly sideways it turns,
                // snapping like a held line.
                val ax = if (endWhich == 0) e[2] else e[0]; val ay = if (endWhich == 0) e[3] else e[1]
                val ox = (if (endWhich == 0) e[0] else e[2]) - ax; val oy = (if (endWhich == 0) e[1] else e[3]) - ay
                val d = LineGrip.drag(ox, oy, wx - p.rect.left - ax, wy - p.rect.top - ay, endTurning, END_TURN_DP * density / scale)
                endTurning = d.turning
                if (d.snapDeg != endSnapDeg) {
                    if (d.snapDeg != null) performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK)
                    endSnapDeg = d.snapDeg
                }
                endX = ax + d.x; endY = ay + d.y
                if (!batch) invalidate()
            }
            Action.GRIP_SEL -> {
                val sel = selection ?: return
                val p = placedFor(sel.sheetId) ?: return
                moveGrip(sel, toWorldX(x) - p.rect.left, toWorldY(y) - p.rect.top)
                if (!batch) invalidate()
            }
            Action.SCALE_SEL -> {
                val sel = selection ?: return
                // The box around every page's part (it scales about that box; the first part
                // alone made the handle run ahead of the pen).
                val w = selUnion(sel).width().coerceAtLeast(4f)
                selScale = ((w + (x - actionDownX) / scale) / w).coerceIn(0.2f, 6f)
                if (!batch) invalidate()
            }
            Action.HANDLE -> {
                val h = handle ?: return
                val dx = x - actionDownX; val dy = y - actionDownY
                handleDrag = when (h.dir) { -1 -> -dx; 1 -> dx; else -> dy }
                // Holding: moving off the "+" (a stroke that merely started on it) cancels.
                if (Settings.handleHoldMs > 0 && hypot(dx, dy) > 28f * density) { removeCallbacks(handleConfirm); handle = null; invalidate(); return }
                if (!batch) invalidate()
            }
            Action.TAP, Action.NONE -> {}
        }
    }

    private fun pointerUp(ev: MotionEvent, idx: Int, canceled: Boolean) {
        val id = ev.getPointerId(idx)
        val now = ev.eventTime
        if (id == actionId) {
            if (action == Action.INK && !canceled) {
                actionMove(ev.getX(idx), ev.getY(idx), ev.getPressure(idx), now, batch = false)
            }
            if (action == Action.TAP && now - actionDownAt < 450 && hypot(ev.getX(idx) - actionDownX, ev.getY(idx) - actionDownY) < touchSlop * 2) {
                val wx = toWorldX(ev.getX(idx)); val wy = toWorldY(ev.getY(idx))
                model?.headers?.firstOrNull { it.rect.contains(wx, wy) }?.let { headerTap(it, wx, ev.getX(idx), ev.getY(idx)) }
            }
            endAction(now, commit = !canceled || actionStylus)
        }
        if (id == penId) {
            if (penHoldId == id) { removeCallbacks(penHold); penHoldId = -1 }
            penId = -1
            videoHooks?.penUp()
            penUpAt = SystemClock.uptimeMillis()
            giveBackTool()
            if (id == loupeGrabId) endLoupeGrab()
            return
        }
        if (id == loupePinchId) { loupePinchId = -1; return }
        // Cancelled (a palm Android took back): no tap in the strip.
        if (id == loupeGrabId) { if (canceled) { loupeGrabId = -1; loupeGrab = Grab.NONE } else endLoupeGrab(); return }
        val f = fingers.remove(id) ?: return
        // Nor a tap on the page (it cleared the selection, folded a group, fitted the page).
        if (!canceled && !f.rejected && gesture == Gesture.PAN_PENDING && id == panId && now - f.downAt < 400 &&
            hypot(f.x - f.downX, f.y - f.downY) < touchSlop
        ) {
            // Presenting: a tap at the edges turns the slide, elsewhere it brings faded controls back.
            val edge = edgeAt(f.downX)
            if (edge != 0) onSlideSwipe?.invoke(edge)
            else { if (presenting) onPresentTap?.invoke(); onTap(f.x, f.y) }
        }
        // A finger that only touched the instrument: its angle field.
        if (!canceled && !f.rejected && gesture == Gesture.RULER && id == rulerA && rulerB == -1 && rulerTap && now - f.downAt < 400 &&
            hypot(f.x - f.downX, f.y - f.downY) < touchSlop
        ) { rulerTap = false; listener?.onInstrumentTap(f.x, f.y) }
        if (!f.rejected) {
            if (gesture == Gesture.PAN && id == panId) {
                if (slide != null && board == null && slideSwipe(f.x - f.downX, f.y - f.downY)) Unit
                else if (lock != Lock.NONE && board == null) endStretch(id) else startFling(id)
                panTracking = false
            }
            if (gesture == Gesture.PINCH || id == panId || (gesture == Gesture.RULER && (id == rulerA || id == rulerB))) gesture = Gesture.NONE
            if (activeFingers().isNotEmpty()) {
                activeFingersChanged(now)
                if (gesture == Gesture.PAN_PENDING) gesture = Gesture.PAN
            }
        }
        if (fingers.isEmpty()) {
            afterPinch = false
            gesture = Gesture.NONE
            velocity?.recycle(); velocity = null
            if (snapBack) {
                snapBack = false
                val at = followAt
                if (followLocked && at != null) followTo(at.first, at.second)
            }
        }
    }

    /** A finger tap that did not move (pen-only mode): fold a group, or drop the selection. */
    private fun onTap(x: Float, y: Float) {
        val m = model ?: return
        // A finger tap in the Mitwandern band moves on, like a pen tap there.
        flowPage()?.let { fp ->
            if (flowBand(fp).contains(x, y)) {
                flowSheet = fp.sheetId; flowLiftX = toWorldX(x)
                if (flowTop.isNaN()) { flowTop = toWorldY(y) - 6f; flowBottom = toWorldY(y) + 6f }
                writeFlow()
                return
            }
        }
        eyedropper?.let { pick -> eyedropper = null; pickColorAt(x.toInt(), y.toInt())?.let(pick); return }
        val wx = toWorldX(x); val wy = toWorldY(y)
        val tapePage = if (selection == null) board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } else null
        // Covering masking tape hides what is under it, a link too: a tap there opens the tape.
        if (tapePage != null && tool != Tool.TEXT && toggleTape(tapePage, wx - tapePage.rect.left, wy - tapePage.rect.top, coveringOnly = true)) { lastTapAt = 0L; return }
        // pkg2 V: a timestamp chip, a still's badge, a video's play button: into the video.
        if (tool != Tool.TEXT) (board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) })?.let { p -> if (videoHooks?.tap(p, wx - p.rect.left, wy - p.rect.top, scale) == true) return }
        // A link in a PDF page: to another page of it, or a web address.
        if (tool != Tool.TEXT && linkTap(wx, wy)) return
        val now = SystemClock.uptimeMillis()
        val double = now - lastTapAt < DOUBLE_TAP_MS && hypot(x - lastTapX, y - lastTapY) < 60f * density
        lastTapAt = if (double) 0L else now
        lastTapX = x; lastTapY = y
        // Text tool with fingers that only scroll (pen-only mode): a tap edits or creates text.
        if (tool == Tool.TEXT) {
            val p = m.placed.firstOrNull { it.rect.contains(wx, wy) }
            if (p != null && !p.isBoard) {
                val lx = wx - p.rect.left; val ly = wy - p.rect.top
                listener?.onTextTap(p, textAt(p, lx, ly)?.id, lx, ly)
                return
            }
        }
        // On masking tape (nothing selected to let go of): opens or covers it. Not the start of a
        // double tap then, so tapping a band twice covers it again rather than fitting the page.
        if (tapePage != null && toggleTape(tapePage, wx - tapePage.rect.left, wy - tapePage.rect.top)) { lastTapAt = 0L; return }
        if (double && Settings.doubleTapFit) {
            // Double tap: fit the page to the screen (a board opens full screen).
            if (board != null) { board?.let { b -> animateTo(scale, width / 2f - b.rect.centerX() * scale, height / 2f - b.rect.centerY() * scale) }; return }
            val p = m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return
            if (p.isBoard) enterBoard(p) else fitSheet(p) // with the zoom lock on, the lock follows the new fit
            return
        }
        m.headers.firstOrNull { it.rect.contains(wx, wy) }?.let { headerTap(it, wx, x, y); return }
        if (selection != null) clearSelection()
    }

    /** The links of PDF pages (blob, page), read once each. */
    private val links = HashMap<Pair<String, Int>, List<uniffi.n0te_ffi.FfiPdfLink>>()
    /** Where the view was before following links (back goes there), newest last. */
    private val linkBack = ArrayList<FloatArray>()

    /** A tap at (wx, wy) on a link (in a text box, or of a PDF page) follows it; true if there was one. */
    private fun linkTap(wx: Float, wy: Float): Boolean {
        val m = model ?: return false
        val p = board ?: m.placed.firstOrNull { it.rect.contains(wx, wy) } ?: return false
        // A web address in a text box (or a text page's text): opens like a link in a PDF.
        textAt(p, wx - p.rect.left, wy - p.rect.top)?.let { b -> TextBoxes.local(b, wx - p.rect.left, wy - p.rect.top).let { (lx, ly) -> TextBoxes.linkAt(b, lx, ly) } }?.let { return openUri(it) }
        // pkg2 Q: the line under a picture or a quote from the web opens its page.
        m.sheets[p.sheetId]?.let { st -> SourceLines.at(st, wx - p.rect.left, wy - p.rect.top) }?.let { return openUri(it) }
        val blob = p.spec.pdfBlob ?: return false
        val page = p.spec.pdfPage.toInt()
        // On the PDF page as printed (a turned page turned back, inserted space left out).
        val q = uniffi.n0te_ffi.pdfPoint(p.spec, wx - p.rect.left, wy - p.rect.top)
        if (q.size < 2) return false
        val lx = q[0]
        val ly = q[1]
        val known = links[blob to page]
        if (known == null) {
            // Read once in the background, then act on this tap.
            val svc = N0te.pdf ?: return false
            N0te.background({ svc.pageLinks(blob, page.toUInt()) }) { r -> r.getOrNull()?.let { links[blob to page] = it; followLink(it, blob, lx, ly) } }
            return false
        }
        return followLink(known, blob, lx, ly)
    }

    private fun followLink(list: List<uniffi.n0te_ffi.FfiPdfLink>, blob: String, lx: Float, ly: Float): Boolean {
        val l = list.firstOrNull { lx >= it.x0 && lx <= it.x1 && ly >= it.y0 && ly <= it.y1 } ?: return false
        val target = l.page
        val uri = l.uri
        if (target != null) {
            val p = model?.placed?.firstOrNull { it.spec.pdfBlob == blob && it.spec.pdfPage == target } ?: return false
            // Beside in the split (Einstellungen › Seiten › Links in PDFs öffnen), if the pane does.
            if (listener?.onPageLink(p.sheetId) == true) return true
            linkBack += floatArrayOf(scale, tx, ty)
            if (linkBack.size > 20) linkBack.removeAt(0)
            lookAt(p.sheetId, RectF(0f, 0f, p.rect.width(), p.rect.width() * height / width.coerceAtLeast(1)))
            listener?.onMessage("Zurück-Geste: wieder hierher")
            return true
        }
        if (uri != null) return openUri(uri)
        return false
    }

    /** A web (or mail) address followed from a PDF or a text box: beside in n0te, else its app. */
    /** pkg2 Q: a link card tapped with the text tool opens its link (as a tap on a link does). */
    fun openLink(uri: String) { openUri(uri) }

    private fun openUri(uri: String): Boolean {
        val lower = uri.lowercase()
        // Only web and mail links leave n0te.
        if (!(lower.startsWith("https://") || lower.startsWith("http://") || lower.startsWith("mailto:"))) { listener?.onMessage("Link nicht geöffnet: $uri"); return true }
        // A web page beside, in n0te's split screen (Einstellungen › Seiten & Ansicht), like a page.
        if (listener?.onWebLink(uri) == true) return true
        runCatching { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(uri)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .onFailure { listener?.onMessage("Kein Programm für diesen Link") }
        return true
    }

    /** Back to where the view was before following a link; false when there is none. */
    fun linkBack(): Boolean {
        val c = linkBack.removeLastOrNull() ?: return false
        animateTo(c[0], c[1], c[2])
        return true
    }

    /** End of a locked pan: a long enough sideways pull moves to the side page there. */
    private fun endStretch(id: Int) {
        val pull = stretch * 0.35f
        stretch = 0f
        panTracking = false
        val m = model
        val cur = currentSheet()
        var switched = 0
        if (m != null && cur != null && abs(pull) > width * 0.12f) {
            val row = m.placed.filter { it.mainNode == cur.node }.sortedBy { it.rect.centerX() }
            val i = row.indexOfFirst { abs(it.rect.centerX() - lockCenterX) < 1f }.coerceAtLeast(0)
            val next = row.getOrNull(if (pull > 0) i - 1 else i + 1)
            if (next != null) { lockCenterX = next.rect.centerX(); switched = if (pull > 0) -1 else 1 }
        }
        // Vertical fling stays; horizontally it glides inside a zoomed-in page (bounded by its
        // edges, Settings.lockMomentum) and snaps otherwise.
        val r0 = lockSheet()?.rect
        val margin0 = 12f * density
        val glide = switched == 0 && !zoomLocked && Settings.lockMomentum && r0 != null && r0.width() * scale + 2 * margin0 > width - bar.left - bar.right &&
            tx in (width - bar.right - margin0 - r0.right * scale)..(bar.left + margin0 - r0.left * scale)
        velocity?.let { v ->
            v.computeCurrentVelocity(1000, maxFling)
            val vy = v.getYVelocity(id)
            val vx = if (glide) v.getXVelocity(id) else 0f
            if (abs(vy) > 400f || abs(vx) > 400f) {
                lastFlingX = 0; lastFlingY = 0
                if (glide && r0 != null) {
                    val lo = (width - bar.right - margin0 - r0.right * scale - tx).toInt(); val hi = (bar.left + margin0 - r0.left * scale - tx).toInt()
                    scroller.fling(0, 0, vx.toInt(), vy.toInt(), lo, hi, Int.MIN_VALUE, Int.MAX_VALUE)
                } else scroller.fling(0, 0, 0, vy.toInt(), 0, 0, Int.MIN_VALUE, Int.MAX_VALUE)
            }
        }
        if (glide) { postInvalidateOnAnimation(); return }
        animateTx(if (zoomLocked) midX - lockCenterX * scale else {
            // Page lock: arriving from the right shows the new page's right edge, and vice versa.
            val r = lockSheet()?.rect
            when {
                r == null -> tx
                switched == 1 -> pageTx(Float.MAX_VALUE, scale)
                switched == -1 -> pageTx(-Float.MAX_VALUE, scale)
                else -> pageTx(tx, scale)
            }
        })
    }

    /** Animates only the horizontal position (a running vertical fling continues). */
    private fun animateTx(tx1: Float) {
        anim?.cancel()
        val x0 = tx
        anim = android.animation.ValueAnimator.ofFloat(0f, 1f).setDuration(220).apply {
            interpolator = android.view.animation.DecelerateInterpolator(1.6f)
            addUpdateListener { tx = x0 + (tx1 - x0) * (it.animatedValue as Float); changed() }
            start()
        }
        postInvalidateOnAnimation()
    }

    /** The colour on screen at (x, y) (the view drawn into a bitmap). */
    private fun pickColorAt(x: Int, y: Int): Int? = runCatching {
        val bmp = android.graphics.Bitmap.createBitmap(width, height, android.graphics.Bitmap.Config.ARGB_8888)
        draw(Canvas(bmp))
        val c = bmp.getPixel(x.coerceIn(0, width - 1), y.coerceIn(0, height - 1))
        bmp.recycle()
        c
    }.getOrNull()

    private fun startFling(id: Int) {
        val v = velocity ?: return
        v.computeCurrentVelocity(1000, maxFling)
        val vx = v.getXVelocity(id); val vy = v.getYVelocity(id)
        if (abs(vx) + abs(vy) < 400f) return
        lastFlingX = 0; lastFlingY = 0
        scroller.fling(0, 0, vx.toInt(), vy.toInt(), Int.MIN_VALUE, Int.MAX_VALUE, Int.MIN_VALUE, Int.MAX_VALUE)
        postInvalidateOnAnimation()
    }

    private fun endAction(now: Long, commit: Boolean) {
        val m = model
        val p = target
        when (action) {
            Action.INK -> if (commit && m != null && p != null && count > 0) commitInk(m, p, now) else cancelInk()
            // Not committed (a palm found out late): what it erased comes back.
            Action.ERASE -> if (m != null && p != null) { if (commit) endErase(m, p) else cancelErase(m, p) }
            Action.LASSO -> if (m != null) finishLasso(m)
            Action.SPACE -> finishSpace(m, commit)
            Action.PRE_INK -> preInk.clear()
            Action.MOVE_SEL, Action.SCALE_SEL -> finishSelDrag()
            Action.PLOT_BOX -> finishPlotBox(commit)
            Action.GRIP_SEL -> finishGrip()
            Action.END_SEL -> finishEndDrag()
            Action.HANDLE -> {
                val h = handle
                handle = null
                removeCallbacks(handleConfirm)
                // Instant: a tap or a drag outward creates the page; dragging back cancels. With a
                // hold time, letting go before the ring closed cancels (the page came at the close).
                if (Settings.handleHoldMs <= 0 && h != null && commit && handleDrag > -40f * density) listener?.onAddPage(h.dir, h.mainNode)
            }
            Action.LASER -> {
                laserUpAt = SystemClock.uptimeMillis()
                // A trail that stays keeps the stroke (until let go); else it fades from now.
                if (!Laser.stays(Laser.own.trail)) laserEnded[laserSeg] = laserUpAt
                laserLift()
                if (Laser.own.trail == "hover") { if (laserByPen) postDelayed(hoverRelease, 600) else releaseLaser() }
                postInvalidateOnAnimation()
            }
            Action.COMPASS -> model?.let { compassUp(it, SystemClock.uptimeMillis()) }
            Action.TAPE -> if (m != null && p != null) finishTape(m, p, commit) else tapeDraft = null
            Action.TEXT -> if (m != null && p != null) {
                val hit = textHit
                if (textMoved && hit != null) {
                    m.sheets[p.sheetId]?.texts?.firstOrNull { it.id == hit.id }?.let { b -> m.placeTextBox(p.sheetId, b.id, b.x, b.y, b.w, b.size) }
                } else if (commit) {
                    listener?.onTextTap(p, hit?.id, textDownLx, textDownLy)
                }
                textHit = null
            }
            Action.TAP, Action.NONE -> {}
        }
        if (action != Action.INK) { action = Action.NONE; actionId = -1 }
        if (action == Action.NONE) mapLoupe = false
        invalidate()
    }

    private fun cancelAll() {
        if (action == Action.INK && !actionStylus) cancelInk()
        else if (action != Action.NONE) endAction(SystemClock.uptimeMillis(), commit = actionStylus)
        action = Action.NONE
        actionId = -1
        penId = -1
        giveBackTool()
        fingers.clear()
        gesture = Gesture.NONE
        afterPinch = false
        // A magnifier grab or a locked pan cut off (Android cancels a palm): nothing of it left
        // over, else the next gesture's first pointer (often the pen) slid the magnifier.
        loupeGrabId = -1; loupeGrab = Grab.NONE; loupePinchId = -1
        panTracking = false
        stretch = 0f
        invalidate()
    }

    private fun rejectAllFingers() {
        var any = false
        for (f in fingers.values) if (!f.rejected) { f.rejected = true; any = true }
        if (action != Action.NONE && !actionStylus) {
            // A finger stroke that started just before the pen arrived was the palm.
            if (action == Action.INK && SystemClock.uptimeMillis() - strokeStart < 1500) cancelInk() else endAction(SystemClock.uptimeMillis(), commit = false)
        }
        if (any) gesture = Gesture.NONE
    }

    // --- ink -----------------------------------------------------------------------------------

    // --- writing flow ("Mitwandern") ----------------------------------------------------------
    //
    // Predictable: while writing zoomed in, a band at the right edge shows where it acts. Only
    // lifting the pen inside it moves the view (a pause alone never does):
    // - more page to the right: the page slides left, the writing ends up at a third of the screen;
    // - at the page's right edge: one line down (lined paper: one rule; grid and dots: whole boxes
    //   for the height written) and back to the page's left edge.
    // Blank paper has no lines to keep to: there it only slides.

    /** The line being written (world coordinates): its top and bottom, and where the pen last lifted. */
    private var flowSheet: String? = null
    private var flowTop = Float.NaN
    private var flowBottom = Float.NaN
    private var flowLiftX = 0f
    private val flowCheck = Runnable { writeFlow() }

    /** The page "Mitwandern" acts on right now: the last written one if in view, else the one in the middle. */
    private fun flowPage(): Placed? {
        if (!Settings.writeFlow || board != null || loupeOpen || tool != Tool.PEN || navigateOnly || readOnly) return null
        val m = model ?: return null
        val vis = RectF(toWorldX(0f), toWorldY(0f), toWorldX(width.toFloat()), toWorldY(height.toFloat()))
        val p = m.placed.firstOrNull { it.sheetId == flowSheet && RectF.intersects(it.rect, vis) } ?: currentRowSheetAtCenter() ?: return null
        // Only zoomed in: a page that fits needs no moving.
        return p.takeIf { !it.isBoard && it.rect.width() * scale > width * 1.08f }
    }

    /** The band (screen pixels) at the right edge of the visible page where a pen lift moves on. */
    private fun flowBand(p: Placed): RectF {
        val right = min(width.toFloat(), p.rect.right * scale + tx)
        val w = max(width * 0.13f, 72f * density)
        return RectF(right - w, max(0f, p.rect.top * scale + ty), right, min(height.toFloat(), p.rect.bottom * scale + ty))
    }

    /** How far the next line is: one rule on lined paper, whole boxes on grid and dots, null on blank paper. */
    private fun lineStep(p: Placed): Float? {
        val sp = p.spec.spacing.takeIf { it >= 4f } ?: 20f
        val h = if (flowTop.isNaN()) 0f else max(flowBottom - flowTop, 0f)
        return when (p.spec.background) {
            FfiBackground.LINES, FfiBackground.CORNELL -> sp * max(1f, kotlin.math.floor(h / sp + 0.35f))
            FfiBackground.GRID, FfiBackground.DOTS -> sp * max(1f, kotlin.math.ceil(h * 1.15f / sp))
            else -> null
        }
    }

    /** After a stroke: extend the line (or start a new one); a lift inside the band moves on shortly after. */
    private fun trackFlow(p: Placed, n: Int) {
        removeCallbacks(flowCheck)
        if (n == 0) return
        var t = Float.MAX_VALUE; var b = -Float.MAX_VALUE
        for (i in 0 until n) { val y = samples[i * 4 + 1] + p.rect.top; t = min(t, y); b = max(b, y) }
        val lineH = if (flowTop.isNaN()) 12f else max(flowBottom - flowTop, 12f)
        val sameLine = flowSheet == p.sheetId && !flowTop.isNaN() && t < flowBottom + lineH * 0.6f && b > flowTop - lineH * 0.6f
        if (sameLine) { flowTop = min(flowTop, t); flowBottom = max(flowBottom, b) } else { flowSheet = p.sheetId; flowTop = t; flowBottom = b }
        val lx = samples[(n - 1) * 4] + p.rect.left; val ly = samples[(n - 1) * 4 + 1] + p.rect.top
        flowLiftX = lx
        val page = flowPage()?.takeIf { it.sheetId == p.sheetId } ?: return
        // A short wait: a dot on the i or a crossed t right after starts the next stroke and cancels it.
        if (flowBand(page).contains(lx * scale + tx, ly * scale + ty)) postDelayed(flowCheck, 380)
    }

    private fun writeFlow() {
        if (action != Action.NONE || gesture != Gesture.NONE) return
        val p = flowPage()?.takeIf { it.sheetId == flowSheet } ?: return
        val edge = 12f * density
        if (p.rect.right * scale + tx > width + 2f) {
            // More page to the right: slide it left under the pen.
            val nx = max(tx - (flowLiftX * scale + tx - width * 0.33f), width - edge - p.rect.right * scale)
            if (nx < tx - 2f) animateTo(scale, nx, ty)
        } else {
            val step = lineStep(p) ?: return
            flowTop += step; flowBottom += step
            animateTo(scale, edge - p.rect.left * scale, ty - step * scale)
        }
    }

    private val flowFill = Paint()
    private val flowEdge = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val flowGlyph = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER; typeface = android.graphics.Typeface.DEFAULT_BOLD }

    /** The band, faint, while the pen is near: "→" slides on, "↵" goes to the next line. */
    private fun drawFlowBand(c: Canvas) {
        if (!penNear(SystemClock.uptimeMillis()) && action != Action.INK) return
        val p = flowPage() ?: return
        // Shown during the grace after the pen left: look again once it is over, to hide it.
        if (!hovering && penId == -1 && action != Action.INK) postInvalidateDelayed(HOVER_GRACE_MS + 60)
        val band = flowBand(p)
        if (band.height() <= 0f) return
        val accent = Ui.theme.accent.toInt()
        flowFill.color = accent; flowFill.alpha = 0x12
        c.drawRect(band, flowFill)
        flowEdge.color = accent; flowEdge.alpha = 0x50; flowEdge.strokeWidth = 1.5f * density
        flowEdge.pathEffect = DashPathEffect(floatArrayOf(6f * density, 5f * density), 0f)
        c.drawLine(band.left, band.top, band.left, band.bottom, flowEdge)
        val more = p.rect.right * scale + tx > width + 2f
        val glyph = if (more) "→" else if (lineStep(p) != null) "↵" else return
        val y = if (!flowTop.isNaN() && flowSheet == p.sheetId) ((flowTop + flowBottom) / 2f) * scale + ty else band.centerY()
        flowGlyph.color = accent; flowGlyph.alpha = 0xB0; flowGlyph.textSize = 22f * density
        c.drawText(glyph, band.centerX(), clampTo(y, band.top + 30f * density, band.bottom - 10f * density), flowGlyph)
    }

    // --- the writing magnifier ("Schreiblupe") ---------------------------------------------
    //
    // A strip at the bottom shows a frame of one page large; writing in the strip lands in the
    // frame, small. The page never moves under the pen. Lifting the pen in the strip's right part
    // moves the frame on (at the page's right edge: next line, back to where the line began). A
    // finger in the strip slides the frame; a pen tap on the page above puts the frame there.

    var loupeOpen = false
        private set
    private var loupeSheet: String? = null
    /** The frame (page points, top-left and width; its height follows the strip's shape). */
    private var loupeX = 0f
    private var loupeY = 0f
    private var loupeW = 200f
    /** Where the frame's line began (a new line goes back there), the ink written on it. */
    private var loupeLineX = 0f
    private var loupeInkTop = Float.NaN
    private var loupeInkBottom = Float.NaN
    /** The running action writes through the magnifier. */
    private var mapLoupe = false
    /** A finger or pen holding part of the magnifier: what it holds and where it was. */
    private var loupeGrabId = -1
    private var loupeGrab = Grab.NONE
    private var loupeGrabX = 0f
    private var loupeGrabY = 0f
    private var loupeGrabDy = 0f
    /** A finger in the strip: when and where it went down, how far it moved (a tap moves on). */
    private var loupeGrabAt = 0L
    private var loupeGrabDownX = 0f
    private var loupeGrabMoved = 0f
    /** A second finger in the strip: pinching sets how large one writes. */
    private var loupePinchId = -1
    private var loupePinchDist = 0f
    /** The strip's place while it is being moved or resized (px); NaN: from the settings. */
    private var padTopPx = Float.NaN
    private var padHPx = Float.NaN
    /** Where the last stroke in the strip ended (page points): past the middle, the move-on part shows stronger. */
    private var loupeLastX = Float.NaN

    private enum class Grab { NONE, PAD, FRAME, CORNER, PAD_MOVE, PAD_SIZE, BAR_H, BAR_V }

    /**
     * Scroll bars in the strip: where the frame is across the page (bottom) and down it (left).
     * A finger on one takes the frame anywhere on the page. Tracks, then the touch areas.
     */
    private fun barTrackH(s: RectF) = RectF(s.left + 34f * density, s.bottom - 11f * density, s.right - 22f * density, s.bottom - 7f * density)
    private fun barTrackV(s: RectF) = RectF(s.left + 7f * density, s.top + 24f * density, s.left + 11f * density, s.bottom - 30f * density)
    private fun barTouchH(s: RectF) = RectF(s.left + 30f * density, s.bottom - 30f * density, s.right, s.bottom)
    private fun barTouchV(s: RectF) = RectF(s.left, s.top + 20f * density, s.left + 30f * density, s.bottom - 30f * density)

    /** The strip's grip (a pill on its top edge: moves it) and height handle (its top-right corner). */
    private fun padGrip(): RectF { val s = loupeStrip(); val w = 34f * density; return RectF(s.centerX() - w, s.top - 16f * density, s.centerX() + w, s.top + 16f * density) }
    private fun padSizer(): RectF { val s = loupeStrip(); return RectF(s.right - 52f * density, s.top - 18f * density, s.right - 12f * density, s.top + 18f * density) }
    private val loupeAdvance = Runnable { loupeMoveOn() }
    /** While the strip draws: its scale (paper hairlines); 0 otherwise. */
    private var loupeDrawScale = 0f

    /** The strip (screen pixels): where it was put (default: at the bottom), 30 % high, inset 16 dp. */
    fun loupeStrip(): RectF {
        val m = 16f * density
        val minTop = 110f * density
        val h = (if (padHPx.isNaN()) height * Settings.loupePadH else padHPx).coerceIn(140f * density, max(140f * density, height * 0.6f))
        val wanted = if (!padTopPx.isNaN()) padTopPx else if (Settings.loupePadTop < 0f) height - m - h else height * Settings.loupePadTop
        val top = wanted.coerceIn(minTop, max(minTop, height - m - h))
        return RectF(m, top, width - m, top + h)
    }

    /** The strip moved by [dy] px (its grip). */
    fun movePad(dy: Float) {
        val s = loupeStrip()
        padTopPx = s.top + dy; padHPx = s.height()
        loupePage()?.let { clampFrame(it) }
        invalidate()
    }

    /** The strip's top edge moved by [dy] px (its height handle); the bottom stays. */
    fun resizePad(dy: Float) {
        val s = loupeStrip()
        val h = clampTo(s.height() - dy, 140f * density, height * 0.6f)
        padHPx = h; padTopPx = s.bottom - h
        loupePage()?.let { clampFrame(it); snapFrameY(it) }
        invalidate()
    }

    /** The strip let go: remembered for next time. */
    fun padDone() {
        val s = loupeStrip()
        Settings.set("loupe_pad_top", s.top / height)
        Settings.set("loupe_pad_h", s.height() / height)
        padTopPx = Float.NaN; padHPx = Float.NaN
        followFrame()
        invalidate()
    }

    private fun loupePage(): Placed? = loupeSheet?.let { id -> model?.placed?.firstOrNull { it.sheetId == id && !it.isBoard } }
    private fun loupeH(s: RectF = loupeStrip()) = loupeW * s.height() / s.width()
    private fun loupeScale(s: RectF = loupeStrip()) = s.width() / loupeW
    private fun loupeTx(p: Placed, s: RectF = loupeStrip()) = s.left - (p.rect.left + loupeX) * loupeScale(s)
    private fun loupeTy(p: Placed, s: RectF = loupeStrip()) = s.top - (p.rect.top + loupeY) * loupeScale(s)

    /** The mapping of the running action: through the magnifier or the page view. */
    private val aScale get() = if (mapLoupe) loupeScale() else scale
    // The magnifier's page looked up only when mapping through it (not for every pen sample of every stroke).
    private val aTx get() = if (!mapLoupe) tx else loupePage()?.let { loupeTx(it) } ?: tx
    private val aTy get() = if (!mapLoupe) ty else loupePage()?.let { loupeTy(it) } ?: ty
    private fun aWorldX(sx: Float) = (sx - aTx) / aScale
    private fun aWorldY(sy: Float) = (sy - aTy) / aScale

    /** Opens the magnifier with its frame at screen (x, y) (the finger-hold menu). */
    fun openLoupeAt(x: Float, y: Float): Boolean {
        val (p, pt) = pageAt(x, y) ?: return false
        if (board != null) return false
        loupeSheet = p.sheetId
        loupeW = clampTo(p.rect.width() * Settings.loupeShare, 40f, p.rect.width())
        loupeOpen = true
        moveLoupeTo(p, pt.x, pt.y)
        return true
    }

    /** Opens the magnifier on the page in view, at its left margin, where the screen's middle is. */
    fun openLoupe(): Boolean {
        val p = focusedSheet()?.takeIf { !it.isBoard && board == null } ?: return false
        loupeSheet = p.sheetId
        loupeW = clampTo(p.rect.width() * Settings.loupeShare, 40f, p.rect.width())
        loupeX = p.rect.width() * 0.06f
        val strip = loupeStrip()
        loupeY = (toWorldY(min(strip.top, height.toFloat()) * 0.45f) - p.rect.top).coerceIn(0f, max(0f, p.rect.height() - loupeH(strip)))
        loupeLineX = loupeX
        loupeInkTop = Float.NaN; loupeInkBottom = Float.NaN
        loupeOpen = true
        snapFrameY(p)
        followFrame()
        invalidate()
        return true
    }

    /** The frame back or on along the line (the arrows on the strip). */
    fun loupeStep(forward: Boolean) {
        val p = loupePage() ?: return
        removeCallbacks(loupeAdvance)
        if (forward) { loupeMoveOn(); return }
        loupeX = max(0f, loupeX - loupeW * 0.62f)
        clampFrame(p)
        followFrame()
        invalidate()
    }

    /** Rules of the page's paper (page points: offset, spacing), or null on blank paper. */
    private fun rules(p: Placed): Pair<Float, Float>? {
        val sp = p.spec.spacing.takeIf { it >= 4f } ?: 20f
        return when (p.spec.background) {
            FfiBackground.LINES, FfiBackground.GRID, FfiBackground.DOTS -> 0f to sp
            FfiBackground.CORNELL -> 90f to sp
            else -> null
        }
    }

    /** On ruled, grid and dot paper the frame sits on a line: the rule nearest its writing height at 72 % of the frame. */
    private fun snapFrameY(p: Placed) {
        val (off, sp) = rules(p) ?: return
        val fh = loupeH()
        val base = loupeY + fh * LOUPE_BASELINE
        loupeY = off + kotlin.math.round((base - off) / sp) * sp - fh * LOUPE_BASELINE
        clampFrame(p)
    }

    fun closeLoupe() {
        if (!loupeOpen) return
        loupeOpen = false
        removeCallbacks(loupeAdvance)
        loupeGrabId = -1; loupeGrab = Grab.NONE; loupePinchId = -1
        invalidate()
        listener?.onLoupeClosed()
    }

    /** The frame's next line: one rule (lined), whole boxes for what was written (grid, dots), else a line's height. */
    fun loupeNewLine() {
        val p = loupePage() ?: return
        removeCallbacks(loupeAdvance)
        val sp = p.spec.spacing.takeIf { it >= 4f } ?: 20f
        val h = if (loupeInkTop.isNaN()) 0f else loupeInkBottom - loupeInkTop
        val step = when (p.spec.background) {
            FfiBackground.LINES, FfiBackground.CORNELL -> sp * max(1f, kotlin.math.floor(h / sp + 0.35f))
            FfiBackground.GRID, FfiBackground.DOTS -> sp * max(1f, kotlin.math.ceil(max(h * 1.15f, loupeH() * 0.4f) / sp))
            else -> max(h * 1.35f, loupeH() * 0.45f)
        }
        val maxY = p.rect.height() - loupeH()
        if (loupeY >= maxY - 0.5f) { listener?.onMessage("Ende der Seite"); return }
        loupeY = (loupeY + step).coerceAtMost(maxY)
        loupeX = loupeLineX
        loupeInkTop = Float.NaN; loupeInkBottom = Float.NaN
        loupeLastX = Float.NaN
        clampFrame(p)
        snapFrameY(p)
        followFrame()
        invalidate()
    }

    /** Moves the frame on along the line; at the page's right edge to the next line. */
    private fun loupeMoveOn() {
        val p = loupePage() ?: return
        if (action != Action.NONE) return
        val right = p.rect.width() * 0.97f
        if (loupeX + loupeW >= right - 1f) { loupeNewLine(); return }
        loupeX = min(loupeX + loupeW * 0.62f, right - loupeW)
        loupeLastX = Float.NaN
        clampFrame(p)
        followFrame()
        invalidate()
    }

    private fun clampFrame(p: Placed) {
        loupeX = loupeX.coerceIn(0f, max(0f, p.rect.width() - loupeW))
        loupeY = loupeY.coerceIn(0f, max(0f, p.rect.height() - loupeH()))
    }

    /** A pen tap on the page above the strip: the frame goes there (the tap at its left, a little above the middle). */
    private fun moveLoupeTo(p: Placed, lx: Float, ly: Float) {
        loupeSheet = p.sheetId
        loupeW = loupeW.coerceAtMost(p.rect.width())
        loupeX = lx - loupeW * 0.04f
        loupeY = ly - loupeH() * LOUPE_BASELINE
        clampFrame(p)
        snapFrameY(p)
        loupeLineX = loupeX
        loupeInkTop = Float.NaN; loupeInkBottom = Float.NaN
        followFrame()
        invalidate()
    }

    /** Keeps the frame in view above the strip. */
    private fun followFrame() {
        val p = loupePage() ?: return
        val strip = loupeStrip()
        val l = (p.rect.left + loupeX) * scale + tx; val r = (p.rect.left + loupeX + loupeW) * scale + tx
        val t = (p.rect.top + loupeY) * scale + ty; val b = (p.rect.top + loupeY + loupeH(strip)) * scale + ty
        // The room the strip leaves: above it, or below it when it was moved up.
        val above = strip.top - 90f * density; val below = height - strip.bottom - 12f * density
        val top = if (above >= below) 90f * density else strip.bottom + 12f * density
        val bottom = if (above >= below) strip.top - 12f * density else height - 12f * density
        var nx = tx; var ny = ty
        if (l < 12f * density || r > width - 12f * density) nx = width / 2f - (p.rect.left + loupeX + loupeW / 2f) * scale
        if (t < top || b > bottom) ny = top + (bottom - top) * 0.3f - (p.rect.top + loupeY) * scale
        if (abs(nx - tx) > 1f || abs(ny - ty) > 1f) animateTo(scale, nx, ny)
    }

    /** Pen down in the strip: ink or eraser into the frame's page. */
    private fun beginLoupeAction(x: Float, y: Float, pressure: Float, now: Long, erasing: Boolean) {
        removeCallbacks(loupeAdvance)
        val p = loupePage()
        if (p == null || (!erasing && tool != Tool.PEN && tool != Tool.MARKER)) { action = Action.NONE; target = null; mapLoupe = false; return }
        if (selection != null) clearSelection()
        target = p
        snapEdge = 0
        val lx = aWorldX(x) - p.rect.left; val ly = aWorldY(y) - p.rect.top
        if (erasing) { action = Action.ERASE; beginErase(p, lx, ly, now) } else startInk(lx, ly, pressure, now, stylus = true)
    }

    /** A stroke written in the strip: the line's ink grows; lifted in the right part, the frame moves on shortly after. */
    private fun loupeAfterStroke(p: Placed, n: Int) {
        for (i in 0 until n) {
            val y = samples[i * 4 + 1]
            loupeInkTop = if (loupeInkTop.isNaN()) y else min(loupeInkTop, y)
            loupeInkBottom = if (loupeInkBottom.isNaN()) y else max(loupeInkBottom, y)
        }
        val lastX = samples[(n - 1) * 4]
        loupeLastX = lastX
        if (p.sheetId == loupeSheet && lastX > loupeX + loupeW * (1f - LOUPE_ADVANCE)) postDelayed(loupeAdvance, 450)
    }

    /** A finger or the pen down at screen (x, y) on the frame (move; only fingers) or its corner (resize). */
    private fun grabLoupe(id: Int, x: Float, y: Float, pen: Boolean): Boolean {
        if (loupeGrabId != -1) return false
        val f = frameScreen() ?: return false
        val grab = when {
            padGrip().contains(x, y) -> Grab.PAD_MOVE
            padSizer().contains(x, y) -> Grab.PAD_SIZE
            hypot(x - f.right, y - f.bottom) < 26f * density -> Grab.CORNER
            !pen && RectF(f).apply { inset(-8f * density, -8f * density) }.contains(x, y) -> Grab.FRAME
            else -> return false
        }
        removeCallbacks(loupeAdvance)
        loupeGrabId = id; loupeGrab = grab; loupeGrabX = x; loupeGrabY = y; loupeGrabDy = 0f
        return true
    }

    private fun moveLoupeGrab(ev: MotionEvent) {
        val i = ev.findPointerIndex(loupeGrabId)
        val p = loupePage()
        if (i < 0 || p == null) return
        val x = ev.getX(i); val y = ev.getY(i)
        val dx = x - loupeGrabX; val dy = y - loupeGrabY
        loupeGrabX = x; loupeGrabY = y
        when (loupeGrab) {
            Grab.PAD -> {
                val j = if (loupePinchId != -1) ev.findPointerIndex(loupePinchId) else -1
                if (j >= 0) {
                    // Two fingers: spreading writes larger (the frame narrows), about its left edge.
                    val d = hypot(ev.getX(j) - x, ev.getY(j) - y).coerceAtLeast(1f)
                    loupeW = (loupeW * loupePinchDist / d).coerceIn(p.rect.width() * 0.12f, p.rect.width() * 0.8f)
                    loupePinchDist = d
                } else {
                    // One finger slides the paper under the window.
                    loupeGrabMoved += hypot(dx, dy)
                    if (loupeGrabMoved < touchSlop) return
                    val k = loupeScale()
                    loupeX -= dx / k; loupeY -= dy / k
                    loupeGrabDy -= dy / k
                }
            }
            Grab.FRAME -> { loupeX += dx / scale; loupeY += dy / scale; loupeGrabDy += dy / scale }
            Grab.CORNER -> loupeW = ((p.rect.left + loupeX + loupeW) + dx / scale - (p.rect.left + loupeX)).coerceIn(p.rect.width() * 0.12f, p.rect.width() * 0.8f)
            Grab.BAR_H, Grab.BAR_V -> { scrubTo(x, y); return }
            Grab.PAD_MOVE -> { movePad(dy); listener?.onLoupePadMoved(); return }
            Grab.PAD_SIZE -> { resizePad(dy); listener?.onLoupePadMoved(); return }
            Grab.NONE -> {}
        }
        clampFrame(p)
        invalidate()
    }

    /** A finger on a scroll bar at (x, y): the frame's middle goes there on the page (absolute, like a scroll bar). */
    private fun scrubTo(x: Float, y: Float) {
        val p = loupePage() ?: return
        val s = loupeStrip()
        val y0 = loupeY
        if (loupeGrab == Grab.BAR_H) {
            val t = barTrackH(s)
            loupeX = ((x - t.left) / t.width()).coerceIn(0f, 1f) * p.rect.width() - loupeW / 2f
        } else {
            val t = barTrackV(s)
            loupeY = ((y - t.top) / t.height()).coerceIn(0f, 1f) * p.rect.height() - loupeH(s) / 2f
        }
        clampFrame(p)
        loupeGrabDy += loupeY - y0
        invalidate()
    }

    private fun endLoupeGrab() {
        val p = loupePage()
        val g = loupeGrab
        loupeGrabId = -1; loupeGrab = Grab.NONE; loupePinchId = -1
        if (g == Grab.PAD_MOVE || g == Grab.PAD_SIZE) { padDone(); listener?.onLoupePadMoved(); return }
        if (p == null) return
        // A finger tap in the strip's move-on part moves on (at the line's end: the next line).
        if (g == Grab.PAD && loupeGrabMoved < touchSlop && SystemClock.uptimeMillis() - loupeGrabAt < TAP_MS) {
            val s = loupeStrip()
            if (loupeGrabDownX > s.right - s.width() * LOUPE_ADVANCE) loupeMoveOn()
            return
        }
        if (g == Grab.CORNER || g == Grab.PAD) Settings.set("loupe_share", loupeW / p.rect.width())
        // Moved to another line: lines begin here now; along the same line the start stays.
        if (abs(loupeGrabDy) > loupeH() * 0.5f) { loupeLineX = loupeX; loupeInkTop = Float.NaN; loupeInkBottom = Float.NaN }
        if (loupeX < loupeLineX) loupeLineX = loupeX
        snapFrameY(p)
        followFrame()
        invalidate()
    }

    private val loupeFramePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val loupeFrameFill = Paint()
    private val loupeBorder = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val loupeClip = Path()

    /** The frame on the page (canvas in world coordinates). */
    private fun drawLoupeFrame(c: Canvas) {
        if (!loupeOpen) return
        val p = loupePage() ?: return
        val r = RectF(p.rect.left + loupeX, p.rect.top + loupeY, p.rect.left + loupeX + loupeW, p.rect.top + loupeY + loupeH())
        val accent = Ui.theme.accent.toInt()
        loupeFrameFill.color = accent; loupeFrameFill.alpha = 0x14
        c.drawRect(r, loupeFrameFill)
        loupeFramePaint.color = accent; loupeFramePaint.strokeWidth = 2f / scale
        c.drawRect(r, loupeFramePaint)
        // Where new lines begin: a short bar left of the line.
        val mx = p.rect.left + loupeLineX - 5f / scale
        loupeFramePaint.strokeWidth = 3f / scale; loupeFramePaint.alpha = 0x90
        c.drawLine(mx, r.top + r.height() * 0.2f, mx, r.bottom - r.height() * 0.1f, loupeFramePaint)
        loupeFramePaint.alpha = 0xFF
        // The corner: drag to write larger or smaller.
        c.drawCircle(r.right, r.bottom, 11f * density / scale, endRing)
        c.drawCircle(r.right, r.bottom, 6.5f * density / scale, handlePaint)
    }

    /** The frame's corner handle (screen) and the frame itself (screen). */
    private fun frameScreen(): RectF? {
        val p = loupePage() ?: return null
        return RectF((p.rect.left + loupeX) * scale + tx, (p.rect.top + loupeY) * scale + ty, (p.rect.left + loupeX + loupeW) * scale + tx, (p.rect.top + loupeY + loupeH()) * scale + ty)
    }

    /** The strip: the frame's part of the page, large, its "move on" part shaded. */
    private fun drawLoupe(c: Canvas, m: NotebookModel) {
        if (!loupeOpen) return
        // Its page went (folded, deleted, changed elsewhere): closed, not an invisible strip that
        // still takes the touches over a third of the screen.
        val p = loupePage() ?: run {
            post { if (loupeOpen && loupePage() == null && model?.placed?.isNotEmpty() == true) closeLoupe() }
            return
        }
        val s = loupeStrip()
        val radius = minOf(Ui.theme.style.panel, 18f) * density
        loupeClip.rewind()
        loupeClip.addRoundRect(s, radius, radius, Path.Direction.CW)
        c.save()
        c.clipPath(loupeClip)
        c.drawColor(bgColor)
        val ls = loupeScale(s)
        c.translate(loupeTx(p, s), loupeTy(p, s))
        c.scale(ls, ls)
        val vis = RectF(p.rect.left + loupeX, p.rect.top + loupeY, p.rect.left + loupeX + loupeW, p.rect.top + loupeY + loupeH(s))
        m.ensureLoaded(p.sheetId, p.rect.width())
        loupeDrawScale = ls
        drawPaper(c, p, vis)
        loupeDrawScale = 0f
        if (p.spec.pdfBlob != null) { val req = ArrayList<uniffi.n0te_ffi.FfiTileRequest>(); PdfTiles.draw(c, p, scale, vis, req, pdfSlot); PdfTiles.flush(req) }
        m.sheets[p.sheetId]?.let { drawImages(c, p, it); drawInk(c, p, it, vis, tiles = false) }
        if (action == Action.INK && mapLoupe && inkLayer?.active != true) {
            c.save(); c.translate(p.rect.left, p.rect.top); drawLive(c); c.restore()
        }
        c.restore()
        // Lifting the pen in here moves the frame on.
        val accent = Ui.theme.accent.toInt()
        val zone = RectF(s.right - s.width() * LOUPE_ADVANCE, s.top, s.right, s.bottom)
        val past = !loupeLastX.isNaN() && loupeLastX > loupeX + loupeW * 0.5f
        c.save(); c.clipPath(loupeClip)
        flowFill.color = accent; flowFill.alpha = if (past) 0x24 else 0x0E
        c.drawRect(zone, flowFill)
        // Where new lines begin, if it is in view.
        val mx = s.left + (loupeLineX - loupeX) * ls - 6f * density
        if (mx > s.left) {
            flowEdge.color = accent; flowEdge.alpha = 0x80; flowEdge.strokeWidth = 3f * density; flowEdge.pathEffect = null
            c.drawLine(mx, s.top + s.height() * 0.2f, mx, s.bottom - s.height() * 0.12f, flowEdge)
        }
        c.restore()
        flowEdge.color = accent; flowEdge.alpha = 0x60; flowEdge.strokeWidth = 1.5f * density
        flowEdge.pathEffect = DashPathEffect(floatArrayOf(6f * density, 5f * density), 0f)
        c.drawLine(zone.left, zone.top + 10f * density, zone.left, zone.bottom - 10f * density, flowEdge)
        val atEnd = loupeX + loupeW >= p.rect.width() * 0.97f - 1f
        flowGlyph.color = accent; flowGlyph.alpha = 0xB0; flowGlyph.textSize = 24f * density
        c.drawText(if (atEnd) "↵" else "→", zone.centerX(), zone.top + 40f * density, flowGlyph)
        loupeBorder.color = Ui.theme.border.toInt(); loupeBorder.strokeWidth = 1f * density
        c.drawRoundRect(s, radius, radius, loupeBorder)
        // The grip on the top edge (drag: the strip goes up or down) and the height handle.
        val g = padGrip()
        val cap = RectF(g.centerX() - 26f * density, g.centerY() - 9f * density, g.centerX() + 26f * density, g.centerY() + 9f * density)
        loupeFrameFill.color = Ui.theme.surface.toInt(); loupeFrameFill.alpha = 0xFF
        c.drawRoundRect(cap, 9f * density, 9f * density, loupeFrameFill)
        c.drawRoundRect(cap, 9f * density, 9f * density, loupeBorder)
        flowEdge.color = Ui.theme.muted.toInt(); flowEdge.alpha = 0xFF; flowEdge.strokeWidth = 2f * density; flowEdge.pathEffect = null
        for (dy in floatArrayOf(-3f, 3f)) c.drawLine(cap.centerX() - 12f * density, cap.centerY() + dy * density, cap.centerX() + 12f * density, cap.centerY() + dy * density, flowEdge)
        val z = padSizer()
        val r = 13f * density
        c.drawCircle(z.centerX(), z.centerY(), r, loupeFrameFill)
        c.drawCircle(z.centerX(), z.centerY(), r, loupeBorder)
        val ax = z.centerX(); val ay = z.centerY(); val a = 6.5f * density; val h2 = 3.5f * density
        c.drawLine(ax, ay - a, ax, ay + a, flowEdge)
        c.drawLine(ax - h2, ay - a + h2, ax, ay - a, flowEdge); c.drawLine(ax + h2, ay - a + h2, ax, ay - a, flowEdge)
        c.drawLine(ax - h2, ay + a - h2, ax, ay + a, flowEdge); c.drawLine(ax + h2, ay + a - h2, ax, ay + a, flowEdge)
        // Scroll bars: where the frame is on the page (stronger while held).
        val th = barTrackH(s); val tv = barTrackV(s)
        val held = loupeGrab == Grab.BAR_H || loupeGrab == Grab.BAR_V
        loupeFrameFill.color = Ui.theme.border.toInt(); loupeFrameFill.alpha = 0xB0
        c.drawRoundRect(th, 2f * density, 2f * density, loupeFrameFill)
        c.drawRoundRect(tv, 2f * density, 2f * density, loupeFrameFill)
        loupeFrameFill.color = accent; loupeFrameFill.alpha = if (held) 0xFF else 0xB0
        val pw = p.rect.width(); val ph = p.rect.height()
        val hx0 = th.left + th.width() * (loupeX / pw); val hx1 = th.left + th.width() * ((loupeX + loupeW) / pw)
        c.drawRoundRect(RectF(hx0, th.top - 1.5f * density, max(hx1, hx0 + 8f * density), th.bottom + 1.5f * density), 3.5f * density, 3.5f * density, loupeFrameFill)
        val vy0 = tv.top + tv.height() * (loupeY / ph); val vy1 = tv.top + tv.height() * ((loupeY + loupeH(s)) / ph)
        c.drawRoundRect(RectF(tv.left - 1.5f * density, vy0, tv.right + 1.5f * density, max(vy1, vy0 + 8f * density)), 3.5f * density, 3.5f * density, loupeFrameFill)
    }

    /** The fountain pen's character on the running stroke (Fountain.kt). */
    private var fountainOn = false
    private var fountainState = Fountain.State()
    private var fountainOpts = Fountain.Options(0.65f, 0.5f, "round", true)

    /** A pen sample as written: the fountain pen shapes its pressure (speed, nib, taper). */
    private fun appendInk(x: Float, y: Float, p: Float, t: Long) =
        append(x, y, if (fountainOn) Fountain.pressure(fountainState, fountainOpts, x, y, p, (t - strokeStart).toFloat()) else p, t)

    private fun append(x: Float, y: Float, p: Float, t: Long) {
        liveStale = true
        if ((count + 1) * 4 > samples.size) samples = samples.copyOf(samples.size * 2)
        samples[count * 4] = x
        samples[count * 4 + 1] = y
        samples[count * 4 + 2] = p
        samples[count * 4 + 3] = (t - strokeStart).toFloat()
        count++
    }

    /** Samples came since the live stroke was last drawn. */
    private var liveStale = false

    /**
     * A long stroke's finished part for the low-latency layer: outlines of [LIVE_CHUNK] samples
     * each, in screen coordinates, so a new sample computes only the rest (the whole outline
     * every sample made a long stroke slower the longer it got). Opaque solid pens only: there
     * the overlap of the pieces doesn't show. [liveChunkedTo]: samples they cover;
     * [liveChunkAt]: the scale and offset they were made for; [liveTail]: [liveOutline] is only
     * the rest (the stroke's outline is made whole when it is stored).
     */
    private val liveChunks = ArrayList<Path>()
    private var liveChunkedTo = 0
    private val liveChunkAt = FloatArray(3)
    private var liveTail = false

    private fun updateLive() {
        val p = target ?: return
        liveStale = false
        val b = brush
        val ov0 = inkLayer?.takeIf { !stretched }
        val chunkable = ov0 != null && ov0.active && !snapped && b.kind.toInt() == 0 && (liveColor ushr 24) == 0xFF
        if (!chunkable || count < liveChunkedTo) { liveChunks.clear(); liveChunkedTo = 0 }
        if (chunkable && ov0 != null && (liveChunkedTo > 0 || count >= LIVE_CHUNK + 2 * LIVE_OVERLAP)) {
            val k = aScale; val ox = aTx + p.rect.left * k; val oy = aTy + p.rect.top * k
            if (liveChunkAt[0] != k || liveChunkAt[1] != ox || liveChunkAt[2] != oy) {
                liveChunks.clear(); liveChunkedTo = 0
                liveChunkAt[0] = k; liveChunkAt[1] = ox; liveChunkAt[2] = oy
            }
            while (count - liveChunkedTo >= LIVE_CHUNK + 2 * LIVE_OVERLAP) {
                val from = maxOf(0, liveChunkedTo - LIVE_OVERLAP)
                val to = liveChunkedTo + LIVE_CHUNK
                liveChunks += screenPath(floatsOf(strokeOutline(b, bytesOf(samples.copyOfRange(from * 4, to * 4)))), k, ox, oy)
                liveChunkedTo = to
            }
            val from = maxOf(0, liveChunkedTo - LIVE_OVERLAP)
            liveOutline = floatsOf(strokeOutline(b, if (from == 0) bytesOf(samples, count * 4) else bytesOf(samples.copyOfRange(from * 4, count * 4))))
            liveTail = from > 0
            liveLayers = emptyList()
            sendLiveSamples(false)
            val paths = ArrayList<Path>(liveChunks.size + 1)
            paths += liveChunks
            paths += screenPath(liveOutline, k, ox, oy)
            ov0.draw(paths, liveColor, null)
            return
        }
        liveTail = false
        val bytes = bytesOf(samples, count * 4)
        liveOutline = floatsOf(strokeOutline(b, bytes))
        val pencil = b.kind == KIND_PENCIL.toUByte()
        liveLayers = if (pencil) strokeLayers(b, bytes).map { floatsOf(it) } else emptyList()
        sendLiveSamples(false)
        val ov = inkLayer?.takeIf { !stretched }
        if (ov != null && ov.active) {
            // Straight into screen coordinates for the low-latency layer (new paths each time: its
            // thread draws them later).
            val k = aScale; val ox = aTx + p.rect.left * k; val oy = aTy + p.rect.top * k
            val mtx = if (pencil) Matrix().apply { setScale(k, k); postTranslate(ox, oy) } else null
            val paths = ArrayList<Path>(1 + liveLayers.size)
            paths += screenPath(liveOutline, k, ox, oy)
            for (l in liveLayers) paths += screenPath(l, k, ox, oy)
            ov.draw(paths, liveColor, if (mtx != null) Pencil.texelFor(k) to mtx else null)
        } else {
            liveLayerPaths = liveLayers.map { InkStroke.pathOf(it) }
            livePath.rewind()
            val n = liveOutline.size / 2
            if (n > 0) {
                livePath.moveTo(liveOutline[0], liveOutline[1])
                for (i in 1 until n) livePath.lineTo(liveOutline[2 * i], liveOutline[2 * i + 1])
                livePath.close()
            }
            invalidate()
        }
    }

    /** A closed path through [outline] (x, y pairs, sheet points) scaled by [k] and moved by ([ox], [oy]). */
    private fun screenPath(outline: FloatArray, k: Float, ox: Float, oy: Float): Path {
        val path = Path()
        val n = outline.size / 2
        if (n == 0) return path
        path.moveTo(outline[0] * k + ox, outline[1] * k + oy)
        for (i in 1 until n) path.lineTo(outline[2 * i] * k + ox, outline[2 * i + 1] * k + oy)
        path.close()
        return path
    }

    private fun commitInk(m: NotebookModel, p: Placed, now: Long) {
        val tap = now - strokeStart < TAP_MS && inkExtent(count) * aScale < 6f * density
        // A tap in the magnifier's move-on part moves the frame on (no dot).
        if (mapLoupe && tap && samples[0] > loupeX + loupeW * (1f - LOUPE_ADVANCE)) {
            cancelInk()
            loupeMoveOn()
            return
        }
        // A tap in the Mitwandern band moves on right away (no dot).
        if (!mapLoupe && tap && board == null && Settings.writeFlow && tool == Tool.PEN) {
            val fp = flowPage()
            if (fp != null && fp.sheetId == p.sheetId && flowBand(fp).contains((p.rect.left + samples[0]) * scale + tx, (p.rect.top + samples[1]) * scale + ty)) {
                flowSheet = p.sheetId; flowLiftX = p.rect.left + samples[0]
                if (flowTop.isNaN()) { flowTop = p.rect.top + samples[1] - 6f; flowBottom = p.rect.top + samples[1] + 6f }
                cancelInk()
                writeFlow()
                return
            }
        }
        // With the magnifier open, a pen tap on the page above puts its frame there (no dot).
        if (loupeOpen && !mapLoupe && board == null && tap) {
            moveLoupeTo(p, samples[0], samples[1])
            cancelInk()
            return
        }
        sendLiveSamples(true)
        var n = count
        // Scribbling over ink deletes what it covers (and is not kept itself); colouring in and
        // hatching stay ink. The core decides, with the same rules as n0te Tablet.
        if (Settings.scribbleErase && tool != Tool.MARKER && !splitStroke && snapEdge == 0) {
            val bytes = bytesOf(samples, n * 4)
            if (scribbleMoves(bytes)) {
                val v = scribbleJudge(bytes, brush.width, scribbleTargets(m, p, samples, n))
                if (v.delete.isNotEmpty() || v.cut.isNotEmpty()) {
                    m.scribbleOut(p.sheetId, v)
                    // The others saw it drawn: it goes there now, and what it scribbled out hides at once.
                    live?.cancel(p.sheetId, liveStrokeId)
                    if (v.delete.isNotEmpty()) live?.erase(p.sheetId, v.delete, FloatArray(0))
                    val k = v.delete.size + v.cut.size
                    listener?.onMessage(if (k == 1) "1 Strich weggekritzelt" else "$k Striche weggekritzelt")
                    cancelInk()
                    return
                }
            }
        }
        removeCallbacks(holdCheck)
        /** The stroke becomes [shape] (a head, a shape, an arrow). */
        fun become(shape: FloatArray) {
            shaped = true
            samples = if (shape.size > samples.size) shape.copyOf(shape.size * 2) else samples
            System.arraycopy(shape, 0, samples, 0, shape.size)
            n = shape.size / 4
            count = n
            liveOutline = floatsOf(strokeOutline(brush, bytesOf(samples, n * 4)))
            liveLayers = if (brush.kind == KIND_PENCIL.toUByte()) strokeLayers(brush, bytesOf(samples, n * 4)).map { floatsOf(it) } else emptyList()
            liveTail = false
        }
        // Held still at the end (only then: writing never turns into shapes): an arrowhead at
        // a line's end, or a clean line, triangle, rectangle, ellipse, arrow (not along the ruler).
        // The core decides, with the same rules as n0te Tablet.
        val restMs = rest?.heldMs((now - strokeStart).coerceAtLeast(0L).toUInt()) ?: 0u
        if (Settings.shapes && !snapped && !splitStroke && snapEdge == 0 && n > 3 && restMs > 600u) {
            val (ids, lines) = snapLines(m, p)
            snapOnLift(bytesOf(samples, n * 4), stillPts(), restMs, lines, snapOptions())?.let { sn ->
                sn.delete?.let { i -> ids.getOrNull(i.toInt())?.let { m.deleteStrokes(p.sheetId, listOf(it)) } }
                become(floatsOf(sn.samples))
            }
        }
        // The fountain pen lifts off thin (not for a snapped shape).
        if (fountainOn && !snapped && !shaped) {
            Fountain.taperEnd(samples, n, fountainOpts)
            liveOutline = floatsOf(strokeOutline(brush, bytesOf(samples, n * 4)))
            liveTail = false
        }
        shaped = false
        // A long stroke drawn in pieces: its whole outline once now (the preview until stored).
        if (liveTail) { liveOutline = floatsOf(strokeOutline(brush, bytesOf(samples, n * 4))); liveTail = false }
        liveChunks.clear(); liveChunkedTo = 0
        m.addStroke(p.sheetId, brush, bytesOf(samples, n * 4), liveOutline, liveLayers, at = inkVideoAt)
        videoHooks?.inked(p.sheetId, NotebookModel.boundsOf(liveOutline))
        if (mapLoupe) loupeAfterStroke(p, n) else if (Settings.writeFlow && board == null && tool == Tool.PEN) trackFlow(p, n)
        count = 0
        action = Action.NONE
        actionId = -1
        invalidate()
        // Clear the low-latency layer once the page itself shows the stroke.
        postOnAnimation { postOnAnimation { inkLayer?.clear() } }
    }

    /** How far the first [n] samples spread (page points). */
    private fun inkExtent(n: Int): Float {
        if (n <= 0) return 0f
        var l = samples[0]; var r = l; var t = samples[1]; var b = t
        for (i in 1 until n) { val x = samples[i * 4]; val y = samples[i * 4 + 1]; l = min(l, x); r = max(r, x); t = min(t, y); b = max(b, y) }
        return max(r - l, b - t)
    }

    /**
     * The pen at (lx, ly) while a snapped stroke is held: a line's end follows it (angle steps, a
     * wiggle frees it), a closed shape's corner does (after a little play), with a tick at each
     * new step or when it becomes a square or circle (core snap).
     */
    private fun moveHeld(h: SnapHeld, lx: Float, ly: Float, t: Long, batch: Boolean) {
        val u = h.penAt(lx, ly, (t - strokeStart).coerceAtLeast(0L).toUInt(), aScale, density)
        u.freed?.let { free ->
            performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
            listener?.onMessage(if (free) "Linie frei: rastet nicht mehr ein" else "Linie rastet wieder ein")
        }
        if (u.tick) performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK)
        val out = u.samples?.let { floatsOf(it) } ?: return
        samples = if (out.size > samples.size) out.copyOf(out.size * 2) else samples
        System.arraycopy(out, 0, samples, 0, out.size)
        count = out.size / 4
        if (!batch) updateLive()
    }

    /** How far (page points) the pen may tremble and still rest: 6 px or a millimetre of glass (core snap). */
    private fun stillPts(): Float = snapStill(aScale, resources.displayMetrics.xdpi / 25.4f)

    private fun snapOptions() = FfiSnapOptions(Settings.shapes, Settings.arrows, tool == Tool.PEN)

    /** The hold check runs when the core says it is due (the pen resting on: again and again). */
    private fun holdLater() {
        removeCallbacks(holdCheck)
        val r = rest ?: return
        val now = SystemClock.uptimeMillis() - strokeStart
        postDelayed(holdCheck, (r.nextDue().toLong() - now).coerceAtLeast(1L))
    }

    private fun holdDue() {
        val r = rest ?: return
        if (action != Action.INK || snapped || !Settings.shapes) return
        val now = (SystemClock.uptimeMillis() - strokeStart).coerceAtLeast(0L).toUInt()
        r.due(now, Settings.arrows)?.let { trySnap(arrows = it == 1.toUByte()) }
        if (action == Action.INK && !snapped) holdLater()
    }

    /** The strokes near the one being drawn on [p] as lines for arrowheads (their ids alongside); none when it can't be a head. */
    private fun snapLines(m: NotebookModel?, p: Placed?): Pair<List<String>, List<FfiLineStroke>> {
        val st = p?.let { m?.sheets?.get(it.sheetId) } ?: return emptyList<String>() to emptyList()
        if (!Settings.arrows || tool != Tool.PEN || count > 600) return emptyList<String>() to emptyList()
        var x0 = Float.MAX_VALUE; var y0 = Float.MAX_VALUE; var x1 = -Float.MAX_VALUE; var y1 = -Float.MAX_VALUE
        for (i in 0 until count) { x0 = min(x0, samples[i * 4]); x1 = max(x1, samples[i * 4]); y0 = min(y0, samples[i * 4 + 1]); y1 = max(y1, samples[i * 4 + 1]) }
        val area = RectF(x0 - 200f, y0 - 200f, x1 + 200f, y1 + 200f)
        val near = st.strokes.filter { it.id !in st.hidden && RectF.intersects(it.bounds, area) }
        return near.map { it.id } to near.map { s -> FfiLineStroke(listOf(s.bounds.left, s.bounds.top, s.bounds.right, s.bounds.bottom), s.ends.toList()) }
    }

    /**
     * The pen rests: from half a second on a shape ([arrows] false), from 0.9 s an arrow
     * ([arrows] true: a head at a line's end — a V, a triangle, the second of two barbs — or an
     * arrow drawn in one stroke, else a shape after all). The core decides, as at pen-up.
     */
    private fun trySnap(arrows: Boolean) {
        if (action != Action.INK || snapped || !Settings.shapes || splitStroke || snapEdge != 0 || count < 5) return
        val m0 = model; val p0 = target
        val (ids, lines) = snapLines(m0, p0)
        val snap = snapOnHold(arrows, bytesOf(samples, count * 4), stillPts(), lines, snapOptions()) ?: return
        snap.delete?.let { i -> ids.getOrNull(i.toInt())?.let { id -> if (m0 != null && p0 != null) m0.deleteStrokes(p0.sheetId, listOf(id)) } }
        val shape = floatsOf(snap.samples)
        // The laptop: the raw stroke ends here, the shape follows as a new one.
        sendLiveSamples(true)
        liveSent = 0; liveSeq = 0; liveStrokeId = System.nanoTime()
        liveChunks.clear(); liveChunkedTo = 0; liveTail = false
        samples = if (shape.size > samples.size) shape.copyOf(shape.size * 2) else samples
        System.arraycopy(shape, 0, samples, 0, shape.size)
        count = shape.size / 4
        snapped = true
        // Still holding: moving the pen now changes a line's length and angle (it stays straight)
        // or a closed shape's size (the corner by the pen follows).
        held = snap.held
        liveHold = held != null
        performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK)
        updateLive()
    }

    /** Ends the running stroke on [from] and continues it on [to] (the pen crossed pages). */
    private fun splitInk(from: Placed, to: Placed, t: Long) {
        val m = model ?: return
        sendLiveSamples(true)
        liveSent = 0; liveSeq = 0; liveStrokeId = System.nanoTime()
        liveChunks.clear(); liveChunkedTo = 0; liveTail = false
        val b = brush
        val bytes = bytesOf(samples, count * 4)
        val outline = floatsOf(strokeOutline(b, bytes))
        val layers = if (b.kind == KIND_PENCIL.toUByte()) strokeLayers(b, bytes).map { floatsOf(it) } else emptyList()
        m.addStroke(from.sheetId, b, bytes, outline, layers)
        // The new part starts where the old one ended, so the line looks continuous.
        val lx = samples[(count - 1) * 4] + from.rect.left - to.rect.left
        val ly = samples[(count - 1) * 4 + 1] + from.rect.top - to.rect.top
        val pr = samples[(count - 1) * 4 + 2]
        target = to
        count = 0
        splitStroke = true
        append(lx, ly, pr, t)
        rest?.relocate(lx, ly)
    }

    /** What a scribble over the path (n samples) on [p]'s sheet could cover: strokes by their outline, pictures and graphs by their box. */
    private fun scribbleTargets(m: NotebookModel, p: Placed, pts: FloatArray, n: Int): List<FfiScribbleTarget> {
        val st = m.sheets[p.sheetId] ?: return emptyList()
        val r = brush.width + 4f
        var x0 = Float.MAX_VALUE; var y0 = Float.MAX_VALUE; var x1 = -Float.MAX_VALUE; var y1 = -Float.MAX_VALUE
        for (i in 0 until n) { x0 = min(x0, pts[i * 4]); y0 = min(y0, pts[i * 4 + 1]); x1 = max(x1, pts[i * 4]); y1 = max(y1, pts[i * 4 + 1]) }
        val area = RectF(x0 - r, y0 - r, x1 + r, y1 + r)
        val out = ArrayList<FfiScribbleTarget>()
        for (s in st.strokes) if (s.id !in st.hidden && RectF.intersects(area, s.bounds)) out += FfiScribbleTarget(s.id, bytesOf(s.outline, s.outline.size), false)
        for (im in st.images) {
            val box = turnedBox(im)
            if (RectF.intersects(area, box)) out += FfiScribbleTarget(im.id, bytesOf(floatArrayOf(box.left, box.top, box.right, box.bottom), 4), true)
        }
        return out
    }

    private fun cancelInk() {
        removeCallbacks(holdCheck)
        mapLoupe = false
        count = 0
        livePath.rewind()
        action = Action.NONE
        actionId = -1
        inkLayer?.clear()
        invalidate()
    }

    // --- eraser --------------------------------------------------------------------------------

    /** Eraser radius in sheet points when not moving: the set size, or the pen's (automatic). */
    private fun eraserBaseRadius(): Float =
        if (Settings.eraserAuto) (Tools.widths[widthIdx] * Tools.pen.widthMul / 2f + 0.8f).coerceAtLeast(1f) else Settings.eraserSize / 2f

    private fun beginErase(p: Placed, lx: Float, ly: Float, now: Long) {
        eraseR = eraserBaseRadius()
        lastEraseX = lx; lastEraseY = ly; lastEraseT = now
        erasePath.clear()
        eraseSheet = p.sheetId
        if (Settings.eraserArea) { eraseClip = Path(); addEraseDab(lx, ly, eraseR) } else { eraseClip = null; eraseAt(p, lx, ly, eraseR) }
    }

    private fun eraseMove(p: Placed, lx: Float, ly: Float, t: Long) {
        val d = hypot(lx - lastEraseX, ly - lastEraseY)
        if (Settings.eraserAuto) {
            // Wider the faster it moves (pt per ms), smoothed so it doesn't jump.
            val speed = d / (t - lastEraseT).coerceAtLeast(1L)
            val base = eraserBaseRadius()
            val target = (base * (1f + speed * 9f)).coerceAtMost(max(base * 8f, 28f))
            eraseR = eraseR * 0.75f + target * 0.25f
        } else eraseR = eraserBaseRadius()
        // Fill the gap between samples so a fast swipe misses nothing.
        val steps = (d / max(eraseR * 0.5f, 0.5f)).toInt().coerceIn(1, 64)
        for (i in 1..steps) {
            val f = i / steps.toFloat()
            val x = lastEraseX + (lx - lastEraseX) * f; val y = lastEraseY + (ly - lastEraseY) * f
            if (eraseClip != null) addEraseDab(x, y, eraseR) else eraseAt(p, x, y, eraseR)
        }
        lastEraseX = lx; lastEraseY = ly; lastEraseT = t
    }

    private fun addEraseDab(x: Float, y: Float, r: Float) {
        erasePath += x; erasePath += y; erasePath += r
        eraseClip?.addCircle(x, y, r, Path.Direction.CW)
        eraseSheet?.let { queueErase(it, null, floatArrayOf(x, y, r)); model?.sheets?.get(it)?.let { st -> eraseTapes(st, x, y, r) } }
        invalidate()
    }

    /** Masking tape the eraser touches is hidden at once and goes whole when it lifts (with the strokes, see [endErase]). */
    private fun eraseTapes(st: SheetState, x: Float, y: Float, r: Float): Boolean {
        if (st.tapes.isEmpty()) return false
        val hit = Tapes.touched(st.tapes, x, y, r, st.hidden)
        st.hidden.addAll(hit)
        return hit.isNotEmpty()
    }

    /** Live: what the eraser just did goes to the laptop (batched; [force] at the end). */
    private fun queueErase(sheetId: String, id: String?, dab: FloatArray?, force: Boolean = false) {
        val sink = live ?: return
        if (eraseSendSheet != null && eraseSendSheet != sheetId) flushErase(sink)
        eraseSendSheet = sheetId
        id?.let { eraseIds += it }
        dab?.forEach { eraseDabs += it }
        val now = SystemClock.uptimeMillis()
        if (force || now - eraseSentAt >= 50) flushErase(sink)
    }

    private fun flushErase(sink: LiveSink) {
        val sheet = eraseSendSheet ?: return
        if (eraseIds.isNotEmpty() || eraseDabs.isNotEmpty()) sink.erase(sheet, eraseIds.toList(), eraseDabs.toFloatArray())
        eraseIds.clear(); eraseDabs.clear()
        eraseSentAt = SystemClock.uptimeMillis()
    }

    /** Someone else erasing (a guest): their hidden strokes vanish here at once. */
    fun remoteErase(sheetId: String, ids: List<String>) {
        val st = model?.sheets?.get(sheetId) ?: return
        if (ids.isEmpty()) return
        st.hidden.addAll(ids)
        st.invalidateNode()
        invalidate()
    }

    private fun endErase(m: NotebookModel, p: Placed) {
        live?.let { flushErase(it) }
        if (eraseClip != null) {
            val path = erasePath.toFloatArray()
            erasePath.clear()
            // Keep hiding the erased area until the cut strokes are back — unless the next swipe
            // began meanwhile (the core busy with a dense page): its clip stays, else the rest of
            // it erased whole strokes and its first dabs were never applied.
            val mine = eraseClip
            val tapes = m.sheets[p.sheetId]?.let { st -> st.tapes.mapNotNullTo(HashSet()) { t -> t.id.takeIf { it in st.hidden } } } ?: emptySet()
            m.eraseArea(p.sheetId, path, tapes) { if (eraseClip === mine) { eraseClip = null; eraseSheet = null }; invalidate() }
        } else {
            m.commitErase(p.sheetId)
            eraseSheet = null
        }
    }

    /** An eraser gesture taken back: nothing it covered is erased. */
    private fun cancelErase(m: NotebookModel, p: Placed) {
        if (eraseClip != null) { eraseClip = null; erasePath.clear() }
        m.sheets[p.sheetId]?.let { st -> if (st.hidden.isNotEmpty()) { st.hidden.clear(); st.invalidateNode() } }
        eraseSheet = null
        invalidate()
    }

    private fun eraseAt(p: Placed, lx: Float, ly: Float, r: Float) {
        val st = model?.sheets?.get(p.sheetId) ?: return
        var any = false
        for (s in st.strokes) {
            if (s.id in st.hidden) continue
            if (lx < s.bounds.left - r || lx > s.bounds.right + r || ly < s.bounds.top - r || ly > s.bounds.bottom + r) continue
            if (polygonNear(s.outline, lx, ly, r)) { st.hidden += s.id; any = true; queueErase(p.sheetId, s.id, null) }
        }
        if (any) st.invalidateNode()
        if (eraseTapes(st, lx, ly, r) || any) invalidate()
    }

    // --- lasso ---------------------------------------------------------------------------------

    /** The lasso (world coordinates) let go: what it caught on every page it crossed. */
    private fun finishLasso(m: NotebookModel) {
        val poly = lasso.toFloatArray()
        lasso.clear()
        fun local(p: Placed) = FloatArray(poly.size) { i -> poly[i] - if (i % 2 == 0) p.rect.left else p.rect.top }
        val pages = board?.let { listOf(it) } ?: m.placed
        // A tap: the image under the pen.
        if (poly.size < 6 || polyExtent(poly) < 4f) {
            val wx = poly.getOrNull(0) ?: return; val wy = poly.getOrNull(1) ?: return
            // A board has no edge: a tap anywhere on it counts (its frame cut off what lay outside).
            val p = board ?: pages.firstOrNull { it.rect.contains(wx, wy) } ?: return
            val st = m.sheets[p.sheetId] ?: return
            val tx0 = wx - p.rect.left; val ty0 = wy - p.rect.top
            // The stroke under it first (a shape, a line, a label written on a graph: ink lies on
            // top): tapped, it is selected with its grips.
            val r = 10f * density / scale
            st.strokes.lastOrNull { it.id !in st.hidden && RectF(it.bounds).apply { inset(-r, -r) }.contains(tx0, ty0) && polygonNear(it.outline, tx0, ty0, r) }?.let { s ->
                selectStrokes(p.sheetId, listOf(s))
                return
            }
            // Else the image or coordinate system there.
            st.images.lastOrNull { onImage(it, tx0, ty0) }?.let { im ->
                selection = Selection(p.sheetId, setOf(im.id), turnedBox(im))
                selDx = 0f; selDy = 0f; selScale = 1f
                listener?.onSelectionChanged(selection)
            }
            return
        }
        val area = RectF(poly[0], poly[1], poly[0], poly[1])
        for (i in poly.indices step 2) area.union(poly[i], poly[i + 1])
        if (Settings.selectMode == "snip") {
            // A screenshot comes from one page: the one the box covers most.
            val p = pages.filter { RectF.intersects(it.rect, area) }.maxByOrNull { val r = RectF(it.rect); if (r.intersect(area)) r.width() * r.height() else 0f } ?: return
            val st = m.sheets[p.sheetId] ?: return
            val r = RectF(area).apply { offset(-p.rect.left, -p.rect.top) }
            r.intersect(0f, 0f, p.rect.width(), p.rect.height())
            if (r.width() > 4f && r.height() > 4f) {
                // For a friend: to who asked for it, not to the clipboard.
                val to = cutFor
                if (to == null) snip(m, p, st, r) else { cutFor = null; snip(m, p, st, r) { bmp -> to(p, r, bmp) } }
            }
            return
        }
        val parts = ArrayList<Selection>()
        for (p in pages) {
            if (board == null && !RectF.intersects(p.rect, area)) continue
            val st = m.sheets[p.sheetId] ?: continue
            val lp = local(p)
            val ids = HashSet<String>()
            val b = RectF()
            // Images whose middle lies inside; a coordinate system mostly inside (its middle and
            // three corners), so circling a label written on it takes the label, not the graph.
            for (im in st.images) {
                val q = uniffi.n0te_ffi.turnedCorners(im.x, im.y, im.w, im.h, im.angle, true)
                val corners = if (im.plot == null) 4 else (0 until 4).count { pointInPolygon(q[2 * it], q[2 * it + 1], lp) }
                if (pointInPolygon(im.x + im.w / 2, im.y + im.h / 2, lp) && corners >= 3) {
                    ids += im.id
                    val r = turnedBox(im)
                    if (b.isEmpty) b.set(r) else b.union(r)
                }
            }
            // Text boxes and tapes whose middle lies inside (core lasso_objects' rule).
            for (t in st.texts) {
                if (t.id == BODY_ID) continue
                val (mx, my) = TextBoxes.middle(t)
                if (pointInPolygon(mx, my, lp)) { ids += t.id; val r = TextBoxes.bounds(t); if (b.isEmpty) b.set(r) else b.union(r) }
            }
            for (t in st.tapes) {
                if (pointInPolygon((t.x0 + t.x1) / 2, (t.y0 + t.y1) / 2, lp)) {
                    ids += t.id
                    val r = RectF(minOf(t.x0, t.x1) - t.w / 2, minOf(t.y0, t.y1) - t.w / 2, maxOf(t.x0, t.x1) + t.w / 2, maxOf(t.y0, t.y1) + t.w / 2)
                    if (b.isEmpty) b.set(r) else b.union(r)
                }
            }
            // A page full of handwriting is thousands of outline edges: tested on the lasso's grid,
            // strokes beside its box not at all.
            val mask = LassoMask(lp)
            val box = RectF(area).apply { offset(-p.rect.left, -p.rect.top) }
            for (s in st.strokes) {
                val n = s.outline.size / 2
                if (n == 0 || !RectF.intersects(s.bounds, box)) continue
                // Half of it inside (a straight line: a quarter, core lasso_share), measured along
                // its length (not by its points: a line drawn as a shape has most of them packed
                // at its round ends).
                var inLen = 0f; var allLen = 0f
                for (i in 0 until n) {
                    val j = (i + 1) % n
                    val x0 = s.outline[2 * i]; val y0 = s.outline[2 * i + 1]; val x1 = s.outline[2 * j]; val y1 = s.outline[2 * j + 1]
                    val l = hypot(x1 - x0, y1 - y0)
                    allLen += l
                    if (mask.contains((x0 + x1) / 2, (y0 + y1) / 2)) inLen += l
                }
                val share = if (s.ends.size >= 9) uniffi.n0te_ffi.lassoShare(hypot(s.ends[4] - s.ends[0], s.ends[5] - s.ends[1]), s.ends[8]) else 0.5f
                val inside = if (allLen > 0.5f) inLen >= allLen * share else mask.contains(s.outline[0], s.outline[1])
                if (inside) { ids += s.id; if (b.isEmpty) b.set(s.bounds) else b.union(s.bounds) }
            }
            if (ids.isNotEmpty()) parts += Selection(p.sheetId, ids, b)
        }
        if (parts.isEmpty()) return
        selection = Selection(parts[0].sheetId, parts[0].ids, parts[0].bounds, parts.drop(1))
        selDx = 0f; selDy = 0f; selScale = 1f
        listener?.onSelectionChanged(selection)
    }

    private fun hitSelection(x: Float, y: Float): Action {
        val sel = selection ?: return Action.NONE
        val p = placedFor(sel.sheetId) ?: return Action.NONE
        if (!sel.multi) selEnds?.let { e ->
            for (i in 0..1) {
                val sx = (p.rect.left + e[2 * i]) * scale + tx; val sy = (p.rect.top + e[2 * i + 1]) * scale + ty
                if (hypot(x - sx, y - sy) < 22f * density) { endWhich = i; endX = e[2 * i]; endY = e[2 * i + 1]; endTurning = false; endSnapDeg = null; return Action.END_SEL }
            }
        }
        val b = selectionRectWorld(sel)
        // On what is selected: it moves (however small it is, the grips sit outside it). One
        // turned thing: on it as it lies (its grips may lie in the box around it).
        val frame = if (sel.multi) null else selFrame(sel)
        val inside = selUnion(sel).apply { offset(selDx, selDy) }
        if (frame?.contains(toWorldX(x) - p.rect.left - selDx, toWorldY(y) - p.rect.top - selDy) ?: inside.contains(toWorldX(x), toWorldY(y))) return Action.MOVE_SEL
        if (!sel.multi && selEnds == null) {
            // One page: the grips around the box (and the turning one above it).
            val grips = grips(sel, p)
            val near = grips.indices.filter { grips[it] != null }.minByOrNull { val g = grips[it]!!; hypot(x - (g.x * scale + tx), y - (g.y * scale + ty)) }
            if (near != null) {
                val g = grips[near]!!
                if (hypot(x - (g.x * scale + tx), y - (g.y * scale + ty)) < 22f * density) { startGrip(sel, p, near); return Action.GRIP_SEL }
            }
        }
        val sx = b.right * scale + tx; val sy = b.bottom * scale + ty
        if (sel.multi && hypot(x - sx, y - sy) < HANDLE_PX * 2.5f) return Action.SCALE_SEL
        val wx = toWorldX(x); val wy = toWorldY(y)
        if (frame != null) return if (frame.grown(selPad()).contains(wx - p.rect.left - selDx, wy - p.rect.top - selDy)) Action.MOVE_SEL else Action.NONE
        return if (b.contains(wx, wy)) Action.MOVE_SEL else Action.NONE
    }

    private fun startSelDrag() {
        val sel = selection ?: return
        selDx = 0f; selDy = 0f; selScale = 1f
        for (part in sel.parts) model?.state(part.sheetId)?.let { it.floating = part.ids; it.invalidateNode() }
    }

    /** A line's end let go: turn and stretch the stroke about its other end (width kept). */
    private fun finishEndDrag() {
        val sel = selection ?: return
        val m = model ?: return
        val e = selEnds ?: return
        val ax = if (endWhich == 0) e[2] else e[0]; val ay = if (endWhich == 0) e[3] else e[1]
        val ox = (if (endWhich == 0) e[0] else e[2]) - ax; val oy = (if (endWhich == 0) e[1] else e[3]) - ay
        val nx = endX - ax; val ny = endY - ay
        val d = ox * ox + oy * oy
        val done = { m.state(sel.sheetId).let { it.floating = emptySet(); it.invalidateNode() }; invalidate() }
        if (d < 0.01f || hypot(nx - ox, ny - oy) < 0.5f || hypot(nx, ny) < 2f) { done(); return }
        val re = (nx * ox + ny * oy) / d
        val im = (ny * ox - nx * oy) / d
        m.spin(sel.sheetId, sel.ids, ax, ay, re, im) {
            m.state(sel.sheetId).floating = emptySet()
            // The selection follows the stroke's new shape (its bounds, its ends).
            val nb = m.sheets[sel.sheetId]?.strokes?.firstOrNull { it.id in sel.ids }?.bounds?.let { RectF(it) } ?: sel.bounds
            if (selection === sel) {
                selection = Selection(sel.sheetId, sel.ids, nb)
                listener?.onSelectionChanged(selection)
            }
            invalidate()
        }
    }

    private fun finishSelDrag() {
        val sel = selection ?: return
        val m = model ?: return
        var dx = selDx; var dy = selDy; val k = selScale
        if (abs(dx) < 0.5f && abs(dy) < 0.5f && abs(k - 1f) < 0.01f) {
            for (part in sel.parts) m.state(part.sheetId).let { it.floating = emptySet(); it.invalidateNode() }
            invalidate()
            return
        }
        if (sel.multi) {
            // Every page's part moves and scales about the same point; each stays on its page.
            val u = selUnion(sel)
            val moved = ArrayList<Selection>()
            var left = sel.parts.size
            for (part in sel.parts) {
                val p = placedFor(part.sheetId)
                if (p == null) { left--; continue }
                val ox = u.left - p.rect.left; val oy = u.top - p.rect.top
                val b = part.bounds
                val nb = RectF(ox + (b.left - ox) * k + dx, oy + (b.top - oy) * k + dy, ox + (b.right - ox) * k + dx, oy + (b.bottom - oy) * k + dy)
                m.transform(part.sheetId, part.ids, dx, dy, k, ox, oy) {
                    m.state(part.sheetId).let { it.floating = emptySet(); it.invalidateNode() }
                    moved += Selection(part.sheetId, part.ids, nb)
                    // Another selection made meanwhile (the core was busy) stays.
                    if (--left == 0 && selection === sel) {
                        val order = sel.parts.map { it.sheetId }
                        val parts = moved.sortedBy { order.indexOf(it.sheetId) }
                        selection = Selection(parts[0].sheetId, parts[0].ids, parts[0].bounds, parts.drop(1))
                        selDx = 0f; selDy = 0f; selScale = 1f
                        listener?.onSelectionChanged(selection)
                        invalidate()
                    }
                }
            }
            return
        }
        // A coordinate system moved on squared paper lands on the squares (its axes on lines).
        val plot = m.sheets[sel.sheetId]?.images?.firstOrNull { it.id in sel.ids && it.plot != null }
        val grid = placedFor(sel.sheetId)?.spec?.takeIf { it.background == uniffi.n0te_ffi.FfiBackground.GRID && it.spacing > 2f }
        if (plot != null && sel.ids.size == 1 && grid != null && abs(k - 1f) < 0.01f) {
            val u = grid.spacing
            dx = Math.round((plot.x + dx) / u) * u - plot.x
            dy = Math.round((plot.y + dy) / u) * u - plot.y
        }
        // Dropped onto another page: the strokes move there.
        val src = placedFor(sel.sheetId)
        val moved = src?.let { selectionRectWorld(sel) }
        val dst = if (board == null && moved != null) m.placed.firstOrNull { it.rect.contains(moved.centerX(), moved.centerY()) } else null
        val st0 = m.sheets[sel.sheetId]
        val boxesOnly = st0 != null && (st0.texts.any { it.id in sel.ids } || st0.tapes.any { it.id in sel.ids })
        if (src != null && dst != null && dst.sheetId != sel.sheetId && !boxesOnly) {
            m.moveStrokes(sel.sheetId, dst.sheetId, sel.ids, dx, dy, k, sel.bounds.left, sel.bounds.top, src.rect.left - dst.rect.left, src.rect.top - dst.rect.top) { added ->
                selectStrokes(dst.sheetId, added)
            }
            return
        }
        m.transform(sel.sheetId, sel.ids, dx, dy, k, sel.bounds.left, sel.bounds.top) {
            if (selection !== sel) return@transform invalidate()
            val nb = RectF(sel.bounds.left + dx, sel.bounds.top + dy, sel.bounds.left + dx + sel.bounds.width() * k, sel.bounds.top + dy + sel.bounds.height() * k)
            selection = Selection(sel.sheetId, sel.ids, nb)
            selDx = 0f; selDy = 0f; selScale = 1f
            listener?.onSelectionChanged(selection)
            invalidate()
        }
    }

    companion object {
        /** The bar as the last view knew it: the next one opens right at once. */
        private val lastBar = RectF()
        /** [AxisDrag.axis] where a page graph's axes cross: the picture moves with the pen. */
        private const val CROSS = 3
        const val PALM_MM = 30f
        const val HOVER_GRACE_MS = 300L
        const val ERASER_PX = 44f
        const val HANDLE_PX = 9f
        const val MARGIN_PT = 40f
        const val HANDLE_R = 15f
        /** Room (dp) above a web page full screen for its bar. */
        const val WEB_BAR_DP = 56f
        /** A line's end dragged this far (dp) across the line turns it (closer, only its length changes). */
        const val END_TURN_DP = 28f
        /** The biggest layer a selection gets (pixels a side, pixels in all: 32 MB). */
        const val SEL_LAYER_MAX = 4096
        const val SEL_LAYER_PIXELS = 8L shl 20
        const val KIND_PENCIL = 1
        /** A filled area (the paint bucket; core ink KIND_FILL). */
        const val KIND_FILL = 3
        /** The zoom counts as resting this long after it last changed (the ink's tiles are then drawn at it). */
        const val ZOOM_REST_MS = 220L
        const val LAYOUT_ANIM_MS = 300f
        /** The magnifier strip's height (share of the view) and its "move on" part (share of its width). */
        const val LOUPE_H = 0.3f
        const val LOUPE_ADVANCE = 0.22f
        /** A pen down and up within this long without moving is a tap (moves the writing pad on, places its frame). */
        const val TAP_MS = 450L
        /** A long live stroke's pieces: samples per piece, and how far the next goes back over it. */
        const val LIVE_CHUNK = 128
        const val LIVE_OVERLAP = 4
        /** One millimetre in page points. */
        const val MM = 72f / 25.4f
        /** Where the line one writes on sits in the frame (share of its height from the top). */
        const val LOUPE_BASELINE = 0.72f
        const val LASER_RED = 0xFFFF3B30.toInt()
        /** How long a finished stroke from elsewhere shows when its stored stroke doesn't come. */
        /**
         * How long a finished stroke from elsewhere shows when its stored stroke doesn't come: a
         * safety net only (a scribble that is cancelled goes at once, a stored one replaces it).
         * At 3 s, writing that was stored late (a guest behind the laptop, a slow link) showed
         * only its last few letters.
         */
        const val REMOTE_DONE_MS = 60_000L
        /** The laser dot's radius (dp; core laser Style). */
        const val LASER_DOT = 4.5f
        /** Width of a group title's fold button (points). */
        const val FOLD_W = 30f
        const val DOUBLE_TAP_MS = 300L
        /** A finger resting this long opens the hold menu. */
        const val HOLD_MS = 500L
        const val RULER_LEN = 560f
        const val RULER_W = 56f

        fun normPressure(p: Float, stylus: Boolean) = if (stylus) p.coerceIn(0.05f, 1f) else 0.5f

        fun segDist(px: Float, py: Float, ax: Float, ay: Float, bx: Float, by: Float): Float {
            val dx = bx - ax; val dy = by - ay
            val l2 = dx * dx + dy * dy
            val t = if (l2 < 1e-6f) 0f else (((px - ax) * dx + (py - ay) * dy) / l2).coerceIn(0f, 1f)
            return hypot(px - (ax + t * dx), py - (ay + t * dy))
        }

        fun pointInPolygon(x: Float, y: Float, poly: FloatArray): Boolean {
            val n = poly.size / 2
            var inside = false
            var j = n - 1
            for (i in 0 until n) {
                val xi = poly[2 * i]; val yi = poly[2 * i + 1]; val xj = poly[2 * j]; val yj = poly[2 * j + 1]
                if ((yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside
                j = i
            }
            return inside
        }

        /** The eraser circle touches the filled outline polygon. */
        fun polygonNear(poly: FloatArray, x: Float, y: Float, r: Float): Boolean {
            if (pointInPolygon(x, y, poly)) return true
            val n = poly.size / 2
            for (i in 0 until n) {
                val j = (i + 1) % n
                if (segDist(x, y, poly[2 * i], poly[2 * i + 1], poly[2 * j], poly[2 * j + 1]) <= r) return true
            }
            return false
        }

    }
}

/** A stroke's line style, in its kind byte (core ink: the base kind in the low 4 bits, the dash in bits 4–5). */
object LineStyle {
    val NAMES = listOf("Durchgezogen", "Gestrichelt", "Gepunktet", "Strich-Punkt")
    /** As said after a change: "3 Striche gestrichelt". */
    val DONE = listOf("durchgezogen", "gestrichelt", "gepunktet", "strichpunktiert")
    fun dashOf(kind: Int): Int = (kind shr 4) and 3
    /** Pen strokes and fills can have a line; pencil and marker strokes only draw solid. */
    fun dashable(kind: Int): Boolean = (kind and 0x0F).let { it == 0 || it == 3 }
}
