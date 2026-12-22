package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FriendInfo
import uniffi.n0te_ffi.FriendRules
import uniffi.n0te_ffi.FriendsGroup
import uniffi.n0te_ffi.FriendsMember
import uniffi.n0te_ffi.FriendsOverview

/** A round thing to do with a friend: its glyph in a circle, its word below. Off: greyed, not gone (it comes back when they are there). */
@Composable
private fun Deed(g: Glyph, label: String, enabled: Boolean = true, on: Boolean = false, onClick: () -> Unit) {
    val shape = Rows.shape(26f)
    Column(Modifier.widthIn(min = 84.dp).clip(Rows.shape(14f)).clickable(enabled = enabled, onClickLabel = label, onClick = onClick).alpha(if (enabled) 1f else 0.4f).padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(7.dp)) {
        Box(Modifier.clip(shape).background(if (on) Ui.Chalk else Rows.ground).padding(15.dp)) { GlyphIcon(g, if (on) Ui.Black else Ui.Chalk, 22.dp) }
        Text(label, color = Ui.Chalk, fontSize = 12.5.sp, maxLines = 1)
    }
}

/** What is unclear about a friend's devices, and the way to settle it. */
@Composable
fun DoubtCard(f: FriendInfo, nav: FriendsNav) {
    val id = FriendsLogic.doubt(f) ?: return
    val w = remember(id, f.name) { Friends.words.doubt(id, f.name) }
    NoticeCard(w.first, w.second, warn = true) { Btn("Wörter vergleichen", BtnKind.PRIMARY) { nav.go(FriendsPage.Again(f.person)) } }
}

