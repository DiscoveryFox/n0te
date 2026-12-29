package dev.n0bridge.n0te

import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.n0te_ffi.FfiBrush
import uniffi.n0te_ffi.FfiDevice
import uniffi.n0te_ffi.FfiSyncEvent
import uniffi.n0te_ffi.SyncEngine
import uniffi.n0te_ffi.SyncListener
import java.util.concurrent.CopyOnWriteArrayList

/**
 * The sync engine (peer to peer over iroh, inside the app): keeps notebooks the same as on
 * the paired laptop, delivers live events (presence, strokes being drawn, open/follow
 * requests) to whoever listens, on the main thread.
 */
object SyncHub : SyncListener {
    /** The running engine (Compose state: the settings card follows it). */
    var engine by mutableStateOf<SyncEngine?>(null)
        private set
    /** Why the engine didn't start (shown in the settings, retried by itself). */
    var startError by mutableStateOf<String?>(null)
        private set
    @Volatile private var starting = false
    private var attempts = 0
    /** Paired devices (Compose state: the LAPTOP chip and the settings follow it). */
    var devices by mutableStateOf<List<FfiDevice>>(emptyList())
    /** Whether the engine has told its devices yet (before that nothing says "none paired"). */
    var devicesKnown by mutableStateOf(false)
        private set
    /** The paired laptop (first paired device), connected or not. */
    val laptop: FfiDevice? get() = devices.firstOrNull { it.online } ?: devices.firstOrNull()
    /** A paired device is connected right now. */
    /** Someone sees this device's notebooks live: an own device, a guest, or (as a guest) the owner. Saves go out sooner then. */
    val online: Boolean get() = devices.any { it.online } || guests.isNotEmpty() || joined.any { it.online }
    /** The name this engine was started with (Settings.displayName then). */
    var startedName = ""
        private set
    /** Our guests connected right now (all notebooks); Compose state. */
    var guests by mutableStateOf<List<uniffi.n0te_ffi.FfiGuest>>(emptyList())
        private set
    /** A summon for a notebook that wasn't open: it opens, then jumps there. */
    @Volatile private var pendingSummon: FfiSyncEvent.Summoned? = null
    fun takeSummon(notebook: String): FfiSyncEvent.Summoned? = pendingSummon?.takeIf { it.notebook == notebook }?.also { pendingSummon = null }

    /** New guests waiting to be let in (invites with approval); Compose state. */
    var waiting by mutableStateOf<List<uniffi.n0te_ffi.FfiGuest>>(emptyList())
        private set
    /** Notebooks we joined as a guest (with our rights and whether the owner is there). */
    var joined by mutableStateOf<List<uniffi.n0te_ffi.FfiJoined>>(emptyList())
        private set
    /** As a guest: notebooks whose owner leads our view (→ the owner's device id); Compose state. */
    var led by mutableStateOf<Map<String, String>>(emptyMap())
        private set

    /** Who a device id is: own device, guest, or the owner of a joined notebook. */
    fun nameOf(device: String): String =
        devices.firstOrNull { it.id == device }?.name ?: guests.firstOrNull { it.device == device }?.name ?: joined.firstOrNull { it.owner == device }?.ownerName ?: "Gast"
    fun isGuest(device: String) = guests.any { it.device == device }
    /** Our rights in a joined notebook: null when it's ours. */
    fun joinedRole(notebook: String): uniffi.n0te_ffi.FfiJoined? = joined.firstOrNull { it.notebook == notebook && !it.revoked }

    fun refreshGuests() {
        val e = engine ?: return
        N0te.io.execute {
            val st = runCatching { e.status() }.getOrNull()
            N0te.main.post { if (st != null) { guests = st.guests; joined = st.joined; waiting = st.waiting } }
        }
    }

