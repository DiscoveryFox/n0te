package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import uniffi.n0te_ffi.FriendsOverview

/** Where one can be in the friends screens. */
sealed interface FriendsPage {
    data object Home : FriendsPage
    data object Add : FriendsPage
    /** The four words once more with somebody who is a friend already. */
    data class Again(val person: String) : FriendsPage
    data class Compare(val person: String) : FriendsPage
    data class Talk(val chat: String) : FriendsPage
    data class About(val person: String) : FriendsPage
    data class May(val person: String) : FriendsPage
    data object NewGroup : FriendsPage
    data class Group(val chat: String) : FriendsPage
    data class Study(val chat: String) : FriendsPage
    data object Me : FriendsPage
    data object Ways : FriendsPage
    data object Safe : FriendsPage
}

/** The way through the friends screens: back goes one page up, at the end [leave]. */
class FriendsNav(start: List<FriendsPage> = emptyList(), private val leave: () -> Unit) {
    private val stack = mutableStateListOf<FriendsPage>().apply { addAll(start) }
    val now: FriendsPage get() = stack.lastOrNull() ?: FriendsPage.Home
    val deep get() = stack.isNotEmpty()
    fun go(p: FriendsPage) { if (now == p) return; stack.remove(p); if (p == FriendsPage.Home) stack.clear() else stack += p }
    /** Chosen in the list: nothing above it stays. */
    fun open(p: FriendsPage) { stack.clear(); if (p != FriendsPage.Home) stack += p }
    fun replace(p: FriendsPage) { if (stack.isNotEmpty()) stack.removeAt(stack.size - 1); go(p) }
    fun back() { if (stack.isNotEmpty()) stack.removeAt(stack.size - 1) else leave() }
}

/** What the friends screens need from where they are shown (a screen of their own, or beside a notebook). */
interface FriendsHost {
    /** The notebook they are beside, if any. */
    val beside: FriendsBeside? get() = null
    fun scan(got: (String) -> Unit)
    fun shareText(text: String)
    fun copyText(text: String)
    fun clipboard(): String
    fun pickFile(got: (uniffi.n0te_ffi.FriendFile) -> Unit)
    fun openFile(f: uniffi.n0te_ffi.FriendFile)
    fun saveFile(f: uniffi.n0te_ffi.FriendFile)
    fun intoLibrary(f: uniffi.n0te_ffi.FriendFile)
    /** Opens [notebook] (at [sheet], lighting up [at]). False: it isn't here. */
    fun openNotebook(notebook: String, sheet: String = "", at: List<Float> = emptyList()): Boolean
    /** Joins a notebook shared by [link] and opens it. */
    fun join(link: String, done: () -> Unit)
}

/** The notebook the conversation is shown beside. */
interface FriendsBeside {
    val id: String
    val title: String
    /** The page in view: "Seite 4". */
    val label: String
    /** The page in view as a place with a small picture. */
    fun page(done: (uniffi.n0te_ffi.FriendPart.Place?) -> Unit)
    /** Lets the person draw round something on the page, then gives it as a place. */
    fun cutting(done: (uniffi.n0te_ffi.FriendPart.Place) -> Unit)
    fun pages(done: (uniffi.n0te_ffi.FriendFile) -> Unit)
    /** Starts a note on the page in view for [chat]. */
    fun note(chat: String)
    /** Follows a friend who is in this notebook; again: stops. */
    fun canFollow(f: uniffi.n0te_ffi.FriendInfo): Boolean
    fun follows(f: uniffi.n0te_ffi.FriendInfo): Boolean
    fun follow(f: uniffi.n0te_ffi.FriendInfo)
}

// --- pieces ---------------------------------------------------------------------------------------

/** The dot's green, as on the devices' page. */
val Online = Color(0xFF3DDC84)

/** Now, moving on by itself (times and "zuletzt gesehen"). */
@Composable
fun rememberNow(): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { kotlinx.coroutines.delay(30_000); now = System.currentTimeMillis() } }
    return now
}

