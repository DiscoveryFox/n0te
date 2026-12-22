package dev.n0bridge.n0te

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FriendPart
import java.io.ByteArrayOutputStream

/** The picture that goes with a place: small enough for every way (JPEG under 60 KB). */
object PlacePicture {
    const val MAX_BYTES = 58_000
    private const val SIDE = 720

    /** Off the UI thread; [bmp] is let go. Empty: it wouldn't get small enough. */
    fun jpeg(bmp: Bitmap): ByteArray {
        var side = SIDE
        var from = bmp
        while (side >= 180) {
            val k = minOf(1f, side.toFloat() / maxOf(from.width, from.height))
            val small = if (k < 1f) Bitmap.createScaledBitmap(from, maxOf(1, (from.width * k).toInt()), maxOf(1, (from.height * k).toInt()), true) else from
            if (small !== from) { from.recycle(); from = small }
            for (q in intArrayOf(85, 70, 52)) {
                val out = ByteArrayOutputStream()
                from.compress(Bitmap.CompressFormat.JPEG, q, out)
                if (out.size() <= MAX_BYTES) { from.recycle(); return out.toByteArray() }
            }
            side = side * 2 / 3
        }
        from.recycle()
        return ByteArray(0)
    }
}

/**
 * "{Titel} teilen" in the share menu's place: friends and groups to tick, what they may do, the
 * invitation goes with one tap. [link]: someone else by link, as before.
 */