    fun setShareView(on: Boolean) {
        Settings.set("share_view", on)
        val e = engine ?: return
        N0te.io.execute { runCatching { e.setShareView(on) } }
    }
    /** The screen in front (gets live events); the library or an open notebook. */
    private val listeners = CopyOnWriteArrayList<(FfiSyncEvent) -> Unit>()
    /** The notebook open right now (an open request for another one starts it). */
    @Volatile var openNotebook: String? = null
    /**
     * Every notebook on screen (two side by side); [openNotebook] is the main one. The engine
     * hears it: as a guest, having a joined notebook open is being "in" it (the owner sees the
     * guest, "… ist dazugekommen"); merely running n0te syncs in the background, unseen.
     */
    @Volatile var openNotebooks: Set<String> = emptySet()
        set(v) {
            field = v
            // None open while the screen merely pauses (the settings, a picker, the screen off):
            // told after a grace, not at once (the owner saw the guest come and go each time).
            N0te.main.removeCallbacks(tellLater)
            if (v.isEmpty()) N0te.main.postDelayed(tellLater, 30_000) else tellOpen()
        }
    private val tellLater = Runnable { tellOpen() }
    private var told: List<String>? = null

    /** The notebook screen closed for good: the engine hears at once. */
    fun closedNow() {
        N0te.main.removeCallbacks(tellLater)
        tellOpen()
    }

    /** Tells the engine which notebooks are open here (in order: the I/O thread). */
    private fun tellOpen() {
        val e = engine ?: return
        val list = openNotebooks.toList().sorted()
        if (list == told) return
        told = list
        N0te.io.execute { runCatching { e.setOpen(list) } }
    }
    /**
     * The notebook screen in front, which can open a notebook asked for from outside (the
     * laptop's LIVE, a summon) in its main pane: true when it did. Main thread.
     */
    var openHere: ((String, String?) -> Boolean)? = null
    /** The notebook screen in front, which can show a page beside (a split) asked for by an own device: true when it did. Main thread. */
    var openBesideHere: ((String, String) -> Boolean)? = null
    private lateinit var app: Context

    /** The activity in front (for screenshot requests from the laptop). */
    @Volatile private var front: java.lang.ref.WeakReference<android.app.Activity>? = null
    val inFront: android.app.Activity? get() = front?.get()

    fun start(ctx: Context) {
        app = ctx.applicationContext
        (app as? android.app.Application)?.registerActivityLifecycleCallbacks(object : android.app.Application.ActivityLifecycleCallbacks {
            override fun onActivityResumed(a: android.app.Activity) { front = java.lang.ref.WeakReference(a); Together.resumed(); FriendsWake.resumed() }
            override fun onActivityPaused(a: android.app.Activity) { if (front?.get() === a) front = null; Together.paused(); FriendsWake.paused() }
            override fun onActivityCreated(a: android.app.Activity, b: android.os.Bundle?) = begin()
            override fun onActivityStarted(a: android.app.Activity) {}
            override fun onActivityStopped(a: android.app.Activity) {}
            override fun onActivitySaveInstanceState(a: android.app.Activity, b: android.os.Bundle) {}
            override fun onActivityDestroyed(a: android.app.Activity) {}
        })
        NativeContext.init(app)
        Together.init(app)
        FriendsWake.init(app)
    }

    /** The engine is wanted: from the first screen on (or "Sofort"). A process Android only woke for a look at friends' messages does without. */
    @Volatile var wanted = false
        private set
    fun begin() {
        if (wanted) return
        wanted = true
        tryStart()
    }

    /** Starts the engine; on failure tries again after 5, 15, 30, then every 60 s. */
    private fun tryStart() {
        if (engine != null || starting) return
        starting = true
        val attempt = attempts++
        // Something hanging shows instead of a silent "starting".
        N0te.main.postDelayed({ if (starting && engine == null) startError = "Der Start dauert ungewöhnlich lange …" }, 20_000)
        Thread({
            val r = runCatching { SyncEngine.start(N0te.root.path, Settings.displayName.also { startedName = it }, this).also { AppConfig.whole(it) } }
            N0te.main.post {
                starting = false
                r.onSuccess { engine = it; startError = null; attempts = 0; refreshDevices(); refreshGuests(); told = null; tellOpen(); N0te.io.execute { runCatching { it.setShareView(Settings.shareView) } }; PersonName.apply(); watchNetwork(it); Together.started(); AppConfig.soon(); Friends.started(); FriendsWake.started() }
                    .onFailure { e ->
                        Log.w(N0te.TAG, "sync engine: ${e.message}")
                        startError = e.message ?: e.toString()
                        N0te.main.postDelayed({ tryStart() }, longArrayOf(5_000, 15_000, 30_000, 60_000)[minOf(attempt, 3)])
                    }
            }
        }, "n0te-sync-start").start()
    }

