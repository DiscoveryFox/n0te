package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FriendMessage
import uniffi.n0te_ffi.FriendPart

/** A message that just came, shown small over the notebook: [id] is the message's. */
data class FriendsQuick(val chat: String, val id: String, val title: String, val text: String)

/** The signs there are, with their glyphs. */
object Signs {
    class Sign(val id: String, val word: String, val glyph: Glyph)
    val all: List<Sign> by lazy { uniffi.n0te_ffi.friendsSigns().mapNotNull { s -> runCatching { Glyph.valueOf(s.glyph) }.getOrNull()?.let { Sign(s.id, s.word, it) } } }
}

/** The five signs in a row, to put one under [m]; the own one is lit and goes with a second tap. */
@Composable
fun SignRow(m: FriendMessage, modifier: Modifier = Modifier, done: () -> Unit = {}) = Row(modifier, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
    Signs.all.forEach { s ->
        val on = m.signs.any { it.mine && it.sign == s.id }
        RoundBtn(s.glyph, s.word, on = on, size = 42.dp) { done(); Friends.react(m, s.id) }
    }
}

/** What stands under a message: each sign with how many put it there. A tap does the same. */
@Composable
fun SignPills(m: FriendMessage, can: Boolean, modifier: Modifier = Modifier) {
    if (m.signs.isEmpty()) return
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        m.signs.forEach { x ->
            val s = Signs.all.firstOrNull { it.id == x.sign } ?: return@forEach
            val shape = Rows.shape(12f)
            Row(Modifier.clip(shape).background(onCard()).border(1.dp, if (x.mine) Ui.Red else Ui.Border, shape)
                .clickable(onClickLabel = "${s.word}: ${FriendsLogic.names(x.names)}") { if (can && !m.mine) Friends.react(m, s.id) else Friends.toast("${s.word}: ${FriendsLogic.names(x.names)}") }
                .padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(s.glyph, if (x.mine) Ui.Red else Ui.Chalk, 14.dp)
                if (x.names.size > 1) Text("${x.names.size}", color = Ui.Chalk, fontSize = 12.sp, modifier = Modifier.padding(start = 5.dp))
            }
        }
    }
}

/** What lies on a card: a shade of the text's colour (in some designs the card itself is as light as [Ui.Elevated], and a bubble on it had no edge). */
private fun onCard() = Ui.Chalk.copy(alpha = 0.1f)

/** A field with its button, for an answer on the spot. */
@Composable
fun AnswerField(value: String, hint: String, busy: Boolean, change: (String) -> Unit, send: () -> Unit) = Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    LinesField(value, hint, Modifier.weight(1f), maxLines = 4) { change(it.take(20_000)) }
    RoundBtn(Glyph.SEND, "Schicken", accent = true, enabled = value.isNotBlank() && !busy, size = 42.dp, onClick = send)
}

