package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.Window
import android.widget.FrameLayout
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiRole
import uniffi.n0te_ffi.FfiWebInput
import uniffi.n0te_ffi.webFit
import uniffi.n0te_ffi.webFrameOk
import uniffi.n0te_ffi.webTextMax
import uniffi.n0te_ffi.webNextShot
import uniffi.n0te_ffi.webShot
import uniffi.n0te_ffi.webTextPieces
import uniffi.n0te_ffi.webTilesOk
import uniffi.n0te_ffi.webInside
import uniffi.n0te_ffi.webToPage

/**
 * The browser pane shared with guests (0.48), pure parts (tested on the JVM): a guest's touch on
 * the picture as input for the owner's page, keys both ways, the input's names. The geometry
 * and the pace come from the core (`webshare`, the same on every device).
 */
object WebInputs {
    /** A finger on the picture shown at [shown] (x, y, w, h px) as input for a [w]×[h] page; a touch starting beside the picture is none. */
    fun pointer(phase: String, x: Float, y: Float, shown: List<Float>, w: Int, h: Int): FfiWebInput? {
        if (phase == "cancel" || (phase == "down" && !webInside(x, y, shown))) return null
        val p = webToPage(x, y, shown, w.toUInt(), h.toUInt())
        return FfiWebInput.Pointer(phase, p[0], p[1], "left", 0u)
    }

    /** The phase of a touch's action ("down", "move", "up", "cancel"), or null for others. */
    fun phase(action: Int): String? = when (action) {
        MotionEvent.ACTION_DOWN -> "down"
        MotionEvent.ACTION_MOVE -> "move"
        MotionEvent.ACTION_UP -> "up"
        MotionEvent.ACTION_CANCEL -> "cancel"
        else -> null
    }

    /** The owner's side: a touch action for a phase. */
    fun action(phase: String): Int = when (phase) {
        "down" -> MotionEvent.ACTION_DOWN
        "move" -> MotionEvent.ACTION_MOVE
        "up" -> MotionEvent.ACTION_UP
        else -> MotionEvent.ACTION_CANCEL
    }

    private val KEYS = listOf(
        "Enter" to KeyEvent.KEYCODE_ENTER, "Backspace" to KeyEvent.KEYCODE_DEL, "Delete" to KeyEvent.KEYCODE_FORWARD_DEL,
        "Tab" to KeyEvent.KEYCODE_TAB, "Escape" to KeyEvent.KEYCODE_ESCAPE, "ArrowLeft" to KeyEvent.KEYCODE_DPAD_LEFT,
        "ArrowRight" to KeyEvent.KEYCODE_DPAD_RIGHT, "ArrowUp" to KeyEvent.KEYCODE_DPAD_UP, "ArrowDown" to KeyEvent.KEYCODE_DPAD_DOWN,
        "Home" to KeyEvent.KEYCODE_MOVE_HOME, "End" to KeyEvent.KEYCODE_MOVE_END, "PageUp" to KeyEvent.KEYCODE_PAGE_UP,
        "PageDown" to KeyEvent.KEYCODE_PAGE_DOWN,
    )

    /** Android's key code of a named key ("Enter", "ArrowLeft", …), or 0. */
    fun keyCode(name: String): Int = KEYS.firstOrNull { it.first == name }?.second ?: 0

    /** The name of a key code, or null when it isn't one of the named keys. */
    fun keyName(code: Int): String? = KEYS.firstOrNull { it.second == code }?.first

    /** Modifier bits (1 Shift, 2 Ctrl, 4 Alt, 8 Meta) of a key event's meta state, and back. */
    fun mods(meta: Int): UInt = ((if (meta and KeyEvent.META_SHIFT_ON != 0) 1 else 0) or (if (meta and KeyEvent.META_CTRL_ON != 0) 2 else 0) or
        (if (meta and KeyEvent.META_ALT_ON != 0) 4 else 0) or (if (meta and KeyEvent.META_META_ON != 0) 8 else 0)).toUInt()
    fun meta(mods: UInt): Int = (if (mods and 1u != 0u) KeyEvent.META_SHIFT_ON else 0) or (if (mods and 2u != 0u) KeyEvent.META_CTRL_ON else 0) or
        (if (mods and 4u != 0u) KeyEvent.META_ALT_ON else 0) or (if (mods and 8u != 0u) KeyEvent.META_META_ON else 0)

