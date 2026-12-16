package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** pkg2 V: the player's dark controls. */
private val Dark = Color(0xFF111114)

/** A round control on the dark player: a white icon. */
@Composable
private fun Ctl(g: Glyph, size: Int = 32, enabled: Boolean = true, onClick: () -> Unit) {
    Box(Modifier.size(size.dp).clip(CircleShape).clickable(enabled = enabled, onClick = onClick), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (enabled) Color.White else Color.White.copy(alpha = 0.4f), (size * 0.6f).dp)
    }
}

/** A small text control on the dark player ("−10", "1,5×"). */
@Composable
private fun CtlText(text: String, w: Int, onClick: () -> Unit) {
    Box(Modifier.width(w.dp).height(30.dp).clip(RoundedCornerShape(15.dp)).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Text(text, color = Color.White, fontSize = 12.sp, fontFamily = Type.Mono, maxLines = 1)
    }
}

/** The seek bar: the part played in the accent; a tap or a drag seeks (on letting go). */
@Composable
private fun SeekBar(pl: VideoPlayer, dur: Double, t: Double) {
    var drag by remember { mutableFloatStateOf(-1f) }
    val f = if (drag >= 0f) drag else (if (dur > 0) (t / dur).toFloat() else 0f).coerceIn(0f, 1f)
    androidx.compose.foundation.layout.BoxWithConstraints(
        Modifier.fillMaxWidth().height(22.dp).padding(horizontal = 10.dp)
            .pointerInput(dur) { detectTapGestures { pl.seek(dur * (it.x / size.width).coerceIn(0f, 1f)) } }
            .pointerInput(dur) {
                detectHorizontalDragGestures(onDragEnd = { if (drag >= 0f) pl.seek(dur * drag); drag = -1f }, onDragCancel = { drag = -1f }) { c, _ ->
                    c.consume(); drag = (c.position.x / size.width).coerceIn(0f, 1f)
                }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(Color.White.copy(alpha = 0.25f)))
        Box(Modifier.width(maxWidth * f).height(3.dp).clip(RoundedCornerShape(2.dp)).background(Ui.Red))
        Box(Modifier.offset(x = maxWidth * f - 6.dp).size(12.dp).clip(CircleShape).background(Color.White))
    }
}

/**
 * pkg2 V: the player over the notebook (root px, like the panes): its controls around the web
 * view's picture (which shows through: nothing is drawn there), floating or under its frame
 * on a video page; the panel on the right.
 */
/** The speaker; struck through in red while muted. */
@Composable
private fun SoundGlyph(muted: Boolean, size: Int) {
    Box(Modifier.size(size.dp), contentAlignment = Alignment.Center) {
        GlyphIcon(Glyph.SPEAKER, if (muted) Color.White.copy(alpha = 0.6f) else Color.White, size.dp)
        if (muted) androidx.compose.foundation.Canvas(Modifier.size(size.dp)) {
            drawLine(Ui.Red, androidx.compose.ui.geometry.Offset(1f, 1f), androidx.compose.ui.geometry.Offset(this.size.width - 1f, this.size.height - 1f), strokeWidth = 2.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round)
        }
    }
}

