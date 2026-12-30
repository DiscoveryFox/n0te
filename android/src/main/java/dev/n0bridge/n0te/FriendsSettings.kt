package dev.n0bridge.n0te

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FriendsOverview
import uniffi.n0te_ffi.FriendsSettings

/** A row's glyph, as in the other cards. */
private fun glyphOf(id: String) = when (id) {
    "on" -> Glyph.SYNCED; "online" -> Glyph.EYE; "read_marks" -> Glyph.CHECK; "relays" -> Glyph.GLOBE
    "drive" -> Glyph.CLOUD; "carry" -> Glyph.SWAP; "carriers" -> Glyph.GROUP; else -> Glyph.BELL
}
private fun lead(g: Glyph): @Composable () -> Unit = { GlyphIcon(g, Ui.Muted, 20.dp) }

private fun switchOf(s: FriendsSettings, id: String) = when (id) {
    "on" -> s.on; "online" -> s.online; "read_marks" -> s.readMarks; "relays" -> s.relays
    "drive" -> s.drive; "carry" -> s.carry; "carriers" -> s.carriers; "instant" -> s.instant; else -> false
}

/**
 * Einstellungen › Geräte & Freunde, the card "Freunde": the way to the friends page always; with
 * a profile also every switch (its honest explanation at the right, or below it on a phone), the
 * ways things take, the own profile and how safe all of it is.
 */
@Composable
fun FriendsBlock(a: SettingsActivity) {
    LaunchedEffect(Unit) { Friends.refresh() }
    val o = Friends.over
    fun open(page: String = "") = a.startActivity(Intent(a, FriendsActivity::class.java).putExtra(FriendsActivity.EXTRA_PAGE, page))
    val n = o?.friends?.count { !it.blocked } ?: 0
    val rows = ArrayList<@Composable () -> Unit>()
    rows += { SettingRow(Ui.word("friends", "Freunde"), lead = lead(Glyph.PEOPLE), onPick = { open() }) { RowNext(if (n == 0) "Noch keine" else "$n") } }
    if (o != null && o.ready) {
        // After a device was removed: whoever doesn't know yet can still be read along by it.
        val missing = o.friends.count { !it.blocked && !it.heard }
        rows += { SettingRow("Du bei Freunden", lead = lead(Glyph.PERSON), onPick = { open("me") }) { if (missing > 0) RowNext(if (missing == 1) "Einer weiß es noch nicht" else "$missing wissen es noch nicht", dot = Ui.Red) else RowNext(o.me.name.take(24)) } }
        uniffi.n0te_ffi.friendsSwitches().forEach { id ->
            rows += {
                val w = remember(id) { uniffi.n0te_ffi.friendsSwitchWords(id) }
                val on = switchOf(o.settings, id)
                // The row above is already called "Freunde".
                val name = if (id == "on") "Freunde eingeschaltet" else w.title
                val picked = SettingsPick.key == "adhoc:$name"
                Column {
                    SettingRow(name, picked, lead = lead(glyphOf(id)), enabled = id == "on" || o.settings.on, onPick = { SettingsPick.pick(name, w.text) }) {
                        RowSwitch(on, enabled = id == "on" || o.settings.on) { v -> Friends.call({ it.friendsSet(id, v) }) { Friends.refresh() } }
                    }
                    // No right side here: the explanation stands under its row.
                    if (SettingsPick.inline && picked) Plain(w.text, Modifier.padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 14.dp), 13.5f, muted = true)
                }
            }
        }
        rows += {
            val name = "Freunde im Notizbuch zeigen"
            val say = "Ein kleiner Knopf neben der Seitenzahl: wer zuletzt geschrieben hat und wie viel ungelesen ist. Beim Präsentieren ist er weg."
            var on by remember { mutableStateOf(Friends.chipOn) }
            val picked = SettingsPick.key == "adhoc:$name"
            Column {
                SettingRow(name, picked, lead = lead(Glyph.BOOK), enabled = o.settings.on, onPick = { SettingsPick.pick(name, say) }) { RowSwitch(on, enabled = o.settings.on) { on = it; Friends.chipOn = it } }
                if (SettingsPick.inline && picked) Plain(say, Modifier.padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 14.dp), 13.5f, muted = true)
            }
        }
        rows += { SettingRow("Wege", lead = lead(Glyph.LINK), onPick = { open("ways") }) { RowNext("${FriendsLogic.reachable(o.ways.relays)} erreichbar") } }
        rows += { SettingRow("Wie sicher ist das?", lead = lead(Glyph.SHIELD), onPick = { open("safe") }) { RowNext("") } }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // Here too: a device that rests is looked for among the devices, by somebody without friends as well.
        if (o != null) DeviceCards(o)
        SettingCard(Ui.word("friends", "Freunde"), rows = rows)
    }
}

