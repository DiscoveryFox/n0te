package dev.n0bridge.n0te

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.util.Log
import java.util.concurrent.Executors
import uniffi.n0te_ffi.FfiSyncEvent
import uniffi.n0te_ffi.FriendsNews
import uniffi.n0te_ffi.SyncEngine
import uniffi.n0te_ffi.friendsAlone

/**
 * pkg F3 (1.0): messages from friends while n0te isn't on the screen. Android wakes n0te about
 * every quarter of an hour for one look, or, with "Sofort", n0te keeps a connection (with
 * Android's lasting notification). Who has no friend and no usable code gets none of it: no
 * job, no network listener, no timer, no service, no start after the tablet was switched on.
 */
object FriendsWake {
    /** News of a look while the app was closed, to notify about (any thread). With the app running they come as [FfiSyncEvent.Friends]. */
    @Volatile var show: ((Context, List<FriendsNews>) -> Unit)? = null

    /** What there is to do in the background. */
    enum class Plan { Nothing, Look, Line }

    fun plan(wants: Long, instant: Boolean) = when {
        wants <= 0 -> Plan.Nothing
        instant -> Plan.Line
        else -> Plan.Look
    }

    private const val JOB = 7712
    private const val EVERY = 15 * 60_000L
    /** Seconds one look may take. */
    const val LOOK = 25u
    private lateinit var app: Context
    /** Friends may wait for the disk: never on the I/O thread, notebooks are saved there. */
    private val own = Executors.newSingleThreadExecutor { r -> Thread(r, "n0te-friends-wake").apply { isDaemon = true } }
    /** Somebody is there to wait for (main thread). */
    private var busy = false
    private var listening = false
    private val arrangeSoon = Runnable { arrange() }
    private var arranging = false
    private val asleep = Runnable { if (SyncHub.inFront == null) awake(false) }

    fun init(ctx: Context) {
        app = ctx.applicationContext
    }

    /** The engine runs. */
    fun started() {
        awake(SyncHub.inFront != null)
        arrange()
    }

    fun resumed() {
        if (!busy) return
        N0te.main.removeCallbacks(asleep)
        awake(true)
        // "Sofort" may only be started from the front.
        soon()
    }

    fun paused() {
        // (From one screen to the next is a moment without any.)
        if (busy) N0te.main.postDelayed(asleep, 5_000)
    }

    fun onEvent(event: FfiSyncEvent) {
        if (event is FfiSyncEvent.Friends && event.news !is FriendsNews.Typing && event.news !is FriendsNews.File) soon()
    }

    private fun awake(on: Boolean) {
        if (!Friends.shipped) return
        val e = SyncHub.engine ?: return
        own.execute { runCatching { e.friendsAwake(on) } }
    }

    private fun soon() {
        if (arranging) return
        arranging = true
        N0te.main.postDelayed(arrangeSoon, 2_000)
    }

    /** Main thread. */
    private fun arrange() {
        arranging = false
        val e = SyncHub.engine ?: return
        own.execute {
            val p = runCatching {
                val wants = if (Friends.shipped) e.friendsWantsWaking().toLong() else 0L
                plan(wants, wants > 0 && e.friends().settings.instant)
            }.getOrElse { return@execute }
            N0te.main.post { follow(p, e) }
        }
    }

    private fun follow(p: Plan, e: SyncEngine) {
        val was = busy
        busy = p != Plan.Nothing
        // Asked for before anybody was there: how things are now.
        if (busy && !was) awake(SyncHub.inFront != null)
        if (busy) listen(e)
        look(app, busy)
        // Off the main thread this asks another process, but only when something changes.
        FriendsLine.boot(app, p == Plan.Line)
        if (p == Plan.Line) FriendsLine.start(app) else FriendsLine.stop(app)
    }

    /** The regular look: there while somebody is there to wait for. */
    fun look(ctx: Context, on: Boolean) {
        val jobs = ctx.getSystemService(JobScheduler::class.java) ?: return
        runCatching {
            val there = jobs.getPendingJob(JOB) != null
            if (on && !there) {
                jobs.schedule(
                    JobInfo.Builder(JOB, ComponentName(ctx, FriendsLookService::class.java))
                        .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                        .setPeriodic(EVERY)
                        .setPersisted(true)
                        .build(),
                )
            } else if (!on && there) {
                jobs.cancel(JOB)
            }
        }.onFailure { Log.w(N0te.TAG, "friends' look: ${it.message}") }
    }

