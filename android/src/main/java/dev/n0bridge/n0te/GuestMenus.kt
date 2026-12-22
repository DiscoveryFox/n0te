package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiInvite
import uniffi.n0te_ffi.FfiRole

/**
 * 1.0 (pkg M): guests and invites in small menus. "Gäste einladen" (Teilen › Gäste einladen, or
 * the guests chip's "Einladen"): everything visible before anything is sent — rights, for whom,
 * how long, safety — then Teilen, Kopieren or QR-Code; the link is made on the first of those.
 * A link's own menu (the chip's "Links"): share it again, revoke it, change what it allows, let
 * removed devices back in. "Einladung öffnen": what a link says (title, owner, rights, until
 * when) before joining, the PIN asked right there.
 */
object GuestWords {
    /** "Bis 25. Dez.", "Ohne Ablauf", "Abgelaufen" ([now] unix seconds). */
    fun until(expires: Long, now: Long = System.currentTimeMillis() / 1000): String = when {
        expires == 0L -> "Ohne Ablauf"
        expires < now -> "Abgelaufen"
        else -> "Bis " + java.text.SimpleDateFormat("d. MMM", java.util.Locale.GERMAN).format(java.util.Date(expires * 1000))
    }

    /** The validity to pick (days; 0: no end). */
    val DAYS = listOf(1, 7, 30, 0)

    fun days(d: Int): String = when (d) {
        0 -> "Unbegrenzt"
        1 -> "1 Tag"
        else -> "$d Tage"
    }

    /** What "Sicherheit" says at its end: "Aus", "PIN 4821", "Bestätigen", "Ein Gerät", or how many are on. */
    fun safety(approve: Boolean, single: Boolean, pin: String?): String {
        val on = listOfNotNull(if (approve) "Bestätigen" else null, if (single) "Ein Gerät" else null, pin?.let { "PIN $it" })
        return when (on.size) {
            0 -> "Aus"
            1 -> on[0]
            else -> pin?.let { "PIN $it +${on.size - 1}" } ?: "${on.size} an"
        }
    }

    /** What guests may do, for a row. */
    fun rights(write: Boolean) = if (write) "Mitschreiben" else "Nur lesen"

    /** The line under a QR code: "Handschrift · nur lesen · 7 Tage". */
    fun qrLine(title: String, write: Boolean, valid: String) = listOf(title.ifBlank { "Notizbuch" }, if (write) "mitschreiben" else "nur lesen", valid).joinToString(" · ")

    /** The text sent with a link (the web form opens n0te from any chat, or shows how to get it). */
    fun shareText(title: String, link: String) = if (title.isBlank()) "Einladung zu meinem Notizbuch in n0te: $link" else "Einladung zu „$title“ in n0te: $link"

    /** A new random 4-digit PIN. */
    fun newPin(): String = (java.security.SecureRandom().nextInt(9000) + 1000).toString()

    /** The join card's second line: "von Max · nur lesen". */
    fun from(owner: String, write: Boolean) = "von ${owner.ifBlank { "jemandem" }} · " + if (write) "darf mitschreiben" else "nur lesen"

    /** The join card's third line: "gültig bis 25. Dez." (and when the owner lets one in). */
    fun valid(expires: Long, approve: Boolean, now: Long = System.currentTimeMillis() / 1000): String {
        val v = when {
            expires == 0L -> "ohne Ablauf"
            expires < now -> "abgelaufen"
            else -> "gültig " + until(expires, now).replaceFirstChar { it.lowercase() }
        }
        return if (approve) "$v · mit Bestätigung" else v
    }
}

/** What the guests menus need from the notebook they are in. */
interface GuestHost {
    val notebookId: String
    val notebookTitle: String
    fun flash(text: String)
    /** The system's share sheet with [text]. */
    fun shareText(text: String)
    fun copyText(text: String)
    /** The menu closes. */
    fun closeMenu()
}

/** Runs an engine call off the main thread; failures show as a short message, then [then]. */
fun engineCall(host: GuestHost, fail: String, then: () -> Unit = {}, call: (uniffi.n0te_ffi.SyncEngine) -> Unit) {
    val e = SyncHub.engine ?: return host.flash("Sync startet noch …")
    N0te.background({ call(e) }) { r ->
        r.onFailure { host.flash("$fail: ${it.message}") }
        SyncHub.refreshGuests()
        then()
    }
}