    /**
     * A hardware key on the guest's side as input, pressed ([down]) or let go: named keys as
     * keys, a letter with Ctrl / ⌘ as a shortcut, other letters as text when pressed; null for
     * what isn't any of them.
     */
    fun fromKey(code: Int, char: Int, meta: Int, down: Boolean): FfiWebInput? {
        val m = mods(meta)
        keyName(code)?.let { return FfiWebInput.Key(it, down, m) }
        if (char == 0) return null
        val c = String(Character.toChars(char))
        return if (m and 10u != 0u) FfiWebInput.Key(c.lowercase(), down, m) else if (down) FfiWebInput.Text(c) else null
    }

    /** A key pressed and let go (the bar's Enter and Backspace). */
    fun press(key: String): List<FfiWebInput> = listOf(FfiWebInput.Key(key, true, 0u), FfiWebInput.Key(key, false, 0u))

    /** Whether the page's focus is somewhere text can be typed (run in the page; "true" or "false"). */
    const val FIELD_JS = "(()=>{const a=document.activeElement;return !!a&&(a.isContentEditable||/^(INPUT|TEXTAREA|SELECT)\$/.test(a.tagName))})()"

    /** How long the badge says who typed after their last key (ms). */
    const val TYPING_MS = 2500L

    /** Input that is typing (keys and text), not pointing: who sent it is shown. */
    fun typing(input: FfiWebInput): Boolean = input is FfiWebInput.Text || input is FfiWebInput.Key

    /** The shared page's badge: "Geteilt", or who types in it right now ("Mia tippt"). */
    fun badge(typing: String?): String = if (typing.isNullOrBlank()) "Geteilt" else "$typing tippt"

    /** The bar's short form of who shares and where: "geteilt von Alex · example.org". */
    fun caption(owner: String, url: String): String = listOf(if (owner.isBlank()) "geteilt" else "geteilt von $owner", WebLinks.shown(url)).filter { it.isNotBlank() }.joinToString(" · ")

    /** A picture from the owner may be decoded: a JPEG (its header read first) of a sane size (core `frame_ok`). */
    fun frameFits(mime: String?, w: Int, h: Int, size: Int): Boolean =
        mime == "image/jpeg" && w > 0 && h > 0 && webFrameOk(w.toUInt(), h.toUInt(), size.toULong())

    /** What the bar's field takes at most (the owner drops longer texts). */
    val textMax: Int by lazy { webTextMax().toInt() }

    /** What the bar's field takes at most: a paste, sent in pieces of [textMax]. */
    const val PASTE_MAX = 4096
}

/**
 * At most [max] things waiting for the main thread (a guest's input, pictures): more are
 * dropped, so a flood can't pile up there. [take] before posting, [done] when it runs.
 */
class Backlog(private val max: Int) {
    private val n = java.util.concurrent.atomic.AtomicInteger()
    fun take(): Boolean {
        if (n.incrementAndGet() > max) { n.decrementAndGet(); return false }
        return true
    }
    fun done() { n.decrementAndGet() }
    val waiting: Int get() = n.get()
}

/**
 * Shares a [WebPane]'s page with the notebook's guests: tells the sync engine what is shared
 * (address, title, the view's size, again when they change), sends pictures of the page while
 * it changes (the core's pace: up to thirty a second, rough while it moves and sharp once it
 * rests, a refresh every two seconds; at most 1280 px wide, JPEG; one the same as the last isn't
 * sent) and puts guests' input into the page as
 * touches, wheel turns, keys and text. The engine sends each guest only the newest picture, so
 * a slow one gets fewer. Main thread.
 */
class WebSharer(private val pane: WebPane, val notebook: String, private val window: Window) {
    /** Who typed into the page a moment ago (a guest's name: the badge says "… tippt"), or null. */
    var typist by mutableStateOf<String?>(null)
        private set
    /** Guests with write rights may type ("Gäste dürfen tippen", on by default): off, their keys and text are dropped (clicks and scrolling still go). */
    var guestsType by mutableStateOf(true)
    private var typedAt = 0L
    /** The guest whose press came last, and whether it put the page's focus into a field (theirs). */
    private var pressedBy = ""
    private var guestField = false
    /** The state last told to the viewers. */
    private var told: Triple<Boolean, String, String>? = null
    private var lastAt = -1L
    private var busy = false
    private var roughLast = false
    private var lastHash = 0
    private var announced: List<Any>? = null
    private var running = false
    private var downAt = 0L
    private val tick = object : Runnable {
        override fun run() {
            if (!running) return
            step()
            // (On the main thread, not on the page's view: a tab not shown runs no posts.)
            N0te.main.postDelayed(this, 16)
        }
    }