/** A person's round picture: the first letter on their colour; [online] adds the dot, [count] a group's size instead. */
@Composable
fun Face(name: String, given: Int, size: Dp = 40.dp, online: Boolean? = null, count: Int = 0, ground: Color = Ui.Surface, group: Boolean = count > 0) {
    val colour = FriendsLogic.faceColour(given)
    Box(Modifier.size(size)) {
        Box(Modifier.fillMaxSize().clip(CircleShape).background(Color(colour or 0xFF000000.toInt())), contentAlignment = Alignment.Center) {
            if (group) GlyphIcon(Glyph.PEOPLE, Color(FriendsLogic.inkOn(colour)), size * 0.56f)
            else Text(FriendsLogic.initial(name), color = Color(FriendsLogic.inkOn(colour)), fontSize = (size.value * 0.42f).sp, fontWeight = FontWeight.Bold, maxLines = 1)
        }
        if (online != null) {
            val d = (size * 0.3f).coerceAtLeast(9.dp)
            Box(Modifier.align(Alignment.BottomEnd).offset(1.dp, 1.dp).size(d).clip(CircleShape).background(ground).padding(2.dp).clip(CircleShape).background(if (online) Online else Ui.Muted))
        }
        if (count > 0) Box(Modifier.align(Alignment.BottomEnd).offset(3.dp, 2.dp).heightIn(min = 16.dp).widthIn(min = 16.dp).clip(CircleShape).background(ground).padding(horizontal = 4.dp), contentAlignment = Alignment.Center) {
            Text("$count", color = Ui.Chalk, fontSize = 10.sp, fontWeight = FontWeight.Bold, maxLines = 1)
        }
    }
}

/** "Mathematische Met…, Seite 12": a long title is shortened, its page stays (as on the devices' tiles). */
@Composable
fun PlaceLine(line: String, color: Color, size: Float, weight: FontWeight = FontWeight.Normal) {
    val (title, page) = remember(line) { placeParts(line) }
    Row {
        Text(title, color = color, fontSize = size.sp, fontWeight = weight, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        if (page.isNotEmpty()) Text(page, color = color, fontSize = size.sp, fontWeight = weight, maxLines = 1, softWrap = false)
    }
}

/** How many are unread, in the accent. */
@Composable
fun UnreadCount(n: Int, quiet: Boolean = false) {
    if (n <= 0) return
    Box(Modifier.heightIn(min = 20.dp).widthIn(min = 20.dp).clip(CircleShape).background(if (quiet) Ui.Muted else Ui.Red).padding(horizontal = 6.dp), contentAlignment = Alignment.Center) {
        Text(if (n > 99) "99+" else "$n", color = if (quiet) Ui.Black else Ui.OnAccent, fontSize = 11.5.sp, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}

/** A round button with a glyph, 40 dp to hit. */
@Composable
fun RoundBtn(g: Glyph, label: String, accent: Boolean = false, on: Boolean = false, enabled: Boolean = true, size: Dp = 40.dp, onClick: () -> Unit) {
    val shape = Rows.shape(size.value / 2)
    Box(Modifier.size(size).clip(shape).background(if (accent) (if (enabled) Ui.Red else Ui.Red.copy(alpha = 0.35f)) else if (on) Ui.Chalk else Color.Transparent)
        .clickable(enabled = enabled, onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (accent) Ui.OnAccent else if (on) Ui.Black else if (enabled) Ui.Chalk else Ui.Muted, 20.dp)
    }
}

/** A small menu under its button. */
@Composable
fun UnderMenu(close: () -> Unit, fromStart: Boolean = false, content: @Composable ColumnScope.() -> Unit) =
    Popup(popupPositionProvider = remember(fromStart) { if (fromStart) UnderStart(6) else UnderEnd(6) }, onDismissRequest = close, properties = PopupProperties(focusable = true)) { MenuPanel(content = content) }

/** Closes the conversation beside a notebook (its head shows a ✕); null on a screen of its own. */
val LocalFriendsClose = androidx.compose.runtime.staticCompositionLocalOf<(() -> Unit)?> { null }

/** A page's head: back, its title, what stands at the right. */
@Composable
fun PageHead(title: String, back: (() -> Unit)?, right: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = if (back != null) 6.dp else 18.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        if (back != null) { RoundBtn(Glyph.BACK, "Zurück", onClick = back); Spacer(Modifier.width(6.dp)) }
        Heading(title, 21.sp, Modifier.weight(1f), oneLine = true)
        right()
        LocalFriendsClose.current?.let { RoundBtn(Glyph.CLOSE, "Schließen", onClick = it) }
    }
}

/** A page: its head, then its rows in the middle of the width, scrolling. */
@Composable
fun FriendsColumn(title: String, back: (() -> Unit)?, right: @Composable RowScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        PageHead(title, back, right)
        Box(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 620.dp).fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 6.dp, bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(16.dp), content = content)
        }
    }
}