/** "Über Lea". */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AboutPage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, person: String) {
    val f = o.friends.firstOrNull { it.person == person }
    if (f == null) { FriendsColumn("", { nav.back() }) { Plain("Dieser Freund ist nicht mehr hier.", muted = true) }; return }
    val now = rememberNow()
    var ask by remember { mutableStateOf("") }
    FriendsColumn("Über ${f.name}", { nav.back() }) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Face(f.name, f.colour.toInt(), 88.dp, online = f.online, ground = Ui.Black)
            // A name stays as it is written (some designs set titles in small letters).
            Text(f.name, color = Ui.Chalk, fontSize = 24.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Plain(FriendsLogic.presence(f, now), size = 14f, muted = true)
        }
        DoubtCard(f, nav)
        if (f.newer) NoticeCard("${f.name} hat ein neueres n0te. Manches wird hier erst nach einem Update gezeigt.")
        if (!f.blocked) FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally)) {
            val shared = f.shares.firstOrNull { it.open }
            if (shared != null) Deed(Glyph.BOOK, "Mitmachen") { if (!host.openNotebook(shared.notebook)) Friends.toast("Das Notizbuch ist hier nicht") }
            Deed(Glyph.SEND, "Schicken") { nav.go(FriendsPage.Talk(f.chat)) }
            Deed(Glyph.BELL, "Anstupsen") { Friends.call({ it.friendsNudge(person) }) { ok -> Friends.toast(if (ok) "${f.name} angestupst" else "${f.name} ist gerade nicht verbunden.") } }
            val b = host.beside
            if (b != null && b.canFollow(f)) Deed(Glyph.EYE, "Folgen", on = b.follows(f)) { b.follow(f) }
        }
        val groups = o.groups.filter { g -> !g.out && g.invited.isEmpty() && g.members.any { it.person == person } }
        if (f.shares.isNotEmpty() || groups.isNotEmpty()) SettingCard("Gemeinsam · ${f.shares.size + groups.size}", rows = f.shares.map { s ->
            @Composable {
                var menu by remember { mutableStateOf(false) }
                var sure by remember { mutableStateOf(false) }
                SettingRow(s.title.ifBlank { "Notizbuch" }, lead = { GlyphIcon(Glyph.BOOK, Ui.Muted, 20.dp) }, onPick = { host.openNotebook(s.notebook) },
                    sub = if (!s.taken) "noch nicht angenommen" else if (s.write) "schreibt" else "liest") {
                    Box {
                        RoundBtn(Glyph.MORE, "Mehr") { menu = true; sure = false }
                        if (menu) UnderMenu({ menu = false }) {
                            MenuRow(Glyph.CLOSE, if (sure) "Wirklich nicht mehr teilen?" else "Nicht mehr teilen", danger = true) {
                                if (!sure) sure = true else { menu = false; Friends.call({ it.friendsUnshare(s.invite) }) { Friends.refresh() } }
                            }
                            if (sure) MenuNoteLine("${f.name} behält den Stand von jetzt.")
                        }
                    }
                }
            }
        } + groups.map { g ->
            @Composable { SettingRow(g.name, sub = FriendsLogic.count(g.members.size, "Person", "Personen"), lead = { GlyphIcon(Glyph.PEOPLE, Ui.Muted, 20.dp) }, onPick = { nav.go(FriendsPage.Group(g.chat)) }) { GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp) } }
        })
        SettingCard("", rows = listOfNotNull(
            { SettingRow("Was ${f.name} darf", onPick = { nav.go(FriendsPage.May(person)) }) { GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp) } },
            { SettingRow("Verbindung") { Text(FriendsLogic.line(f.line), color = Ui.Muted, fontSize = 14.sp, maxLines = 1) } },
            { SettingRow("Wörter noch einmal vergleichen", onPick = { nav.go(FriendsPage.Again(person)) }) { GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp) } },
        ))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (f.blocked) Btn("Aufheben", BtnKind.SECONDARY) { Friends.call({ it.friendsBlock(person, false) }) { Friends.refresh() } }
            else Btn("Blockieren", BtnKind.DANGER) { ask = "block" }
            Btn("Freund entfernen", BtnKind.DANGER) { ask = "remove" }
        }
    }
    when (ask) {
        "block" -> AskDialog("${f.name} blockieren?", "Solange ${f.name} blockiert ist, kommt nichts an und geht nichts hin. Was ${f.name} in der Zeit schreibt, kann danach noch kommen. Geteilte Notizbücher werden zurückgenommen. ${f.name} erfährt es nicht.", { ask = "" }) {
            Btn("Abbrechen", BtnKind.QUIET) { ask = "" }
            Btn("Blockieren", BtnKind.PRIMARY) { ask = ""; Friends.call({ it.friendsBlock(person, true) }) { Friends.refresh() } }
        }
        "remove" -> AskDialog("${f.name} entfernen?", "Euer Gespräch kann hier bleiben oder gleich mit gelöscht werden.", { ask = "" }) {
            fun remove(all: Boolean) { ask = ""; Friends.call({ it.friendsRemove(person, all) }) { Friends.refresh(); nav.open(FriendsPage.Home) } }
            Btn("Abbrechen", BtnKind.QUIET) { ask = "" }
            Btn("Mit Gespräch", BtnKind.DANGER) { remove(true) }
            Btn("Nur entfernen", BtnKind.PRIMARY) { remove(false) }
        }
    }
}

private fun ruleOf(r: FriendRules, id: String) = when (id) {
    "see_online" -> r.seeOnline; "see_open" -> r.seeOpen; "see_where" -> r.seeWhere
    "send" -> r.send; "write" -> r.write; "fetch" -> r.fetch; else -> r.quiet
}