    /** Tells friends how the network is. Registered once, when the first one is there. */
    private fun listen(first: SyncEngine) {
        if (listening) return
        val cm = app.getSystemService(ConnectivityManager::class.java) ?: return
        listening = true
        fun tell(online: Boolean, metered: Boolean) {
            val e = SyncHub.engine ?: first
            own.execute { runCatching { e.friendsNetwork(online, metered) } }
        }
        runCatching {
            if (cm.activeNetwork == null) tell(false, false)
            var last: Boolean? = null
            cm.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(n: Network, caps: NetworkCapabilities) {
                    // (Comes with every change of the signal.)
                    val metered = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                    if (last != metered) tell(true, metered)
                    last = metered
                }
                override fun onLost(n: Network) {
                    last = null
                    tell(false, false)
                }
            })
        }.onFailure { listening = false }
    }
}

/** The look every quarter of an hour. */
class FriendsLookService : JobService() {
    @Volatile private var stopped = false

    override fun onStartJob(params: JobParameters): Boolean {
        Thread({
            val again = runCatching {
                val e = SyncHub.engine
                when {
                    // A release without friends: the last look.
                    !Friends.shipped -> 0uL
                    // (Its news come as events.)
                    e != null -> e.friendsRound(FriendsWake.LOOK).again
                    // The app is just starting: it looks itself.
                    SyncHub.wanted -> 1uL
                    else -> friendsAlone(N0te.root.path, FriendsWake.LOOK).also { r ->
                        if (r.news.isNotEmpty()) FriendsWake.show?.invoke(applicationContext, r.news)
                    }.again
                }
            }.onFailure { Log.w(N0te.TAG, "friends' look: ${it.message}") }.getOrDefault(1uL)
            // Nobody left (a code that is over, say): the last look.
            N0te.main.post {
                if (!stopped) jobFinished(params, false)
                if (again == 0uL) FriendsWake.look(applicationContext, false)
            }
        }, "n0te-friends-look").start()
        return true
    }

    /** The time is up; the look ends by itself within seconds. The next one comes as planned. */
    override fun onStopJob(params: JobParameters): Boolean {
        stopped = true
        return false
    }
}

/** "Sofort": keeps n0te and its connection to friends alive. Android wants a notification for it. */
class FriendsLine : Service() {
    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            if (Build.VERSION.SDK_INT >= 34) startForeground(ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING) else startForeground(ID, notification())
        } catch (e: Exception) {
            // Android doesn't allow it just now (started again by the system in the background):
            // the look every quarter of an hour goes on, and this again when n0te is opened.
            Log.w(N0te.TAG, "friends' line: ${e.message}")
            running = false
            stopSelf()
            return START_NOT_STICKY
        }
        // (Started again by the system after an update to a release without friends.)
        if (!Friends.shipped) { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(); return START_NOT_STICKY }
        running = true
        SyncHub.begin()
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }

    private fun notification(): Notification {
        val nm = getSystemService(NotificationManager::class.java)
        if (nm?.getNotificationChannel(CHANNEL) == null) nm?.createNotificationChannel(NotificationChannel(CHANNEL, "Freunde: Verbindung", NotificationManager.IMPORTANCE_MIN))
        val open = packageManager.getLaunchIntentForPackage(packageName)?.let { PendingIntent.getActivity(this, 3, it, PendingIntent.FLAG_IMMUTABLE) }
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle("n0te wartet auf Nachrichten")
            .setContentText("Für „Sofort“ bei den Freunden. Dort lässt es sich ausschalten.")
            .setOngoing(true)
            .setShowWhen(false)
            .setContentIntent(open)
            .build()
    }

    companion object {
        private const val ID = 7713
        private const val CHANNEL = "friends-line"
        @Volatile private var running = false

        fun start(ctx: Context) {
            // (From the background Android refuses; the next time n0te is in front.)
            if (!running && SyncHub.inFront != null) runCatching { ctx.startForegroundService(Intent(ctx, FriendsLine::class.java)) }
        }

        fun stop(ctx: Context) {
            if (running) runCatching { ctx.stopService(Intent(ctx, FriendsLine::class.java)) }
        }

        /** Whether it comes back after the device was switched on: only with "Sofort". */
        fun boot(ctx: Context, on: Boolean) {
            val me = ComponentName(ctx, FriendsBoot::class.java)
            val want = if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
            runCatching {
                if (ctx.packageManager.getComponentEnabledSetting(me) != want) ctx.packageManager.setComponentEnabledSetting(me, want, PackageManager.DONT_KILL_APP)
            }
        }
    }
}

/** The device was switched on, or n0te updated. Off in the manifest; [FriendsLine.boot] switches it on. */
class FriendsBoot : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        if (!Friends.shipped) return FriendsLine.boot(ctx, false)
        runCatching { ctx.startForegroundService(Intent(ctx, FriendsLine::class.java)) }.onFailure { Log.w(N0te.TAG, "friends' line: ${it.message}") }
    }
}
