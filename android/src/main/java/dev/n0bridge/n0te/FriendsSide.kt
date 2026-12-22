package dev.n0bridge.n0te

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import uniffi.n0te_ffi.FriendInfo
import uniffi.n0te_ffi.FriendPart
import java.io.File

/**
 * Friends beside a notebook: the same screens as in the library, in a panel at the right, and
 * what is about to be sent from a page. [now]: the notebook in use; [jump] shows a spot there.
 */
class FriendsSide(a: ComponentActivity, private val now: () -> FriendsBeside?, private val jump: (String, String, List<Float>) -> Unit) {
    var shown by mutableStateOf(false)
        private set
    /** What is about to be sent ([FriendsSendCard]). */
    var draft by mutableStateOf<FriendsDraft?>(null)
    val nav = FriendsNav { shown = false }
    val host = object : AndroidFriendsHost(a) {
        override val beside get() = now()
        override fun openNotebook(notebook: String, sheet: String, at: List<Float>): Boolean {
            if (!File(N0te.root, "notebooks/$notebook").isDirectory) return false
            jump(notebook, sheet, at)
            return true
        }
    }

    /** The conversation there was, else the last one (without friends: the friends page). */
    fun toggle() {
        if (shown) { shown = false; return }
        Friends.refresh()
        val o = Friends.over
        if (nav.now == FriendsPage.Home) FriendsLogic.latest(o)?.let { nav.go(FriendsPage.Talk(it)) }
        shown = true
    }
    fun open(chat: String) { nav.open(FriendsPage.Home); nav.go(FriendsPage.Talk(chat)); shown = true }
    fun close() { shown = false }
    /** Back: one page up, at the end the panel goes. False: it isn't there. */
    fun back(): Boolean { if (!shown) return false; nav.back(); return true }

    companion object {
        const val WIDTH = 384
        /** From this width on the notebook makes room; narrower, the panel lies over it. */
        const val WIDE = 840
    }
}

/** The panel itself, at the right edge (all of the screen on a phone). */
@Composable
fun FriendsPanel(s: FriendsSide, screen: Float, modifier: Modifier) {
    val beside = screen >= FriendsSide.WIDE
    Box(modifier.then(if (screen < 560) Modifier.fillMaxWidth() else Modifier.width(FriendsSide.WIDTH.dp)).fillMaxHeight()
        .then(if (beside) Modifier else Modifier.shadow(12.dp)).background(Ui.Border).padding(start = if (beside) 1.dp else 0.dp).background(Ui.Black)
        .pointerInput(Unit) { detectTapGestures {} }.statusBarsPadding().navigationBarsPadding().imePadding()) {
        CompositionLocalProvider(LocalFriendsClose provides { s.close() }) { Box(Modifier.fillMaxSize()) { FriendsFrame(s.nav, s.host, wide = false) } }
    }
}

/** Which device of a friend is in [notebook] now: as our guest, or as the owner we are guests of. */
fun friendDevice(f: FriendInfo, notebook: String): String? {
    return SyncHub.guests.firstOrNull { it.notebook == notebook && it.device in f.nodes }?.device
        ?: SyncHub.joined.firstOrNull { it.notebook == notebook && !it.revoked && it.owner in f.nodes && it.online }?.owner
}

/** A place on [sheet] with its picture made small off the UI thread. */
fun placeOf(notebook: String, title: String, sheet: String, label: String, at: List<Float>, bmp: android.graphics.Bitmap?, done: (FriendPart.Place) -> Unit) =
    N0te.background({ bmp?.let { PlacePicture.jpeg(it) } ?: ByteArray(0) }) { r -> done(FriendPart.Place(notebook = notebook, sheet = sheet, at = at, title = title, label = label, picture = r.getOrDefault(ByteArray(0)), here = true)) }