/** "Was Lea darf": the core's rules with what each really does under its name. */
@Composable
fun MayPage(nav: FriendsNav, o: FriendsOverview, person: String) {
    val f = o.friends.firstOrNull { it.person == person } ?: return FriendsColumn("", { nav.back() }) {}
    @Composable fun Card(title: String, ids: List<String>) = Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        if (title.isNotEmpty()) CardTitle(title, Modifier.padding(start = 4.dp))
        Column(Modifier.fillMaxWidth().settingsBox()) {
            ids.forEachIndexed { i, id ->
                if (i > 0) Box(Modifier.fillMaxWidth().heightIn(min = 1.dp).background(Rows.hairline))
                val w = remember(id) { uniffi.n0te_ffi.friendsRuleWords(id) }
                SwitchWords(w.title, w.text, ruleOf(f.rules, id)) { Friends.rule(person, id, it) }
            }
        }
    }
    FriendsColumn("Was ${f.name} darf", { nav.back() }) {
        Card("Was ${f.name} sieht", listOf("see_online", "see_open", "see_where"))
        Card("${f.name} darf ohne Nachfrage", listOf("send", "write", "fetch"))
        Card("", listOf("quiet"))
    }
}

/** A switch with its honest sentence below its name. */
@Composable
fun SwitchWords(title: String, text: String, on: Boolean, enabled: Boolean = true, set: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(enabled = enabled) { set(!on) }.padding(horizontal = Rows.SIDE, vertical = 12.dp).alpha(if (enabled) 1f else 0.45f), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 14.dp)) {
            Text(title, color = Ui.Chalk, fontSize = 15.5.sp, fontFamily = Voice.titleFont)
            if (text.isNotEmpty()) Plain(text, Modifier.padding(top = 2.dp), 13f, muted = true)
        }
        Switch(on)
    }
}

// --- groups ---------------------------------------------------------------------------------------

