package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FriendMessage
import uniffi.n0te_ffi.FriendPart

/**
 * Friends' notes on the pages: their own layer above the notebook's view. They are in no
 * notebook, in no export and in no picture; they hang on their page and move and grow with it.
 */
object Zettel {
    /** A sticky note's yellow, and what stands on it. */
    val PAPER = Color(0xFFF7E08A)
    val INK = Color(0xFF3A2F10)
}

/** What the layer needs from the pane it lies on. */
class ZettelPane(val notebook: String, val view: NotebookView, val label: (Placed) -> String, val answer: (chat: String, m: FriendMessage) -> Unit)

/**
 * The notes and questions on the pages laid out in [z]'s view. [moved] is read where a note is
 * placed (it counts up when the view moves), so moving the page only moves the layer.
 */
@Composable
fun ZettelLayer(z: ZettelPane, all: List<Placed>, moved: () -> Int) {
    if (!Friends.any) return
    // Only the pages in view and a screen around it are asked about and laid out.
    val laid = androidx.compose.runtime.rememberUpdatedState(all)
    val pages by remember(z) {
        androidx.compose.runtime.derivedStateOf {
            moved()
            val w = z.view.worldView().apply { inset(-300f, -height()) }
            laid.value.filter { it.isBoard || android.graphics.RectF.intersects(it.rect, w) }
        }
    }
    val notes = remember(z.notebook) { mutableStateMapOf<String, List<FriendMessage>>() }
    var questions by remember(z.notebook) { mutableStateOf<List<FriendMessage>>(emptyList()) }
    var opened by remember { mutableStateOf<FriendMessage?>(null) }
    val tick = Friends.pageTick
    val ids = remember(pages) { pages.map { it.sheetId } }
    LaunchedEffect(ids, tick) {
        // Many news in a row (a conversation catching up) are one look.
        kotlinx.coroutines.delay(120)
        Friends.pageNotes(z.notebook, ids) { found, asked -> notes.keys.retainAll(found.keys); found.forEach { (k, v) -> if (notes[k] != v) notes[k] = v }; questions = asked }
    }
    if (notes.isEmpty() && questions.isEmpty()) return
    val d = androidx.compose.ui.platform.LocalDensity.current.density
    Box(Modifier.fillMaxSize().clipToBounds()) {
        for (p in pages) {
            val list = FriendsLogic.open(notes[p.sheetId].orEmpty())
            val at = FriendsLogic.notePlaces(list.map { FriendsLogic.place(it)?.at.orEmpty() }, p.rect.width().takeIf { !p.isBoard } ?: 0f, p.rect.height().takeIf { !p.isBoard } ?: 0f)
            list.forEachIndexed { k, m ->
                androidx.compose.runtime.key(m.id) { Sticky(m, z.view, p, at[k], d, moved) { opened = m } }
            }
            questions.filter { q -> FriendsLogic.place(q)?.sheet == p.sheetId }.forEach { q -> androidx.compose.runtime.key(q.id) { Question(q, z, p, d, moved) } }
        }
    }
    opened?.let { m -> NoteCard(m, pages.firstOrNull { it.sheetId == FriendsLogic.place(m)?.sheet }?.let(z.label) ?: FriendsLogic.place(m)?.label.orEmpty(), { opened = null }) { opened = null; z.answer(m.chat, m) } }
}