    fun start() {
        if (running) return
        running = true
        pane.dirty = true
        N0te.main.post(tick)
    }

    fun stop() {
        if (!running) return
        running = false
        N0te.main.removeCallbacks(tick)
        SyncHub.webShare(notebook, null)
    }

    private fun step() {
        val w = pane.web
        if (w.width < 8 || w.height < 8) return
        // What is shared: told again when the address, the title or the size changed.
        val now = listOf(pane.url, pane.title, w.width, w.height)
        if (now != announced) {
            announced = now
            SyncHub.webShare(notebook, WebPage(pane.url, pane.title, w.width, w.height))
        }
        tellState()
        val t = SystemClock.uptimeMillis()
        // Rough while the page moves (smaller, more compressed: keeps up), sharp once it rests.
        val shot = webNextShot(if (lastAt < 0) -1 else t - lastAt, pane.dirty, busy, roughLast) ?: return
        val rough = shot == "rough"
        roughLast = rough
        pane.dirty = false
        busy = true
        pane.capture(window) { bmp ->
            if (bmp == null || !running) { bmp?.recycle(); busy = false; return@capture }
            N0te.io.execute {
                val size = webShot(bmp.width.toUInt(), bmp.height.toUInt(), rough)
                val img = if (size[0].toInt() != bmp.width) Bitmap.createScaledBitmap(bmp, size[0].toInt(), size[1].toInt(), true) else bmp
                val out = java.io.ByteArrayOutputStream()
                img.compress(Bitmap.CompressFormat.JPEG, size[2].toInt(), out)
                val jpeg = out.toByteArray()
                val hash = jpeg.contentHashCode()
                val changed = hash != lastHash
                if (changed) SyncHub.engine?.let { e -> runCatching { e.webFrame(notebook, img.width.toUInt(), img.height.toUInt(), jpeg) } }
                if (img !== bmp) img.recycle()
                bmp.recycle()
                N0te.main.post { busy = false; lastAt = SystemClock.uptimeMillis(); if (changed) lastHash = hash }
            }
        }
    }

    /** A guest's input goes in: not their keys and text while typing is off. */
    fun takes(input: FfiWebInput): Boolean = guestsType || !WebInputs.typing(input)

    /** Guest [name] typed: the badge says so for [WebInputs.TYPING_MS]. */
    fun typing(name: String) {
        val at = SystemClock.uptimeMillis()
        typedAt = at
        typist = name
        N0te.main.postDelayed({ if (typedAt == at) typist = null }, WebInputs.TYPING_MS)
    }

    /** A guest's ([guest]) input (checked and made safe by the engine) into the page, as theirs (this tablet's keyboard stays away). */
    fun inject(guest: String, input: FfiWebInput) {
        val down = input is FfiWebInput.Pointer && input.phase == "down"
        if (down) { pressedBy = guest; guestField = false }
        pane.asGuest(down) { put(input) }
        // A tap: did it put the focus into a field? (Then the guest's own keyboard comes up.)
        if (input is FfiWebInput.Pointer && input.phase == "up") pane.web.postDelayed({
            pane.web.evaluateJavascript(WebInputs.FIELD_JS) { r -> guestField = r == "true" && pane.guestFocus }
        }, 150)
    }

    /** Tells the viewers what changed: guests may type, whose field has the focus, who typed. */
    private fun tellState() {
        val now = Triple(guestsType, if (guestField && pane.guestFocus) pressedBy else "", typist ?: "")
        if (now == told) return
        told = now
        SyncHub.webState(notebook, now.first, now.second, now.third)
    }