// --- "Du bei Freunden" -------------------------------------------------------------------------------

@Composable
fun MePage(nav: FriendsNav, o: FriendsOverview, two: Boolean) {
    var name by remember(o.me.name) { mutableStateOf(o.me.name) }
    var colour by remember(o.me.colour) { mutableStateOf(o.me.colour.toInt()) }
    var remove by remember { mutableStateOf<uniffi.n0te_ffi.FriendsDevice?>(null) }
    var removed by remember { mutableStateOf(false) }
    FriendsColumn("Du bei Freunden", { nav.back() }) {
        // With the list beside it the card stands there already.
        if (!two) TroubleCards(o)
        Column(Modifier.fillMaxWidth().settingsBox().padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Face(name, colour, 56.dp)
                Column(Modifier.weight(1f).padding(start = 14.dp)) { Field(name, "So sehen dich deine Freunde", label = "Dein Name") { name = it.take(40) } }
            }
            Caption("Deine Farbe")
            ColourRow(colour) { colour = it }
            if (name.isNotBlank() && (name.trim() != o.me.name || colour != o.me.colour.toInt()))
                Btn("Speichern", BtnKind.PRIMARY) { Friends.call({ it.friendsStart(name.trim(), colour.toUInt()) }) { Friends.refresh() } }
        }
        SettingCard("Deine Geräte", rows = o.me.devices.map { d ->
            @Composable {
                SettingRow(FriendsLogic.deviceName(d.name), sub = listOfNotNull(if (d.`this`) "Dieses Gerät" else if (d.online) "Online" else null, if (d.heard) null else "Kennt deine Geräteliste noch nicht").joinToString(" · ").ifEmpty { null }, lead = { GlyphIcon(Glyph.TABLET, if (d.`this` || d.online) Online else Ui.Muted, 20.dp) }) {
                    if (!d.`this`) Btn("Entfernen", BtnKind.DANGER) { remove = d }
                }
            }
        })
        // After a removal: who already knows. Until then that device can still read what they write.
        if (removed || o.friends.any { !it.blocked && !it.heard }) {
            Plain("Bis ein Freund davon weiß, kann das Gerät bei ihm weiter mitlesen und als du schreiben.", Modifier.padding(horizontal = 4.dp))
            SettingCard("Wissen deine Freunde davon?", rows = o.friends.filter { !it.blocked }.sortedBy { it.heard }.map { f ->
            @Composable { val w = remember(f.heard, f.name) { Friends.words.doubt(if (f.heard) "heard" else "unheard", f.name) }; SwitchlessWords(w.first, w.second, f.heard) }
            })
        }
    }
    remove?.let { d -> LostDevice(o, d, { remove = null }) { removed = true } }
}

/**
 * Takes the own device [d] off, everywhere and for good. Whoever came in through it is asked about first,
 * and how things are at that moment counts: someone who turned up meanwhile is asked about, too.
 */
@Composable
fun LostDevice(o: FriendsOverview, d: uniffi.n0te_ffi.FriendsDevice, close: () -> Unit, done: () -> Unit) {
    /** As it was when it came: what is shown is what is handed over. */
    var ask by remember { mutableStateOf(if (FriendsLogic.unasked(o, d.id, null)) FriendsLogic.lost(o, d) else null) }
    /** The plain question came first: another one that follows it comes at a tap. */
    val plain = remember { ask == null }
    fun off(asked: FriendsLogic.Question?, keep: List<String>, gone: List<String>) = Friends.call({ it.friends() }, failed = { close(); Friends.toast(it) }) { now ->
        when {
            now.me.devices.none { it.id == d.id } -> { close(); Friends.refresh() }
            FriendsLogic.unasked(now, d.id, asked) -> { if (asked != null) Friends.toast(ONE_MORE); ask = FriendsLogic.lost(now, now.me.devices.first { it.id == d.id }) }
            else -> Friends.call({ it.friendsRemoveDevice(d.id, keep, gone) }, failed = { close(); Friends.toast(it) }) { close(); done(); Friends.refresh(); SyncHub.refreshDevices() }
        }
    }
    val name = FriendsLogic.deviceName(d.name)
    val q = ask
    if (q == null) {
        val w = remember(name) { Friends.words.doubt("remove", name) }
        AskDialog(w.first, w.second, close) {
            Btn("Abbrechen", BtnKind.QUIET, onClick = close)
            Btn("Entfernen", BtnKind.PRIMARY) { off(null, emptyList(), emptyList()) }
        }
    } else {
        val g = remember { Friends.words.doubt("brought_off", "") }
        // Only such as are off already: "Welche hast du noch?" would ask about nothing.
        val w = if (q.devices.isEmpty()) g else remember(name) { Friends.words.doubt("brought", name) }
        DevicesDialog(w.first, w.second, q, "Entfernen", close, g, if (q.devices.isEmpty()) "Was du nicht auswählst, bleibt für immer entfernt." else "", after = plain) { keep, others -> off(q, keep, others) }
    }
}

