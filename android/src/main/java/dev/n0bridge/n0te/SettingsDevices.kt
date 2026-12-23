package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Einstellungen › Geräte & Freunde (1.0, r6/Geraete6): every device at a glance — this one
 * first with its battery, then the paired ones with what is open there and whether they are up to
 * date, or since when they are off — and "Gerät dazu" (pairing as before: QR scannen, Code
 * einfügen, a code typed, "Neu versuchen" when the sync didn't start). Tapping a device: rename
 * it (also another one), knock, open there what is open here, go on here, remove it.
 */
object DevicePairing {
    var text by mutableStateOf("")
    var status by mutableStateOf<String?>(null)
}

/** A device's tile as core draws it from its last news: its kind and two lines. */
fun deviceTile(name: String, online: Boolean, lastSeen: ULong, news: String, waiting: Int): uniffi.n0te_ffi.FfiDeviceTile {
    val now = System.currentTimeMillis()
    return uniffi.n0te_ffi.togetherTile(name, online, lastSeen, news, waiting.coerceAtLeast(0).toUInt(), now.toULong(), java.util.TimeZone.getDefault().getOffset(now) / 60_000, false)
}

/** "Gerät dazu" (beside the area's name; in a narrow window over the tiles). */
@Composable
fun AddDevice(activity: SettingsActivity) = Btn("+ Gerät dazu", BtnKind.PRIMARY) { activity.pairing = !activity.pairing; activity.device = null }

@Composable
fun DevicesBlock(activity: SettingsActivity, tick: Int, changed: () -> Unit) {
    @Suppress("UNUSED_VARIABLE") val t = tick
    val engine = SyncHub.engine
    val devices = SyncHub.devices
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        // While the page shows: where the others are, what waits for them.
        LaunchedEffect(engine, devices.size) { while (true) { Together.refreshPage(); kotlinx.coroutines.delay(3000) } }
        if (activity.slim) AddDevice(activity)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val tiles = listOf<Triple<String?, String, Boolean>>(Triple(null, Settings.displayName, true)) + devices.map { Triple(it.id, it.name, it.online) }
            // (So wide that "12 Änderungen warten" fits; four stand two by two, none alone below three.)
            val per = if (maxWidth < 480.dp) 2 else if (maxWidth >= 660.dp) 4 else if (tiles.size == 4) 2 else 3
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                tiles.chunked(per).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        line.forEach { (id, name, online) ->
                            val d = devices.firstOrNull { it.id == id }
                            val here = id == null
                            val told = if (here) null else deviceTile(name, online, d?.lastSeen ?: 0uL, Together.nows[id] ?: "", Together.waiting[id] ?: 0)
                            DeviceTile(
                                name = name, kind = told?.kind ?: Together.kind, here = here, online = online,
                                line = told?.line1 ?: "Dieses Gerät", line2 = if (!here && FriendsLogic.rests(Friends.over, name)) "Abgleich ruht" else told?.line2 ?: batteryLine(),
                                picked = activity.device == (id ?: "self"), modifier = Modifier.weight(1f),
                            ) { activity.device = if (activity.device == (id ?: "self")) null else (id ?: "self"); activity.pairing = false; SettingsPick.clear() }
                        }
                        repeat(per - line.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
        // (Not before the engine has told its devices: "none paired" flashed at every start.)
        if (engine == null || devices.isEmpty() && SyncHub.devicesKnown) Text(
            when {
                engine == null -> SyncHub.startError?.let { "Der Sync startet nicht: $it" } ?: "Der Sync startet …"
                else -> "Noch kein anderes Gerät gekoppelt. „Gerät dazu“, dann den QR-Code des anderen Geräts scannen."
            },
            color = if (SyncHub.startError != null) Ui.Red else Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(horizontal = 4.dp),
        )
        if (engine == null && SyncHub.startError != null) Btn("Neu versuchen") { SyncHub.retryStart() }
        // Without a right column the device's choices show here, under the tiles.
        if (activity.device != null && SettingsPick.inline) Column(Modifier.fillMaxWidth().settingsBox().padding(20.dp)) { DeviceWhy(activity, activity.device!!) }
        if (activity.pairing) PairingCard(activity, changed)
        NetworkLine()
    }
}

/** "Analysis, Seite 4" ("Analysis · Seite 4") in its title and its page (", Seite 4"; "" when the line names none). */
fun placeParts(line: String): Pair<String, String> {
    val m = Regex("(, | · )Seite \\d+$").find(line) ?: return line to ""
    return line.substring(0, m.range.first) to m.value
}

@Composable
private fun DeviceTile(name: String, kind: String, here: Boolean, online: Boolean, line: String, line2: String, picked: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = Rows.shape(minOf(Ui.theme.style.card, 20f))
    Column(
        modifier.clip(shape).background(Ui.Surface).border(if (picked) 2.dp else 1.dp, if (picked) Ui.Chalk else Ui.Border, shape).clickable(onClick = onClick).padding(bottom = 16.dp),
    ) {
        DeviceDots(kind, here, online, Modifier.fillMaxWidth().padding(horizontal = 17.dp).padding(top = 13.dp, bottom = 7.dp).height(104.dp))
        Row(Modifier.padding(horizontal = 17.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(name, color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Box(Modifier.size(9.dp).clip(CircleShape).background(if (online) Color(0xFF3DDC84) else Ui.Muted.copy(alpha = 0.6f)))
        }
        // A long title is shortened, its page stays ("Mathematische Met…, Seite 12").
        val (title, page) = remember(line) { placeParts(line) }
        Row(Modifier.padding(horizontal = 17.dp)) {
            Text(title, color = Ui.Chalk.copy(alpha = 0.75f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            if (page.isNotEmpty()) Text(page, color = Ui.Chalk.copy(alpha = 0.75f), fontSize = 13.sp, maxLines = 1, softWrap = false)
        }
        Text(line2, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 17.dp, vertical = 1.dp))
    }
}

/** "Akku 82 %" of this device. */
private fun batteryLine(): String = Together.battery?.let { (p, c) -> uniffi.n0te_ffi.togetherBatteryLine(p.coerceIn(0, 100).toUByte(), c, false) } ?: ""

/** A device drawn in dots, like the n0te wordmark (core `device_art`): its outline lit, this device with an accent heart, an absent one faint. */
@Composable
private fun DeviceDots(kind: String, here: Boolean, online: Boolean, modifier: Modifier) {
    val on = Ui.Chalk.copy(alpha = if (online || here) 0.95f else 0.3f)
    val off = Ui.Chalk.copy(alpha = 0.07f)
    val accent = Ui.Red
    val art = remember(kind) { uniffi.n0te_ffi.togetherDeviceArt(kind) }
    Canvas(modifier) {
        val step = minOf(8.dp.toPx(), size.width / 21f)
        val x0 = (size.width - 20 * step) / 2f
        val y0 = (size.height - 12 * step) / 2f
        art.forEachIndexed { r, line ->
            line.forEachIndexed { c, cell ->
                val lit = cell == '#' || cell == 'o' && here
                drawCircle(if (!lit) off else if (cell == 'o') accent else on, step * if (lit) 0.33f else 0.3f, Offset(x0 + c * step, y0 + r * step))
            }
        }
    }
}

/** A device tapped: what it is doing, and what can be done with it. */
@Composable
fun DeviceWhy(activity: SettingsActivity, id: String) {
    val here = id == "self"
    val d = SyncHub.devices.firstOrNull { it.id == id }
    var asking by remember(id) { mutableStateOf(false) }
    var typed by remember(id) { mutableStateOf<String?>(null) }
    val name = if (here) Settings.displayName else d?.name ?: return
    if (here) return WhyBody(name, "Dieses Gerät" + batteryLine().let { if (it.isEmpty()) "" else " · $it" } + ". So heißt es auf deinen anderen Geräten.") {
        Btn(Ui.word("rename", "Umbenennen")) { activity.device = null; activity.goTo("display_name") }
    }
    val online = d?.online == true
    val told = deviceTile(name, online, d?.lastSeen ?: 0uL, Together.nows[id] ?: "", Together.waiting[id] ?: 0)
    val lets = remember(asking) { if (asking) FriendsLogic.letIn(Friends.over, id) else null }
    WhyBody(name, "${told.line1} · ${told.line2}") {
        when {
            typed != null -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Field(typed!!, "Name") { typed = it.filter { c -> !c.isISOControl() }.take(64) }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Speichern", BtnKind.PRIMARY, enabled = typed!!.isNotBlank()) { Together.rename(id, typed!!); typed = null }
                    Btn("Abbrechen", BtnKind.QUIET) { typed = null }
                }
                Text("Es heißt dann auf allen deinen Geräten so, auch dort selbst. Ist es gerade aus, bekommt es den Namen beim nächsten Verbinden.", color = Ui.Muted, fontSize = 12.sp, lineHeight = 17.sp)
            }
            // Others came in through it: the question about them, as on the friends page.
            asking && lets != null -> LostDevice(Friends.over!!, lets, { asking = false }) { activity.device = null }
            asking -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("„$name“ entfernen? Es gleicht dann nichts mehr mit diesem Tablet ab. Koppeln kannst du es jederzeit wieder.", color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.sp, lineHeight = 20.sp)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Abbrechen", BtnKind.QUIET) { asking = false }
                    Btn("Entfernen", BtnKind.DANGER) {
                        val e = SyncHub.engine ?: return@Btn
                        N0te.aside("n0te-unpair", { e.removeDevice(id) }) { r ->
                            r.onFailure { activity.toast("Entfernen ging nicht: ${it.message}") }
                            SyncHub.refreshDevices(); Friends.refresh()
                            activity.device = null
                        }
                    }
                }
            }
            else -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn(Ui.word("rename", "Umbenennen")) { typed = name }
                    Btn("Anklopfen", enabled = online) { Together.knock(id, name) }
                }
                Together.here?.let { p -> Btn("Dort öffnen: ${short(p.title)}", enabled = online, keepCase = true) { Together.openThere(id, name) } }
                told.notebook?.let { nb ->
                    Btn("Hier weitermachen: ${short(told.line1)}", keepCase = true) {
                        val now = told
                        Together.openPlace(uniffi.n0te_ffi.FfiPlace(nb, now.title, now.sheet, now.page, now.viewport, now.zoom, 0uL))
                    }
                }
                if (!online) Text("Anklopfen und Öffnen gehen, sobald es wieder da ist.", color = Ui.Muted, fontSize = 12.sp)
                Btn("Entfernen", BtnKind.DANGER, modifier = Modifier.padding(top = 8.dp)) { asking = true }
            }
        }
    }
}