    private fun put(input: FfiWebInput) {
        val w = pane.web
        val now = SystemClock.uptimeMillis()
        when (input) {
            is FfiWebInput.Pointer -> {
                // Touch semantics: a tap clicks, a drag scrolls; the mouse hovering does nothing here.
                if (input.button == "none") return
                val action = WebInputs.action(input.phase)
                fun touch(a: Int) {
                    val ev = MotionEvent.obtain(downAt, now, a, input.x, input.y, 0)
                    ev.source = InputDevice.SOURCE_TOUCHSCREEN
                    w.dispatchTouchEvent(ev)
                    ev.recycle()
                }
                if (action == MotionEvent.ACTION_DOWN) {
                    // The last one never lifted (its end was lost): given up first.
                    if (downAt != 0L) touch(MotionEvent.ACTION_CANCEL)
                    downAt = now
                }
                // A move or lift without a down (it came before sharing began): nothing.
                if (downAt == 0L) return
                touch(action)
                if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) downAt = 0L
            }
            is FfiWebInput.Wheel -> {
                val vc = ViewConfiguration.get(w.context)
                val props = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_MOUSE })
                val coords = arrayOf(MotionEvent.PointerCoords().apply {
                    x = input.x; y = input.y
                    setAxisValue(MotionEvent.AXIS_VSCROLL, -input.dy / vc.scaledVerticalScrollFactor)
                    setAxisValue(MotionEvent.AXIS_HSCROLL, input.dx / vc.scaledHorizontalScrollFactor)
                })
                val ev = MotionEvent.obtain(now, now, MotionEvent.ACTION_SCROLL, 1, props, coords, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_MOUSE, 0)
                w.dispatchGenericMotionEvent(ev)
                ev.recycle()
            }
            is FfiWebInput.Key -> {
                val meta = WebInputs.meta(input.mods)
                val code = WebInputs.keyCode(input.key).takeIf { it != 0 }
                    ?: KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD).getEvents(input.key.toCharArray())?.firstOrNull { it.action == KeyEvent.ACTION_DOWN }?.keyCode
                    ?: return
                w.requestFocus()
                w.dispatchKeyEvent(KeyEvent(now, now, if (input.down) KeyEvent.ACTION_DOWN else KeyEvent.ACTION_UP, code, 0, meta))
            }
            is FfiWebInput.Text -> type(input.text)
        }
    }

    /** Text as key presses where the keyboard map has them, else inserted at the page's cursor. */
    private fun type(text: String) {
        val w = pane.web
        w.requestFocus()
        val events = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD).getEvents(text.toCharArray())
        if (events != null) events.forEach { w.dispatchKeyEvent(it) }
        else w.evaluateJavascript("document.execCommand('insertText', false, ${org.json.JSONObject.quote(text)})", null)
    }
}

/** What a shared page is (as SyncHub tells the engine). */
data class WebPage(val url: String, val title: String, val w: Int, val h: Int)

/**
 * A page the owner shares, beside the notebook on a guest's tablet: the live picture (drawn as
 * large as fits), the owner's address and title for the bar, and with write rights touches, the
 * keyboard and the bar's text field going into the owner's page. Read-only guests just watch.
 */
class SharedPage(context: Context, var notebook: String, var id: ULong) {
    var url by mutableStateOf("")
    var title by mutableStateOf("")
    var owner by mutableStateOf("")
    var w = 1
    var h = 1
    /** The guest may use the page (write rights). */
    var write by mutableStateOf(false)
    /** Its place in the split: 0 left (top when upright), 1 right (bottom). */
    var slot = 1
    /** A picture arrived (the bar says "Warte auf das Bild" until then). */
    var pictured by mutableStateOf(false)
    /** The owner lets guests type (else the bar has no field), who typed a moment ago (a name or ""). */
    var typing by mutableStateOf(true)
    var typist by mutableStateOf("")
    /** The owner says our tap put the page's focus into a field: the bar's field takes the keys (counts up each time). */
    var fieldAsks by mutableIntStateOf(0)
    /** Marking the owner's page with the pen (write rights; WebMarks.kt), while on; how it marks. */
    var marking by mutableStateOf<Marking?>(null)
        private set
    var markKind by mutableStateOf("marker")
    var markColour by mutableIntStateOf(WebMarks.colours[0])
    /** Only the pen marks ("Nur Stift"; the activity sets it): a finger scrolls the page then. */
    var penOnly = true