@Composable
fun Plain(text: String, modifier: Modifier = Modifier, size: Float = 15f, muted: Boolean = false, align: TextAlign? = null) =
    Text(text, modifier, color = if (muted) Ui.Muted else Ui.Chalk, fontSize = (size * Ui.look.fontScale).sp, lineHeight = (size * 1.42f * Ui.look.fontScale).sp, textAlign = align)

/** Something to decide or to know, with its buttons below (they wrap on narrow screens). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NoticeCard(title: String, text: String = "", warn: Boolean = false, lead: (@Composable () -> Unit)? = null, note: String = "", buttons: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().settingsBox().then(if (warn) Modifier.border(1.5.dp, Ui.Red, Rows.card) else Modifier).padding(horizontal = 16.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (lead != null) { lead(); Spacer(Modifier.width(12.dp)) }
            Column(Modifier.weight(1f)) {
                Text(title, color = Ui.Chalk, fontSize = 15.5.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium, maxLines = 4, overflow = TextOverflow.Ellipsis)
                if (text.isNotEmpty()) Plain(text, Modifier.padding(top = 3.dp), 13.5f, muted = true)
            }
        }
        if (note.isNotEmpty()) Plain(note, size = 12.5f, muted = true)
        if (buttons != null) FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }
    }
}

/** A question asked before something can't be taken back: over everything, the safe answer first. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AskDialog(title: String, text: String, close: () -> Unit, buttons: @Composable () -> Unit) =
    androidx.compose.ui.window.Dialog(onDismissRequest = close) {
        N0teType {
            Column(Modifier.widthIn(max = 440.dp).fillMaxWidth().panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Heading(title, 21.sp)
                if (text.isNotEmpty()) Plain(text, size = 14.5f, muted = true)
                FlowRow(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }
            }
        }
    }

/** The eight colours for the round picture. */
@Composable
fun ColourRow(value: Int, onPick: (Int) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
    FriendsLogic.COLOURS.forEach { c ->
        val on = c == value
        Box(Modifier.size(38.dp).clip(CircleShape).clickable(onClickLabel = "Farbe") { onPick(c) }.then(if (on) Modifier.border(2.dp, Ui.Chalk, CircleShape) else Modifier).padding(5.dp).clip(CircleShape).background(Color(c)))
    }
}

// --- the frame ------------------------------------------------------------------------------------

/**
 * The friends screens in the room there is: on a wide one the list stays at the left and the
 * page is beside it, else one page at a time. Beside a notebook ([wide] = false) always one.
 */
@Composable
fun FriendsFrame(nav: FriendsNav, host: FriendsHost, wide: Boolean = true) {
    val o = Friends.over
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val all = maxWidth
        val two = wide && maxWidth >= 720.dp
        when {
            o == null -> Box(Modifier.fillMaxSize()) {
                Column { PageHead(Ui.word("friends", "Freunde"), { nav.back() }) }
                Plain(if (SyncHub.engine == null) (SyncHub.startError ?: "n0te startet …") else "…", Modifier.align(Alignment.Center).padding(24.dp), muted = true, align = TextAlign.Center)
            }
            !o.ready -> StartPage(nav, o)
            // Nobody there yet: one page in the middle, not a list beside nothing.
            two && FriendsLogic.empty(o) -> Page(nav, host, o, two = false)
            two -> Row(Modifier.fillMaxSize()) {
                Box(Modifier.width(if (all >= 1100.dp) 360.dp else 300.dp).fillMaxHeight()) { HomePage(nav, host, o, nav.now) }
                Box(Modifier.width(1.dp).fillMaxHeight().background(Ui.Border))
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    if (nav.now == FriendsPage.Home) Plain("Wähle ein Gespräch.", Modifier.align(Alignment.Center).padding(24.dp), muted = true, align = TextAlign.Center)
                    else Page(nav, host, o, two = true)
                }
            }
            else -> Page(nav, host, o, two = false)
        }
    }
}