/** A note as it hangs on its page: page points are its dp, the layer scales it with the page. */
@Composable
private fun Sticky(m: FriendMessage, view: NotebookView, p: Placed, at: Pair<Float, Float>, d: Float, moved: () -> Int, onClick: () -> Unit) {
    val lean = remember(m.id) { FriendsLogic.lean(m.id) }
    val colour = Friends.colourOf(m)
    Column(Modifier.graphicsLayer {
        moved()
        val k = view.scale / d
        transformOrigin = TransformOrigin(0f, 0f)
        translationX = view.toScreenX(p.rect.left + at.first); translationY = view.toScreenY(p.rect.top + at.second)
        scaleX = k; scaleY = k; rotationZ = lean
        // Out of sight: not drawn (a long notebook keeps every page laid out).
        alpha = if (translationX > view.width + 300 * k * d || translationY > view.height || translationY < -200 * k * d || translationX < -300 * k * d) 0f else 1f
    }.requiredWidth(FriendsLogic.NOTE_W.dp).heightIn(min = 56.dp, max = FriendsLogic.NOTE_H.dp).shadow(4.dp, RoundedCornerShape(2.dp)).background(Zettel.PAPER).clickable(onClickLabel = "Zettel von ${m.name}", onClick = onClick).padding(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        m.parts.forEach { x ->
            when (x) {
                is FriendPart.Text -> Text(x.text, color = Zettel.INK, fontSize = 13.sp, lineHeight = 15.sp, fontFamily = Type.Hand, maxLines = 4, overflow = TextOverflow.Ellipsis)
                is FriendPart.Ink -> InkView(x, 50.dp)
                else -> {}
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Face(m.name, colour, 13.dp)
            Text(if (m.mine) "Du" else m.name, color = Zettel.INK.copy(alpha = 0.75f), fontSize = 8.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 5.dp))
        }
    }
}

/** "Lea fragt hier": a small flag in their colour at the spot; it keeps its size. */
@Composable
private fun Question(q: FriendMessage, z: ZettelPane, p: Placed, d: Float, moved: () -> Int) {
    val at = FriendsLogic.place(q)?.at ?: return
    val colour = Color(Friends.colourOf(q) or 0xFF000000.toInt())
    val on = Color(FriendsLogic.inkOn(Friends.colourOf(q)))
    Row(Modifier.graphicsLayer {
        moved()
        val x = z.view.toScreenX(p.rect.left + at[0]); val y = z.view.toScreenY(p.rect.top + at[1])
        translationX = x; translationY = y - 34 * d
        alpha = if (x < -200 * d || y < -10 * d || x > z.view.width || y > z.view.height + 40 * d) 0f else 1f
    }.clip(RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp, bottomEnd = 12.dp, bottomStart = 0.dp)).background(colour).clickable { z.answer(q.chat, q) }.padding(start = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("${q.name.take(24)} fragt hier", color = on, fontSize = 12.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        Box(Modifier.clickable(onClickLabel = "Ausblenden") { Friends.refuse(q.id); Friends.pagesChanged() }.padding(horizontal = 10.dp, vertical = 9.dp)) { GlyphIcon(Glyph.CLOSE, on, 13.dp) }
    }
}

/** A note opened: all of it, answer it, done with it. */
@Composable
private fun NoteCard(m: FriendMessage, label: String, close: () -> Unit, answer: () -> Unit) = androidx.compose.ui.window.Dialog(close) {
    N0teType {
        Column(Modifier.widthIn(max = 420.dp).fillMaxWidth().panel().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Face(m.name, Friends.colourOf(m), 40.dp)
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(if (m.mine) "Dein Zettel" else "Zettel von ${m.name}", color = Ui.Chalk, fontSize = 16.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (label.isNotEmpty()) Plain("Klebt auf $label", size = 13f, muted = true)
                }
                RoundBtn(Glyph.CLOSE, "Schließen", onClick = close)
            }
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(3.dp)).background(Zettel.PAPER).border(1.dp, Zettel.INK.copy(alpha = 0.12f)).heightIn(max = 300.dp).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                m.parts.forEach { x -> when (x) {
                    is FriendPart.Text -> Text(x.text, color = Zettel.INK, fontSize = 20.sp, lineHeight = 25.sp, fontFamily = Type.Hand)
                    is FriendPart.Ink -> InkView(x, 240.dp)
                    else -> {}
                } }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                Btn("Antworten", onClick = answer)
                if (m.mine) Btn("Entfernen", BtnKind.PRIMARY) { close(); Friends.call({ it.friendsDelete(m.chat, m.id) }) { Friends.pagesChanged() } }
                else Btn("Erledigt", BtnKind.PRIMARY) { close(); Friends.call({ it.friendsDone(m.chat, m.id, true) }) { Friends.pagesChanged() } }
            }
        }
    }
}