/** A choice in a small menu: its name, a quiet note, a check when it is the one picked. */
@Composable
fun MenuPick(title: String, on: Boolean, note: String? = null, enabled: Boolean = true, onClick: () -> Unit) =
    MenuRow(null, title, enabled, trailing = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (note != null) MenuNote(note)
            if (on) Box(Modifier.padding(start = 8.dp)) { GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) }
        }
    }, onClick = onClick)

/** The invite being put together in "Gäste einladen" (the link is made on the first Teilen/Kopieren/QR). */
class InviteDraft {
    var write by mutableStateOf(false)
    var person by mutableStateOf(false)
    var days by mutableIntStateOf(7)
    var approve by mutableStateOf(false)
    var single by mutableStateOf(false)
    var pin by mutableStateOf<String?>(null)
    /** The link made, and its id (null until then). */
    var link by mutableStateOf<String?>(null)
    var id by mutableStateOf<String?>(null)

    fun expires(): ULong = if (days == 0) 0uL else (System.currentTimeMillis() / 1000 + days * 86_400L).toULong()
}

/**
 * "Gäste einladen" (menu 2): [back] to where it was opened from (the share menu, the guests
 * menu). [links]: how many links this notebook has; [toLinks] opens them (the guests menu).
 */
@Composable
fun InviteMenuBody(host: GuestHost, back: (() -> Unit)?, links: Int = 0, toLinks: (() -> Unit)? = null) {
    val d = remember { InviteDraft() }
    var sub by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    /** The link (made now if it isn't yet), then [then]. */
    fun made(then: (String) -> Unit) {
        d.link?.let { return then(it) }
        if (busy) return
        val e = SyncHub.engine ?: return host.flash("Sync startet noch …")
        busy = true
        val nb = host.notebookId
        val role = if (d.write) FfiRole.READ_WRITE else FfiRole.READ
        val exp = d.expires()
        val approve = d.approve
        val single = d.single && !d.person
        val pin = d.pin
        val person = d.person
        N0te.background({
            val link = e.createInviteWith(nb, role, exp, approve, single, pin, person)
            link to e.listInvites().firstOrNull { it.link == link }?.id
        }) { r ->
            busy = false
            r.onSuccess { (link, id) -> d.link = link; d.id = id; SyncHub.refreshGuests(); then(link) }
                .onFailure { host.flash("Einladen fehlgeschlagen: ${it.message}") }
        }
    }
    /** A change after the link was made goes to it too. */
    fun change(fail: String, call: (uniffi.n0te_ffi.SyncEngine, String) -> Unit) { d.id?.let { id -> engineCall(host, fail) { call(it, id) } } }
    when (sub) {
        "for" -> {
            MenuBack("Für") { sub = null }
            MenuPick("Alle mit Link", !d.person) { if (d.person) { d.person = false; d.link = null; d.id = null }; sub = null }
            MenuPick("Eine Person", d.person) { if (!d.person) { d.person = true; d.link = null; d.id = null }; sub = null }
            MenuNoteLine("Eine Person: wer den Link als Erstes öffnet, mit den eigenen Geräten – sonst niemand.")
            return
        }
        "valid" -> {
            MenuBack("Gültig") { sub = null }
            GuestWords.DAYS.forEach { n ->
                MenuPick(GuestWords.days(n), d.days == n) {
                    d.days = n; sub = null
                    change("Ablauf ändern fehlgeschlagen") { e, id -> e.setExpiry(id, d.expires()) }
                }
            }
            return
        }
        "safety" -> {
            MenuBack("Sicherheit") { sub = null }
            SafetyRows(d.approve, d.single, d.person, d.pin,
                setApprove = { d.approve = it; change("Ändern fehlgeschlagen") { e, id -> e.setInviteOptions(id, d.approve, d.single) } },
                setSingle = { d.single = it; change("Ändern fehlgeschlagen") { e, id -> e.setInviteOptions(id, d.approve, d.single) } },
                setPin = { p -> d.pin = p; change("PIN ändern fehlgeschlagen") { e, id -> e.setPin(id, p) } })
            return
        }
        "qr" -> {
            MenuBack("QR-Code") { sub = null }
            d.link?.let { QrCard(it, GuestWords.qrLine(host.notebookTitle, d.write, GuestWords.days(d.days))) }
            return
        }
    }
    if (back != null) MenuBack("Gäste einladen", back) else MenuSection("Gäste einladen")
    MenuSeg(listOf("Nur lesen", "Mitschreiben"), if (d.write) 1 else 0) { i ->
        d.write = i == 1
        change("Rechte ändern fehlgeschlagen") { e, id -> e.setRole(id, if (d.write) FfiRole.READ_WRITE else FfiRole.READ) }
    }
    MenuSub(Glyph.PERSON, "Für", if (d.person) "Eine Person" else "Alle mit Link") { sub = "for" }
    MenuSub(Glyph.CLOCK, "Gültig", GuestWords.days(d.days)) { sub = "valid" }
    MenuSub(Glyph.SHIELD, "Sicherheit", GuestWords.safety(d.approve, d.single && !d.person, d.pin)) { sub = "safety" }
    MenuLine()
    MenuIconRow(listOf(
        MenuIcon(Glyph.SHARE, Ui.word("share", "Teilen"), enabled = !busy) { made { link -> host.closeMenu(); host.shareText(GuestWords.shareText(host.notebookTitle, link)) } },
        MenuIcon(Glyph.COPY, Ui.word("copy", "Kopieren"), enabled = !busy) { made { link -> host.copyText(link); host.flash("Link kopiert") } },
        MenuIcon(Glyph.QR, "QR-Code", enabled = !busy) { made { sub = "qr" } },
    ))
    if (links > 0 && toLinks != null) {
        MenuLine()
        MenuSub(Glyph.LINK, "Bestehende Links", links.toString()) { toLinks() }
    }
}

