package dev.n0bridge.n0te

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import uniffi.n0te_ffi.FriendsNews

/**
 * Friends' notifications while n0te isn't in front. The permission is asked for once, when the
 * first friend (or group) is there: before that there is nothing to tell. One notification per
 * conversation, a newer one takes its place; opening the conversation takes it away.
 */
object FriendsNotify {
    private const val CHANNEL = "friends"
    private const val ASKED = "friends_notify_asked"

    /** The background look (FriendsWake) brought [news] while nothing of n0te is open. */
    fun show(ctx: Context, news: List<FriendsNews>) = news.forEach { n -> FriendsLogic.notice(n, emptySet(), Friends.words)?.let { show(ctx, it) } }

    fun show(ctx: Context, n: FriendsLogic.Notice) {
        val nm = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (Build.VERSION.SDK_INT >= 33 && ctx.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Freunde", NotificationManager.IMPORTANCE_DEFAULT).apply { description = "Nachrichten, Anfragen und Einladungen von Freunden" })
        val to = n.page?.let { (nb, sheet) ->
            // A note on a page: to that page, when the notebook is here.
            if (java.io.File(N0te.root, "notebooks/$nb").isDirectory) Intent(ctx, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, nb).putExtra(NotebookActivity.EXTRA_SHEET, sheet) else null
        } ?: Intent(ctx, FriendsActivity::class.java).putExtra(FriendsActivity.EXTRA_CHAT, n.chat).putExtra(FriendsActivity.EXTRA_PERSON, n.person)
        to.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val pi = PendingIntent.getActivity(ctx, n.key.hashCode(), to, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        nm.notify(n.key, 1, NotificationCompat.Builder(ctx, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_notify_chat).setContentTitle(n.title).setContentText(n.text.ifEmpty { null })
            .setStyle(if (n.text.length > 40) NotificationCompat.BigTextStyle().bigText(n.text) else null)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE).setAutoCancel(true).setContentIntent(pi).build())
    }

    fun clear(ctx: Context, key: String) { ctx.getSystemService(NotificationManager::class.java)?.cancel(key, 1) }

    /** Asks for the permission, once, when there is a friend and a screen of n0te is in front. */
    fun permission() {
        if (Build.VERSION.SDK_INT < 33 || !Friends.any || Settings.str(ASKED, "") == "1") return
        val a = SyncHub.inFront ?: return
        // Not in the middle of writing on a page: the friends or library screen comes soon enough.
        if (a !is FriendsActivity && a !is LibraryActivity) return
        Settings.set(ASKED, "1")
        if (a.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
            a.requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 71)
    }
}
