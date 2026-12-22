package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.withResumed
import uniffi.n0te_ffi.FriendCode
import uniffi.n0te_ffi.FriendsOverview

/** A QR code on white, as wide as [Modifier] lets it be. */
@Composable
fun QrPlate(link: String, modifier: Modifier = Modifier) {
    val qr = remember(link) { if (link.isEmpty()) null else uniffi.n0te_ffi.qrCode(link) }
    Box(modifier.aspectRatio(1f).clip(RoundedCornerShape(minOf(Ui.theme.style.card, 18f).dp)).background(Color.White).padding(18.dp)) {
        if (qr != null) Canvas(Modifier.fillMaxSize()) {
            val n = qr.size.toInt()
            val cell = size.minDimension / n
            for (y in 0 until n) for (x in 0 until n) if (qr.dark[y * n + x]) drawRect(Color.Black, Offset(x * cell, y * cell), Size(cell + 0.5f, cell + 0.5f))
        }
    }
}

/** Friend links from outside: a tapped n0te://friend/… comes in here, and the words the own one goes out with. */
object FriendsLink {
    /** The link just tapped, until the page has read it (nothing is asked without a tap on "Anfragen"). */
    var given by mutableStateOf<String?>(null)

    private val LINK = Regex("(?i)n0te://friend/[A-Za-z0-9_-]+")
    fun find(text: String?): String? = text?.let { LINK.find(it)?.value }

    /** Messengers don't make every link a link: how to use it without a tap stands with it. */
    fun toSend(code: String) = "Werde mein Freund in n0te: Link antippen, oder alles kopieren und in n0te unter Freunde, Freund hinzufügen auf Einfügen tippen.\n\n$code"
}