/** A quiet explaining line in a smaller menu (where a choice needs one). */
@Composable
fun MenuNoteLine(text: String) = Text(text, color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp))

/** Sicherheit: approve first, one device (not with "Eine Person": that binds already), a PIN (shown, new one). */
@Composable
fun SafetyRows(approve: Boolean, single: Boolean, person: Boolean, pin: String?, setApprove: (Boolean) -> Unit, setSingle: (Boolean) -> Unit, setPin: (String?) -> Unit) {
    MenuSwitch(null, "Erst bestätigen", approve) { setApprove(it) }
    if (!person) MenuSwitch(null, "Nur ein Gerät", single) { setSingle(it) }
    MenuSwitch(null, "PIN verlangen", pin != null) { on -> setPin(if (on) GuestWords.newPin() else null) }
    if (pin != null) {
        MenuRow(Glyph.RELOAD, "Neue PIN", trailing = { Text(pin, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Type.Mono, letterSpacing = 2.sp) }) { setPin(GuestWords.newPin()) }
        MenuNoteLine("Sag die PIN getrennt vom Link.")
    }
}

/** An invite as a big QR code on white, what it is under it. */
@Composable
fun QrCard(link: String, line: String) {
    val qr = remember(link) { uniffi.n0te_ffi.qrCode(link) }
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(212.dp).clip(RoundedCornerShape(12.dp)).background(Color.White).padding(12.dp)) {
            if (qr != null) Canvas(Modifier.fillMaxWidth().height(188.dp)) {
                val n = qr.size.toInt()
                val cell = size.minDimension / n
                for (y in 0 until n) for (x in 0 until n) if (qr.dark[y * n + x]) drawRect(Color.Black, Offset(x * cell, y * cell), Size(cell + 0.5f, cell + 0.5f))
            }
        }
        Text(line, color = Ui.Muted, fontSize = 12.sp, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 10.dp))
    }
}

/**
 * A link's own menu (in the guests chip's menu): share it again, copy, QR, revoke (asks once);
 * what guests may do, until when, its safety; devices removed from it, let in again.
 */