private fun short(t: String) = if (t.length > 26) t.take(25).trimEnd() + "…" else t

/** "Gerät dazu": pairing as before — the other device shows a QR code, this one reads it (or its code). */
@Composable
private fun PairingCard(activity: SettingsActivity, changed: () -> Unit) {
    val engine = SyncHub.engine
    fun pair(code: String) {
        val e = engine ?: return
        if (!code.startsWith("n0te-pair:")) { DevicePairing.status = "Das ist kein Koppel-Code von n0te"; return }
        DevicePairing.status = "Kopple …"
        N0te.aside("n0te-pair", { e.acceptPair(code) }) { r ->
            DevicePairing.status = r.fold({ null }, { "Koppeln fehlgeschlagen: ${it.message?.substringAfter("msg=")}" })
            // (Done: the card goes, the new device stands above.)
            r.onSuccess { DevicePairing.text = ""; activity.pairing = false; activity.toast("Gekoppelt mit ${it.name}") }
            SyncHub.refreshDevices()
            changed()
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        CardTitle("Gerät dazu", Modifier.padding(start = 4.dp))
        Column(Modifier.fillMaxWidth().settingsBox().padding(Rows.SIDE), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Am anderen Gerät: n0te → Einstellungen → Geräte & Freunde → Gerät dazu. Es zeigt einen QR-Code: hier scannen, oder seinen Code einfügen.", color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.sp, lineHeight = 20.sp)
            if (engine == null) {
                Text(SyncHub.startError?.let { "Der Sync startet nicht: $it" } ?: "Der Sync startet …", color = if (SyncHub.startError != null) Ui.Red else Ui.Muted, fontSize = 13.sp)
                if (SyncHub.startError != null) Btn("Neu versuchen") { SyncHub.retryStart() }
                return@Column
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("QR scannen", BtnKind.PRIMARY) {
                    runCatching {
                        com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(activity).startScan()
                            .addOnSuccessListener { b -> b.rawValue?.trim()?.let { pair(it) } }
                            .addOnFailureListener { e -> DevicePairing.status = "QR-Scanner: ${e.message} — Code stattdessen unten einfügen" }
                    }.onFailure { DevicePairing.status = "QR-Scanner nicht verfügbar — Code unten einfügen" }
                }
                Btn("Code einfügen") {
                    val clip = (activity.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClip?.getItemAt(0)?.text?.toString().orEmpty().trim()
                    val code = if (clip.startsWith("n0te-pair:")) clip else DevicePairing.text.trim()
                    if (!code.startsWith("n0te-pair:")) DevicePairing.status = "Kein Koppel-Code in der Zwischenablage — unten einfügen" else pair(code)
                }
            }
            Field(DevicePairing.text, "oder Code hier einfügen (n0te-pair:…)", mono = true) { DevicePairing.text = it }
            if (DevicePairing.text.trim().startsWith("n0te-pair:")) Btn("Koppeln", BtnKind.PRIMARY) { pair(DevicePairing.text.trim()) }
            DevicePairing.status?.let { Text(it, color = Ui.Chalk, fontSize = 13.sp) }
        }
    }
}

/** What to check first when a device doesn't show up: the network, refreshed while it shows. */
@Composable
private fun NetworkLine() {
    val engine = SyncHub.engine ?: return
    var net by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(engine) {
        while (true) {
            val s = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { engine.status() }.getOrNull() }
            net = s?.let {
                (if (it.relay != null) "Relay verbunden" else "Kein Relay: nur im selben WLAN") +
                    " · ${it.directAddrs} direkte Adressen · " + (if (it.systemDns) "System-DNS" else "Ersatz-DNS") + " · Gerät ${it.nodeId.take(8)}"
            }
            kotlinx.coroutines.delay(3000)
        }
    }
    net?.let { Text(it, color = Ui.Muted, fontSize = 12.sp, fontFamily = Type.Mono, modifier = Modifier.padding(horizontal = 4.dp)) }
}
