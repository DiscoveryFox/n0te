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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** What a group shares while it studies together: one timer and the tasks for today. */
data class StudyRoom(val timer: Timer, val tasks: List<Task>) {
    /** [until]: when it ends (unix ms) while it runs; [left]: seconds left while it rests; [total]: seconds it started with. */
    data class Timer(val running: Boolean, val until: Long, val left: Int, val total: Int, val by: String = "")
    /** [person] "": nobody has taken it. */
    data class Task(val id: String, val text: String, val person: String, val name: String, val done: Boolean, val doneBy: String = "")

    companion object {
        val MINUTES = listOf(5, 15, 25, 45, 60)
        const val USUAL = 25
        const val MOST = 50

        fun seconds(t: Timer, now: Long): Int = if (t.running) ((t.until - now + 999) / 1000).coerceIn(0, 86_400).toInt() else t.left.coerceAtLeast(0)
        /** It ran down (and nobody set it anew). */
        fun over(t: Timer, now: Long) = t.total > 0 && seconds(t, now) == 0
        /** "25:00", "1:05:00". */
        fun face(s: Int): String = if (s >= 3600) "%d:%02d:%02d".format(java.util.Locale.ROOT, s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(java.util.Locale.ROOT, s / 60, s % 60)
        fun chip(t: Task): String = t.text + if (t.done) "" else " · " + t.name.ifEmpty { "frei" }
    }
}

/** What can be done with it; [seconds] 0 goes on, an empty [id] is a new task. */
sealed interface StudyDo {
    data class Start(val seconds: Int) : StudyDo
    data object Pause : StudyDo
    data object Reset : StudyDo
    data class Put(val id: String, val text: String, val person: String, val done: Boolean) : StudyDo
    data class Delete(val id: String) : StudyDo
}

/** The timer all of the group sees: its time (tap: how long), start and pause. */
@Composable
fun StudyTimer(r: StudyRoom, act: (StudyDo) -> Unit) {
    val t = r.timer
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(t) { while (true) { now = System.currentTimeMillis(); if (!t.running) break; kotlinx.coroutines.delay(250) } }
    var pick by remember { mutableStateOf(false) }
    val left = StudyRoom.seconds(t, now)
    val over = StudyRoom.over(t, now)
    Row(Modifier.fillMaxWidth().settingsBox().padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.TIMER, if (over || t.running) Ui.Red else Ui.Muted, 24.dp)
        Box {
            Column(Modifier.clip(Rows.shape(10f)).clickable(onClickLabel = "Minuten") { pick = true }.padding(horizontal = 13.dp, vertical = 5.dp)) {
                Text(StudyRoom.face(if (t.total == 0) StudyRoom.USUAL * 60 else left), color = Ui.Chalk, fontSize = 26.sp, fontWeight = FontWeight.Medium, fontFamily = Voice.metaFont, maxLines = 1)
                if (over) Text("Zeit ist um", color = Ui.Red, fontSize = 13.sp)
            }
            if (pick) UnderMenu({ pick = false }) {
                MenuSection("Minuten")
                StudyRoom.MINUTES.forEach { m -> MenuRow(null, "$m Minuten", trailing = if (t.total == m * 60) ({ GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) }) else null) { pick = false; act(StudyDo.Start(m * 60)) } }
                if (t.total > 0) { MenuLine(); MenuRow(Glyph.CLOSE, "Timer beenden") { pick = false; act(StudyDo.Reset) } }
            }
        }
        Spacer(Modifier.weight(1f))
        if (t.running && !over) Btn("Pause") { act(StudyDo.Pause) }
        else Btn(if (t.total > 0 && !over) "Weiter" else "Start", BtnKind.PRIMARY) { act(StudyDo.Start(if (t.total > 0 && !over) 0 else if (t.total > 0) t.total else StudyRoom.USUAL * 60)) }
    }
}

/** "Aufgaben für heute": chips; a tap offers what can be done with one. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StudyTasks(r: StudyRoom, me: String, act: (StudyDo) -> Unit) {
    var adding by remember { mutableStateOf(false) }
    var text by remember { mutableStateOf("") }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        CardTitle("Aufgaben für heute", Modifier.padding(start = 4.dp))
        val add = { if (text.isNotBlank()) { act(StudyDo.Put("", text.trim(), "", false)); text = ""; adding = false } }
        // Above the tasks: the keyboard leaves it in view.
        if (adding) Row(verticalAlignment = Alignment.CenterVertically) {
            val focus = remember { androidx.compose.ui.focus.FocusRequester() }
            LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
            LinesField(text, "Was ist zu tun?", Modifier.weight(1f).focusRequester(focus), onEnter = add) { text = it.take(200) }
            Spacer(Modifier.width(6.dp))
            RoundBtn(Glyph.CLOSE, "Abbrechen") { adding = false; text = "" }
            RoundBtn(Glyph.CHECK, "Hinzufügen", accent = true, enabled = text.isNotBlank(), onClick = add)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            r.tasks.forEach { t ->
                var menu by remember(t.id) { mutableStateOf(false) }
                Box {
                    Row(Modifier.heightIn(min = 42.dp).widthIn(max = 320.dp).clip(Rows.shape(21f)).background(if (t.done) Ui.Surface else Ui.Elevated).border(1.dp, if (t.person == me && !t.done) Ui.Red else Ui.Border, Rows.shape(21f))
                        .clickable { menu = true }.padding(horizontal = 15.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        if (t.done) Box(Modifier.padding(end = 8.dp)) { GlyphIcon(Glyph.CHECK, Online, 16.dp) }
                        Text(StudyRoom.chip(t), color = if (t.done) Ui.Muted else Ui.Chalk, fontSize = 14.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    if (menu) UnderMenu({ menu = false }) {
                        if (t.done && t.doneBy.isNotEmpty()) MenuSection("Erledigt: ${t.doneBy}")
                        if (!t.done && t.person != me) MenuRow(Glyph.HAND, "Ich mache das") { menu = false; act(StudyDo.Put(t.id, t.text, me, false)) }
                        if (t.done) MenuRow(Glyph.UNDO, "Wieder offen") { menu = false; act(StudyDo.Put(t.id, t.text, t.person, false)) }
                        else MenuRow(Glyph.CHECK, "Erledigt") { menu = false; act(StudyDo.Put(t.id, t.text, t.person.ifEmpty { me }, true)) }
                        MenuRow(Glyph.TRASH, Ui.word("delete", "Löschen"), danger = true) { menu = false; act(StudyDo.Delete(t.id)) }
                    }
                }
            }
            if (!adding && r.tasks.size < StudyRoom.MOST) Btn("+ Aufgabe") { adding = true }
        }
    }
}