/** People to tick, with their round pictures. */
@Composable
fun PickRow(name: String, colour: Int, sub: String, on: Boolean, online: Boolean? = null, count: Int = 0, enabled: Boolean = true, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = Rows.ROW).clickable(enabled = enabled, onClick = onClick).padding(horizontal = Rows.SIDE, vertical = 8.dp).alpha(if (enabled) 1f else 0.45f), verticalAlignment = Alignment.CenterVertically) {
        Face(name, colour, 38.dp, online = online, count = count)
        Column(Modifier.weight(1f).padding(horizontal = 13.dp)) {
            Text(name, color = Ui.Chalk, fontSize = 15.5.sp, fontFamily = Voice.titleFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (sub.isNotEmpty()) Text(sub, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val shape = Rows.shape(12f)
        Box(Modifier.clip(shape).background(if (on) Ui.Red else Color.Transparent).then(if (on) Modifier else Modifier.border(1.5.dp, Ui.Muted, shape)).padding(4.dp)) {
            GlyphIcon(Glyph.CHECK, if (on) Ui.OnAccent else Color.Transparent, 16.dp)
        }
    }
}

@Composable
fun NewGroupPage(nav: FriendsNav, o: FriendsOverview) {
    var name by remember { mutableStateOf("") }
    var picked by remember { mutableStateOf<Set<String>>(emptySet()) }
    var wrong by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val list = o.friends.filter { !it.blocked && !it.inDoubt }
    FriendsColumn("Neue Gruppe", { nav.back() }) {
        Field(name, "Name der Gruppe") { name = it.take(60) }
        SettingCard("", rows = list.map { f ->
            @Composable {
                val on = f.person in picked
                // (Everybody but me: seven.)
                PickRow(f.name, f.colour.toInt(), if (f.online) "Online" else "", on, online = f.online, enabled = on || picked.size < FriendsLogic.GROUP_MAX - 1) { picked = if (on) picked - f.person else picked + f.person }
            }
        })
        Plain("Bis zu acht Personen. Alle sehen, wer dabei ist.", size = 13f, muted = true)
        if (wrong.isNotEmpty()) Text(wrong, color = Ui.Red, fontSize = 14.sp)
        Btn(if (picked.isEmpty()) "Einladen" else "${picked.size} einladen", BtnKind.PRIMARY, enabled = picked.isNotEmpty() && name.isNotBlank() && !busy) {
            busy = true
            Friends.call({ it.friendsGroup(name.trim(), picked.toList()) }, failed = { busy = false; wrong = it }) { chat -> Friends.refresh(); nav.open(FriendsPage.Talk(chat)) }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun GroupPage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, chat: String) {
    val g = o.groups.firstOrNull { it.chat == chat }
    if (g == null) { FriendsColumn("Gruppe", { nav.back() }) { Plain("Diese Gruppe gibt es nicht mehr.", muted = true) }; return }
    val leads = FriendsLogic.leads(g)
    val founder = FriendsLogic.founderName(g)
    var ask by remember { mutableStateOf("") }
    var inviting by remember { mutableStateOf(false) }
    var name by remember(g.name) { mutableStateOf(g.name) }
    FriendsColumn(g.name, { nav.back() }, right = { if (!g.out) RoundBtn(Glyph.SEND, "Gespräch") { nav.go(FriendsPage.Talk(chat)) } }) {
        g.members.filter { it.inDoubt }.forEach { m ->
            val w = remember(m.name, founder) { Friends.words.doubt("group", m.name, founder) }
            NoticeCard(w.first, w.second, warn = true)
        }
        SettingCard("${FriendsLogic.count(g.members.size, "Person", "Personen")}, höchstens acht", rows = g.members.map { m -> @Composable { MemberRow(nav, g, m, leads, founder) } })
        g.members.filter { it.leaving && !it.me }.forEach { Plain("${it.name} möchte gehen und liest vielleicht noch mit.", size = 13f, muted = true) }
        if (leads && !g.out) {
            val rest = o.friends.filter { f -> !f.blocked && !f.inDoubt && g.members.none { it.person == f.person } }
            if (g.members.size < FriendsLogic.GROUP_MAX && rest.isNotEmpty()) {
                if (!inviting) Btn("Person einladen", BtnKind.SECONDARY) { inviting = true }
                else SettingCard("Person einladen", rows = rest.map { f ->
                    @Composable { SettingRow(f.name, lead = { Face(f.name, f.colour.toInt(), 34.dp) }) { Btn("Einladen", BtnKind.SECONDARY) { inviting = false; Friends.call({ it.friendsGroupAdd(chat, f.person) }) { Friends.refresh() } } } }
                })
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(name, "Name der Gruppe", label = "Name der Gruppe") { name = it.take(60) }
                if (name.trim() != g.name && name.isNotBlank()) Btn("Speichern", BtnKind.PRIMARY) { Friends.call({ it.friendsGroupRename(chat, name.trim()) }) { Friends.refresh() } }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (!g.out) Btn("Lerngruppe", BtnKind.SECONDARY) { nav.go(FriendsPage.Study(chat)) }
            if (!g.out) Btn("Gruppe verlassen", BtnKind.DANGER) { ask = "leave" }
            else Btn("Gespräch löschen", BtnKind.DANGER) { ask = "delete" }
        }
    }
    when (ask) {
        "leave" -> AskDialog("Gruppe verlassen?", "Das Gespräch bleibt zum Nachlesen hier.", { ask = "" }) {
            Btn("Abbrechen", BtnKind.QUIET) { ask = "" }
            Btn("Verlassen", BtnKind.PRIMARY) { ask = ""; Friends.call({ it.friendsGroupLeave(chat) }) { Friends.refresh() } }
        }
        "delete" -> AskDialog("Gespräch löschen?", "Es geht von allen deinen Geräten.", { ask = "" }) {
            Btn("Behalten", BtnKind.QUIET) { ask = "" }
            Btn(Ui.word("delete", "Löschen"), BtnKind.PRIMARY) { ask = ""; Friends.call({ it.friendsGroupDelete(chat) }) { Friends.refresh(); nav.open(FriendsPage.Home) } }
        }
    }
}

@Composable
private fun MemberRow(nav: FriendsNav, g: FriendsGroup, m: FriendsMember, leads: Boolean, founder: String) {
    var menu by remember { mutableStateOf(false) }
    var sure by remember { mutableStateOf(false) }
    SettingRow(m.name, sub = FriendsLogic.memberLine(m, g.founder).ifEmpty { null }, lead = { Face(m.name, m.colour.toInt(), 38.dp, online = if (m.me) null else m.online) },
        onPick = if (m.friend && !m.me) ({ nav.go(FriendsPage.About(m.person)) }) else null) {
        if (leads && !m.me && !g.out) Box {
            RoundBtn(Glyph.MORE, "Mehr") { menu = true; sure = false }
            if (menu) UnderMenu({ menu = false }) {
                MenuRow(Glyph.CLOSE, if (sure) "Wirklich herausnehmen?" else "Aus der Gruppe nehmen", danger = true) { if (!sure) sure = true else { menu = false; Friends.call({ it.friendsGroupRemove(g.chat, m.person) }) { Friends.refresh() } } }
            }
        } else if (m.friend && !m.me) GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp)
    }
}

/** Studying together: who is there and what they have open, one tap to be beside them. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StudyPage(nav: FriendsNav, host: FriendsHost, o: FriendsOverview, chat: String) {
    val g = o.groups.firstOrNull { it.chat == chat } ?: return FriendsColumn("Lerngruppe", { nav.back() }) {}
    val (here, away) = FriendsLogic.study(g)
    FriendsColumn(g.name, { nav.back() }, right = { RoundBtn(Glyph.SEND, "Gespräch") { nav.go(FriendsPage.Talk(chat)) } }) {
        // Timer and tasks as soon as the engine has them for this group.
        val room = Friends.study(chat)
        if (room != null) StudyTimer(room) { Friends.studyDo(chat, it) }
        if (here.isEmpty()) Plain("Gerade ist niemand da. Stups jemanden an, oder schreib in die Gruppe.", muted = true)
        here.forEach { m -> StudyTile(host, o.friends.firstOrNull { it.person == m.person }, m) }
        if (away.isNotEmpty()) Plain("Nicht da: ${away.joinToString(", ")}", size = 13.5f, muted = true)
        val asleep = g.members.filter { m -> !m.me && !m.online && m.friend }
        if (asleep.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            asleep.forEach { m -> Btn("${m.name.take(20)} anstupsen", BtnKind.SECONDARY, keepCase = true) { Friends.call({ it.friendsNudge(m.person) }) { ok -> Friends.toast(if (ok) "${m.name} angestupst" else "${m.name} ist gerade nicht verbunden.") } } }
        }
        if (room != null) StudyTasks(room, o.me.person) { Friends.studyDo(chat, it) }
        host.beside?.let { b ->
            Btn("„${b.title.take(28)}“ mit allen teilen", BtnKind.PRIMARY, keepCase = true) { Friends.share(chat, b.id, true, "") { Friends.toast("An ${g.name} geteilt"); nav.go(FriendsPage.Talk(chat)) } }
        }
    }
}

@Composable
private fun StudyTile(host: FriendsHost, f: FriendInfo?, m: FriendsMember) {
    val c = Color(m.colour.toInt() or 0xFF000000.toInt())
    val shared = f?.shares?.firstOrNull { it.open }
    Row(Modifier.fillMaxWidth().settingsBox().border(2.dp, c, Rows.card).then(if (shared != null) Modifier.clickable { host.openNotebook(shared.notebook) } else Modifier).padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
        Face(m.name, m.colour.toInt(), 44.dp, online = true)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text(m.name, color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(if (f == null || f.open.isEmpty()) "Zeigt nicht, wo" else listOf(f.open, f.place).filter { it.isNotEmpty() }.joinToString(" · "), color = Ui.Muted, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val b = host.beside
        if (f != null && b != null && b.canFollow(f)) RoundBtn(Glyph.EYE, "Folgen", on = b.follows(f)) { b.follow(f) }
        else if (shared != null) { Spacer(Modifier.width(4.dp)); GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp) }
    }
}