@Composable
fun LinkMenuBody(inv: FfiInvite, host: GuestHost, title: String, back: () -> Unit, changed: () -> Unit) {
    var sub by remember(inv.id) { mutableStateOf<String?>(null) }
    var sure by remember(inv.id) { mutableStateOf(false) }
    val write = inv.role == FfiRole.READ_WRITE
    fun act(fail: String, call: (uniffi.n0te_ffi.SyncEngine) -> Unit) = engineCall(host, fail, changed, call)
    when (sub) {
        "valid" -> {
            MenuBack("Gültig") { sub = null }
            GuestWords.DAYS.forEach { n ->
                MenuPick(GuestWords.days(n), Follow.expiryPicked(n, inv.expires, inv.days)) {
                    sub = null
                    act("Ablauf ändern fehlgeschlagen") { it.setExpiry(inv.id, if (n == 0) 0uL else (System.currentTimeMillis() / 1000 + n * 86_400L).toULong()) }
                }
            }
            return
        }
        "safety" -> {
            MenuBack("Sicherheit") { sub = null }
            SafetyRows(inv.approve, inv.single, inv.person, inv.pin,
                setApprove = { a -> act("Ändern fehlgeschlagen") { it.setInviteOptions(inv.id, a, inv.single) } },
                setSingle = { s -> act("Ändern fehlgeschlagen") { it.setInviteOptions(inv.id, inv.approve, s) } },
                setPin = { p -> act("PIN ändern fehlgeschlagen") { it.setPin(inv.id, p) } })
            return
        }
        "qr" -> {
            MenuBack("QR-Code") { sub = null }
            QrCard(inv.link, GuestWords.qrLine(title, write, GuestWords.until(inv.expires.toLong())))
            return
        }
    }
    MenuBack("Link · " + if (write) "mitschreiben" else "nur lesen", back)
    MenuIconRow(listOf(
        MenuIcon(Glyph.SHARE, Ui.word("share", "Teilen")) { host.closeMenu(); host.shareText(GuestWords.shareText(title, inv.link)) },
        MenuIcon(Glyph.COPY, Ui.word("copy", "Kopieren")) { host.copyText(inv.link); host.flash("Link kopiert") },
        MenuIcon(Glyph.QR, "QR-Code") { sub = "qr" },
        MenuIcon(Glyph.TRASH, if (sure) "Wirklich?" else "Widerrufen", selected = sure, danger = true) {
            if (!sure) sure = true else { act("Widerrufen fehlgeschlagen") { it.revoke(inv.id) }; host.flash("Widerrufen: wer drin war, ist getrennt"); back() }
        },
    ))
    MenuLine()
    MenuSeg(listOf("Nur lesen", "Mitschreiben"), if (write) 1 else 0) { i ->
        if ((i == 1) != write) act("Rechte ändern fehlgeschlagen") { it.setRole(inv.id, if (i == 1) FfiRole.READ_WRITE else FfiRole.READ) }
    }
    MenuSub(Glyph.CLOCK, "Gültig", GuestWords.until(inv.expires.toLong())) { sub = "valid" }
    MenuSub(Glyph.SHIELD, "Sicherheit", GuestWords.safety(inv.approve, inv.single && !inv.person, inv.pin)) { sub = "safety" }
    if (inv.person) MenuNoteLine("Für eine Person")
    if (inv.banned.isNotEmpty()) {
        MenuLine()
        MenuSection("Entfernt · ${inv.banned.size}")
        inv.banned.forEach { b ->
            MenuRow(Glyph.PERSON, b.name, trailing = { MenuNote("Wieder zulassen") }) {
                act("Zulassen fehlgeschlagen") { it.allowAgain(inv.id, b.device) }
                host.flash("${b.name} darf wieder herein")
            }
        }
    }
}

/** This notebook's links that still count (not revoked), newest first. */
@Composable
fun rememberLinks(notebook: String, tick: Int): List<FfiInvite> {
    var list by remember(notebook) { mutableStateOf<List<FfiInvite>>(emptyList()) }
    LaunchedEffect(notebook, tick, SyncHub.guests, SyncHub.waiting) {
        val e = SyncHub.engine ?: return@LaunchedEffect
        list = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { e.listInvites() }.getOrDefault(emptyList()) }
            .filter { it.notebook == notebook && !it.revoked }.sortedByDescending { it.created }
    }
    return list
}

/** A row for one link in the guests menu: what guests may do, until when, "›". */
@Composable
fun LinkRow(inv: FfiInvite, onClick: () -> Unit) =
    MenuSub(Glyph.LINK, GuestWords.rights(inv.role == FfiRole.READ_WRITE), GuestWords.until(inv.expires.toLong()), onClick = onClick)

/** "Bestehende Links" (from "Gäste einladen" when nobody is in): the links, each opens its own menu. */
@Composable
fun LinksBody(host: GuestHost, back: () -> Unit) {
    var tick by remember { mutableIntStateOf(0) }
    var open by remember { mutableStateOf<String?>(null) }
    val links = rememberLinks(host.notebookId, tick)
    links.firstOrNull { it.id == open }?.let { inv -> return LinkMenuBody(inv, host, host.notebookTitle, back = { open = null }) { tick++ } }
    MenuBack("Links · ${links.size}", back)
    links.forEach { inv -> LinkRow(inv) { open = inv.id } }
    if (links.isEmpty()) MenuNoteLine("Keine Links mehr.")
}

// --- Einladung öffnen ----------------------------------------------------------------------------

/**
 * "Einladung öffnen" (4): a link in the clipboard (or handed over) shows as a card — the
 * notebook's title, from whom, what guests may do, until when — with "Beitreten" (and the PIN
 * field when the link asks for one); then "QR-Code scannen" and "Anderen Link einfügen". No link:
 * a field to paste one, "QR-Code scannen".
 */
