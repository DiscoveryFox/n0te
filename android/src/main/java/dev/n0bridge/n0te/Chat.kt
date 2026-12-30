package dev.n0bridge.n0te

import android.graphics.BitmapFactory
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.n0te_ffi.FfiPen
import uniffi.n0te_ffi.FriendFileState
import uniffi.n0te_ffi.FriendInfo
import uniffi.n0te_ffi.FriendMessage
import uniffi.n0te_ffi.FriendPart
import uniffi.n0te_ffi.FriendStage
import uniffi.n0te_ffi.FriendsGroup
import uniffi.n0te_ffi.FriendsOverview

/** Someone else's picture, never larger in memory than needed; null when it can't be read. */
@Composable
fun rememberPicture(bytes: ByteArray?, path: String = "", px: Int = 900): ImageBitmap? = produceState<ImageBitmap?>(null, bytes, path) {
    value = withContext(Dispatchers.IO) {
        runCatching {
            fun decode(o: BitmapFactory.Options) = if (bytes != null) BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o) else BitmapFactory.decodeFile(path, o)
            val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            decode(o)
            if (o.outWidth <= 0 || o.outHeight <= 0) return@runCatching null
            var s = 1
            while (maxOf(o.outWidth, o.outHeight) / s > px * 2) s *= 2
            decode(BitmapFactory.Options().apply { inSampleSize = s })?.asImageBitmap()
        }.getOrNull()
    }
}.value

/** The shape of a message: the design's corners, the sender's lower one small. */
private fun bubble(mine: Boolean, last: Boolean): androidx.compose.ui.graphics.Shape {
    val r = when (Ui.look.corner) { "square" -> 0f; "cut", "hand" -> return Chrome.shape(if (Ui.look.corner == "cut") 8f else 16f, if (mine) 7u else 11u); else -> 18f }
    val small = if (last) minOf(r, 5f) else r
    return if (mine) RoundedCornerShape(r.dp, r.dp, small.dp, r.dp) else RoundedCornerShape(r.dp, r.dp, r.dp, small.dp)
}

/** One conversation: its head, the messages, what is being written. */
@Composable
fun TalkPage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, chat: String, two: Boolean) {
    val f = o.friends.firstOrNull { it.chat == chat }
    val g = o.groups.firstOrNull { it.chat == chat }
    val title = f?.name ?: g?.name ?: o.chats.firstOrNull { it.chat == chat }?.title ?: ""
    val talk = remember(chat) { Friends.talk(chat) }
    val owner = LocalContext.current as? androidx.lifecycle.LifecycleOwner
    DisposableEffect(chat) {
        Friends.show(chat)
        // Back in front: what came meanwhile is read now.
        val watch = androidx.lifecycle.LifecycleEventObserver { _, ev -> if (ev == androidx.lifecycle.Lifecycle.Event.ON_RESUME) { talk.reload(); talk.read() } }
        owner?.lifecycle?.addObserver(watch)
        onDispose { owner?.lifecycle?.removeObserver(watch); Friends.hide(chat) }
    }
    Column(Modifier.fillMaxSize()) {
        TalkHead(nav, host, o, chat, title, f, g, two)
        Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
        if (f != null && FriendsLogic.doubt(f) != null) Box(Modifier.padding(10.dp)) { DoubtCard(f, nav) }
        Messages(Modifier.weight(1f), host, o, talk, f, g, title)
        when {
            f?.blocked == true -> ClosedLine("Du hast ${f.name} blockiert.") { Btn("Aufheben") { Friends.call({ it.friendsBlock(f.person, false) }) { Friends.refresh() } } }
            g?.out == true -> ClosedLine("Du bist nicht mehr in dieser Gruppe.") {}
            f == null && g == null -> ClosedLine("${FriendsLogic.READ_ONLY}.") {}
            else -> Composer(host, talk, title)
        }
    }
}

@Composable
private fun ClosedLine(text: String, action: @Composable () -> Unit) = Row(Modifier.fillMaxWidth().padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
    Plain(text, Modifier.weight(1f), 14f, muted = true); action()
}

