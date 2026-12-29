package dev.n0bridge.n0te

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog

/**
 * The person's name: what the people you share with see (your guests, the owner of a notebook
 * you joined, your invite links). Your own devices keep their device names ("Tablet"). Asked
 * once (the first start with this version, or a new user) and in Settings › Laptop & Geräte;
 * it reaches the sync engine at once, no restart.
 */
object PersonName {
    /** Device names that aren't a person's: asked for a real one instead. */
    private val DEFAULTS = setOf("", "tablet", "laptop", "ipad", "telefon", "handy", "phone", "n0te")

    fun isDefault(name: String) = name.trim().lowercase() in DEFAULTS

    /** Whether to ask (once): no name yet. */
    val shouldAsk get() = !Settings.nameAsked && Settings.personName.isBlank()

    /** What the field starts with: the old name if it was a person's, else the name a paired device already has. */
    fun suggestion(): String =
        Settings.displayName.takeIf { !isDefault(it) } ?: runCatching { SyncHub.engine?.personHint() }.getOrNull().orEmpty()

    /** Keeps the name and tells the engine (connected devices and guests see it at once). */
    fun set(name: String) {
        Settings.set("person_name", name.trim())
        Settings.set("name_asked", true)
        Diag.log("ui", "Eigener Name geändert")
        apply()
    }

    /** The device's and the person's name to the engine. */
    fun apply() {
        val e = SyncHub.engine ?: return
        val (device, person) = Settings.displayName to Settings.personName
        N0te.io.execute { runCatching { e.setNames(device, person) } }
    }

    /** What is true about where the name goes (no server; into the person's own cloud with the settings, see AppConfig). */
    const val PRIVACY = "Dein Name geht nur an deine eigenen Geräte und an Leute, mit denen du teilst (auch in Einladungslinks), und mit deinen Einstellungen und Freunden in deine eigene Cloud, wenn du eine verbindest. n0te hat keinen Server."
}

/** "Wie heißt du?": asked once; "Später" doesn't ask again (Settings › Laptop & Geräte has the field). */
@Composable
fun NameQuestion(onDone: () -> Unit) {
    var name by remember { mutableStateOf(PersonName.suggestion()) }
    val later = { Settings.set("name_asked", true); onDone() }
    Dialog(onDismissRequest = later) {
        N0teType {
            Column(Modifier.width(520.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Caption("Dein Name")
                Heading("Wie heißt du?", 24.sp)
                Text("Wer mit dir teilt oder von dir eingeladen wird, sieht diesen Namen – so ist klar, wer wer ist. Deine Geräte behalten ihre Gerätenamen.", color = Ui.Muted, fontSize = 14.sp)
                Field(name, "z. B. Alex") { name = it }
                Text(PersonName.PRIVACY, color = Ui.Muted, fontSize = 12.sp)
                Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Btn("Später", BtnKind.QUIET) { later() }
                    Spacer(Modifier.weight(1f))
                    Btn("Speichern", BtnKind.PRIMARY, enabled = name.isNotBlank()) { PersonName.set(name); onDone() }
                }
            }
        }
    }
}