    /**
     * Tells the cloud whether the network is metered (mobile data): with "Nur im WLAN" it waits
     * then. Now and whenever the network changes.
     */
    private fun watchNetwork(e: SyncEngine) {
        val cm = app.getSystemService(android.net.ConnectivityManager::class.java) ?: return
        fun tell(metered: Boolean) = N0te.io.execute { runCatching { e.setMetered(metered) } }
        // iroh can't see network changes on Android: told here, connections find their way
        // again at once (a guest's view stood still for minutes after Wi-Fi → mobile data).
        fun changed() = N0te.io.execute { runCatching { e.networkChange() } }
        tell(cm.isActiveNetworkMetered)
        runCatching {
            cm.registerDefaultNetworkCallback(object : android.net.ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(n: android.net.Network, caps: android.net.NetworkCapabilities) {
                    tell(!caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
                }
                override fun onAvailable(n: android.net.Network) = changed()
                override fun onLost(n: android.net.Network) = changed()
                override fun onLinkPropertiesChanged(n: android.net.Network, lp: android.net.LinkProperties) = changed()
            })
        }.onFailure { Log.w(N0te.TAG, "network callback: ${it.message}") }
    }

    /** "Neu versuchen" in the settings. */
    fun retryStart() {
        attempts = 0
        tryStart()
    }

    fun refreshDevices() {
        val e = engine ?: return
        N0te.io.execute {
            // (Not told: what was known stays.)
            val list = runCatching { e.devices() }.getOrNull() ?: return@execute
            N0te.main.post { devices = list; devicesKnown = true }
        }
    }

    /**
     * Changes from elsewhere per notebook, counted also while no screen listens (main thread):
     * a notebook screen that was paused (the settings, a picker, the screen off) sees it missed some.
     */
    private val remoteChanges = HashMap<String, Int>()
    fun remoteChangeCount(notebook: String) = remoteChanges[notebook] ?: 0

    fun listen(l: (FfiSyncEvent) -> Unit) = listeners.add(l)
    fun unlisten(l: (FfiSyncEvent) -> Unit) = listeners.remove(l)

    /** A guest's input and the shared page's pictures waiting for the main thread: bounded (the rest is dropped). */
    private val webInputs = Backlog(64)
    private val webFrames = Backlog(3)
    /** Changed parts build on each other: many may wait (dropping one leaves the picture until the next whole one). */
    private val webTiles = Backlog(240)