@Composable
private fun Page(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, two: Boolean) {
    // Kept apart by page: a field typed into on one never shows on another.
    androidx.compose.runtime.key(nav.now) {
        when (val p = nav.now) {
            FriendsPage.Home -> HomePage(nav, host, o, null)
            FriendsPage.Add -> AddPage(nav, host, o)
            is FriendsPage.Again -> AddPage(nav, host, o, again = o.friends.firstOrNull { it.person == p.person }?.name)
            is FriendsPage.Compare -> ComparePage(nav, o, p.person)
            is FriendsPage.Talk -> TalkPage(nav, host, o, p.chat, two)
            is FriendsPage.About -> AboutPage(nav, host, o, p.person)
            is FriendsPage.May -> MayPage(nav, o, p.person)
            FriendsPage.NewGroup -> NewGroupPage(nav, o)
            is FriendsPage.Group -> GroupPage(nav, host, o, p.chat)
            is FriendsPage.Study -> StudyPage(nav, host, o, p.chat)
            FriendsPage.Me -> MePage(nav, o, two)
            FriendsPage.Ways -> WaysPage(nav, o)
            FriendsPage.Safe -> SafePage(nav)
        }
    }
}

// --- first page -----------------------------------------------------------------------------------

/** Before anybody uses friends: what it is, the name, and only a tap starts anything. */
@Composable
private fun StartPage(nav: FriendsNav, o: FriendsOverview) {
    var name by remember { mutableStateOf(Settings.personName.ifBlank { PersonName.suggestion() }) }
    var colour by remember { mutableStateOf(FriendsLogic.COLOURS[3]) }
    var wrong by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    FriendsColumn(Ui.word("friends", "Freunde"), { nav.back() }) {
        Plain("Teile Notizbücher mit einem Tipp und schreibt euch, auch wenn ihr nie gleichzeitig online seid.", size = 18f)
        Plain("Kein Konto, kein Server von n0te. Nur ihr könnt lesen, was ihr schickt. Vorher geht nichts ins Netz.", muted = true)
        Plain("Noch eine Vorschau: Die Verschlüsselung hat noch niemand von außen geprüft. Schreib hier nichts, was geheim bleiben muss.", muted = true)
        TroubleCards(o)
        Column(Modifier.fillMaxWidth().settingsBox().padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Face(name, colour, 56.dp)
                Column(Modifier.weight(1f).padding(start = 14.dp)) { Field(name, "So sehen dich deine Freunde", label = "Dein Name") { name = it.take(40); wrong = "" } }
            }
            Caption("Deine Farbe")
            ColourRow(colour) { colour = it }
        }
        val devices = (listOf(Settings.displayName) + SyncHub.devices.map { it.name }).distinct()
        Plain("Freunde sehen auch die Namen deiner Geräte: ${devices.joinToString(", ")}.", size = 13f, muted = true)
        if (wrong.isNotEmpty()) Text(wrong, color = Ui.Red, fontSize = 14.sp)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Btn("Los geht's", BtnKind.PRIMARY, enabled = name.isNotBlank() && !busy) {
                busy = true
                if (Settings.personName.isBlank()) PersonName.set(name)
                Friends.call({ it.friendsStart(name.trim(), colour.toUInt()) }, failed = { busy = false; wrong = it }) { busy = false; Friends.refresh() }
            }
        }
    }
}

// --- the friends page -------------------------------------------------------------------------------

/** What keeps friends from working here, and what to do about it. */
@Composable
fun TroubleCards(o: FriendsOverview) {
    var sure by remember { mutableStateOf(false) }
    if (o.trouble.isNotEmpty()) {
        val w = remember(o.trouble) { uniffi.n0te_ffi.friendsTroubleWords(o.trouble) }
        NoticeCard(w.title, w.text, warn = true, buttons = if (!FriendsLogic.anew(o.trouble)) null else ({
            Btn(if (sure) "Wirklich neu anfangen?" else "Hier neu anfangen", BtnKind.DANGER) {
                if (!sure) sure = true else { sure = false; Friends.call({ it.friendsForget() }) { Friends.refresh() } }
            }
        }))
    }
    if (o.newerOwn) {
        val w = remember { uniffi.n0te_ffi.friendsTroubleWords("newer_own") }
        NoticeCard(w.title, w.text, warn = true)
    }
    DeviceCards(o)
}