    fun mark(on: Boolean) {
        marking = if (on && write) Marking(markKind, markColour) else null
        view.invalidate()
    }

    fun markLook(kind: String = markKind, colour: Int = markColour) {
        markKind = kind; markColour = colour
        marking?.let { it.kind = kind; it.colour = colour }
    }

    /** Marks to the owner (write rights only). */
    fun sendMarks(marks: List<uniffi.n0te_ffi.FfiWebMark>) {
        if (write) marks.forEach { SyncHub.webMark(notebook, it) }
    }

    /** The owner's state of the page (see [SyncHub.webState]). */
    fun state(typing: Boolean, field: String, typist: String) {
        this.typing = typing
        this.typist = typist
        if (typing && field.isNotEmpty() && field == SyncHub.me) fieldAsks++
    }

    val view = PictureView(context)
    /** What the split lays out: the room for the bar at the top ([topRoom]), the picture. */
    val container = FrameLayout(context).apply {
        addView(view, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
    }

    fun topRoom(px: Int) {
        val p = px.coerceAtLeast(0)
        if (container.paddingTop != p) container.setPadding(0, p, 0, 0)
    }

    fun background(color: Int) = container.setBackgroundColor(color)

    /** The announcement (again: the address, title or size changed). */
    fun update(url: String, title: String, owner: String, w: Int, h: Int) {
        this.url = url; this.title = title; this.owner = owner; this.w = w.coerceAtLeast(1); this.h = h.coerceAtLeast(1)
    }

    /** Pictures are painted in order on a thread of their own; the picture so far is [canvas] (that thread's only). */
    private val painter = java.util.concurrent.Executors.newSingleThreadExecutor()
    private var canvas: Bitmap? = null
    private var canvasSeq = -1L
    /** The newest whole picture that came (older work is skipped). */
    @Volatile private var latestWhole = -1L

    /** Decodes a picture from the owner: only a JPEG of a sane size (its header read first: an owner can't send a bomb). */
    private fun decode(jpeg: ByteArray): Bitmap? {
        val head = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        runCatching { BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, head) }
        if (!WebInputs.frameFits(head.outMimeType, head.outWidth, head.outHeight, jpeg.size)) return null
        return runCatching { BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size) }.getOrNull()
    }

    /** Shows a copy of the picture so far (the painter goes on painting on its own). */
    private fun showCanvas(seq: Long) {
        val c = canvas ?: return
        val copy = c.copy(Bitmap.Config.ARGB_8888, false) ?: return
        N0te.main.post {
            if (seq < latestWhole) { copy.recycle(); return@post }
            view.show(copy)
            pictured = true
        }
    }

    /** Another share in the same place (its pictures count anew). */
    fun restart() {
        latestWhole = -1
        painter.execute { canvas?.recycle(); canvas = null; canvasSeq = -1 }
    }

    /** A whole picture: decoded off the main thread, shown if nothing newer came meanwhile. */
    fun frame(seq: Long, jpeg: ByteArray) {
        latestWhole = seq
        painter.execute {
            if (seq < latestWhole) return@execute
            val bmp = decode(jpeg) ?: return@execute
            canvas?.recycle()
            canvas = bmp.copy(Bitmap.Config.ARGB_8888, true)
            bmp.recycle()
            canvasSeq = seq
            showCanvas(seq)
        }
    }

    /** Only the changed parts of the next picture: painted onto the picture they belong to (else left until the next whole one). */
    fun tiles(seq: Long, base: Long, w: Int, h: Int, tiles: List<uniffi.n0te_ffi.FfiWebTile>) {
        painter.execute {
            val c = canvas ?: return@execute
            if (seq < latestWhole || canvasSeq != base || c.width != w || c.height != h || !webTilesOk(tiles, w.toUInt(), h.toUInt())) return@execute
            val draw = Canvas(c)
            for (t in tiles) {
                val part = decode(t.jpeg) ?: continue
                draw.drawBitmap(part, t.x.toFloat(), t.y.toFloat(), null)
                part.recycle()
            }
            canvasSeq = seq
            showCanvas(seq)
        }
    }

    fun send(input: FfiWebInput) {
        if (write) SyncHub.webInput(notebook, input)
    }

    /** The live picture; touches (and keys while it has the focus) go to the owner's page. */
    inner class PictureView(context: Context) : View(context) {
        private var bmp: Bitmap? = null
        private val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
        private var shown: List<Float> = listOf(0f, 0f, 0f, 0f)
        private var down = false
        /** Marking: the pen (a finger when it draws) marks; a finger otherwise scrolls (never clicks): from here. */
        private var marks = false
        private var scrollX = 0f
        private var scrollY = 0f
        private val markPaint = Paint(Paint.ANTI_ALIAS_FLAG)

        init {
            isFocusable = true
            isFocusableInTouchMode = true
        }

        fun show(b: Bitmap) {
            bmp?.recycle()
            bmp = b
            invalidate()
        }

        private val note = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER; textSize = 15f * resources.displayMetrics.scaledDensity }

        override fun onDraw(canvas: Canvas) {
            val b = bmp
            if (b == null) {
                note.color = Ui.Muted.toArgb()
                canvas.drawText("Warte auf das Bild …", width / 2f, height / 2f, note)
                return
            }
            val pad = 8f * resources.displayMetrics.density
            val f = webFit(b.width.toFloat(), b.height.toFloat(), width - 2 * pad, height - 2 * pad)
            shown = listOf(f[0] + pad, f[1] + pad, f[2], f[3])
            canvas.drawBitmap(b, null, RectF(shown[0], shown[1], shown[0] + shown[2], shown[1] + shown[3]), paint)
            // Marking: this guest's stroke at once (the owner's picture brings it a moment later).
            marking?.let { m ->
                val pts = m.newest(WebMarks.GUEST_TAIL_MS)
                if (pts.isEmpty()) return@let
                val kx = shown[2] / w; val ky = shown[3] / h
                val onView = pts.mapIndexed { i, v -> if (i % 2 == 0) shown[0] + v * kx else shown[1] + v * ky }
                canvas.save()
                canvas.clipRect(shown[0], shown[1], shown[0] + shown[2], shown[1] + shown[3])
                drawMark(canvas, onView, m.tailKind, m.tailColour, (kx + ky) / 2 * resources.displayMetrics.density, markPaint)
                canvas.restore()
                postInvalidateDelayed(WebMarks.GUEST_TAIL_MS)
            }
        }

        /** While marking (see [marks]): true when the touch was the marking's. */
        private fun markTouch(e: MotionEvent): Boolean {
            val m = marking ?: return false
            val stylus = e.getToolType(0).let { it == MotionEvent.TOOL_TYPE_STYLUS || it == MotionEvent.TOOL_TYPE_ERASER }
            val page = { x: Float, y: Float -> webToPage(x, y, shown, w.toUInt(), h.toUInt()) }
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    if (!webInside(e.x, e.y, shown)) return true
                    marks = WebMarks.route(stylus, penOnly) == WebMarks.Route.MARK
                    if (marks) page(e.x, e.y).let { sendMarks(m.down(it[0], it[1])) } else { scrollX = e.x; scrollY = e.y }
                    down = true
                }
                MotionEvent.ACTION_MOVE -> if (down) {
                    if (marks) {
                        for (i in 0 until e.historySize) page(e.getHistoricalX(i), e.getHistoricalY(i)).let { m.add(it[0], it[1]) }
                        page(e.x, e.y).let { m.add(it[0], it[1]) }
                        sendMarks(m.flush())
                    } else {
                        // A finger drag scrolls the owner's page (as a wheel: no click).
                        val k = if (shown[2] > 0f) w / shown[2] else 1f
                        val p = page(e.x, e.y)
                        send(FfiWebInput.Wheel(p[0], p[1], (scrollX - e.x) * k, (scrollY - e.y) * k, 0u))
                        scrollX = e.x; scrollY = e.y
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    if (down && marks) page(e.x, e.y).let { sendMarks(m.up(it[0], it[1])) }
                    down = false; marks = false
                }
            }
            invalidate()
            return true
        }

        override fun onTouchEvent(e: MotionEvent): Boolean {
            if (!write) return false
            if (markTouch(e)) return true
            val phase = WebInputs.phase(e.actionMasked) ?: return true
            if (phase == "down") requestFocus()
            if (phase != "down" && !down) return true
            // Given up (the system took the touch): the owner's side hears of it with the next down.
            if (phase == "cancel") { down = false; return true }
            val input = WebInputs.pointer(phase, e.x, e.y, shown, w, h) ?: return true
            down = phase == "down" || phase == "move"
            send(input)
            return true
        }

        override fun onGenericMotionEvent(e: MotionEvent): Boolean {
            if (!write || e.actionMasked != MotionEvent.ACTION_SCROLL || !webInside(e.x, e.y, shown)) return super.onGenericMotionEvent(e)
            val vc = ViewConfiguration.get(context)
            val p = webToPage(e.x, e.y, shown, w.toUInt(), h.toUInt())
            val k = if (shown[2] > 0f) w / shown[2] else 1f
            send(FfiWebInput.Wheel(p[0], p[1], e.getAxisValue(MotionEvent.AXIS_HSCROLL) * vc.scaledHorizontalScrollFactor * k, -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * vc.scaledVerticalScrollFactor * k, WebInputs.mods(e.metaState)))
            return true
        }

        override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
            if (!write) return super.onKeyDown(keyCode, event)
            // A paste: this tablet's own clipboard as text (the owner's never reaches the page).
            if (keyCode == KeyEvent.KEYCODE_V && event.isCtrlPressed) {
                val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? android.content.ClipboardManager
                val text = cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                webTextPieces(text).forEach { send(FfiWebInput.Text(it)) }
                return true
            }
            val input = WebInputs.fromKey(keyCode, event.unicodeChar, event.metaState, true) ?: return super.onKeyDown(keyCode, event)
            send(input)
            return true
        }

        override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
            if (!write) return super.onKeyUp(keyCode, event)
            val input = WebInputs.fromKey(keyCode, event.unicodeChar, event.metaState, false) ?: return super.onKeyUp(keyCode, event)
            send(input)
            return true
        }

        fun release() {
            bmp?.recycle()
            bmp = null
        }
    }

    fun destroy() {
        view.release()
        painter.execute { canvas?.recycle(); canvas = null }
        painter.shutdown()
    }
}