/** A device came to it or was taken off while the question about them was open: nothing is decided, it is asked again. */
const val ONE_MORE = "Ein Gerät ist dazugekommen. Schau noch einmal nach."

/** Asks which devices of [q] the person has: nothing is ticked beforehand, this device always counts. Such as were removed already stand apart below the others. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DevicesDialog(title: String, text: String, q: FriendsLogic.Question, yes: String, close: () -> Unit, offWords: Pair<String, String> = "" to "", note: String = "", after: Boolean = false, done: (mine: List<String>, others: List<String>) -> Unit) {
    val clock = { android.os.SystemClock.uptimeMillis() }
    val hold = remember { FriendsLogic.Hold(after) }
    var rests by remember(q) { hold.show(q, clock()); mutableStateOf(hold.left(clock()) > 0) }
    var ticked by remember(q) { mutableStateOf(hold.ticked) }
    fun tick(id: String, on: Boolean) { hold.tick(id, on); ticked = hold.ticked }
    LaunchedEffect(q) { kotlinx.coroutines.delay(hold.left(clock())); rests = false }
    val now = rememberNow()
    androidx.compose.ui.window.Dialog(onDismissRequest = close) {
        N0teType {
            Column(Modifier.widthIn(max = 440.dp).fillMaxWidth().panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Heading(title, 21.sp)
                Plain(text, size = 14.5f, muted = true)
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                    q.devices.forEach { d -> DeviceTick(d, q.on(d, ticked), now) { tick(d.id, it) } }
                    if (q.off.isNotEmpty()) {
                        if (q.devices.isNotEmpty()) {
                            Box(Modifier.fillMaxWidth().padding(top = 10.dp).height(1.dp).background(Ui.Border))
                            Text(offWords.first, color = Ui.Chalk, fontSize = 15.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(top = 14.dp))
                            Plain(offWords.second, Modifier.padding(top = 2.dp, bottom = 4.dp), 13.5f, muted = true)
                        }
                        q.off.forEach { d -> DeviceTick(d, q.on(d, ticked), now) { tick(d.id, it) } }
                    }
                }
                if (note.isNotEmpty()) Plain(note, size = 14.5f)
                FlowRow(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Abbrechen", BtnKind.QUIET, onClick = close)
                    Btn(yes, BtnKind.PRIMARY, enabled = !rests) { hold.answer(q, clock())?.let { done(it.first, it.second) } }
                }
            }
        }
    }
}

@Composable
private fun DeviceTick(d: FriendsLogic.Own, on: Boolean, now: Long, set: (Boolean) -> Unit) =
    Row(Modifier.fillMaxWidth().clip(Rows.shape(12f)).toggleable(on, enabled = !d.here, role = Role.Checkbox, onValueChange = set).padding(horizontal = 6.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(24.dp).clip(Rows.shape(6f)).background(if (on) Ui.Red else Color.Transparent).border(1.5.dp, if (on) Ui.Red else Ui.Muted, Rows.shape(6f)), contentAlignment = Alignment.Center) {
            if (on) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 16.dp)
        }
        Column(Modifier.weight(1f).padding(start = 14.dp)) {
            Text(d.name, color = Ui.Chalk, fontSize = 15.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            val line = FriendsLogic.deviceLine(d, now)
            if (line.isNotEmpty()) Text(line, color = Ui.Muted, fontSize = 13.sp)
        }
    }

@Composable
private fun SwitchlessWords(title: String, text: String, good: Boolean) = Row(Modifier.fillMaxWidth().padding(horizontal = Rows.SIDE, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
    GlyphIcon(if (good) Glyph.CHECK else Glyph.CLOCK, if (good) Online else Ui.Muted, 20.dp)
    Spacer(Modifier.width(13.dp))
    Column(Modifier.weight(1f)) {
        Text(title, color = Ui.Chalk, fontSize = 15.sp)
        if (text.isNotEmpty()) Plain(text, Modifier.padding(top = 2.dp), 13f, muted = true)
    }
}

// --- "Wege" -----------------------------------------------------------------------------------------

@Composable
fun WaysPage(nav: FriendsNav, o: FriendsOverview) {
    val now = rememberNow()
    val w = o.ways
    var own by remember(o.settings.relayList) { mutableStateOf(o.settings.relayList.joinToString("\n")) }
    var wrong by remember { mutableStateOf("") }
    FriendsColumn("Wege", { nav.back() }) {
        if (w.clockOff != 0L) NoticeCard("Die Uhr dieses Geräts geht falsch. Nachrichten kommen vielleicht verspätet.", warn = true)
        SettingCard("Relays · ${FriendsLogic.reachable(w.relays)} erreichbar", rows = w.relays.map { r ->
            @Composable { SettingRow(FriendsLogic.relayName(r.name), sub = listOf(FriendsLogic.relayState(r, now), r.trouble).filter { it.isNotEmpty() }.joinToString(" · "),
                lead = { GlyphIcon(Glyph.GLOBE, if (r.state == "line" || r.state == "good") Online else Ui.Muted, 20.dp) }) { if (r.own) MenuNote("eigenes") } }
        })
        Column(Modifier.fillMaxWidth().settingsBox().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Eigene Relays", color = Ui.Chalk, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            LinesField(own, "wss://…", minLines = 2) { own = it; wrong = "" }
            Plain("Leer: n0te wählt.", size = 13f, muted = true)
            if (wrong.isNotEmpty()) Text(wrong, color = Ui.Red, fontSize = 14.sp)
            val lines = FriendsLogic.relayLines(own)
            if (lines != o.settings.relayList) Btn("Speichern", BtnKind.PRIMARY) { Friends.call({ it.friendsSetRelays(lines) }, failed = { wrong = it }) { Friends.refresh() } }
        }
        SettingCard("Google Drive", rows = listOf {
            SettingRow(if (!w.driveLinked) "Google-Konto unter Cloud verbinden" else "${FriendsLogic.count(w.driveThings.toInt(), "Ding", "Dinge")}, ${FriendsLogic.size(w.driveBytes.toLong())}",
                sub = if (w.driveRests > 0uL) "Drive ist voll oder erlaubt keine Links. Nächster Versuch: ${FriendsLogic.clock(w.driveRests.toLong())}." else null, lead = { GlyphIcon(Glyph.CLOUD, Ui.Muted, 20.dp) })
        })
        if (w.carrying > 0u) Plain("Trägt gerade ${FriendsLogic.count(w.carrying.toInt(), "Päckchen", "Päckchen")} für Freunde (${FriendsLogic.size(w.carryingBytes.toLong())}).", muted = true)
    }
}

// --- "Wie sicher ist das?" -----------------------------------------------------------------------------

/** Five short, honest paragraphs. */
val FRIENDS_SAFE = listOf(
    "Lesen könnt es nur ihr" to "Alles ist verschlüsselt, bevor es dein Gerät verlässt. Relays, Google und Freunde, die etwas weitertragen, sehen nicht, was drin steht.",
    "Was andere trotzdem merken" to "Relays sehen Internetadresse, Zeit und Größe und können dich über Wochen wiedererkennen, aber nicht, wer du bist. Wer etwas weiterträgt, weiß, von wem es kommt und für wen es ist.",
    "Verlorenes Gerät" to "Wer es hat, kann mitlesen und als du schreiben, bis deine Freunde von der Entfernung wissen. Nimm es deshalb sofort von der Liste.",
    "Auf diesem Gerät" to "Gespräche und Schlüssel liegen hier unverschlüsselt. Es schützen sie nur die Rechte deines Benutzerkontos.",
    "Alte Nachrichten" to "Fällt ein Gerät in fremde Hände, lassen sich damit auch früher abgefangene Nachrichten öffnen.",
)

@Composable
fun SafePage(nav: FriendsNav) = FriendsColumn("Wie sicher ist das?", { nav.back() }) {
    FRIENDS_SAFE.forEach { (t, x) -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { Text(t, color = Ui.Chalk, fontSize = 17.sp, fontWeight = FontWeight.Bold, fontFamily = Voice.titleFont); Plain(x, muted = true) } }
}