/** The friends' button beside the page number: who wrote last, and how much is unread. */
@Composable
fun FriendsChip(open: (String) -> Unit) {
    val o = Friends.over
    val t = FriendsLogic.chip(o) ?: return
    Row(Modifier.clip(Rows.shape(14f)).background(Ui.Chip).clickable(onClickLabel = "Gespräch mit ${t.name}") { open(t.chat) }.padding(horizontal = 6.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        // (Too small for a count on a group: it hid the sign.)
        Face(t.name, t.colour, 22.dp, online = if (t.group) null else t.online, group = t.group)
        UnreadCount(Friends.unread)
    }
}

/**
 * The small message over a notebook. It goes by itself unless it is unfolded; it takes neither
 * the keyboard nor a stroke beside it. [open]: the whole conversation in the panel.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun QuickCard(q: FriendsQuick, modifier: Modifier, open: (String) -> Unit) {
    val unfolded = Friends.quickOpen
    LaunchedEffect(q, unfolded) { if (!unfolded) { kotlinx.coroutines.delay(QUICK_MS); if (Friends.quick == q) Friends.quickAway() } }
    val t = FriendsLogic.targets(Friends.over).firstOrNull { it.chat == q.chat }
    Column(modifier.widthIn(max = 340.dp).fillMaxWidth().shadow(10.dp, Rows.shape(18f)).panel().pointerInput(Unit) { detectTapGestures {} }.padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            Row(Modifier.weight(1f).clip(Rows.shape(12f)).clickable(onClickLabel = "Gespräch öffnen") { Friends.quickAway(); open(q.chat) }, verticalAlignment = if (unfolded) Alignment.CenterVertically else Alignment.Top) {
                Face(t?.name ?: q.title, t?.colour ?: FriendsLogic.GROUP_COLOUR, 34.dp, online = t?.takeIf { !it.group }?.online, count = t?.takeIf { it.group }?.members ?: 0)
                Column(Modifier.padding(start = 10.dp)) {
                    Text(if (unfolded) t?.name ?: q.title else q.title, color = Ui.Chalk, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (!unfolded && q.text.isNotEmpty()) Text(q.text, color = Ui.Chalk, fontSize = 14.sp, lineHeight = 19.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    val typing = FriendsLogic.typing(Friends.typists[q.chat].orEmpty(), t?.group == true)
                    if (unfolded && typing != null) Text(typing, color = Ui.Red, fontSize = 12.sp, maxLines = 1)
                }
            }
            RoundBtn(Glyph.CLOSE, "Schließen", size = 34.dp) { Friends.quickAway() }
        }
        if (unfolded) QuickTalk(q.chat, t)
        // (Someone whose conversation is only there to be read gets no answer.)
        else if (t != null) Btn("Antworten") { if (Friends.talk(q.chat).editing != null) { Friends.quickAway(); open(q.chat) } else Friends.quickOpen = true }
    }
}

private const val QUICK_MS = 8_000L

/** The unfolded part: the last messages, quick answers, a field. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun QuickTalk(chat: String, t: FriendsLogic.Target?) {
    val talk = remember(chat) { Friends.talk(chat) }
    var busy by remember(chat) { mutableStateOf(false) }
    DisposableEffect(chat) { Friends.show(chat); onDispose { Friends.hide(chat) } }
    val maySend = Friends.over?.friends?.firstOrNull { it.chat == chat }?.rules?.send
    talk.list.takeLast(3).forEach { m -> SmallLine(m, t?.group == true, FriendsLogic.asks(m, maySend ?: true, Friends.looked)) }
    fun send(parts: List<FriendPart>?, own: Boolean) {
        if (parts == null || busy) return
        busy = true
        // A quick word leaves what is being written in the field alone.
        Friends.send(chat, parts, if (own) talk.reply?.id.orEmpty() else "", failed = { busy = false; Friends.toast(it) }) { busy = false; if (own) { talk.draft = ""; talk.attached = emptyList(); talk.reply = null } }
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        FriendsLogic.QUICK.forEach { w ->
            val shape = Rows.shape(14f)
            Text(w, color = Ui.Chalk, fontSize = 13.5.sp, modifier = Modifier.clip(shape).background(onCard()).clickable(enabled = !busy) { send(FriendsLogic.parts(w, emptyList()), false) }.padding(horizontal = 13.dp, vertical = 9.dp))
        }
    }
    AnswerField(talk.draft, "Nachricht", busy, { talk.draft = it; if (it.isNotBlank()) Friends.wrote(chat, "") }) { send(FriendsLogic.parts(talk.draft, talk.attached), true) }
}

/** One message in few lines: who, what it says. */
@Composable
fun SmallLine(m: FriendMessage, named: Boolean, ask: Boolean = false, lines: Int = 8) {
    val hand = m.parts.firstNotNullOfOrNull { it as? FriendPart.Ink }
    val text = if (ask) "${m.name} möchte dir etwas schicken" else if (m.deleted) "Gelöscht" else FriendsLogic.text(m).ifEmpty { if (hand != null) "" else Friends.words.line(m) }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = if (m.mine) Alignment.End else Alignment.Start) {
        if (named && !m.mine) Text(m.name, color = Friends.nameColour(m), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Column(Modifier.clip(Rows.shape(13f)).background(if (m.mine) Ui.Chalk else onCard()).padding(horizontal = 11.dp, vertical = 7.dp)) {
            if (text.isNotEmpty()) Text(text, color = if (m.deleted) Ui.Muted else if (m.mine) Ui.Black else Ui.Chalk, fontSize = 14.sp, lineHeight = 19.sp, maxLines = lines, overflow = TextOverflow.Ellipsis)
            if (hand != null && !ask && !m.deleted) Box(Modifier.clip(Rows.shape(8f)).background(Color.White).padding(5.dp)) { InkView(hand, 180.dp) }
        }
    }
}