/** While the page is shared: it wants to open a link out (mail, phone, maps, the store) or a download; the owner decides. */
@Composable
fun OutsideAsk(a: WebPane.Asked, onAnswer: (Boolean) -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = { onAnswer(false) }) {
        N0teType {
            Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Heading("Die Seite möchte ${WebLinks.asking(a.uri.toString(), a.download)} öffnen", 20.sp)
                Text("Sie ist mit Gästen geteilt: das kann auch ein Gast angetippt haben.", color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Btn("Nein", BtnKind.QUIET) { onAnswer(false) }
                    Spacer(Modifier.weight(1f))
                    Btn("Öffnen", BtnKind.PRIMARY) { onAnswer(true) }
                }
            }
        }
    }
}

/** Before the first share to guests who may write: they act in the page as the owner would. */
@Composable
fun WebShareConfirm(onClose: () -> Unit, onConfirm: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onClose) {
        N0teType {
            Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Heading("Mit Gästen teilen?", 22.sp)
                Text("Gäste mit Schreibrecht können auf dieser Seite tippen und klicken, auch wo du angemeldet bist. Gäste, die nur lesen dürfen, sehen zu.", color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Btn("Abbrechen", BtnKind.QUIET) { onClose() }
                    Spacer(Modifier.weight(1f))
                    Btn("Teilen", BtnKind.PRIMARY) { onConfirm() }
                }
            }
        }
    }
}