@Composable
private fun TalkHead(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, chat: String, title: String, f: FriendInfo?, g: FriendsGroup?, two: Boolean) {
    val now = rememberNow()
    var menu by remember { mutableStateOf(false) }
    var delete by remember { mutableStateOf(false) }
    val former = f == null && g == null && o.chats.any { it.chat == chat && FriendsLogic.former(it) }
    val about = { if (f != null) nav.go(FriendsPage.About(f.person)) else if (g != null) nav.go(FriendsPage.Group(chat)) }
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(start = if (two) 14.dp else 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (!two) RoundBtn(Glyph.BACK, "Zurück") { nav.back() }
        Row(Modifier.weight(1f).clip(Rows.shape(14f)).clickable(enabled = f != null || g != null, onClick = about).padding(horizontal = 6.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Face(title, f?.colour?.toInt() ?: FriendsLogic.GROUP_COLOUR, 40.dp, online = f?.online, count = g?.let { FriendsLogic.joined(it) } ?: 0, ground = Ui.Black)
            Column(Modifier.padding(start = 12.dp)) {
                Text(title, color = Ui.Chalk, fontSize = 16.5.sp, fontWeight = FontWeight.Medium, fontFamily = Voice.titleFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val typing = FriendsLogic.typing(Friends.typists[chat].orEmpty(), g != null)
                val line = typing ?: f?.let { FriendsLogic.presence(it, now) } ?: g?.let { FriendsLogic.people(it) } ?: if (former) "Kein Freund mehr" else ""
                if (line.isNotEmpty()) Text(line, color = if (typing != null) Ui.Red else Ui.Muted, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val b = host.beside
        if (f != null && b != null && b.canFollow(f)) RoundBtn(Glyph.EYE, "Folgen", on = b.follows(f)) { b.follow(f) }
        if (f != null || g != null || former) Box {
            RoundBtn(Glyph.MORE, "Mehr") { menu = true }
            if (menu) UnderMenu({ menu = false }) {
                if (f != null) {
                    MenuRow(Glyph.PERSON, "Über ${f.name}") { menu = false; about() }
                    MenuSwitch(Glyph.BELL_OFF, "Stumm", f.rules.quiet) { Friends.rule(f.person, "quiet", it) }
                } else if (g != null) {
                    if (!g.out) MenuRow(Glyph.BOOK, "Lerngruppe") { menu = false; nav.go(FriendsPage.Study(chat)) }
                    MenuRow(Glyph.PEOPLE, "Gruppe") { menu = false; about() }
                    MenuSwitch(Glyph.BELL_OFF, "Stumm", o.chats.firstOrNull { it.chat == chat }?.quiet == true) { on -> Friends.call({ it.friendsChatQuiet(chat, on) }) { Friends.refresh() } }
                } else MenuRow(Glyph.TRASH, "Gespräch löschen", danger = true) { menu = false; delete = true }
            }
        }
        LocalFriendsClose.current?.let { RoundBtn(Glyph.CLOSE, "Schließen", onClick = it) }
    }
    if (delete) AskDialog("Gespräch löschen?", "Es geht von allen deinen Geräten.", { delete = false }) {
        Btn("Behalten", BtnKind.QUIET) { delete = false }
        Btn(Ui.word("delete", "Löschen"), BtnKind.PRIMARY) { delete = false; Friends.call({ it.friendsChatDelete(chat) }) { Friends.refresh(); nav.open(FriendsPage.Home) } }
    }
}

// --- the messages -----------------------------------------------------------------------------------

@Composable
private fun Messages(modifier: Modifier, host: FriendsHost, o: FriendsOverview, talk: Friends.Talk, f: FriendInfo?, g: FriendsGroup?, title: String) {
    val list = rememberLazyListState()
    val now = rememberNow()
    val lines = remember(talk.list, g != null, now) { FriendsLogic.lines(talk.list, g != null, now).asReversed() }
    // Something new at the end: shown, unless one is reading further up.
    val newest = talk.list.lastOrNull()
    LaunchedEffect(newest?.id) { if (newest != null && (newest.mine || list.firstVisibleItemIndex <= 2)) list.scrollToItem(0) }
    LaunchedEffect(talk) { snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index to list.layoutInfo.totalItemsCount }.collect { (at, of) -> if (at != null && at > of - 8) talk.older() } }
    // The last message seen at the end: what came after it is counted on the button down there.
    var seen by remember(talk) { mutableStateOf("") }
    val up by remember { androidx.compose.runtime.derivedStateOf { list.firstVisibleItemIndex > 2 } }
    LaunchedEffect(up, newest?.id) { if (!up || seen.isEmpty()) seen = newest?.id.orEmpty() }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var lit by remember { mutableStateOf("") }
    LaunchedEffect(lit) { if (lit.isNotEmpty()) { kotlinx.coroutines.delay(1_400); lit = "" } }
    fun jump(id: String) { val i = lines.indexOfFirst { it.m.id == id }; if (i >= 0) scope.launch { list.animateScrollToItem(i, -200); lit = id } }
    var state by remember { mutableStateOf<FriendMessage?>(null) }
    var picture by remember { mutableStateOf<FriendPart.Place?>(null) }
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val widest = minOf(maxWidth * 0.82f, 460.dp)
        LazyColumn(Modifier.fillMaxSize(), state = list, reverseLayout = true, contentPadding = PaddingValues(horizontal = 12.dp, vertical = 12.dp)) {
            items(lines, key = { it.m.id }) { l ->
                Column(Modifier.fillMaxWidth().then(if (lit == l.m.id) Modifier.clip(Rows.shape(12f)).background(Rows.picked) else Modifier)) {
                    if (l.m.id == talk.newFrom) Row(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.weight(1f).height(1.dp).background(Ui.Red))
                        Text("Neu", color = Ui.Red, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 10.dp))
                        Box(Modifier.weight(1f).height(1.dp).background(Ui.Red))
                    }
                    l.day?.let { Text(it, color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 8.dp)) }
                    if (l.name) Text(l.m.name, color = Color(g?.members?.firstOrNull { it.person == l.m.person }?.colour?.toInt() ?: FriendsLogic.GROUP_COLOUR), fontSize = 12.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 6.dp, top = 6.dp, bottom = 3.dp))
                    MessageView(l, widest, host, o, talk, f, title, { state = l.m }, ::jump) { picture = it }
                }
            }
            if (talk.loaded && talk.end) item(key = "start") {
                Text(if (g == null) "Nur ihr könnt das lesen. Wer dein entsperrtes Gerät hat, kann es auch." else "Nur die Gruppe kann das lesen. Wer dein entsperrtes Gerät hat, kann es auch.",
                    color = Ui.Muted, fontSize = 12.5.sp, lineHeight = 17.sp, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(horizontal = 28.dp, vertical = 16.dp))
            }
        }
        if (up) Box(Modifier.align(Alignment.BottomEnd).padding(12.dp)) {
            val new = FriendsLogic.newSince(talk.list, seen)
            Row(Modifier.clip(Rows.shape(22f)).background(Ui.Elevated).border(1.dp, Ui.Border, Rows.shape(22f)).clickable(onClickLabel = "Zum Ende") { scope.launch { list.animateScrollToItem(0) } }.padding(11.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) { UnreadCount(new); GlyphIcon(Glyph.CHEVRON_DOWN, Ui.Chalk, 20.dp) }
        }
    }
    state?.let { m -> StateDialog(m, if (g != null) "alle" else title) { state = null } }
    picture?.let { p -> androidx.compose.ui.window.Dialog({ picture = null }) {
        N0teType { Column(Modifier.widthIn(max = 560.dp).panel().clickable { picture = null }.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(listOf(p.title, p.label).filter { it.isNotEmpty() }.joinToString(", "), color = Ui.Chalk, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            rememberPicture(p.picture)?.let { Image(it, null, Modifier.fillMaxWidth().heightIn(max = 560.dp).clip(Rows.shape(10f)).background(Color.White), contentScale = ContentScale.Fit) }
            Plain("Diese Seite hast du hier nicht", size = 13f, muted = true)
        } }
    } }
}

/** Where an own message is, in full; in a group for each person. */
@Composable
private fun StateDialog(m: FriendMessage, name: String, close: () -> Unit) {
    val s = m.sent ?: return
    val w = remember(m) { uniffi.n0te_ffi.friendsSentWords(s, name) }
    AskDialog(w.title, if (s.stage == FriendStage.LATE) w.text + "\n" + FriendsLogic.LATE_NEEDS else w.text, close) {
        if (m.each.size > 1) Column(Modifier.fillMaxWidth()) {
            m.each.forEach { e -> Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                StateGlyph(e.sent.stage)
                Text(e.name, color = Ui.Chalk, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 10.dp))
                Text(uniffi.n0te_ffi.friendsSentWords(e.sent, e.name).title, color = Ui.Muted, fontSize = 13.sp, maxLines = 1)
            } }
        }
        Btn("Gut", BtnKind.PRIMARY, onClick = close)
    }
}