@Composable
fun JoinDialog(start: String, scan: ((String) -> Unit) -> Unit, join: (String, String?) -> Unit, close: () -> Unit) {
    var link by remember(start) { mutableStateOf(start) }
    var typing by remember(start) { mutableStateOf(uniffi.n0te_ffi.inviteFacts(start) == null) }
    var pin by remember(start) { mutableStateOf("") }
    val facts = remember(link) { uniffi.n0te_ffi.inviteFacts(link) }
    androidx.compose.ui.window.Dialog(onDismissRequest = close) {
        N0teType {
            Column(Modifier.width(380.dp).panel().padding(vertical = 8.dp)) {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 6.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Heading("Einladung", 20.sp, Modifier.weight(1f), oneLine = true)
                    Box(Modifier.size(40.dp).clip(RoundedCornerShape(20.dp)).clickable(onClickLabel = "Schließen", onClick = close), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 18.dp) }
                }
                if (facts != null && !typing) {
                    Row(Modifier.padding(horizontal = 14.dp, vertical = 4.dp).fillMaxWidth().group().padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        InviteThumb()
                        Column(Modifier.padding(start = 14.dp).weight(1f)) {
                            Text(facts.title.ifBlank { "Notizbuch" }, color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(GuestWords.from(facts.ownerName, facts.write), color = Ui.Chalk.copy(alpha = 0.8f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
                            Text(GuestWords.valid(facts.expires.toLong(), facts.approve), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(top = 1.dp))
                        }
                    }
                    if (facts.pin) Field(pin, "z. B. 4821", mono = true, digits = true, label = "PIN · wer dich eingeladen hat, sagt sie dir",
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)) { pin = it.filter(Char::isDigit).take(8) }
                    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 8.dp)) {
                        Spacer(Modifier.weight(1f))
                        Btn("Beitreten", BtnKind.PRIMARY, enabled = !facts.pin || pin.length >= 4) { close(); join(link, pin.takeIf { facts.pin && it.isNotBlank() }) }
                    }
                    MenuLine()
                    MenuRow(Glyph.QR, "QR-Code scannen") { scan { link = it; typing = false } }
                    MenuRow(Glyph.PASTE, "Anderen Link einfügen") { link = ""; pin = ""; typing = true }
                } else {
                    Box(Modifier.padding(horizontal = 14.dp, vertical = 4.dp)) {
                        Field(link, "Link einfügen", mono = link.isNotEmpty()) { link = it.trim(); if (uniffi.n0te_ffi.inviteFacts(it) != null) typing = false }
                    }
                    if (link.isNotBlank() && facts == null) MenuNoteLine("Das ist kein n0te-Einladungslink.")
                    MenuRow(Glyph.QR, "QR-Code scannen") { scan { link = it; typing = false } }
                }
            }
        }
    }
}

/** The join card's picture: a sheet of squared paper with a line written on it. */
@Composable
fun InviteThumb() {
    val ink = Color(0xFF1E5BD8)
    Canvas(Modifier.size(56.dp).clip(RoundedCornerShape(8.dp)).background(Ui.Paper).border(1.dp, Ui.Border, RoundedCornerShape(8.dp))) {
        val step = size.width / 8f
        val grid = Color(0xFFCBD2DD)
        for (i in 1 until 8) {
            drawLine(grid, Offset(i * step, 0f), Offset(i * step, size.height), 1f)
            drawLine(grid, Offset(0f, i * step), Offset(size.width, i * step), 1f)
        }
        val w = size.width
        val p = Path().apply {
            moveTo(w * 0.12f, w * 0.42f); cubicTo(w * 0.25f, w * 0.30f, w * 0.32f, w * 0.52f, w * 0.45f, w * 0.40f)
            cubicTo(w * 0.56f, w * 0.30f, w * 0.62f, w * 0.48f, w * 0.74f, w * 0.38f)
        }
        drawPath(p, ink, style = Stroke(width = w * 0.035f))
        drawCircle(ink.copy(alpha = 0.35f), w * 0.07f, Offset(w * 0.82f, w * 0.36f))
        drawCircle(ink, w * 0.07f, Offset(w * 0.82f, w * 0.36f), style = Stroke(width = w * 0.025f))
        drawLine(ink.copy(alpha = 0.6f), Offset(w * 0.14f, w * 0.66f), Offset(w * 0.62f, w * 0.66f), w * 0.03f)
    }
}
