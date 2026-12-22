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
 * first, then the paired ones, online or when they were last there — and "Gerät dazu" (pairing
 * as before: QR scannen, Code einfügen, a code typed, "Neu versuchen" when the sync didn't
 * start). Tapping a device: rename this one, remove another one (the sync engine can't rename a
 * device from elsewhere: each one names itself).
 */
object DevicePairing {
    var text by mutableStateOf("")
    var status by mutableStateOf<String?>(null)
}

/** What kind of device a name sounds like (the engine knows only names): "tablet", "laptop", "pc", "ipad". */
fun deviceKind(name: String): String {
    val n = name.lowercase()
    return when {
        "ipad" in n -> "ipad"
        listOf("pc", "windows", "desktop", "computer", "rechner").any { it in n } -> "pc"
        listOf("tablet", "tab ", "galaxy tab").any { it in n } || n.endsWith(" tab") -> "tablet"
        else -> "laptop"
    }
}

/** "Gerade verbunden", "Zuletzt da: gestern", "Noch nie verbunden". */
fun deviceState(online: Boolean, lastSeen: ULong): String = when {
    online -> "Verbunden"
    lastSeen == 0uL -> "Noch nie verbunden"
    else -> "Zuletzt da: " + SettingsModel.whenText(lastSeen * 1000uL)
}

@Composable
fun DevicesBlock(activity: SettingsActivity, tick: Int, changed: () -> Unit) {
    @Suppress("UNUSED_VARIABLE") val t = tick
    val engine = SyncHub.engine
    val devices = SyncHub.devices
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CardTitle("Deine Geräte", Modifier.weight(1f).padding(start = 4.dp))
            Btn("+  Gerät dazu", BtnKind.PRIMARY) { activity.pairing = !activity.pairing; activity.device = null }
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val per = if (maxWidth < 480.dp) 2 else 4
            val tiles = listOf<Triple<String?, String, Boolean>>(Triple(null, Settings.displayName, true)) + devices.map { Triple(it.id, it.name, it.online) }
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                tiles.chunked(per).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        line.forEach { (id, name, online) ->
                            val d = devices.firstOrNull { it.id == id }
                            val here = id == null
                            DeviceTile(
                                name = name, kind = if (here) "tablet" else deviceKind(name), here = here, online = online,
                                line = if (here) "Dieses Gerät" else deviceState(online, d?.lastSeen ?: 0uL),
                                picked = activity.device == (id ?: "self"), modifier = Modifier.weight(1f),
                            ) { activity.device = if (activity.device == (id ?: "self")) null else (id ?: "self"); activity.pairing = false; SettingsPick.clear() }
                        }
                        repeat(per - line.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
        if (engine == null || devices.isEmpty()) Text(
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

@Composable
private fun DeviceTile(name: String, kind: String, here: Boolean, online: Boolean, line: String, picked: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = Rows.shape(minOf(Ui.theme.style.card, 20f))
    Column(
        modifier.clip(shape).background(Ui.Surface).border(if (picked) 2.dp else 1.dp, if (picked) Ui.Chalk else Ui.Border, shape).clickable(onClick = onClick).padding(bottom = 16.dp),
    ) {
        DeviceDots(kind, here, online, Modifier.fillMaxWidth().height(110.dp))
        Row(Modifier.padding(horizontal = 17.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(name, color = Ui.Chalk, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Box(Modifier.size(9.dp).clip(CircleShape).background(if (online) Color(0xFF3DDC84) else Ui.Muted.copy(alpha = 0.6f)))
        }
        Text(line, color = Ui.Chalk.copy(alpha = 0.75f), fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 17.dp))
    }
}

/** A device drawn in dots, like the n0te wordmark: its outline lit, this device with an accent heart, an absent one faint. */
@Composable
private fun DeviceDots(kind: String, here: Boolean, online: Boolean, modifier: Modifier) {
    val on = if (online || here) Ui.Chalk else Ui.Muted.copy(alpha = 0.55f)
    val off = Ui.Chalk.copy(alpha = 0.06f)
    val accent = Ui.Red
    Canvas(modifier) {
        val step = 6.dp.toPx()
        val cols = 26; val rows = 16
        val x0 = (size.width - (cols - 1) * step) / 2f
        val y0 = (size.height - (rows - 1) * step) / 2f
        fun outline(c: Int, r: Int, a: Int, b: Int, cc: Int, rr: Int) = (r == b || r == rr) && c in a..cc || (c == a || c == cc) && r in b..rr
        for (r in 0 until rows) for (c in 0 until cols) {
            val lit = when (kind) {
                "tablet" -> outline(c, r, 8, 1, 17, 14)
                "ipad" -> outline(c, r, 7, 1, 18, 14)
                "pc" -> outline(c, r, 5, 1, 20, 10) || (r in 11..12 && c in 12..13) || (r == 13 && c in 9..16)
                else -> outline(c, r, 6, 2, 19, 10) || (r == 12 && c in 3..22)
            }
            val heart = here && r in 7..9 && c in 12..14
            drawCircle(if (heart) accent else if (lit) on else off, step * 0.3f, Offset(x0 + c * step, y0 + r * step))
        }
    }
}

/** A device tapped: what it is, and what can be done with it. */
@Composable
fun DeviceWhy(activity: SettingsActivity, id: String) {
    val here = id == "self"
    val d = SyncHub.devices.firstOrNull { it.id == id }
    var asking by remember(id) { mutableStateOf(false) }
    val name = if (here) Settings.displayName else d?.name ?: return
    WhyBody(name, if (here) "Dieses Gerät. So heißt es auf deinen anderen Geräten." else "${deviceState(d?.online == true, d?.lastSeen ?: 0uL)}. Es gleicht deine Notizbücher direkt mit diesem ab, ohne Server.") {
        if (here) Btn(Ui.word("rename", "Umbenennen")) { activity.device = null; activity.goTo("display_name") }
        else if (!asking) Btn("Entfernen", BtnKind.DANGER) { asking = true }
        else Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("„$name“ entfernen? Es gleicht dann nichts mehr mit diesem Tablet ab. Koppeln kannst du es jederzeit wieder.", color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.sp, lineHeight = 20.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Abbrechen", BtnKind.QUIET) { asking = false }
                Btn("Entfernen", BtnKind.DANGER) {
                    val e = SyncHub.engine ?: return@Btn
                    N0te.aside("n0te-unpair", { e.removeDevice(id) }) { r ->
                        r.onFailure { activity.toast("Entfernen ging nicht: ${it.message}") }
                        SyncHub.refreshDevices()
                        activity.device = null
                    }
                }
            }
        }
    }
}

/** "Gerät dazu": pairing as before — the other device shows a QR code, this one reads it (or its code). */
@Composable
private fun PairingCard(activity: SettingsActivity, changed: () -> Unit) {
    val engine = SyncHub.engine
    fun pair(code: String) {
        val e = engine ?: return
        if (!code.startsWith("n0te-pair:")) { DevicePairing.status = "Das ist kein Koppel-Code von n0te"; return }
        DevicePairing.status = "Kopple …"
        N0te.aside("n0te-pair", { e.acceptPair(code) }) { r ->
            DevicePairing.status = r.fold({ "Gekoppelt mit ${it.name}" }, { "Koppeln fehlgeschlagen: ${it.message}" })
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