/** What has to be said or asked about the own devices: here, and on the settings' page of the devices. */
@Composable
fun DeviceCards(o: FriendsOverview) {
    /** Asked about: every own device there was when the question came. */
    var which by remember { mutableStateOf<List<FriendsLogic.Own>?>(null) }
    if (o.removedHere) {
        val w = remember { Friends.words.doubt("removed_here", "") }
        NoticeCard(w.first, w.second, warn = true) {
            Btn("Das war ich nicht", BtnKind.SECONDARY) { which = FriendsLogic.allOwn(o) }
            Btn("Ja, das war ich", BtnKind.PRIMARY) { Friends.call({ it.friendsForget() }) { Friends.refresh() } }
        }
    } else if (o.unclear.isNotEmpty()) {
        val w = remember { Friends.words.doubt("own", "") }
        NoticeCard(w.first, w.second, warn = true) { Btn("Geräte auswählen", BtnKind.PRIMARY) { which = FriendsLogic.allOwn(o) } }
    }
    // Another own device took these off: nothing goes there or comes from there until it is answered.
    // (While the devices are in question that one question covers these, too.)
    if (o.unclear.isEmpty()) o.paused.forEach { p ->
        val w = remember(p) { Friends.words.paused(FriendsLogic.deviceName(p.name), p.by) }
        NoticeCard(w.first, w.second, warn = true) {
            // Without friends nobody can say which devices are theirs: the two simply go on.
            Btn("Nein", BtnKind.SECONDARY) { if (o.ready) which = FriendsLogic.allOwn(o) else Friends.call({ it.friendsPausedAnswer(p.id, false) }) { Friends.refresh() } }
            Btn("Ja, entkoppeln", BtnKind.PRIMARY) { Friends.call({ it.friendsPausedAnswer(p.id, true) }) { Friends.refresh(); SyncHub.refreshDevices() } }
        }
    }
    o.removed.forEach { r ->
        val w = remember(r) { uniffi.n0te_ffi.friendsRemovedWords(r) }
        NoticeCard(w.title, w.text) { Btn("Verstanden", BtnKind.PRIMARY) { Friends.call({ it.friendsRemovedRead(r.id) }) { Friends.refresh() } } }
    }
    which?.let { all ->
        DevicesDialog("Welche davon gehören dir?", "Was du nicht auswählst, wird für immer entfernt und entkoppelt. Freunde, die von beidem gehört haben, vergleichen danach die vier Wörter noch einmal mit dir.", FriendsLogic.Question(all), "Diese sind meine", { which = null }) { mine, others ->
            // Who isn't named goes for good, so nobody may be missing who turned up meanwhile.
            Friends.call({ it.friends() }) { now ->
                if (FriendsLogic.another(now, all)) { which = FriendsLogic.allOwn(now); Friends.toast(ONE_MORE) }
                else { which = null; Friends.call({ it.friendsSettleDevices(mine, others) }) { Friends.toast("Erledigt. Deine Freunde erfahren es, sobald sie erreichbar sind."); Friends.refresh(); SyncHub.refreshDevices() } }
            }
        }
    }
}