/** "Freund hinzufügen": the own code to scan or send, theirs scanned or pasted. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AddPage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, again: String? = null) {
    var code by remember { mutableStateOf("") }
    var wrong by remember { mutableStateOf("") }
    var read by remember { mutableStateOf<Pair<String, FriendCode>?>(null) }
    var pasting by remember { mutableStateOf(false) }
    var typed by remember { mutableStateOf("") }
    fun look(text: String) { if (text.isBlank()) return; wrong = ""; Friends.call({ it.friendsReadCode(text) }, failed = { wrong = it }) { read = text to it; pasting = false } }
    // Only by the screen in front: one further down would take the link away from it.
    val owner = androidx.compose.ui.platform.LocalContext.current as? androidx.lifecycle.LifecycleOwner
    LaunchedEffect(FriendsLink.given) {
        if (FriendsLink.given == null) return@LaunchedEffect
        val take = { FriendsLink.given?.let { FriendsLink.given = null; look(it) }; Unit }
        if (owner == null) take() else owner.lifecycle.withResumed(take)
    }
    LaunchedEffect(Unit) { Friends.call({ it.friendsCode() }, failed = { wrong = it }) { code = it } }
    FriendsColumn(if (again != null) "Wörter vergleichen" else "Freund hinzufügen", { nav.back() }) {
        if (again != null) Plain("Dafür tauscht ihr noch einmal einen Code: Einer zeigt ihn, der andere scannt ihn. $again bleibt dein Freund, euer Gespräch auch.")
        read?.let { (text, c) ->
            // What was scanned: nobody is asked before "Anfragen".
            val add = { again: Boolean -> Friends.call({ it.friendsAdd(text) }, failed = { wrong = it }) { person ->
                read = null; Friends.refresh()
                if (!again) Friends.toast("Anfrage an ${c.name} ist unterwegs")
                nav.replace(FriendsPage.Compare(person))
            } }
            when {
                c.friend -> NoticeCard("${c.name} ist schon dein Freund.", lead = { Face(c.name, FriendsLogic.COLOURS[4]) }) {
                    Btn("Abbrechen", BtnKind.QUIET) { read = null }
                    Btn("Wörter noch einmal vergleichen", BtnKind.PRIMARY) { add(true) }
                }
                c.pending -> NoticeCard("Die Anfrage läuft schon.", lead = { Face(c.name, FriendsLogic.COLOURS[4]) }) { Btn("Gut", BtnKind.PRIMARY) { nav.replace(FriendsPage.Compare(c.person)) } }
                else -> NoticeCard("${c.name} hinzufügen?", if (o.friends.any { it.name.equals(c.name, true) }) "Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein." else "",
                    lead = { Face(c.name, FriendsLogic.COLOURS[4]) }) {
                    Btn("Abbrechen", BtnKind.QUIET) { read = null }
                    Btn("Anfragen", BtnKind.PRIMARY) { add(false) }
                }
            }
        }
        if (wrong.isNotEmpty()) NoticeCard(wrong, warn = true)
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            QrPlate(code, Modifier.widthIn(max = 340.dp).fillMaxWidth())
            Text("Dein Code · ${o.me.name}", color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Plain("Für eine Person, 7 Tage gültig.", size = 13f, muted = true)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Scannen", BtnKind.PRIMARY) { host.scan { look(it) } }
                Btn("Link schicken", enabled = code.isNotEmpty()) { host.shareText(FriendsLink.toSend(code)) }
                Btn("Einfügen") {
                    // A link on the clipboard is read at once; else a field to paste into.
                    val t = host.clipboard()
                    if (t.isBlank()) pasting = true
                    else Friends.call({ it.friendsReadCode(t) }, failed = { pasting = true }) { read = t to it; pasting = false; wrong = "" }
                }
            }
            if (pasting) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(typed, "Code oder Link", modifier = Modifier.weight(1f)) { typed = it }
                Btn("Weiter", BtnKind.PRIMARY, enabled = typed.isNotBlank()) { look(typed) }
            }
        }
        Plain("Beide bestätigen. Beide Geräte zeigen dieselben vier Wörter, damit niemand dazwischen sitzt.", Modifier.fillMaxWidth(), 13.5f, muted = true, align = TextAlign.Center)
    }
}

/** "Stimmen die Wörter?": the four words both sides see, and the answer on the button itself. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ComparePage(nav: FriendsNav, o: FriendsOverview, person: String) {
    val r = o.requests.firstOrNull { it.person == person }
    if (r == null) {
        // Done (or called off): the friend's conversation, or back to the list.
        val f = o.friends.firstOrNull { it.person == person }
        LaunchedEffect(f?.chat) { if (f != null) nav.replace(FriendsPage.Talk(f.chat)) }
        FriendsColumn("Wörter vergleichen", { nav.back() }) { if (f == null) Plain("Diese Anfrage gibt es nicht mehr.", muted = true) }
        return
    }
    FriendsColumn(if (r.words.isEmpty()) r.name else "Stimmen die Wörter?", { nav.back() }) {
        if (r.words.isEmpty()) {
            Column(Modifier.fillMaxWidth().padding(top = 40.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Face(r.name, FriendsLogic.GROUP_COLOUR, 72.dp)
                Plain("Warte auf ${r.name}. Die Wörter kommen, sobald ${r.name} online war.", align = TextAlign.Center)
                Btn("Zurückziehen", BtnKind.QUIET) { Friends.call({ it.friendsDecline(person) }) { Friends.refresh(); nav.back() } }
            }
            return@FriendsColumn
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Face(r.name, FriendsLogic.GROUP_COLOUR, 44.dp)
            Column(Modifier.padding(start = 12.dp)) {
                Text(r.name, color = Ui.Chalk, fontSize = 17.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (r.sameName) Plain("Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein.", size = 13f, muted = true)
            }
        }
        Column(Modifier.fillMaxWidth().settingsBox().padding(vertical = 8.dp)) {
            r.words.forEachIndexed { i, w ->
                Row(Modifier.fillMaxWidth().padding(horizontal = 22.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("${i + 1}", color = Ui.Muted, fontSize = 15.sp, fontFamily = Voice.metaFont, modifier = Modifier.widthIn(min = 28.dp))
                    // (In the plain face: they have to be read aloud without a doubt.)
                    Text(w, color = Ui.Chalk, fontSize = 28.sp, fontWeight = FontWeight.Bold, fontFamily = Type.Sans, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        Plain("Lest sie euch vor, am besten am Telefon oder nebeneinander. Nur wenn alle vier gleich sind, sitzt niemand dazwischen.", muted = true)
        if (r.confirmed) Row(verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.CHECK, Online, 20.dp)
            Plain("Warte auf ${r.name} …", Modifier.padding(start = 10.dp))
        } else FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("Ja, sie stimmen", BtnKind.PRIMARY) { Friends.call({ it.friendsConfirm(person) }) { Friends.refresh() } }
            Btn("Nein, abbrechen", BtnKind.SECONDARY) { Friends.call({ it.friendsDecline(person) }) { Friends.toast("${r.name} erfährt davon nichts."); Friends.refresh(); nav.back() } }
        }
    }
}