    override fun onEvent(event: FfiSyncEvent) {
        val backlog = when (event) {
            is FfiSyncEvent.WebInput, is FfiSyncEvent.WebMark -> webInputs
            is FfiSyncEvent.WebFrame -> webFrames
            is FfiSyncEvent.WebTiles -> webTiles
            else -> null
        }
        if (backlog != null && !backlog.take()) return
        N0te.main.post {
            backlog?.done()
            when (event) {
                is FfiSyncEvent.RemoteChanged -> remoteChanges[event.notebook] = remoteChangeCount(event.notebook) + 1
                is FfiSyncEvent.DeviceOnline -> {
                    // Shown at once; the refresh below fills in the rest.
                    devices = devices.filter { it.id != event.device.id } + event.device
                    refreshDevices()
                }
                is FfiSyncEvent.DeviceOffline -> {
                    devices = devices.map { if (it.id == event.id) it.copy(online = false) else it }
                    refreshDevices()
                }
                is FfiSyncEvent.Paired -> refreshDevices()
                // Kept here too: a notebook opened while led follows at once.
                is FfiSyncEvent.Led -> led = if (event.on) led + (event.notebook to event.device) else led - event.notebook
                // HostOnline: as a guest, the chip "Gast bei …" shows whether the owner is reachable.
                // GuestsChanged: names, rights, whether an owner is in a joined notebook (the library's "Geteilt mit mir").
                is FfiSyncEvent.GuestJoined, is FfiSyncEvent.GuestLeft, is FfiSyncEvent.GuestsChanged, is FfiSyncEvent.RoleChanged, is FfiSyncEvent.AccessRevoked, is FfiSyncEvent.HostOnline -> refreshGuests()
                is FfiSyncEvent.Summoned -> if (openNotebook != event.notebook && event.notebook !in openNotebooks) {
                    // Brought to the owner while elsewhere: open that notebook there.
                    pendingSummon = event
                    if (openHere?.invoke(event.notebook, null) != true) runCatching { app.startActivity(Intent(app, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, event.notebook).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                }
                is FfiSyncEvent.GuestWaiting -> {
                    refreshGuests()
                    // Someone at the door of a notebook that isn't open: say so (letting in
                    // happens in that notebook's guests overview).
                    if (event.on && openNotebook != event.notebook && event.notebook !in openNotebooks) {
                        // Its title from disk: on the I/O thread (a big notebook takes a moment to load).
                        N0te.background({ N0te.library.loadNotebook(event.notebook).use { it.title() } }) { r ->
                            val title = r.getOrNull() ?: "ein Notizbuch"
                            android.widget.Toast.makeText(app, "${event.name} möchte in „$title“ — öffne es, um hereinzulassen", android.widget.Toast.LENGTH_LONG).show()
                        }
                    }
                }
                // The laptop asks for a picture of n0te's screen (own devices only; testing).
                is FfiSyncEvent.ScreenshotRequest -> sendScreenshot(event.device)
                // A picture from an own device ("Senden" there): onto the clipboard here.
                is FfiSyncEvent.Clip -> clipIn(event.name, event.png)
                is FfiSyncEvent.LatexResult -> latexWaiting.remove(event.id.toLong())?.invoke(event.latex, event.engine, event.error)
                // A picture that came after its page (a cut-out pasted elsewhere): shown at once.
                is FfiSyncEvent.BlobArrived -> Images.arrived(event.id)
                // How someone's laser pointer looks (sent when it goes down): drawn so.
                is FfiSyncEvent.LaserLook -> Laser.heard(event.who, event.colour.toInt(), event.size, event.trail)
                // A page shared in a notebook (as a guest: the owner's), also while it isn't open.
                is FfiSyncEvent.WebShare -> webShares = if (event.on) webShares + (event.notebook to event) else webShares - event.notebook
                // The cloud's state (accounts, a backup done, a sign-in finished): the settings ask again.
                is FfiSyncEvent.CloudChanged -> CloudUi.refresh()
                // The browser's lists from an own device (pkg2 T): merged into this tablet's.
                is FfiSyncEvent.Browser -> Browser.take(event.data)
                // Someone renamed (an own device, a guest, an owner): the lists show it at once.
                is FfiSyncEvent.NamesChanged -> { refreshDevices(); refreshGuests() }
                // "Auf dem Tablet daneben öffnen" from the laptop: that page beside what is open (else the notebook at that page).
                is FfiSyncEvent.OpenBeside -> if (openBesideHere?.invoke(event.notebook, event.sheet) != true) runCatching {
                    app.startActivity(Intent(app, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, event.notebook).putExtra(NotebookActivity.EXTRA_SHEET, event.sheet).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }
                is FfiSyncEvent.Friends -> Friends.onNews(event.news)
                is FfiSyncEvent.OpenRequest -> if (openNotebook != event.notebook && event.notebook !in openNotebooks) {
                    // The laptop's LIVE button: open the notebook here (the app is in front).
                    if (openHere?.invoke(event.notebook, event.device) != true) runCatching {
                        app.startActivity(Intent(app, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, event.notebook).putExtra(NotebookActivity.EXTRA_LIVE, event.device).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    }
                }
                else -> {}
            }
            // pkg G: own devices working together (news, settings, copies, two views together).
            Together.onEvent(event)
            FriendsWake.onEvent(event)
            listeners.forEach { it(event) }
        }
    }

    private val latexWaiting = HashMap<Long, (String, String, String?) -> Unit>()
    private var latexNext = 1L

    /**
     * Handwriting (PNG) to LaTeX: the laptop reads it (n0bridge's engine, else its local
     * Pix2Text). [done] gets (latex, engine, error) on the main thread; false if not connected.
     */
    fun requestLatex(png: ByteArray, done: (String, String, String?) -> Unit): Boolean {
        val e = engine ?: return false
        val laptop = devices.firstOrNull { it.online } ?: return false
        val id = latexNext++
        latexWaiting[id] = done
        N0te.io.execute {
            runCatching { e.requestLatex(laptop.id, id.toULong(), png) }.onFailure { err ->
                N0te.main.post { latexWaiting.remove(id)?.invoke("", "", err.message ?: "Senden fehlgeschlagen") }
            }
        }
        N0te.main.postDelayed({ latexWaiting.remove(id)?.invoke("", "", "Keine Antwort vom Laptop") }, 90_000)
        return true
    }

    /** A picture an own device sent ("Senden"): onto Android's clipboard (a content URI of the PNG). */
    private fun clipIn(name: String, png: ByteArray) {
        val f = java.io.File(java.io.File(app.cacheDir, "share").apply { mkdirs() }, "n0te-empfangen.png")
        N0te.background({ f.writeBytes(png); androidx.core.content.FileProvider.getUriForFile(app, "${app.packageName}.files", f) }) { r ->
            r.onSuccess { uri ->
                val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                cm.setPrimaryClip(android.content.ClipData.newUri(app.contentResolver, "n0te", uri))
                android.widget.Toast.makeText(app, "Bild von $name in der Zwischenablage", android.widget.Toast.LENGTH_SHORT).show()
            }.onFailure { Log.w(N0te.TAG, "clip: ${it.message}") }
        }
    }

    /** A picture of n0te's window as shown (PixelCopy), ≤ 1600 px wide, JPEG, to [device]. */
    private fun sendScreenshot(device: String) {
        val e = engine ?: return
        val a = front?.get() ?: return
        val v = a.window.decorView
        if (v.width <= 0 || v.height <= 0) return
        val bmp = android.graphics.Bitmap.createBitmap(v.width, v.height, android.graphics.Bitmap.Config.ARGB_8888)
        android.view.PixelCopy.request(a.window, bmp, { r ->
            if (r != android.view.PixelCopy.SUCCESS) return@request
            N0te.io.execute {
                val k = minOf(1f, 1600f / bmp.width)
                val img = if (k < 1f) android.graphics.Bitmap.createScaledBitmap(bmp, (bmp.width * k).toInt(), (bmp.height * k).toInt(), true) else bmp
                val out = java.io.ByteArrayOutputStream()
                img.compress(android.graphics.Bitmap.CompressFormat.JPEG, 85, out)
                runCatching { e.sendScreenshot(device, out.toByteArray()) }.onFailure { Log.w(N0te.TAG, "screenshot: ${it.message}") }
            }
        }, android.os.Handler(android.os.Looper.getMainLooper()))
    }

    fun notifyChanged(notebook: String) {
        val e = engine ?: return
        runCatching { e.notifyLocalChange(notebook) }
    }

    /** Asks the laptop to open [notebook] (live: it shows this view, laser and strokes). */
    /** Asks an own device to show page [sheet] of [notebook] beside what it shows (a split there). */
    fun requestOpenBeside(device: String, notebook: String, sheet: String) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.requestOpenBeside(device, notebook, sheet) }.onFailure { Log.w(N0te.TAG, "open beside: ${it.message}") } }
    }

    fun requestOpen(device: String, notebook: String) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.requestOpen(device, notebook) }.onFailure { Log.w(N0te.TAG, "open: ${it.message}") } }
    }

    /** Asks the laptop to follow (or stop following) this view. */
    fun setFollow(device: String, on: Boolean) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.setFollow(device, on) }.onFailure { Log.w(N0te.TAG, "follow: ${it.message}") } }
    }

    /** Where this view is (sheet points); throttled by the caller. */
    fun presence(notebook: String, sheet: String?, rect: FloatArray, zoom: Float, laser: FloatArray?) {
        val e = engine ?: return
        if (!sharing(notebook)) return
        runCatching { e.sendPresence(notebook, sheet, rect.toList(), zoom, laser?.toList()) }
    }

    /** A stroke sent live won't be kept (it scribbled something out): the others drop it. */
    fun liveCancel(notebook: String, sheet: String, stroke: Long) {
        val e = engine ?: return
        if (!sharing(notebook)) return
        N0te.io.execute { runCatching { e.sendLiveCancel(notebook, sheet, stroke.toULong()) } }
    }

    /** The laser pointer: samples (x, y, t triples, sheet points) since the last call; guests see it too. */
    fun laser(notebook: String, sheet: String, samples: FloatArray, down: Boolean) {
        val e = engine ?: return
        if (!sharing(notebook)) return
        // With its look: the engine tells the others when it goes down or the look changed.
        val look = Laser.own
        N0te.io.execute { runCatching { e.setLaserLook(look.colour.toUInt(), look.size, look.trail); e.sendLaser(notebook, sheet, samples.toList(), down) } }
    }

    /** Erasing as it happens: strokes just hidden and / or area-eraser dabs (x, y, r triples). */
    fun liveErase(notebook: String, sheet: String, ids: List<String>, dabs: FloatArray) {
        val e = engine ?: return
        if (!sharing(notebook) || (ids.isEmpty() && dabs.isEmpty())) return
        runCatching { e.sendLiveErase(notebook, sheet, ids, dabs.toList()) }
    }

    /**
     * Anyone to send live data to for [notebook]: an own device, a guest in it, or (as a guest)
     * its owner. Guests and hosts got nothing live before (only own devices counted).
     */
    fun sharing(notebook: String) = online || guests.any { it.notebook == notebook } || joined.any { it.notebook == notebook && it.online }

    /** Pages shared in notebooks as heard (as a guest: the owner's), by notebook; Compose state. */
    var webShares by mutableStateOf<Map<String, FfiSyncEvent.WebShare>>(emptyMap())
        private set

    /** Shares this tablet's web page in [notebook] with its guests (again when it changed), or stops (null). */
    fun webShare(notebook: String, page: WebPage?) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.webShare(notebook, page != null, page?.url ?: "", page?.title ?: "", (page?.w ?: 1).toUInt(), (page?.h ?: 1).toUInt()) } }
    }

    /** The state of the page this tablet shares in [notebook] for its viewers: guests may type, whose tap focused a field (a device id or ""), who typed a moment ago (a name or ""). */
    fun webState(notebook: String, typing: Boolean, field: String, typist: String) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.webState(notebook, typing, field, typist) } }
    }

    /** This tablet's device id (a field the owner says is ours brings up our keyboard), or "". */
    val me: String get() = myId.ifEmpty { (runCatching { engine?.nodeId() }.getOrNull() ?: "").also { myId = it } }
    private var myId = ""

    /** As a guest: this tablet shows the page shared in [notebook] (its pictures come), or no longer. */
    fun webWatch(notebook: String, on: Boolean) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.webWatch(notebook, on) } }
    }

    /** As a guest with write rights: input into the owner's page (in order: one thread). */
    fun webInput(notebook: String, input: uniffi.n0te_ffi.FfiWebInput) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.webInput(notebook, input) } }
    }

    /** As a guest with write rights: a mark on the owner's page (in order, with the input). */
    fun webMark(notebook: String, mark: uniffi.n0te_ffi.FfiWebMark) {
        val e = engine ?: return
        N0te.io.execute { runCatching { e.webMark(notebook, mark) } }
    }

    fun liveStroke(notebook: String, sheet: String, stroke: Long, seq: Int, brush: FfiBrush, samples: ByteArray, done: Boolean) {
        val e = engine ?: return
        if (!sharing(notebook)) return
        runCatching { e.sendLiveStroke(notebook, sheet, stroke.toULong(), seq.toUInt(), brush, samples, done) }
    }
}