/** Title, requests, invitations and every conversation. [chosen]: the page open beside it (wide). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HomePage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, chosen: FriendsPage?) {
    var menu by remember { mutableStateOf(false) }
    val now = rememberNow()
    Column(Modifier.fillMaxSize()) {
        PageHead(Ui.word("friends", "Freunde"), if (LocalFriendsClose.current != null) null else ({ if (chosen != null) nav.open(FriendsPage.Home); nav.back() })) {
            Box {
                // While they can't be read here nobody can be added either.
                if (!FriendsLogic.unread(o)) RoundBtn(Glyph.PLUS, "Hinzufügen", accent = true) { menu = true }
                if (menu) UnderMenu({ menu = false }) {
                    MenuRow(Glyph.PERSON, "Freund hinzufügen") { menu = false; nav.open(FriendsPage.Add) }
                    MenuRow(Glyph.PEOPLE, "Neue Gruppe", enabled = o.friends.any { !it.blocked }) { menu = false; nav.open(FriendsPage.NewGroup) }
                }
            }
        }
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 10.dp, end = 10.dp, bottom = 28.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TroubleCards(o)
            if (!o.settings.on) NoticeCard("Freunde sind ausgeschaltet", "Es kommt nichts an und geht nichts hinaus.") {
                Btn("Einschalten", BtnKind.PRIMARY) { Friends.call({ it.friendsSet("on", true) }) { Friends.refresh() } }
            }
            val twin = o.twin
            if (twin != null && !Friends.twinLeft) NoticeCard("Auf ${twin.deviceName} sind andere Freunde (${twin.name}, ${twin.friends}).",
                "Dieses Gerät kann sie übernehmen, die hiesigen werden beiseite gelegt.") {
                Btn("So lassen", BtnKind.QUIET) { Friends.twinLeft = true }
                Btn("Von ${twin.deviceName.take(20)} übernehmen", BtnKind.PRIMARY) { Friends.call({ it.friendsUseOther(twin.device) }) { Friends.refresh() } }
            }
            FriendsLogic.requests(o).forEach { r ->
                NoticeCard(FriendsLogic.requestLine(r), if (r.sameName) "Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein." else "",
                    lead = { Face(r.name, FriendsLogic.GROUP_COLOUR, 40.dp) }) {
                    val no = { Friends.call({ it.friendsDecline(r.person) }) { Friends.refresh() } }
                    if (r.asked && r.words.isEmpty()) Btn("Zurückziehen", BtnKind.QUIET) { no() }
                    else if (r.confirmed) Btn("Wörter ansehen", BtnKind.QUIET) { nav.open(FriendsPage.Compare(r.person)) }
                    else {
                        Btn("Nein", BtnKind.QUIET) { no() }
                        Btn(if (r.asked) "Vergleichen" else "Annehmen", BtnKind.PRIMARY) { nav.open(FriendsPage.Compare(r.person)) }
                    }
                }
            }
            FriendsLogic.invitations(o).forEach { g ->
                NoticeCard("${g.invited} lädt dich in „${g.name}“ ein", note = "Alle in der Gruppe sehen deinen Namen und deine Geräte.",
                    lead = { Face(g.name, FriendsLogic.GROUP_COLOUR, 40.dp, count = maxOf(1, FriendsLogic.joined(g))) }) {
                    Btn("Nein", BtnKind.QUIET) { Friends.call({ it.friendsGroupLeave(g.chat) }) { Friends.refresh() } }
                    Btn("Annehmen", BtnKind.PRIMARY) { Friends.call({ it.friendsGroupAccept(g.chat) }) { Friends.refresh(); nav.open(FriendsPage.Talk(g.chat)) } }
                }
            }
            val rows = FriendsLogic.rows(o, Friends.typists, now, Friends.words)
            if (rows.isNotEmpty()) Caption("Gespräche", Modifier.padding(start = 8.dp, top = 6.dp))
            Column { rows.forEach { r -> TalkRow(r, on = chosen == FriendsPage.Talk(r.chat)) { nav.open(FriendsPage.Talk(r.chat)) } } }
            if (FriendsLogic.nobody(o)) Column(Modifier.fillMaxWidth().padding(top = 60.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                GlyphIcon(Glyph.PEOPLE, Ui.Muted, 44.dp)
                Plain("Noch niemand hier", muted = true)
                Btn("Freund hinzufügen", BtnKind.PRIMARY) { nav.open(FriendsPage.Add) }
            }
        }
    }
}

@Composable
private fun TalkRow(r: FriendsLogic.Row, on: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(Rows.shape(14f)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = onClick).padding(horizontal = 8.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        Face(r.title, r.colour, 46.dp, online = if (r.former) null else r.online, count = if (r.online == null) maxOf(1, r.members) else 0, ground = if (on) Ui.Elevated else Ui.Black)
        Column(Modifier.weight(1f).padding(start = 13.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(r.title, color = Ui.Chalk, fontSize = 15.5.sp, fontWeight = FontWeight.Medium, fontFamily = Voice.titleFont, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (r.time.isNotEmpty()) Text(r.time, color = if (r.unread > 0 && !r.quiet) Ui.Red else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1, modifier = Modifier.padding(start = 8.dp))
            }
            Row(Modifier.padding(top = 2.dp).heightIn(min = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(r.line, color = if (r.warn || r.typing) Ui.Red else if (r.unread > 0) Ui.Chalk else Ui.Muted, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (r.quiet) Box(Modifier.padding(start = 8.dp)) { GlyphIcon(Glyph.BELL_OFF, Ui.Muted, 15.dp) }
                if (r.unread > 0) Box(Modifier.padding(start = 8.dp)) { UnreadCount(r.unread, r.quiet) }
            }
        }
    }
}