@Composable
private fun StateGlyph(s: FriendStage) = when (s) {
    FriendStage.READ -> GlyphIcon(Glyph.EYE, Ui.Chalk, 14.dp)
    FriendStage.ARRIVED -> GlyphIcon(Glyph.CHECK, Online, 14.dp)
    FriendStage.READY -> GlyphIcon(Glyph.CLOUD, Color(0xFFE0A030), 14.dp)
    FriendStage.GOING -> GlyphIcon(Glyph.SEND, Ui.Muted, 13.dp)
    else -> GlyphIcon(Glyph.CLOCK, Ui.Muted, 14.dp)
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageView(l: FriendsLogic.Line, widest: androidx.compose.ui.unit.Dp, host: FriendsHost, o: FriendsOverview, talk: Friends.Talk, f: FriendInfo?, title: String, state: () -> Unit, jump: (String) -> Unit, enlarge: (FriendPart.Place) -> Unit) {
    val m = l.m
    val open = f?.blocked != true && (f != null || o.groups.any { it.chat == m.chat && !it.out })
    var menu by remember { mutableStateOf(false) }
    val sender = o.friends.firstOrNull { it.person == m.person }
    val shape = bubble(m.mine, l.last)
    val ground = if (m.mine) Ui.Chalk else Ui.Elevated
    val ink = if (m.mine) Ui.Black else Ui.Chalk
    Column(Modifier.fillMaxWidth().padding(top = 2.dp), horizontalAlignment = if (m.mine) Alignment.End else Alignment.Start) {
        Box {
            Column(Modifier.widthIn(max = widest).clip(shape).combinedClickable(onLongClick = { menu = true }, onLongClickLabel = "Mehr", onClick = {}), horizontalAlignment = if (m.mine) Alignment.End else Alignment.Start, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                when {
                    m.deleted -> Text("Gelöscht", color = Ui.Muted, fontSize = 14.sp, fontStyle = FontStyle.Italic, modifier = Modifier.border(1.dp, Ui.Border, shape).padding(horizontal = 14.dp, vertical = 9.dp))
                    else -> {
                        if (m.reply.isNotEmpty()) {
                            val to = talk.list.firstOrNull { it.id == m.reply }
                            Row(Modifier.clip(Rows.shape(10f)).background(Ui.Surface).clickable(enabled = to != null, onClickLabel = "Zur Nachricht") { jump(m.reply) }.padding(horizontal = 12.dp, vertical = 7.dp)) {
                                Text(if (to == null) "Antwort" else (if (to.mine) "Du" else to.name) + ": " + if (to.deleted) "Gelöscht" else Friends.words.line(to), color = Ui.Muted, fontSize = 12.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            }
                        }
                        if (m.note) Row(Modifier.clip(Rows.shape(10f)).background(Zettel.PAPER.copy(alpha = if (m.done) 0.45f else 1f)).padding(horizontal = 11.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            GlyphIcon(Glyph.NOTE, Zettel.INK, 15.dp)
                            Text(if (m.done) "Zettel, erledigt" else "Zettel", color = Zettel.INK, fontSize = 12.5.sp, modifier = Modifier.padding(start = 7.dp))
                        }
                        val ask = FriendsLogic.asks(m, sender?.rules?.send ?: (f == null), Friends.looked)
                        m.parts.forEach { p ->
                            if (ask && p !is FriendPart.Text && p !is FriendPart.Ink) return@forEach
                            PartView(m, p, host, shape, ground, ink, enlarge)
                        }
                        if (ask) Column(Modifier.settingsBox().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Plain("${m.name} möchte dir etwas schicken")
                            if (m.id in Friends.refused) Plain("Nicht angesehen", size = 13f, muted = true)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                if (m.id !in Friends.refused) Btn("Nein", BtnKind.QUIET) { Friends.refuse(m.id) }
                                Btn("Ansehen", BtnKind.PRIMARY) { Friends.look(m.id) }
                            }
                        }
                    }
                }
            }
            // Nobody there any more to answer or to take something back from: only copying is left.
            val former = f == null && o.groups.none { it.chat == m.chat }
            if (menu && former) { if (FriendsLogic.text(m).isEmpty() || m.deleted) menu = false else UnderMenu({ menu = false }, fromStart = !m.mine) { MenuRow(Glyph.COPY, Ui.word("copy", "Kopieren")) { menu = false; host.copyText(FriendsLogic.text(m)) } } }
            else if (menu) UnderMenu({ menu = false }, fromStart = !m.mine) {
                if (!m.deleted) {
                    if (!m.mine && open) SignRow(m, Modifier.padding(horizontal = 8.dp, vertical = 4.dp)) { menu = false }
                    MenuRow(Glyph.RETURN, "Antworten") { menu = false; talk.editing = null; talk.reply = m }
                    val text = FriendsLogic.text(m)
                    if (text.isNotEmpty()) MenuRow(Glyph.COPY, Ui.word("copy", "Kopieren")) { menu = false; host.copyText(text) }
                    if (m.note) MenuRow(if (m.done) Glyph.RETURN else Glyph.CHECK, if (m.done) "Wieder zeigen" else "Erledigt") { menu = false; Friends.call({ it.friendsDone(m.chat, m.id, !m.done) }) { talk.reload(); Friends.pagesChanged() } }
                    if (FriendsLogic.editable(m)) MenuRow(Glyph.PEN, "Bearbeiten") { menu = false; talk.reply = null; talk.editing = m; talk.draft = text; talk.attached = emptyList() }
                }
                if (m.mine && m.sent != null) MenuRow(Glyph.INFO, "Wo ist sie gerade?") { menu = false; state() }
                if (m.mine && !m.deleted) MenuRow(Glyph.TRASH, Ui.word("delete", "Löschen"), danger = true) { menu = false; Friends.call({ it.friendsDelete(m.chat, m.id) }) { Friends.toast("Gelöscht. Wer es schon gelesen hat, weiß es noch."); talk.reload(); Friends.pagesChanged() } }
            }
        }
        SignPills(m, open, Modifier.padding(top = 4.dp, start = 4.dp, end = 4.dp))
        if (l.last || l.state) Row(Modifier.clip(Rows.shape(8f)).clickable(enabled = l.state, onClick = state).padding(horizontal = 6.dp, vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(FriendsLogic.under(m), color = Ui.Muted, fontSize = 11.5.sp, fontFamily = Voice.metaFont, maxLines = 1)
            val s = m.sent
            if (l.state && s != null) {
                Spacer(Modifier.width(7.dp)); StateGlyph(s.stage)
                Text(remember(s, title) { uniffi.n0te_ffi.friendsSentWords(s, title).title }, color = if (s.stage == FriendStage.HERE || s.stage == FriendStage.LATE) Ui.Chalk else Ui.Muted, fontSize = 11.5.sp, maxLines = 1, modifier = Modifier.padding(start = 4.dp))
            }
        }
    }
}

/** A card inside a conversation: a picture or glyph at the left, two lines, then its buttons. */
@Composable
private fun ThingCard(lead: @Composable () -> Unit, title: String, sub: String, onClick: (() -> Unit)? = null, top: (@Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit)? = null, more: (@Composable () -> Unit)? = null) =
    Column(Modifier.widthIn(min = 220.dp).settingsBox().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(11.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
        top?.invoke(this)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            lead()
            Column(Modifier.weight(1f, fill = false)) {
                if (placeParts(title).second.isNotEmpty()) PlaceLine(title, Ui.Chalk, 14.5f, FontWeight.Medium)
                else Text(title, color = Ui.Chalk, fontSize = 14.5.sp, lineHeight = 19.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (sub.isNotEmpty()) Text(sub, color = Ui.Muted, fontSize = 12.5.sp, lineHeight = 17.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (more != null) more()
    }

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Buttons(content: @Composable () -> Unit) = androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() }

@Composable
private fun PartView(m: FriendMessage, p: FriendPart, host: FriendsHost, shape: androidx.compose.ui.graphics.Shape, ground: Color, ink: Color, enlarge: (FriendPart.Place) -> Unit) {
    when (p) {
        is FriendPart.Text -> Text(p.text, color = ink, fontSize = 15.sp, lineHeight = 21.sp, modifier = Modifier.clip(shape).background(ground).padding(horizontal = 14.dp, vertical = 9.dp))
        is FriendPart.Ink -> Box(Modifier.clip(shape).background(Color.White).padding(8.dp)) { InkView(p, 260.dp) }
        is FriendPart.Place -> {
            val pic = rememberPicture(p.picture.takeIf { it.isNotEmpty() })
            val spot = p.at.size >= 2
            ThingCard({ if (pic == null) GlyphIcon(Glyph.PAGE, Ui.Muted, 26.dp) }, top = {
                // Large enough to see which page it is; a cutting as wide as the card.
                if (pic != null) Image(pic, null, Modifier.align(Alignment.CenterHorizontally).then(if (spot) Modifier.width(260.dp).heightIn(max = 200.dp) else Modifier.heightIn(max = 190.dp).widthIn(max = 260.dp)).clip(Rows.shape(6f)).background(Color.White), contentScale = ContentScale.Fit)
            }, title = listOf(p.title, p.label).filter { it.isNotEmpty() }.joinToString(", ").ifEmpty { "Seite" }, sub = if (p.here) "Antippen springt hin" else "Diese Seite hast du hier nicht",
                onClick = { if (!p.here) { if (p.picture.isNotEmpty()) enlarge(p) } else if (!host.openNotebook(p.notebook, p.sheet, p.at)) Friends.toast("Die Stelle gibt es nicht mehr") })
        }
        is FriendPart.File -> FileCard(m, p, host)
        is FriendPart.Pen -> {
            val pen = remember(p.json) { FriendsLogic.pen(p.json) }
            if (pen == null) ThingCard({ GlyphIcon(Glyph.PEN, Ui.Muted, 24.dp) }, "Stift", "Dafür braucht n0te ein Update")
            else ThingCard({ GlyphIcon(if (pen.kind == "MARKER") Glyph.MARKER else Glyph.PEN, Ui.Chalk, 26.dp) }, FriendsLogic.penName(pen), "") {
                Box(Modifier.clip(Rows.shape(8f)).background(Color.White).padding(horizontal = 8.dp)) {
                    PenSample(runCatching { PenType.valueOf(pen.kind) }.getOrDefault(PenType.BALLPOINT), 0xFF000000.toInt() or pen.color.toInt(), pen.width, Modifier.width(190.dp).height(44.dp), alpha = if (pen.kind == "MARKER") Ui.HIGHLIGHT_ALPHA else 0xFF)
                }
                if (!m.mine) Buttons { Btn("In die Leiste") { if (FriendsTake.pen(pen)) Friends.toast("Der Stift ist in deiner Leiste") } }
            }
        }
        is FriendPart.Bar -> {
            val name = remember(p.json) { FriendsTake.barName(p.json) }
            ThingCard({ GlyphIcon(Glyph.TOOLBAR, Ui.Chalk, 26.dp) }, name ?: "Leiste", if (name == null) "Das ist keine Leiste von n0te" else "Leiste") {
                if (!m.mine && name != null) Buttons { Btn("Übernehmen") { FriendsTake.bar(p.json) } }
            }
        }
        is FriendPart.Design -> DesignCard(m, p)
        is FriendPart.Share -> ThingCard({ GlyphIcon(Glyph.BOOK, Ui.Red, 28.dp) }, p.title.ifBlank { "Notizbuch" }, (if (m.mine) "Du teilst · " else "${m.name} teilt mit dir · ") + if (p.write) "Mitschreiben" else "Nur lesen") {
            var busy by remember { mutableStateOf(false) }
            if (m.mine) { if (p.notebook.isNotEmpty()) Buttons { Btn("Öffnen") { host.openNotebook(p.notebook) } } }
            else if (m.id in Friends.refused && !p.taken) Plain("Abgelehnt", size = 13f, muted = true)
            else Buttons {
                if (!p.taken) Btn("Nein", BtnKind.QUIET, enabled = !busy) { Friends.refuse(m.id) }
                Btn(if (busy) "Wird geholt …" else "Öffnen", BtnKind.PRIMARY, enabled = !busy) {
                    if (p.taken && host.openNotebook(p.notebook)) return@Btn
                    busy = true; host.join(p.link) { busy = false }
                }
            }
        }
        else -> ThingCard({ GlyphIcon(Glyph.INFO, Ui.Muted, 24.dp) }, "Dafür braucht n0te ein Update", "")
    }
}

@Composable
private fun FileCard(m: FriendMessage, p: FriendPart.File, host: FriendsHost) {
    val x = p.file
    val w = remember(x.state, m.name) { uniffi.n0te_ffi.friendsFileWords(x.state, m.name) }
    val here = x.state == FriendFileState.HERE && x.path.isNotEmpty()
    val pic = if (here && x.what == "picture") rememberPicture(null, x.path, 700) else null
    ThingCard({ if (pic != null) Image(pic, null, Modifier.widthIn(max = 200.dp).heightIn(max = 150.dp).clip(Rows.shape(8f)), contentScale = ContentScale.Fit) else GlyphIcon(when (x.what) { "pdf" -> Glyph.PDF; "notebook" -> Glyph.BOOK; "sheets" -> Glyph.PAGE; "picture" -> Glyph.PICTURE; else -> Glyph.PAGE }, Ui.Chalk, 28.dp) },
        FriendsLogic.safeName(x.name), FriendsLogic.fileFacts(x) + if (here || m.mine) "" else " · ${w.title}",
        onClick = when { FriendsLogic.fetchable(x.state) -> ({ Friends.call({ it.friendsFetch(m.chat, m.id, x.hash) }) }); here && !FriendsLogic.intoLibrary(x.what) && (m.mine || !FriendsLogic.program(x.name)) -> ({ host.openFile(x) }); else -> null }) {
        FriendsLogic.progress(x)?.let { k -> Box(Modifier.width(200.dp).height(4.dp).clip(CircleShape).background(Ui.Border)) { Box(Modifier.width((200 * k).dp).height(4.dp).background(Ui.Red)) } }
        if (here) Buttons {
            if (FriendsLogic.intoLibrary(x.what) && !m.mine) Btn("In die Bibliothek", BtnKind.PRIMARY) { host.intoLibrary(x) }
            if (x.what != "notebook" && x.what != "sheets" && (m.mine || !FriendsLogic.program(x.name))) Btn("Öffnen") { host.openFile(x) }
            if (!m.mine) Btn("Sichern") { host.saveFile(x) }
        }
    }
}

@Composable
private fun DesignCard(m: FriendMessage, p: FriendPart.Design) {
    val d = remember(p.json) { runCatching { uniffi.n0te_ffi.designRead(p.json, false).design }.getOrNull()?.let { Themes.fromCore(it) } }
    var look by remember { mutableStateOf(false) }
    val a = LocalContext.current as? android.app.Activity
    if (d == null) return ThingCard({ GlyphIcon(Glyph.PALETTE, Ui.Muted, 24.dp) }, "Design", "Das lässt sich hier nicht lesen")
    ThingCard({ DesignMiniature(d, Modifier.width(84.dp).height(56.dp).clip(Rows.shape(6f))) }, d.name, "Design") { if (!m.mine) Buttons { Btn("Ansehen") { look = true } } }
    if (look) AskDialog(d.name, d.style.desc, { look = false }) {
        DesignMiniature(d, Modifier.fillMaxWidth().height(230.dp).clip(Rows.shape(12f)))
        Btn("Abbrechen", BtnKind.QUIET) { look = false }
        Btn("Behalten", BtnKind.PRIMARY) { look = false; FriendsTake.design(p.json) { Friends.toast("Design übernommen"); a?.recreate() } }
    }
}

/** Taking over what a friend sent; everything read by the core's own checked readers. */
object FriendsTake {
    /** Behind the pens of the bar in use. */
    fun pen(p: FfiPen): Boolean {
        val json = Settings.barsJson
        val v = uniffi.n0te_ffi.barsView(json, false)
        val bar = v.bars.firstOrNull { it.id == v.active } ?: return false
        val ids = bar.buttons.map { it.id }
        val k = bar.buttons.indexOfLast { it.kind == "pen" || it.kind == "marker" }.let { if (it < 0) ids.size else it + 1 }
        Settings.setBars(uniffi.n0te_ffi.barsInsert(json, v.active, ids, k.toUInt(), null, "pen", p, false).json)
        return true
    }
    fun barName(text: String): String? {
        val mine = uniffi.n0te_ffi.barsLoad(null, null)
        val got = uniffi.n0te_ffi.barsImport(mine, text.take(200_000)) ?: return null
        // (The import numbers a name that is taken here: the card says the bar's own.)
        val own = runCatching { org.json.JSONObject(text).let { it.optJSONObject("bar") ?: it }.optString("name").trim() }.getOrNull()
        return own?.takeIf { it.isNotEmpty() }?.take(40) ?: uniffi.n0te_ffi.barsView(got, false).bars.lastOrNull()?.name
    }
    fun bar(text: String) {
        val new = uniffi.n0te_ffi.barsImport(Settings.barsJson, text)
        if (new != null) Settings.setBars(new)
        Friends.toast(if (new != null) "Die Leiste ist in deiner Sammlung" else if (Settings.bars.bars.size >= 8) "Mehr als acht Leisten gehen nicht" else "Das ist keine Leiste von n0te")
    }
    fun design(text: String, done: () -> Unit) = N0te.background({ uniffi.n0te_ffi.designImport(Themes.folder, text) }) { r ->
        r.onSuccess { d -> Themes.reloadImported(); Settings.set("theme", d.id); Ui.theme = Themes.byId(d.id); done() }.onFailure { Friends.toast(Friends.messageOf(it)) }
    }
}

// --- writing ----------------------------------------------------------------------------------------

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Composer(host: FriendsHost, talk: Friends.Talk, title: String) {
    val ctx = LocalContext.current
    val pad = remember(talk.chat) { InkPad(ctx) }
    var writing by remember { mutableStateOf(false) }
    var plus by remember { mutableStateOf(false) }
    var written by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var asBook by remember { mutableStateOf(false) }
    val wrote = { Friends.wrote(talk.chat, host.beside?.label.orEmpty()) }
    val editing = talk.editing
    val ready = talk.draft.isNotBlank() || talk.attached.isNotEmpty() || (writing && written)
    fun send() {
        val ink = if (writing) FriendsLogic.ink(pad.strokes) else null
        val draft = talk.draft
        if (editing != null) {
            val parts = FriendsLogic.edited(editing, draft) ?: return
            busy = true
            return Friends.call({ it.friendsEdit(talk.chat, editing.id, parts) }, failed = { busy = false; Friends.toast(it) }) { busy = false; talk.editing = null; talk.draft = ""; talk.reload() }
        }
        val parts = FriendsLogic.parts(draft, talk.attached + listOfNotNull(ink)) ?: return
        val reply = talk.reply?.id.orEmpty()
        busy = true
        // What was written stays until the engine has it.
        Friends.send(talk.chat, parts, reply, failed = { busy = false; Friends.toast(it) }) { busy = false; talk.draft = ""; talk.attached = emptyList(); talk.reply = null; pad.clear(); written = false; writing = false }
    }
    Column(Modifier.fillMaxWidth().background(Ui.Surface).padding(horizontal = 10.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) {
        val strip = if (editing != null) "Bearbeiten" else talk.reply?.let { "Antwort an ${if (it.mine) "dich" else it.name}: ${Friends.words.line(it)}" }
        if (strip != null) Row(Modifier.fillMaxWidth().padding(start = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(if (editing != null) Glyph.PEN else Glyph.RETURN, Ui.Muted, 16.dp)
            Text(strip, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = 9.dp))
            RoundBtn(Glyph.CLOSE, "Abbrechen", size = 34.dp) { if (editing != null) talk.draft = ""; talk.editing = null; talk.reply = null }
        }
        if (talk.attached.isNotEmpty()) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            talk.attached.forEachIndexed { i, p ->
                Row(Modifier.clip(Rows.shape(10f)).background(Ui.Elevated).padding(start = 11.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(FriendsLogic.chip(p), color = Ui.Chalk, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 190.dp))
                    RoundBtn(Glyph.CLOSE, "Entfernen", size = 34.dp) { talk.attached = talk.attached.filterIndexed { k, _ -> k != i } }
                }
            }
        }
        if (writing) InkSheet(pad, { writing = false }) { written = pad.strokes.isNotEmpty(); wrote() }
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            if (editing == null) Box {
                RoundBtn(Glyph.PLUS, "Schicken", size = 42.dp) { plus = true }
                if (plus) UnderMenu({ plus = false }, fromStart = true) { PlusMenu(host, talk, { plus = false }) { asBook = true } }
            }
            LinesField(talk.draft, "Nachricht", Modifier.weight(1f)) { talk.draft = it.take(20_000); if (it.isNotBlank()) wrote() }
            if (editing == null) {
                if (!writing) RoundBtn(Glyph.PEN, "Von Hand", size = 42.dp) { writing = true }
                host.beside?.let { b -> RoundBtn(Glyph.LASSO, "Ausschnitt", size = 42.dp) { b.cutting { p -> talk.attached = talk.attached + p } } }
            }
            Spacer(Modifier.width(2.dp))
            RoundBtn(Glyph.SEND, "Schicken", accent = true, enabled = ready && !busy, size = 42.dp) { send() }
        }
    }
    if (asBook) host.beside?.let { b ->
        AskDialog("Ganzes Notizbuch als Kopie?", "$title bekommt „${b.title}“ so, wie es jetzt ist. Was ihr danach schreibt, bleibt getrennt. Zum gemeinsamen Schreiben teile es lieber.", { asBook = false }) {
            Btn("Abbrechen", BtnKind.QUIET) { asBook = false }
            Btn("Anhängen", BtnKind.PRIMARY) {
                asBook = false
                (host as? AndroidFriendsHost)?.let { h -> N0te.background({ h.given(java.io.File(h.outbox(), NotebookFile.shareName(b.title)).also { N0te.library.exportBundle(b.id, it.path) }, "notebook", 0) }) { r ->
                    r.onSuccess { talk.attached = talk.attached + FriendPart.File(it) }.onFailure { Friends.toast("Packen ging nicht: ${it.message}") }
                } }
            }
        }
    }
}

/** "+": what can be sent from here. What can't work isn't shown. */
@Composable
private fun PlusMenu(host: FriendsHost, talk: Friends.Talk, close: () -> Unit, book: () -> Unit) {
    var sub by remember { mutableStateOf("") }
    fun attach(p: FriendPart) { talk.attached = talk.attached + p }
    val b = host.beside
    when (sub) {
        "bar" -> {
            MenuBack("Leiste") { sub = "" }
            uniffi.n0te_ffi.barsView(Settings.barsJson, false).bars.forEach { d -> MenuRow(Glyph.TOOLBAR, d.name) { close(); uniffi.n0te_ffi.barsShare(Settings.barsJson, d.id)?.let { attach(FriendPart.Bar(it)) } } }
        }
        "design" -> {
            MenuBack("Design") { sub = "" }
            (listOf(Ui.theme) + Themes.imported.filter { it.id != Ui.theme.id }).forEach { t -> MenuRow(Glyph.PALETTE, t.name) { close(); attach(FriendPart.Design(t.json)) } }
        }
        else -> {
            if (b != null) {
                MenuRow(Glyph.PAGE, "Diese Seite") { close(); b.page { p -> if (p != null) attach(p) else Friends.toast("Diese Seite lässt sich nicht schicken") } }
                MenuRow(Glyph.GRID, "Seiten …") { close(); b.pages { attach(FriendPart.File(it)) } }
                MenuRow(Glyph.NOTE, "Zettel") { close(); b.note(talk.chat) }
                MenuRow(Glyph.BOOK, "Ganzes Notizbuch als Kopie") { close(); book() }
            }
            MenuRow(Glyph.FOLDER, "Datei …") { close(); host.pickFile { attach(FriendPart.File(it)) } }
            MenuSection("Aus der App")
            MenuRow(Glyph.PEN, "Stift", trailing = { MenuNote(Tools.pen.label) }) {
                close()
                attach(FriendPart.Pen(FriendsLogic.penJson(FfiPen(Tools.pen.name, (Tools.penSet.ink() and 0xFFFFFF).toUInt(), Tools.penSet.widthNow(), Tools.dash.toUByte()))))
            }
            MenuSub(Glyph.TOOLBAR, "Leiste") { sub = "bar" }
            MenuSub(Glyph.PALETTE, "Design") { sub = "design" }
        }
    }
}