@Composable
fun FriendsShareBody(notebook: String, title: String, back: () -> Unit, close: () -> Unit, link: () -> Unit) {
    val o = Friends.over ?: return
    var picked by remember { mutableStateOf<Set<String>>(emptySet()) }
    var write by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    val list = FriendsLogic.targets(o)
    val chosen = list.filter { it.chat in picked }
    MenuBack("${title.ifBlank { "Notizbuch" }} teilen", back)
    list.forEach { t ->
        val on = t.chat in picked
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable { picked = if (on) picked - t.chat else picked + t.chat }.padding(horizontal = 14.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
            Face(t.name, t.colour, 32.dp, online = if (t.group) null else t.online, count = if (t.group) t.members else 0)
            Column(Modifier.weight(1f).padding(horizontal = 11.dp)) {
                Text(t.name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(FriendsLogic.shareLine(t, o, notebook), color = Ui.Muted, fontSize = 11.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Tick(on)
        }
    }
    MenuSeg(listOf("Nur lesen", "Mitschreiben"), if (write) 1 else 0) { write = it == 1 }
    FriendsLogic.onlyRead(chosen, write).forEach { MenuNoteLine("$it darf nur lesen (Was $it darf).") }
    Box(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 8.dp)) {
        Btn(if (chosen.isEmpty()) "Einladen" else "${chosen.size} einladen", BtnKind.PRIMARY, Modifier.fillMaxWidth(), enabled = chosen.isNotEmpty() && !busy) {
            busy = true
            // One after the other: a refusal names whom it was about.
            var left = chosen.size
            val went = ArrayList<String>()
            fun done() { if (--left == 0) { busy = false; if (went.isNotEmpty()) { Friends.toast("An ${FriendsLogic.names(went)} geteilt"); close() } } }
            chosen.forEach { t -> Friends.share(t.chat, notebook, write && t.mayWrite, "", failed = { Friends.toast("${t.name}: $it"); done() }) { went += t.name; done() } }
        }
    }
    MenuLine()
    MenuSub(Glyph.LINK, "Jemand anderes per Link") { link() }
}

/** The tick at a row's end. */
@Composable
fun Tick(on: Boolean) {
    val shape = Rows.shape(11f)
    Box(Modifier.clip(shape).background(if (on) Ui.Red else Color.Transparent).border(1.5.dp, if (on) Ui.Red else Ui.Muted, shape).padding(3.dp)) { GlyphIcon(Glyph.CHECK, if (on) Ui.OnAccent else Color.Transparent, 15.dp) }
}

/** What is about to be sent from a page: a cutting, the page, or a note for a spot. [chat]: for whom, if that is clear already. */
class FriendsDraft(val place: FriendPart.Place, val kind: Kind, val chat: String = "") { enum class Kind { CUTTING, PAGE, NOTE } }

/** "Ausschnitt schicken", "Seite schicken", "Zettel für Lea": to whom, with which words (or by hand). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FriendsSendCard(d: FriendsDraft, close: () -> Unit) {
    val list = FriendsLogic.targets(Friends.over)
    var picked by remember { mutableStateOf(if (d.chat.isNotEmpty()) setOf(d.chat) else if (list.size == 1) setOf(list[0].chat) else emptySet()) }
    var text by remember { mutableStateOf("") }
    var hand by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    val ctx = LocalContext.current
    val pad = remember { InkPad(ctx) }
    var written by remember { mutableStateOf(false) }
    val note = d.kind == FriendsDraft.Kind.NOTE
    val chosen = list.filter { it.chat in picked }
    fun go(stick: Boolean) {
        val words = FriendsLogic.parts(text, listOfNotNull(if (hand) FriendsLogic.ink(pad.strokes) else null)).orEmpty()
        busy = true
        var left = chosen.size
        var ok = false
        fun done() { if (--left == 0) { busy = false; if (ok) close() } }
        chosen.forEach { t ->
            val parts = listOf(d.place) + words
            val then = { s: String -> ok = true; Friends.toast(FriendsLogic.sentToast(t.name, s)); done() }
            val fail = { s: String -> Friends.toast("${t.name}: $s"); done() }
            if (stick) Friends.stick(t.chat, parts, fail, then) else Friends.send(t.chat, parts, "", fail, then)
        }
    }
    androidx.compose.ui.window.Dialog(onDismissRequest = close, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
        N0teType {
            Column(Modifier.padding(16.dp).widthIn(max = 520.dp).fillMaxWidth().panel().verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(13.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading(when (d.kind) { FriendsDraft.Kind.CUTTING -> "Ausschnitt schicken"; FriendsDraft.Kind.PAGE -> "Seite schicken"; FriendsDraft.Kind.NOTE -> if (chosen.isEmpty()) "Zettel" else "Zettel für ${FriendsLogic.names(chosen.map { it.name })}" }, 20.sp, Modifier.weight(1f), oneLine = true)
                    RoundBtn(Glyph.CLOSE, "Schließen", onClick = close)
                }
                val pic = rememberPicture(d.place.picture.takeIf { it.isNotEmpty() })
                if (!note && pic != null) Image(pic, null, Modifier.fillMaxWidth().heightIn(max = 190.dp).clip(Rows.shape(10f)).background(Color.White), contentScale = ContentScale.Fit)
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    list.forEach { t ->
                        val on = t.chat in picked
                        Column(Modifier.width(76.dp).clip(Rows.shape(14f)).then(if (on) Modifier.background(Rows.picked).border(2.dp, Ui.Red, Rows.shape(14f)) else Modifier)
                            .clickable { picked = if (on) picked - t.chat else picked + t.chat }.padding(vertical = 8.dp, horizontal = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                            Face(t.name, t.colour, 44.dp, online = if (t.group) null else t.online, count = if (t.group) t.members else 0)
                            Text(t.name, color = Ui.Chalk, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 5.dp))
                        }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    LinesField(text, if (note) "Was soll draufstehen?" else "Dazu schreiben …", Modifier.weight(1f)) { text = it.take(4_000) }
                    if (!hand) RoundBtn(Glyph.PEN, "Von Hand", size = 44.dp) { hand = true }
                }
                if (hand) InkSheet(pad, { hand = false }) { written = pad.strokes.isNotEmpty() }
                val words = text.isNotBlank() || (hand && written)
                if (note) Plain("Zettel sind nie im PDF und nicht im Notizbuch.", size = 12.5f, muted = true)
                FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (note) Btn("Kleben", BtnKind.PRIMARY, enabled = chosen.isNotEmpty() && words && !busy) { go(true) }
                    else {
                        Btn("Als Zettel", enabled = chosen.isNotEmpty() && words && !busy) { go(true) }
                        Btn("Schicken", BtnKind.PRIMARY, enabled = chosen.isNotEmpty() && !busy) { go(false) }
                    }
                }
            }
        }
    }
}