@Composable
fun VideoLayer(pl: VideoPlayer, readOnly: Boolean) {
    val v = pl.video ?: return
    @Suppress("UNUSED_VARIABLE") val heard = pl.heard // (the time shown follows each answer)
    val d = LocalDensity.current
    val st = pl.state
    val pic = pl.pictureRect()
    val floating = pl.dockRect == null
    val wDp = with(d) { pic.width().toDp() }
    val hDp = with(d) { pic.height().toDp() }
    Box(Modifier.offset { IntOffset(pic.left.toInt(), pic.top.toInt()) }) {
        // The picture: a tap plays or pauses, a drag moves the floating player.
        Box(
            Modifier.size(wDp, hDp)
                .pointerInput(Unit) { detectTapGestures(onTap = { pl.toggle() }) }
                .then(if (floating) Modifier.pointerInput(Unit) { detectDragGestures(onDragEnd = { pl.letGo() }) { c, a -> c.consume(); pl.moveBy(a.x, a.y) } } else Modifier)
        ) {
            val e = pl.ends
            if (!e[0].isNaN() && !e[1].isNaN()) {
                Text("Wiederholt ${uniffi.n0te_ffi.videoFmtTime(e[0])}–${uniffi.n0te_ffi.videoFmtTime(e[1])}", color = Color.White, fontSize = 11.sp,
                    modifier = Modifier.padding(8.dp).clip(RoundedCornerShape(8.dp)).background(Ui.Red.copy(alpha = 0.85f)).padding(horizontal = 8.dp, vertical = 2.dp))
            }
            // 0.52.0: muted (the page did it, or the person): a clear mark top left, a tap brings the sound.
            if (st?.ok == true && st.muted) Row(Modifier.align(Alignment.TopStart).padding(6.dp).clip(RoundedCornerShape(14.dp)).background(Color.Black.copy(alpha = 0.6f))
                .clickable(onClickLabel = "Ton an") { pl.toggleSound() }.padding(horizontal = 10.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                SoundGlyph(true, 14)
                Text("Ton an", color = Color.White, fontSize = 11.sp, modifier = Modifier.padding(start = 6.dp))
            }
            // ✕ (top right) and, floating, the size grip (bottom right): always in sight.
            Box(Modifier.align(Alignment.TopEnd).padding(6.dp).size(28.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.55f)).clickable(onClickLabel = "Schließen") { pl.close() }, contentAlignment = Alignment.Center) {
                GlyphIcon(Glyph.CLOSE, Color.White, 14.dp)
            }
            if (floating) Box(Modifier.align(Alignment.BottomEnd).padding(4.dp).size(28.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.45f))
                .pointerInput(Unit) { detectDragGestures(onDragEnd = { pl.letGo() }) { c, a -> c.consume(); pl.resizeBy(a.x) } }, contentAlignment = Alignment.Center) {
                Text("⤡", color = Color.White.copy(alpha = 0.85f), fontSize = 15.sp)
            }
            if (st?.ok != true) {
                val old = android.os.SystemClock.uptimeMillis() - pl.openedAtMs > 8000
                Text(if (old) "Kein Video zu sehen – „Zur Videoseite“ zeigt die Seite (vielleicht will sie eine Anmeldung oder Zustimmung)" else "Lädt …",
                    color = Color.White.copy(alpha = 0.8f), fontSize = 12.sp, lineHeight = 16.sp, modifier = Modifier.align(Alignment.Center).padding(14.dp))
            }
        }
        // The controls under it.
        val t = pl.now()
        val dur = if ((st?.duration ?: 0.0) > 0) st!!.duration else maxOf(v.duration, t, 1.0)
        Column(
            Modifier.offset(y = hDp).width(wDp).height(VideoPlayer.BAR_H_DP.dp)
                .shadow(8.dp, RoundedCornerShape(bottomStart = 12.dp, bottomEnd = 12.dp))
                .clip(RoundedCornerShape(bottomStart = 12.dp, bottomEnd = 12.dp)).background(Dark)
                .pointerInput(Unit) { detectTapGestures { } }
        ) {
            SeekBar(pl, dur, t)
            // 0.51.1: the few things used all the time; the rest under ⋯ (✕ and the size grip are in
            // the picture's corners, so they never fall off a narrow player).
            Row(Modifier.fillMaxWidth().height(42.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Ctl(if (st?.playing == true) Glyph.PAUSE else Glyph.PLAY) { pl.toggle() }
                CtlText("−10", 36) { pl.skip(-10.0) }
                CtlText("+10", 36) { pl.skip(10.0) }
                Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = if (st?.muted == true) "Ton an" else "Ton aus") { pl.toggleSound() }, contentAlignment = Alignment.Center) { SoundGlyph(st?.muted == true, 18) }
                if (wDp >= 300.dp) Text("${uniffi.n0te_ffi.videoFmtTime(t)} / ${uniffi.n0te_ffi.videoFmtTime(dur)}", color = Color.White.copy(alpha = 0.8f), fontSize = 11.sp, fontFamily = Type.Mono, maxLines = 1)
                Spacer(Modifier.weight(1f))
                Ctl(Glyph.CLOCK, 30, enabled = !readOnly) { pl.chip() }
                Ctl(Glyph.CAMERA, 30, enabled = !readOnly) { pl.still() }
                Box {
                    var more by remember { mutableStateOf(false) }
                    CtlText("⋯", 32) { more = !more }
                    if (more) androidx.compose.ui.window.Popup(alignment = Alignment.BottomEnd, offset = IntOffset(0, -with(d) { 46.dp.roundToPx() }),
                        onDismissRequest = { more = false }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                        MenuPanel(width = 232.dp) {
                            MenuRow(Glyph.CLOCK, "Tempo", trailing = { MenuNote(uniffi.n0te_ffi.videoSpeedLabel(st?.rate ?: 1.0)) }) { pl.speed(true) }
                            MenuRow(Glyph.STAR, "Wichtig-Marke", enabled = !readOnly) { more = false; pl.mark() }
                            MenuRow(Glyph.LIST, "Transkript & Kapitel") {
                                more = false
                                pl.panel = "transcript"
                                if (pl.cues == null && pl.cuesNote == null) pl.loadCues()
                            }
                            if (v.url.isNotEmpty()) MenuRow(Glyph.GLOBE, "Zur Videoseite") { more = false; pl.toPage() }
                            if (!floating) MenuRow(Glyph.MAXIMIZE, "Lösen") { more = false; pl.undock() }
                            MenuLine()
                            MenuRow(Glyph.CLOSE, "Schließen") { more = false; pl.close() }
                        }
                    }
                }
            }
        }
    }
    pl.panel?.let { VideoPanel(pl, it, readOnly) }
}