/**
 * In the web page's address while it is shared: small, a dot and "Geteilt", or who types in the
 * page right now ("Mia tippt"). No banner, no frame (the share button stops it).
 */
@Composable
fun SharedBadge(writers: Boolean, typing: String?, onClick: () -> Unit) {
    Row(Modifier.padding(start = 6.dp).clip(RoundedCornerShape(10.dp)).background(Ui.Chalk.copy(alpha = 0.08f)).clickable(onClickLabel = "Geteilt", onClick = onClick).padding(horizontal = 8.dp, vertical = 2.dp)
        .semantics { contentDescription = if (writers) "Geteilt · Gäste mit Schreibrecht können bedienen" else "Geteilt · Gäste sehen zu" },
        verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(6.dp).clip(CircleShape).background(Ui.Red))
        Text(WebInputs.badge(typing), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(start = 5.dp))
    }
}

/**
 * The bar of a page the owner shares (a guest's side): who shares it and where, its title; with
 * write rights a field to type into the page, Enter and Backspace; close (only here).
 */
@Composable
fun SharedBar(s: SharedPage, modifier: Modifier, onClose: () -> Unit) {
    val write = SyncHub.joinedRole(s.notebook)?.role == FfiRole.READ_WRITE
    SideEffect { s.write = write }
    var typed by remember { mutableStateOf("") }
    @Composable
    fun Round(g: Glyph, label: String, onClick: () -> Unit) =
        Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) { GlyphIcon(g, Ui.Chalk, 20.dp) }
    fun send() {
        // (A long paste goes in pieces the owner takes.)
        if (typed.isNotEmpty()) { webTextPieces(typed).forEach { s.send(FfiWebInput.Text(it)) }; typed = "" }
    }
    Column(modifier) {
        Row(Modifier.fillMaxWidth().bar(24f).padding(horizontal = 6.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            Box(Modifier.size(38.dp), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CAST, Ui.Red, 20.dp) }
            Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                Text(s.title.ifBlank { WebLinks.shown(s.url) }, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(WebInputs.caption(s.owner, s.url) + (if (write) "" else " · nur ansehen") + (if (s.typist.isBlank()) "" else " · ${s.typist} tippt"), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // With write rights: marking with the pen (the strip under the bar while on).
            if (write) Box(Modifier.size(38.dp).clip(CircleShape).background(if (s.marking != null) Ui.Chalk else androidx.compose.ui.graphics.Color.Transparent)
                .clickable(onClickLabel = if (s.marking != null) "Markieren beenden" else "Markieren") { s.mark(s.marking == null) }, contentAlignment = Alignment.Center) {
                GlyphIcon(Glyph.MARKER, if (s.marking != null) Ui.Bar else Ui.Chalk, 20.dp)
            }
            Round(Glyph.CLOSE, "Schließen", onClose)
        }
        if (write && s.marking != null) MarkStrip(s.markKind, s.markColour, "Meine löschen", Modifier.padding(top = 6.dp), { s.markLook(kind = it) }, { s.markLook(colour = it) },
            { s.sendMarks(listOf(uniffi.n0te_ffi.FfiWebMark.Clear)) }) { s.mark(false) }
        // Our tap put the owner's page into a field: the field takes the keys (the keyboard comes up).
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
        androidx.compose.runtime.LaunchedEffect(s.fieldAsks) { if (s.fieldAsks > 0 && write && s.typing) runCatching { focus.requestFocus(); keyboard?.show() } }
        if (write && s.typing) Row(Modifier.padding(top = 6.dp).fillMaxWidth().bar(24f).padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).padding(horizontal = 4.dp).height(34.dp).clip(RoundedCornerShape(17.dp)).background(Ui.Black.copy(alpha = 0.7f)).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
                if (typed.isEmpty()) Text("In die Seite tippen …", color = Ui.Muted, fontSize = 14.sp)
                BasicTextField(typed, { typed = it.take(WebInputs.PASTE_MAX) }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send), keyboardActions = KeyboardActions(onSend = { send() }), modifier = Modifier.fillMaxWidth().focusRequester(focus))
            }
            Round(Glyph.SEND, "Senden") { send() }
            Round(Glyph.RETURN, "Eingabetaste") { send(); WebInputs.press("Enter").forEach { s.send(it) } }
            Round(Glyph.BACK, "Zeichen löschen") { WebInputs.press("Backspace").forEach { s.send(it) } }
        }
    }
}

/** A guest's offer to see the page the owner shares when it isn't beside the notebook (closed, or the place is taken). */
@Composable
fun SharedOffer(owner: String, modifier: Modifier, onOpen: () -> Unit) {
    Row(modifier.clip(RoundedCornerShape(16.dp)).background(Ui.Red).clickable(onClickLabel = "Ansehen") { onOpen() }.padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.CAST, Ui.OnAccent, 16.dp)
        Text("${owner.ifBlank { "Der Besitzer" }} teilt eine Webseite · Ansehen", color = Ui.OnAccent, fontSize = 13.sp, modifier = Modifier.padding(start = 8.dp))
    }
}