/** The panel's place: on the right below the tool bar. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun VideoPanel(pl: VideoPlayer, tab: String, readOnly: Boolean) {
    val v = pl.video ?: return
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.padding(top = pl.topDp().dp, end = 16.dp, bottom = 16.dp).fillMaxWidth()) {
        // 0.51.1: not the whole height any more — at most 60 % (and 460 dp), the notes stay in sight.
        val w = minOf(340.dp, maxWidth * 0.42f)
        Column(
            Modifier.align(Alignment.TopEnd).width(w).heightIn(max = minOf(maxHeight * 0.6f, 460.dp)).panel().padding(12.dp).pointerInput(Unit) { detectTapGestures { } },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(v.name, color = Ui.Chalk, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(uniffi.n0te_ffi.videoFmtTime(pl.now()), color = Ui.Muted, fontSize = 11.sp)
                }
                Box(Modifier.size(36.dp).clip(CircleShape).clickable { pl.panel = null }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Chalk, 20.dp) }
            }
            androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf("transcript" to "Transkript", "chapters" to "Kapitel", "marks" to "Wichtig", "tools" to "Werkzeuge").forEach { (k, l) ->
                    SmallChoice(l, tab == k) { pl.panel = k; if (k == "transcript" && pl.cues == null && pl.cuesNote == null) pl.loadCues() }
                }
            }
            // (As tall as what it shows: a short note keeps the panel small.)
            Box(Modifier.weight(1f, fill = false)) {
                when (tab) {
                    "transcript" -> Transcript(pl, readOnly)
                    "chapters" -> Chapters(pl, readOnly)
                    "marks" -> Marks(pl, readOnly)
                    else -> Tools(pl, readOnly)
                }
            }
        }
    }
}

@Composable
private fun TimeLabel(t: Double) {
    Text(uniffi.n0te_ffi.videoFmtTime(t), color = Ui.Red, fontSize = 12.sp, fontFamily = Type.Mono, modifier = Modifier.width(52.dp))
}

@Composable
private fun Line(on: Boolean, onClick: () -> Unit, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(if (on) Ui.Red.copy(alpha = 0.16f) else Color.Transparent).clickable(onClick = onClick).padding(horizontal = 8.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) { content() }
}

@Composable
private fun Transcript(pl: VideoPlayer, readOnly: Boolean) {
    val cues = pl.cues
    if (cues == null) {
        val busy = pl.cuesNote == "…"
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(if (busy) "Untertitel werden gesucht …" else pl.cuesNote ?: "", color = Ui.Muted, fontSize = 13.sp)
            if (!busy) Btn("Erneut suchen") { pl.loadCues() }
        }
        return
    }
    @Suppress("UNUSED_VARIABLE") val heard = pl.heard
    val now = uniffi.n0te_ffi.videoCueAt(cues, pl.now())?.toInt()
    val shown: List<Int> = if (pl.query.isBlank()) {
        val from = maxOf(0, (now ?: 0) - 3)
        (from until minOf(cues.size, from + 80)).toList()
    } else uniffi.n0te_ffi.videoCuesFind(cues, pl.query).take(200).map { it.toInt() }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Field(pl.query, "Im Transkript suchen") { pl.query = it }
        LazyColumn(Modifier.weight(1f)) {
            items(shown, key = { it }) { i ->
                val c = cues[i]
                val picked = i in pl.picked
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(28.dp).clip(CircleShape).clickable { pl.picked = if (picked) pl.picked - i else pl.picked + i }, contentAlignment = Alignment.Center) {
                        Text(if (picked) "●" else "○", color = if (picked) Ui.Red else Ui.Muted, fontSize = 14.sp)
                    }
                    Line(i == now, { pl.seek(c.start) }) {
                        TimeLabel(c.start)
                        Text(c.text.replace('\n', ' '), color = Ui.Chalk, fontSize = 13.sp, lineHeight = 17.sp, modifier = Modifier.weight(1f))
                    }
                }
            }
        }
        if (pl.picked.isNotEmpty() && !readOnly) Btn("Als Zitat einfügen (${pl.picked.size})", BtnKind.PRIMARY) { pl.quote() }
    }
}

@Composable
private fun Chapters(pl: VideoPlayer, readOnly: Boolean) {
    val ch = pl.video?.chapters.orEmpty()
    if (ch.isEmpty()) {
        Text("Dieses Video hat keine Kapitel (sie kommen aus der Beschreibung des Videos oder seiner Seite)", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp)
        return
    }
    @Suppress("UNUSED_VARIABLE") val heard = pl.heard
    val now = uniffi.n0te_ffi.videoChapterAt(ch, pl.now())?.toInt()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LazyColumn(Modifier.weight(1f)) {
            items(ch.indices.toList()) { i ->
                Line(i == now, { pl.seek(ch[i].t) }) {
                    TimeLabel(ch[i].t)
                    Text(ch[i].title, color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                }
            }
        }
        if (!readOnly) Btn("Als Gliederung einfügen") { pl.outline() }
    }
}

@Composable
private fun Marks(pl: VideoPlayer, readOnly: Boolean) {
    val marks = pl.video?.marks.orEmpty()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (!readOnly) Btn("★ Wichtig bei ${uniffi.n0te_ffi.videoFmtTime(pl.now())}", BtnKind.PRIMARY) { pl.mark() }
        if (marks.isEmpty()) Text("Noch nichts markiert: ★ im Player merkt sich die Stelle", color = Ui.Muted, fontSize = 13.sp)
        LazyColumn(Modifier.weight(1f)) {
            items(marks, key = { it.id }) { m ->
                val editing = pl.note?.takeIf { it.first == m.id }
                if (editing != null) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Box(Modifier.weight(1f)) { Field(editing.second, "Notiz") { pl.note = m.id to it.take(2000) } }
                        Btn("OK", BtnKind.PRIMARY) { pl.saveNote() }
                    }
                } else Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) {
                        Line(false, { pl.seek(m.t) }) {
                            TimeLabel(m.t)
                            Text(m.note.ifEmpty { "Wichtig" }, color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                        }
                    }
                    if (!readOnly) {
                        Box(Modifier.size(34.dp).clip(CircleShape).clickable { pl.note = m.id to m.note }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.PEN, Ui.Chalk, 18.dp) }
                        Box(Modifier.size(34.dp).clip(CircleShape).clickable { pl.deleteMark(m.id) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.TRASH, Ui.Chalk, 18.dp) }
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolSwitch(title: String, sub: String?, on: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, color = Ui.Chalk, fontSize = 14.sp)
            if (sub != null) Text(sub, color = Ui.Muted, fontSize = 11.sp, lineHeight = 14.sp)
        }
        Switch(on)
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Tools(pl: VideoPlayer, readOnly: Boolean) {
    val v = pl.video ?: return
    val e = pl.ends
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Caption("Stelle wiederholen")
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            SmallChoice(if (e[0].isNaN()) "A setzen" else "A ${uniffi.n0te_ffi.videoFmtTime(e[0])}", !e[0].isNaN(), keepCase = true) { pl.loopA() }
            SmallChoice(if (e[1].isNaN()) "B setzen" else "B ${uniffi.n0te_ffi.videoFmtTime(e[1])}", !e[1].isNaN(), keepCase = true) { pl.loopB() }
            SmallChoice("Aus", false) { pl.loopClear() }
        }
        Caption("Tempo")
        androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (r in uniffi.n0te_ffi.videoSpeeds()) SmallChoice(uniffi.n0te_ffi.videoSpeedLabel(r), kotlin.math.abs((pl.state?.rate ?: 1.0) - r) < 0.01, keepCase = true) { pl.speedTo(r) }
        }
        ToolSwitch("Mit Video abspielen", "Was beim Schauen geschrieben wurde, erscheint im Takt des Videos", pl.replay) { pl.replayOn(!pl.replay) }
        if (!readOnly) {
            ToolSwitch("Folien sammeln", "Jede neue Folie (oder Tafel) wird eine Seite mit Zeitmarke · ${pl.slideCount} bisher", pl.collecting) { pl.collectOn(!pl.collecting) }
            if (pl.local) {
                val s = pl.scan
                if (s != null) Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Folien werden geholt … $s %", color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                    Btn("Abbrechen") { pl.stopScan() }
                } else Btn("Alle Folien holen") { pl.slidesAll() }
            }
        }
        if (SyncHub.engine != null) {
            ToolSwitch("Gemeinsam schauen", "Abspielen, Anhalten und Springen gelten für alle in diesem Notizbuch (jedes Gerät spielt seine eigene Kopie)", pl.together) { pl.togetherOn(!pl.together) }
            if (pl.together && !readOnly) ToolSwitch("Gäste dürfen steuern", null, pl.guestsSteer) { pl.guestsSteerOn(!pl.guestsSteer) }
        }
        if (v.file != null && !readOnly) ToolSwitch("Videodatei abgleichen und sichern", "Mit „Nur ausgewählte Videos“: diese Datei kommt auf deine anderen Geräte und in Sicherungen", v.keep) { pl.setKeep(!v.keep) }
        if (!readOnly) Btn("Videodatei einfügen …") { pl.onPickFile?.invoke() }
        // pkg2 D: the video downloaded (yt-dlp) and attached to it when done.
        if (v.file == null && v.url.isNotEmpty() && !readOnly) {
            // 0.52.0: a small menu at the button (the quality, "Laden"); it runs in the background, the file comes to this video.
            var dl by remember { mutableStateOf<DlSheet?>(null) }
            Box {
                Btn("Video herunterladen …") { dl = DlSheet(emptyList(), v.url.substringBefore('#'), v.title.ifEmpty { "Video" }, pl.nbId to v.id) }
                dl?.let { sheet ->
                    androidx.compose.ui.window.Popup(alignment = Alignment.TopStart, offset = IntOffset(0, with(LocalDensity.current) { 44.dp.roundToPx() }),
                        onDismissRequest = { dl = null }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
                        MenuPanel { DownloadSheet(sheet, onBack = null) { dl = null } }
                    }
                }
            }
        }
    }
}

/** "+ → Video": an address or a file, the page's format. */
@Composable
fun VideoAskDialog(onDone: (url: String, format: String) -> Unit, onFile: (format: String) -> Unit, onCancel: () -> Unit) {
    var typed by remember { mutableStateOf("") }
    val formats = remember { uniffi.n0te_ffi.videoPageFormats() }
    var format by remember { mutableStateOf(formats.first()) }
    // (An address, not words to search for.)
    val looks = typed.trim().let { it.startsWith("http") || (it.contains('.') && !it.contains(' ')) }
    val url = uniffi.n0te_ffi.webAddress(typed)?.takeIf { looks && WebLinks.isWeb(it) }
    androidx.compose.ui.window.Dialog(onDismissRequest = onCancel) {
        N0teType {
            Column(Modifier.width(560.dp).panel().padding(22.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Caption("Video-Seite")
                Text("Das Video oben auf der Seite, darunter Platz für Notizen. Es läuft im Mini-Player weiter, wenn du blätterst.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp)
                Field(typed, "Adresse des Videos (YouTube, Mediathek, Moodle …)") { typed = it }
                Caption("Format")
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val names = uniffi.n0te_ffi.webFormats().associate { it.id to it.name }
                    for (f in formats) SmallChoice(names[f] ?: f, format == f) { format = f }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Videodatei wählen …") { onFile(format) }
                    Spacer(Modifier.weight(1f))
                    Btn("Abbrechen", BtnKind.QUIET, onClick = onCancel)
                    Btn("Einfügen", BtnKind.PRIMARY, enabled = url != null) { url?.let { onDone(it, format) } }
                }
            }
        }
    }
}
