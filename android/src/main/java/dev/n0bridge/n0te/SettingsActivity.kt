package dev.n0bridge.n0te

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiBackground

/** SETTINGS: switch n0te's features on or off and tune input, view and paper. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
class SettingsActivity : ComponentActivity() {

    private var tick by mutableIntStateOf(0)
    private val sectionState = mutableStateOf(lastSection)
    private var section: String
        get() = sectionState.value
        set(v) { sectionState.value = v; lastSection = v }
    private val themeId = Ui.theme.id
    private var pencilVersion by mutableIntStateOf(0)

    companion object {
        /** The open section survives a design switch (the activity is re-created). */
        private var lastSection = "design"
        /** Open at this section ("news": the changelog). */
        const val EXTRA_SECTION = "section"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Themes.applyWindow(this)
        // Only when opened (not again when rebuilt for a new design); a section that exists.
        if (savedInstanceState == null) intent.getStringExtra(EXTRA_SECTION)?.takeIf { s -> sections.any { it.first == s } }?.let { section = it }
        Handwriting.onChange(handwritingListener)
        if (Settings.handwritingSearch) Handwriting.check(fetch = false)
        setContent { Screen() }
    }

    private val handwritingListener: () -> Unit = { tick++ }

    override fun onDestroy() {
        // Else every settings screen opened stayed in Handwriting's listeners for good.
        Handwriting.offChange(handwritingListener)
        super.onDestroy()
    }

    private val sections = listOf(
        "design" to "Design", "laptop" to "Laptop", "cloud" to "Cloud & Backup", "input" to "Stift & Eingabe", "pages" to "Seiten & Ansicht",
        "paper" to "Papier", "text" to "Text & Formeln", "toolbar" to "Werkzeugleiste", "browser" to "Browser", "updates" to "Updates", "diag" to "Diagnose", "news" to "Neuigkeiten", "about" to "Über n0te",
    )

    @Composable
    private fun Screen() = N0teType {
        @Suppress("UNUSED_VARIABLE") val t = tick
        Column(Modifier.fillMaxSize().background(Ui.Black).statusBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(44.dp).clip(CircleShape).clickable { finish() }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.BACK, Ui.Chalk) }
                Heading("Einstellungen", 26.sp, Modifier.padding(start = 10.dp))
            }
            Row(Modifier.fillMaxSize()) {
                // Sections, like a sidebar.
                Column(Modifier.width(250.dp).fillMaxHeight().padding(start = 16.dp, end = 8.dp, top = 6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    sections.forEach { (id, label) -> NavItem(label, section == id) { section = id } }
                }
                Column(
                    Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 32.dp, top = 6.dp, bottom = 32.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp)
                ) {
                    when (section) {
                        // The designs are tiles themselves: no box around them.
                        "design" -> Card("Design", "Farben, Formen und Schrift. Exportierte PDFs bleiben weiß.", boxed = false) {
                            DesignPicker { t -> Settings.set("theme", t.id); Ui.theme = t; recreate() }
                        }
                        "laptop" -> Card("Laptop", "Sync direkt zwischen Tablet und Laptop, ohne Server und ohne n0bridge.") { SyncCard() }
                        "cloud" -> {
                            androidx.compose.runtime.LaunchedEffect(Unit) { CloudUi.error = null; CloudUi.refresh() }
                            CloudSection(this@SettingsActivity)
                        }
                        "input" -> {
                            Card("Eingabe") {
                                Toggle("pen_only", "Nur Stift (beim Öffnen)", "Finger verschieben und zoomen, zeichnen nie", Settings.penOnlyDefault)
                                // The pen's buttons and its eraser end: what each does while held (there was
                                // one choice for every button, and the eraser end always erased).
                                Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Text("Stifttasten", color = Ui.Chalk, fontSize = 15.sp)
                                    Text("Was die Tasten am Stift und sein Radierer-Ende machen, solange sie gedrückt sind. Welche Taste welche ist, zeigt der Stift-Test unter Diagnose.", color = Ui.Muted, fontSize = 12.sp)
                                    PenButtons.INPUTS.forEach { (input, key) ->
                                        val now = PenButtons.action(input)
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            Column(Modifier.width(130.dp)) {
                                                Text(PenButtons.name(input), color = Ui.Chalk, fontSize = 13.sp)
                                                // Button 2 follows button 1 until it is chosen itself.
                                                if (input == PenButtons.Input.BUTTON2 && !Settings.has(key)) Text("wie Taste 1", color = Ui.Muted, fontSize = 11.sp)
                                            }
                                            androidx.compose.foundation.layout.FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                                PenButtons.CHOICES.forEach { (v, l) -> Choice(l, now == v) { Settings.set(key, v); tick++ } }
                                            }
                                        }
                                    }
                                }
                                Toggle("double_tap", "Doppeltippen passt die Seite ein", "Zweimal: Seitenbreite", Settings.doubleTapFit)
                                Toggle("shapes", "Formen erkennen", "Am Strichende still halten: Linie, Kreis, Rechteck …", Settings.shapes)
                                Toggle("arrows", "Pfeile erkennen", "Spitze an ein Linienende zeichnen und still halten: wird eine saubere Pfeilspitze", Settings.arrows)
                                Toggle("handwriting_search", "Handschrift durchsuchbar", handwritingNote(), Settings.handwritingSearch)
                                Toggle("scribble_erase", "Wegkritzeln löscht", "Schnelles Zickzack über Striche löscht sie (nicht mit dem Textmarker)", Settings.scribbleErase)
                                Toggle("write_flow", "Mitwandern beim Schreiben", "Hineingezoomt: den Stift im markierten Streifen rechts absetzen schiebt die Seite weiter; am Seitenrand eine Zeile tiefer (auf Linien und Kästchen)", Settings.writeFlow)
                                SliderRow("palm_mm", "Handballen ab", Settings.palmMm, 15f, 50f, { "%.0f mm".format(it) }, "Größere Berührungen werden ignoriert")
                            }
                            Card("Bleistift") {
                                PenSample(PenType.PENCIL, 0xFF111111.toInt(), Tools.widths[1], Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(84.dp),
                                    alpha = PenType.PENCIL.inkAlpha(), version = pencilVersion)
                                SliderRow("pencil_grain", "Körnung", Settings.pencilGrain, 0f, 1f, PERCENT, "Links glatt, rechts rau: viel Papier sichtbar") { Pencil.refresh(); pencilVersion++ }
                                SliderRow("pencil_softness", "Weiche Kante", Settings.pencilSoftness, 0f, 1f, PERCENT, "Links gleichmäßig, rechts weicher Rand mit dunklem Kern bei Druck") { Pencil.refresh(); pencilVersion++ }
                                SliderRow("pencil_opacity", "Deckkraft", Settings.pencilOpacity, 0.3f, 1f, PERCENT, "Gilt für neue Striche") { pencilVersion++ }
                            }
                            // The laser's look (also in its menu: hold the laser in the bar).
                            Card("Laserpointer", "Deine anderen Geräte und Gäste sehen ihn so (ältere Versionen: rot).") {
                                LaserLookPicker(Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
                            }
                        }
                        "pages" -> {
                            Card("Zoom beim Öffnen", "Wie groß eine Seite erscheint, wenn du ein Notizbuch öffnest") {
                                androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    val d = Settings.pageScale
                                    listOf("width" to "Seitenbreite", "page" to "Ganze Seite", "75" to "75 %", "100" to "100 %", "150" to "150 %").forEach { (v, label) ->
                                        Choice(label, d == v) { Settings.set("page_scale", v); tick++ }
                                    }
                                }
                            }
                            Card("Sprung aus der Gliederung", "Weit herausgezoomt zoomt ein Tippen auf eine Seite in der Gliederung hinein, bis die Seite mindestens so groß ist (100 %: die ganze Seite füllt den Bildschirm). Das Beispiel zeigt es.") {
                                JumpZoomSetting()
                            }
                            // 1.0 (pkg M): the hold menu; package E moves it to Finger & Gesten.
                            Card("Finger halten", "Ausprobieren geht direkt auf der Vorschau", boxed = false) { HoldSettings() }
                            Card("Bilder einer Seite") {
                                Toggle("snip_paper", "Ausschnitt mit Hintergrund", "Kästchen, Linien oder Punkte der Seite im Ausschnitt (aus: weiß, passt auf jede Seite)", Settings.snipPaper)
                                Toggle("picture_paper", "„Als Bild“ mit Hintergrund", "Kästchen, Linien oder Punkte der Seite im Bild einer Auswahl", Settings.picturePaper)
                            }
                            Card("Seiten") {
                                Toggle("side_pages", "Seitenblätter links und rechts", "Neben jede Seite weitere Blätter legen", Settings.sidePages)
                                Toggle("handles", "Plus-Knöpfe an der Seite", "Neue Seite links, rechts und unten", Settings.handles)
                                if (Settings.handles) Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Text("Plus-Knopf bestätigen", color = Ui.Chalk, fontSize = 15.sp)
                                    Text("Halten, bis sich der Ring um das Plus schließt: verhindert versehentliche Seiten. Sofort: Antippen genügt.", color = Ui.Muted, fontSize = 12.sp)
                                    androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                        listOf(0f to "Sofort", 300f to "0,3 s", 500f to "0,5 s", 800f to "0,8 s", 1200f to "1,2 s").forEach { (v, l) ->
                                            Choice(l, kotlin.math.abs(Settings.handleHoldMs - v) < 1f, keepCase = true) { Settings.set("handle_hold_ms", v); tick++ }
                                        }
                                    }
                                }
                                Toggle("boards", "Boards (unendliche Fläche)", "Im Plus-Menü anbieten", Settings.boards)
                                Toggle("groups", "Gruppen", "Seiten zu einklappbaren Gruppen zusammenfassen", Settings.groups)
                                Toggle("pdf_chapters", "Inhaltsverzeichnis von PDFs übernehmen", "Beim Import werden Kapitel zu Gruppen, einseitige Kapitel zu Seitentiteln", Settings.pdfChapters)
                                Toggle("many_panes", "Mehr als zwei Bereiche", "Im Splitscreen bis zu vier: ⧉ → „Bereich teilen“ teilt den aktiven nebeneinander oder untereinander", Settings.manyPanes)
                            }
                            Card("Ansicht") {
                                Toggle("main_column", "Hauptspalte hervorheben", "Ein sanftes Band hinter den Hauptseiten, wenn es Seitenblätter gibt", Settings.mainColumn)
                                Toggle("lock_momentum", "Schwung bei Seitensperre", "Gesperrt und hineingezoomt: Wischen gleitet innerhalb der Seite weiter", Settings.lockMomentum)
                                Toggle("show_zoom", "Zoomstufe anzeigen", "Unten rechts, antippen zum Sperren", Settings.showZoom)
                                Toggle("page_numbers", "Seitenzahlen", "Neben jeder Seite", Settings.pageNumbers)
                                Toggle("minimap", "Minikarte im Board", "Beim Verschieben und Zoomen", Settings.minimap)
                                Toggle("hover_cursor", "Stift-Vorschau", "Kreis unter dem schwebenden Stift", Settings.hoverCursor)
                            }
                            Card("Abstände") {
                                SliderRow("page_gap_v", "Zwischen Seiten (unten)", Settings.pageGapV, 8f, 120f, MM, null)
                                SliderRow("page_gap_h", "Zu Seitenblättern (seitlich)", Settings.pageGapH, 8f, 120f, MM, null)
                            }
                        }
                        "paper" -> {
                            Card("Papier", "Für neue Notizbücher; ein Notizbuch behält sein Papier für neue Seiten") {
                                androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte", FfiBackground.CORNELL to "Cornell")
                                        .forEach { (b, label) -> Choice(label, Settings.defaultPaper == b) { Settings.set("paper", b.name); tick++ } }
                                }
                                // Only the spacing of the paper chosen above.
                                when (Settings.defaultPaper) {
                                    FfiBackground.GRID -> SliderRow("grid_size", "Kästchengröße", Settings.gridSize, 8f, 40f, MM1, null)
                                    FfiBackground.DOTS -> SliderRow("dot_spacing", "Punktabstand", Settings.dotSpacing, 8f, 40f, MM1, null)
                                    FfiBackground.LINES, FfiBackground.CORNELL -> SliderRow("line_spacing", "Linienabstand", Settings.lineSpacing, 12f, 40f, MM1, null)
                                    else -> {}
                                }
                            }
                            Card("Format", "Für neue Notizbücher; jede Seite lässt sich später drehen oder ändern: unten rechts auf die Seitenzahl tippen") {
                                val (w, h) = Settings.newSize
                                FormatPicker(w, h, Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { nw, nh -> Settings.setNewSize(nw, nh); tick++ }
                            }
                        }
                        "text" -> {
                            Card("Text & Formeln") {
                                Toggle("formula_center", "Formeln zentrieren", "Eine Zeile nur mit \$\$…\$\$ steht in der Mitte", Settings.formulaCenter)
                            }
                            FormulaCard()
                        }
                        "browser" -> BrowserSection()
                        "toolbar" -> Card("Werkzeugleiste", "Leiste anpassen: welche Knöpfe sie zeigt und in welcher Reihenfolge, eine oder zwei Leisten. Im Notizbuch: eine freie Stelle der Leiste (oder ⚙) halten") {
                            BarEditor(listMax = 560.dp)
                            Toggle("tool_fill", "Füllen", "Eine Farbe aus der Leiste in eine umrandete Fläche ziehen füllt sie (Fläche oder Schraffur: im Farbmenü)", Settings.toolFill)
                        }
                        "diag" -> {
                            TestModeCard(this@SettingsActivity, tick) { tick++ }
                            // Write, hover, press the button: what the pen reports, drawn.
                            Card("Stift-Test", "Schreiben, schweben, die Tasten drücken: die Linie wird so dick, wie fest du drückst. Die Zeile „n0te“ sagt, was n0te damit macht.") {
                                var penTest by remember { mutableStateOf<PenTestView?>(null) }
                                androidx.compose.ui.viewinterop.AndroidView(
                                    factory = { PenTestView(it).also { v -> penTest = v } },
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().height(340.dp).clip(RoundedCornerShape(minOf(Ui.theme.style.card, 12f).dp))
                                )
                                Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
                                    Btn("Leeren", BtnKind.QUIET) { penTest?.clear() }
                                }
                            }
                            Card("Messungen", "Für Fehlersuche: wie schnell dieses Tablet schreibt und rechnet.") {
                                Row(Modifier.padding(horizontal = 16.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Btn("Schreib-Verzögerung testen") { startActivity(android.content.Intent(this@SettingsActivity, InkSpikeActivity::class.java)) }
                                    Btn("Rechentempo messen", BtnKind.QUIET) { startActivity(android.content.Intent(this@SettingsActivity, MainActivity::class.java)) }
                                }
                                Text("${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL} · Android ${android.os.Build.VERSION.RELEASE}", color = Ui.Muted, fontSize = 12.sp, fontFamily = Type.Mono,
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                            }
                        }
                        "updates" -> UpdateSettings()
                        "news" -> Changelog.all.forEachIndexed { i, e ->
                            Card("Version ${e.version} · ${e.date}" + if (i == 0) " · neueste" else "") {
                                Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Heading(e.title, 19.sp)
                                    e.items.forEach { ChangeItem(it) }
                                }
                            }
                        }
                        "about" -> Card("Über n0te") {
                            val version = runCatching { packageManager.getPackageInfo(packageName, 0).versionName }.getOrNull() ?: "?"
                            Row(Modifier.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                Wordmark(cell = 3.dp)
                                Text("Version $version", color = Ui.Muted, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 16.dp))
                            }
                            Text("Schriften: Space Grotesk, Space Mono, Doto (SIL Open Font License).", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                        }
                    }
                }
            }
        }
    }

    /**
     * New versions from a GitHub repo's releases: which repo (a token for a private one), when
     * to look, a look now; a downloaded update is installed from here or the start screen.
     */
    @Composable
    private fun UpdateSettings() {
        var repo by remember { mutableStateOf(Settings.str("update_repo", Updater.DEFAULT_REPO)) }
        var token by remember { mutableStateOf(Settings.str("update_token", "")) }
        var mode by remember { mutableStateOf(Updater.mode) }
        var pre by remember { mutableStateOf(Updater.prerelease) }
        Card("Updates von GitHub", "n0te sucht neue Versionen in den Releases eines GitHub-Repos, lädt sie herunter und installiert sie, wenn du tippst.") {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Field(repo, "besitzer/repo", mono = true, label = "GitHub-Repo") { repo = it; Settings.set("update_repo", it.trim()) }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Caption("Zugangs-Token (nur für private Repos)")
                    SecretField(token, "github_pat_…") { token = it; Settings.set("update_token", it.trim()) }
                    Text("Bleibt nur auf diesem Tablet. Lesen der Releases reicht (Contents: read).", color = Ui.Muted, fontSize = 12.sp)
                }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Caption("Nachsehen")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf("open" to "Beim Öffnen", "periodic" to "Beim Öffnen und alle 6 Stunden", "manual" to "Nur von Hand").forEach { (v, l) ->
                            Choice(l, mode == v) { mode = v; Settings.set("update_mode", v) }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth().clickable { pre = !pre; Settings.set("update_pre", if (pre) "1" else "0") }, verticalAlignment = Alignment.CenterVertically) {
                    Text("Auch Vorabversionen (Pre-Releases)", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                    Switch(pre)
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Btn("Jetzt nach Updates suchen", enabled = Updater.state !is Updater.State.Checking && Updater.state !is Updater.State.Downloading) { Updater.check(this@SettingsActivity, manual = true) }
                    (Updater.state as? Updater.State.Ready)?.let { r -> Btn("Version ${r.release.version} installieren", BtnKind.PRIMARY) { Updater.install(this@SettingsActivity) } }
                }
                val status = when (val st = Updater.state) {
                    is Updater.State.Idle -> "Installiert: ${Updater.current(this@SettingsActivity)}"
                    is Updater.State.Checking -> "Sucht …"
                    is Updater.State.UpToDate -> "Aktuell: ${st.version} ist die neueste Version"
                    is Updater.State.Downloading -> "Lädt ${st.release.version} …" + if (st.total > 0) " ${st.done * 100 / st.total} %" else ""
                    is Updater.State.Ready -> "${st.release.version} ist heruntergeladen und bereit"
                    is Updater.State.Installing -> "Wird installiert …"
                    is Updater.State.Failed -> st.message
                }
                Text(status, color = if (Updater.state is Updater.State.Failed) Ui.Red else Ui.Muted, fontSize = 13.sp, fontFamily = Voice.metaFont)
                Text("Die APK im Release muss mit demselben Schlüssel signiert sein wie diese App, sonst lehnt Android das Update ab.", color = Ui.Muted, fontSize = 12.sp)
            }
        }
    }

    /** A field whose text shows as dots until the eye is tapped. */
    @Composable
    private fun SecretField(value: String, hint: String, onChange: (String) -> Unit) {
        var show by remember { mutableStateOf(false) }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(horizontal = 14.dp, vertical = 12.dp)) {
                if (value.isEmpty()) Text(hint, color = Ui.Muted, fontSize = 15.sp, fontFamily = Type.Mono)
                androidx.compose.foundation.text.BasicTextField(value, onChange, singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 15.sp, fontFamily = Type.Mono),
                    cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red),
                    visualTransformation = if (show) androidx.compose.ui.text.input.VisualTransformation.None else androidx.compose.ui.text.input.PasswordVisualTransformation(),
                    keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(autoCorrectEnabled = false, keyboardType = androidx.compose.ui.text.input.KeyboardType.Password),
                    modifier = Modifier.fillMaxWidth())
            }
            Btn(if (show) "Verbergen" else "Zeigen", BtnKind.QUIET) { show = !show }
        }
    }

    @Composable
    private fun NavItem(label: String, on: Boolean, onClick: () -> Unit) {
        val st = Ui.theme.style
        val shape = RoundedCornerShape(minOf(st.button, 12f).dp)
        val bg = when {
            !on -> Color.Transparent
            st.fill == Fill.TONAL -> Voice.tonal
            st.fill == Fill.RULE -> Ui.Chalk
            else -> Ui.Surface
        }
        Row(
            Modifier.fillMaxWidth().clip(shape).background(bg)
                .then(if (on && st.fill == Fill.OUTLINE) Modifier.border(1.dp, Ui.Border, shape) else Modifier)
                .clickable(onClick = onClick).padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (on && st.fill != Fill.RULE) Box(Modifier.size(6.dp).clip(CircleShape).background(Ui.Red))
            Text(Voice.cased(label), color = if (on) (if (st.fill == Fill.RULE) Ui.Black else Ui.Chalk) else Ui.Muted,
                fontSize = if (Voice.mono) 12.sp else 15.sp, fontFamily = if (Voice.mono) Type.Mono else Voice.titleFont,
                fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, letterSpacing = Voice.labelSpacing,
                modifier = Modifier.padding(start = if (on && st.fill != Fill.RULE) 10.dp else 16.dp))
        }
    }

    private var pairText by mutableStateOf("")
    private var pairStatus by mutableStateOf<String?>(null)

    /** Paired devices and pairing with the laptop (code from the clipboard or typed). */
    @Composable
    private fun SyncCard() {
        @Suppress("UNUSED_VARIABLE") val t = tick
        val engine = SyncHub.engine
        Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (engine == null) {
                val err = SyncHub.startError
                Text(if (err == null) "Sync startet …" else "Sync startet nicht: $err", color = if (err == null) Ui.Muted else Ui.Red, fontSize = 13.sp)
                if (err != null) Btn("Neu versuchen") { SyncHub.retryStart() }
                return@Column
            }
            // Network state, refreshed while the settings are open (what to check first when
            // the laptop doesn't show up).
            var net by androidx.compose.runtime.remember { mutableStateOf<String?>(null) }
            androidx.compose.runtime.LaunchedEffect(engine) {
                while (true) {
                    val s = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { engine.status() }.getOrNull() }
                    net = s?.let {
                        (if (it.relay != null) "Relay verbunden" else "kein Relay — nur im selben WLAN") +
                            " · ${it.directAddrs} direkte Adr. · " + (if (it.systemDns) "System-DNS" else "Ersatz-DNS") + " · Gerät ${it.nodeId.take(8)}"
                    }
                    kotlinx.coroutines.delay(3000)
                }
            }
            net?.let { Text(it, color = Ui.Muted, fontSize = 12.sp, fontFamily = Type.Mono) }
            // Your name (guests, owners, invite links) and this device's (your other devices); both at once.
            var person by remember { mutableStateOf(Settings.personName) }
            Text("Dein Name", color = Ui.Chalk, fontSize = 14.sp)
            Field(person, "z. B. Alex") { person = it; Settings.set("person_name", it.trim()); Settings.set("name_asked", true); PersonName.apply() }
            Text(PersonName.PRIVACY, color = Ui.Muted, fontSize = 12.sp)
            var name by remember { mutableStateOf(Settings.displayName) }
            Text("Name dieses Geräts", color = Ui.Chalk, fontSize = 14.sp)
            Field(name, "z. B. Tablet") { name = it; Settings.set("display_name", it.trim()); PersonName.apply() }
            Text("So heißt dieses Tablet auf deinen anderen Geräten (Laptop, iPad).", color = Ui.Muted, fontSize = 12.sp)
            if (SyncHub.devices.isEmpty()) Text("Noch kein Laptop gekoppelt. Am Laptop: n0te → Einstellungen → Geräte → Tablet koppeln, dann hier QR scannen (oder den Code einfügen).", color = Ui.Muted, fontSize = 13.sp)
            SyncHub.devices.forEach { d ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(if (d.online) "●" else "○", color = if (d.online) Ui.Red else Ui.Muted, fontSize = 14.sp, modifier = Modifier.width(22.dp))
                    Text(d.name, color = Ui.Chalk, fontSize = 14.sp)
                    Text(if (d.online) "  verbunden" else "  nicht erreichbar", color = Ui.Muted, fontSize = 12.sp)
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                // The laptop shows the code as a QR code (n0te → Einstellungen → TABLET KOPPELN).
                Btn("QR scannen", BtnKind.PRIMARY) {
                    scanQr { code ->
                        if (!code.startsWith("n0te-pair:")) { pairStatus = "Das ist kein Koppel-Code von n0te"; return@scanQr }
                        pairStatus = "Kopple …"
                        N0te.aside("n0te-pair", { engine.acceptPair(code) }) { r ->
                            pairStatus = r.fold({ "Gekoppelt mit ${it.name}" }, { "Koppeln fehlgeschlagen: ${it.message}" })
                            SyncHub.refreshDevices()
                            tick++
                        }
                    }
                }
                Btn("Code einfügen") {
                    val clip = (getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClip?.getItemAt(0)?.text?.toString().orEmpty()
                    val code = if (clip.trim().startsWith("n0te-pair:")) clip.trim() else pairText.trim()
                    if (!code.startsWith("n0te-pair:")) { pairStatus = "Kein Koppel-Code in der Zwischenablage — unten einfügen"; return@Btn }
                    pairStatus = "Kopple …"
                    N0te.aside("n0te-pair", { engine.acceptPair(code) }) { r ->
                        pairStatus = r.fold({ "Gekoppelt mit ${it.name}" }, { "Koppeln fehlgeschlagen: ${it.message}" })
                        SyncHub.refreshDevices()
                        tick++
                    }
                }
            }
            Field(pairText, "oder Code hier einfügen (n0te-pair:…)", mono = true) { pairText = it }
            pairStatus?.let { Text(it, color = Ui.Chalk, fontSize = 12.sp) }
        }
    }

    /** Scans a QR code with Google's code scanner (no camera permission; Play services). */
    private fun scanQr(done: (String) -> Unit) {
        runCatching {
            com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(this).startScan()
                .addOnSuccessListener { b -> b.rawValue?.trim()?.let(done) }
                .addOnFailureListener { e -> pairStatus = "QR-Scanner: ${e.message} — Code stattdessen unten einfügen" }
        }.onFailure { pairStatus = "QR-Scanner nicht verfügbar — Code unten einfügen" }
    }

    /** The formula reader: load it once (about 120 MB), see how far, remove it. */
    @Composable
    private fun FormulaCard() {
        var state by remember { mutableStateOf(if (FormulaReader.loading) -1 else if (FormulaReader.installed()) 101 else 0) }
        var error by remember { mutableStateOf<String?>(null) }
        // While loading: the percent, looked at twice a second.
        androidx.compose.runtime.LaunchedEffect(state < 0 || state in 1..100) {
            while (FormulaReader.loading) { state = FormulaReader.progress().coerceAtLeast(1); kotlinx.coroutines.delay(500) }
        }
        Card("Formel-Leser (Handschrift → LaTeX)", "Liest handgeschriebene Formeln auf dem Tablet selbst: ohne Laptop, ohne Internet, ohne Konto. Einmal laden, danach offline.") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                when {
                    FormulaReader.loading || state in 1..100 -> {
                        Text("Lädt … ${state.coerceIn(0, 100)} %", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.weight(1f))
                        Btn("Abbrechen", BtnKind.QUIET) { FormulaReader.cancel() }
                    }
                    state == 101 -> {
                        Text("Bereit · Pix2Text-MFR 1.5", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.weight(1f))
                        Btn("Entfernen", BtnKind.QUIET) { FormulaReader.remove(); state = 0 }
                    }
                    else -> {
                        Text(error?.let { "Ging nicht: $it" } ?: "Nicht geladen", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.weight(1f))
                        Btn("Laden (${FormulaReader.sizeMb} MB)", BtnKind.PRIMARY) {
                            error = null
                            state = 1
                            FormulaReader.install { e -> if (e == null) state = 101 else { error = e.message; state = 0 } }
                        }
                    }
                }
            }
        }
    }

    // --- pkg B: Einstellungen › Browser ------------------------------------------------------------

    /** What is asked before it goes: "history" or "cookies". */
    private var browserClear by mutableStateOf<String?>(null)
    /** The start page being typed ("Eigene Adresse" chosen; null: the one kept shows). */
    private var homeTyped by mutableStateOf<String?>(null)

    /** Which group of Einstellungen › Browser shows (0.51.1). */
    private var browserGroup by mutableStateOf("general")

    /** Suchmaschine, Startseite, Links, Webseiten (desktop version, dark, tabs, guests), Daten. */
    @Composable
    private fun BrowserSection() {
        // 0.51.1: the browser's settings in groups (one at a time), not twenty cards in a row.
        androidx.compose.foundation.layout.FlowRow(Modifier.padding(start = 4.dp, bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("general" to "Allgemein", "notes" to "Notizen & Lesen", "privacy" to "Datenschutz", "videos" to "Videos", "devices" to "Geräte").forEach { (k, l) ->
                SmallChoice(l, browserGroup == k) { browserGroup = k }
            }
        }
        if (browserGroup == "general") Card("Suchmaschine", "Womit die Adressleiste sucht, was keine Adresse ist") {
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                uniffi.n0te_ffi.browserEngines().forEach { e -> Choice(e.name, Settings.webEngine == e.key, keepCase = true) { Settings.set("web_engine", e.key); tick++ } }
            }
        }
        if (browserGroup == "general") Card("Startseite", "Was „+ → Browser“ und ein neuer Tab zeigen") {
            val own = homeTyped != null || Settings.webHome.isNotEmpty()
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice("Die Suchseite", !own) { homeTyped = null; Settings.set("web_home", ""); tick++ }
                Choice("Eigene Adresse", own) { homeTyped = Settings.webHome; tick++ }
            }
            if (own) Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val typed = homeTyped ?: Settings.webHome
                val save = {
                    val u = uniffi.n0te_ffi.browserHomePage(typed)
                    if (u == null) android.widget.Toast.makeText(this@SettingsActivity, "Keine Webadresse", android.widget.Toast.LENGTH_SHORT).show()
                    else { Settings.set("web_home", u); homeTyped = u; android.widget.Toast.makeText(this@SettingsActivity, "Startseite gespeichert", android.widget.Toast.LENGTH_SHORT).show() }
                }
                Box(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    if (typed.isEmpty()) Text("https://…", color = Ui.Muted, fontSize = 15.sp)
                    androidx.compose.foundation.text.BasicTextField(typed, { homeTyped = it }, singleLine = true,
                        textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 15.sp),
                        cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri, imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { save() }),
                        modifier = Modifier.fillMaxWidth())
                }
                Btn("Speichern", BtnKind.SECONDARY) { save() }
            }
        }
        // (Its old place: Seiten & Ansicht › Links in PDFs öffnen; the key stays.)
        if (browserGroup == "general") Card("Links aus Notizen und PDFs", "Eine Webseite (oder Seite des Notizbuchs), auf die ein Link zeigt: im Splitscreen daneben oder im Browser des Systems (Seiten: die Ansicht springt hin)") {
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("beside" to "Daneben in n0te", "here" to "Im Browser des Systems").forEach { (v, l) -> Choice(l, Settings.linksOpen == v) { Settings.set("links_open", v); tick++ } }
            }
        }
        if (browserGroup == "general") Card("Webseiten") {
            Toggle("web_desktop", "Desktop-Version anfordern", "Webseiten kommen wie auf einem Computer, nicht in der Handy-Ansicht", Settings.webDesktop)
            Toggle("web_dark", "Webseiten dunkel",
                if (android.os.Build.VERSION.SDK_INT >= 33) "In dunklen Designs: Seiten, die es können, kommen dunkel, die anderen werden abgedunkelt"
                else "In dunklen Designs: Seiten, die eine dunkle Ansicht haben, zeigen sie (Abdunkeln: ab Android 13)", Settings.webDark)
            Toggle("web_restore", "Tabs wiederherstellen", "„+ → Browser“ öffnet die Tabs von zuletzt", Settings.webRestore)
            Toggle("web_guests_type", "Gäste dürfen tippen", "So beginnt das Teilen einer Seite: Gäste mit Schreibrecht tippen in Felder der Seite", Settings.webGuestsType)
        }
        // pkg2 T: the lists with the own devices, Schnellzugriff, downloads, passwords.
        if (browserGroup == "devices") Card("Mit deinen Geräten", "Direkt zwischen deinen gekoppelten Geräten über n0te-sync, ohne Server und nie mit Gästen") {
            Toggle("web_sync_marks", "Lesezeichen abgleichen", "Auch Schnellzugriff und die Tabs der Notizbücher", Settings.webSyncMarks)
            Toggle("web_sync_history", "Verlauf abgleichen", "Seiten aus privaten Tabs nie", Settings.webSyncHistory)
        }
        if (browserGroup == "devices") Card("Schnellzugriff", "Seiten als Kacheln im neuen Tab: überall, nur in einem Ordner oder nur in einem Notizbuch") {
            @Suppress("UNUSED_VARIABLE") val t = tick + Browser.came
            val tiles = Browser.quickAll()
            if (tiles.isEmpty()) Text("Noch keine: ⋮ → „Zum Schnellzugriff …“ auf einer Seite", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            tiles.forEach { q ->
                Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(q.title, color = Ui.Chalk, fontSize = 15.sp)
                        Text("${WebLinks.shown(q.url)} · ${QuickFit.scopeLabel(q.scope, q.label)}", color = Ui.Muted, fontSize = 12.sp)
                    }
                    Box(Modifier.size(32.dp).clip(RoundedCornerShape(16.dp)).clickable { Browser.unpin(q.key); tick++ }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 12.dp) }
                }
            }
        }
        if (browserGroup == "general") Card("Downloads und Passwörter") {
            Text("Dateien von Webseiten kommen in den Ordner Downloads; ⋮ → Downloads zeigt sie", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
            Text("Passwörter: dein Passwort-Manager (Bitwarden, Google …) füllt Anmeldefelder auf Webseiten aus, wie in anderen Apps. n0te speichert selbst keine.", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
        }
        // pkg2 Q
        if (browserGroup == "notes") Card("In die Notizen", "Was aus dem Browser ins Notizbuch kommt") {
            Toggle("web_sources", "Quelle unter Eingefügtem zeigen", "Titel, Adresse und Datum klein unter Bildern und Zitaten aus dem Web (auch im PDF); gemerkt wird die Quelle immer", Settings.webSources)
            Toggle("web_cards", "Links als Karte einfügen", "Mit Titel, Beschreibung und Bild der Seite; dafür lädt n0te die Seite direkt von ihrem Server", Settings.webCards)
        }
        if (browserGroup == "privacy") Card("Daten", "Lesezeichen und Zoom bleiben") {
            Row(Modifier.fillMaxWidth().clickable { browserClear = "history" }.padding(horizontal = 16.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Verlauf löschen", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text("${Browser.history("", 1000).size} Seiten", color = Ui.Muted, fontSize = 12.sp)
            }
            Column(Modifier.fillMaxWidth().clickable { browserClear = "cookies" }.padding(horizontal = 16.dp, vertical = 11.dp)) {
                Text("Cookies & Anmeldungen löschen", color = Ui.Chalk, fontSize = 15.sp)
                Text("Webseiten melden dich ab und vergessen, was sie gespeichert haben", color = Ui.Muted, fontSize = 12.sp)
            }
        }
        // pkg2 K: the blocker, marking
        if (browserGroup == "privacy") Card("Werbung & Cookie-Banner", "Die Filterlisten lädt jedes Gerät selbst von ihren Autoren und erneuert sie wöchentlich, kein n0te-Server. Werbung in Videos (YouTube) bleibt oft.") {
            Toggle("web_block_ads", "Werbung und Tracker blockieren", "EasyList, EasyList Germany und EasyPrivacy, von easylist.to", Settings.webBlockAds)
            Toggle("web_block_cookies", "Cookie-Banner ausblenden", "EasyList Cookie, von secure.fanboy.co.nz: Einwilligungsfenster verschwinden, die Seite scrollt wieder", Settings.webBlockCookies)
            val lists = remember(tick) { uniffi.n0te_ffi.blockerLists() }
            Text(if (lists.isEmpty()) "Noch keine Liste geladen: bis dahin eine kleine eigene. Geladen wird, sobald eine Webseite offen ist." else "Geladen: ${lists.joinToString(", ")}",
                color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 2.dp))
            val off = Settings.webBlockOff.split(' ').filter { it.isNotBlank() }
            if (off.isNotEmpty()) Row(Modifier.fillMaxWidth().clickable { Settings.set("web_block_off", ""); WebBlock.configure(this@SettingsActivity); tick++ }.padding(horizontal = 16.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Aus auf ${off.size} Seiten", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text("Alle wieder blockieren", color = Ui.Red, fontSize = 12.sp)
            }
        }
        if (browserGroup == "notes") Card("Markieren") {
            Toggle("web_mark_snap", "Marker rastet auf Text ein", "Über Text markiert der Marker sauber die Wörter, die er überstreicht", Settings.webMarkSnap)
            Toggle("web_mark_keep", "Markierungen merken", "Die Markierungen einer Seite kommen wieder, wenn du sie im selben Notizbuch wieder öffnest (auf diesem Gerät)", Settings.webMarkKeep)
            Row(Modifier.fillMaxWidth().clickable { browserClear = "marks" }.padding(horizontal = 16.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Alle gemerkten Markierungen löschen", color = Ui.Chalk, fontSize = 15.sp)
            }
        }
        browserClear?.takeIf { it == "marks" }?.let {
            androidx.compose.ui.window.Dialog(onDismissRequest = { browserClear = null }) {
                N0teType {
                    Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Heading("Gemerkte Markierungen löschen?", 22.sp)
                        Text("Die Markierungen aller Webseiten in allen Notizbüchern auf diesem Gerät gehen. Was gerade auf einer Seite markiert ist, bleibt bis zum Neuladen.", color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                        Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Btn("Abbrechen", BtnKind.QUIET) { browserClear = null }
                            Spacer(Modifier.weight(1f))
                            Btn("Löschen", BtnKind.DANGER) {
                                browserClear = null
                                uniffi.n0te_ffi.webMarksForget(WebMarks.dir(this@SettingsActivity), null, null)
                                android.widget.Toast.makeText(this@SettingsActivity, "Gemerkte Markierungen gelöscht", android.widget.Toast.LENGTH_SHORT).show()
                                tick++
                            }
                        }
                    }
                }
            }
        }
        // pkg2 R: Leseansicht, Vorlesen, Nachschlagen, Übersetzen (WebReader.kt).
        val look = uniffi.n0te_ffi.webReaderLook(Settings.webReaderLook)
        val setLook = { change: String -> Settings.set("web_reader_look", uniffi.n0te_ffi.webReaderLookWith(look.key, change).key); tick++ }
        if (browserGroup == "notes") Card("Leseansicht", "Das Buch in der Adressleiste zeigt Artikel ruhig und sauber, in n0tes Schrift und Farben") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Größe", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Btn("A−", BtnKind.SECONDARY, enabled = look.size > 0u, keepCase = true) { setLook("smaller") }
                Text("${look.px} px", color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont)
                Btn("A+", BtnKind.SECONDARY, enabled = look.size + 1u < look.steps, keepCase = true) { setLook("bigger") }
            }
            listOf(ReaderLabels.fonts to look.font, ReaderLabels.widths to look.width, ReaderLabels.themes to look.theme).forEach { (items, now) ->
                androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items.forEach { (k, l) -> Choice(l, now == k) { setLook(k) } }
                }
            }
        }
        if (browserGroup == "notes") Card("Vorlesen", "Mit den Stimmen des Tablets (Android-Sprachausgabe), auf dem Gerät; die Stimme wählst du beim Vorlesen") {
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                uniffi.n0te_ffi.webSaySpeeds().forEach { v -> Choice(uniffi.n0te_ffi.webSaySpeedLabel(v), kotlin.math.abs(v - Settings.webSaySpeed) < 0.01f, keepCase = true) { Settings.set("web_say_speed", v); tick++ } }
            }
        }
        if (browserGroup == "notes") Card("Nachschlagen") {
            Toggle("web_lookup", "Nachschlagen", "Fragt Wikipedia und Wiktionary direkt, nur wenn du „Nachschlagen“ tippst – kein n0te-Server", Settings.webLookup)
        }
        if (browserGroup == "notes") Card("Übersetzen", "Auf dem Tablet (ML Kit): jedes Sprachpaket einmal von Google, danach ohne Internet – der Text verlässt das Tablet nicht") {
            Text("Übersetzen in", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 16.dp, top = 6.dp))
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                uniffi.n0te_ffi.webTranslateLangs().take(12).forEach { l -> Choice(l.name, Settings.webTranslateTo == l.code) { Settings.set("web_translate_to", l.code); tick++ } }
            }
            Text("Sprachpakete auf dem Tablet", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 16.dp, top = 6.dp))
            TranslatePacks(tick) { tick++ }
        }
        // pkg2 V: videos
        if (browserGroup == "videos") Card("Videos", "Der Mini-Player beim Schreiben: Video-Seiten, Zeitmarken, Standbilder") {
            Toggle("video_ink_time", "Schrift läuft mit dem Video", "Was du schreibst, während ein Video läuft, merkt sich die Stelle im Video: antippen springt hin, „Mit Video abspielen“ zeigt es im Takt", Settings.videoInkTime)
            Toggle("video_pause_writing", "Beim Schreiben anhalten", "Das Video hält an, solange der Stift schreibt, und läuft kurz danach weiter", Settings.videoPauseWriting)
            Text("Danach ein Stück zurück", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(start = 16.dp, top = 6.dp))
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(0f to "Nicht", 2f to "2 Sekunden", 5f to "5 Sekunden").forEach { (v, l) -> Choice(l, Settings.videoBack == v) { Settings.set("video_back", v); tick++ } }
            }
        }
        // pkg2 D: videos for offline use (VideoDownload.kt), after the mini player's own settings.
        if (browserGroup == "videos") VideoSettings()
        browserClear?.takeIf { it != "marks" }?.let { what ->
            val history = what == "history"
            androidx.compose.ui.window.Dialog(onDismissRequest = { browserClear = null }) {
                N0teType {
                    Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Heading(if (history) "Verlauf löschen?" else "Cookies & Anmeldungen löschen?", 22.sp)
                        Text(if (history) "Die Liste der besuchten Seiten auf diesem Gerät geht. Lesezeichen bleiben." else "Webseiten melden dich ab und vergessen, was sie auf diesem Gerät gespeichert haben.",
                            color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                        Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Btn("Abbrechen", BtnKind.QUIET) { browserClear = null }
                            Spacer(Modifier.weight(1f))
                            Btn("Löschen", BtnKind.DANGER) {
                                browserClear = null
                                if (history) Browser.clearHistory() else Browser.clearData(this@SettingsActivity)
                                android.widget.Toast.makeText(this@SettingsActivity, if (history) "Verlauf gelöscht" else "Cookies und Anmeldungen gelöscht", android.widget.Toast.LENGTH_SHORT).show()
                                tick++
                            }
                        }
                    }
                }
            }
        }
    }

    // --- pkg2 D: Einstellungen › Browser › Videos --------------------------------------------------

    /** The download tool (yt-dlp: version, space, Laden / Aktualisieren / Entfernen), the quality the dialog starts with, "Videos abgleichen und sichern". */
    @Composable
    private fun VideoSettings() {
        androidx.compose.runtime.LaunchedEffect(Unit) { VideoDl.refresh(this@SettingsActivity) }
        @Suppress("UNUSED_VARIABLE") val redraw = VideoDl.tick + tick
        val st = VideoDl.status
        Card("Videos herunterladen", "„Video herunterladen“ im ⋮ des Browsers: Videos offline, für Notizen zum Video. yt-dlp kommt direkt von seinen Machern auf GitHub, nicht von n0te.") {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val line = listOfNotNull(
                    "yt-dlp " + (st?.version ?: "nicht geladen"),
                    if (st?.qjs == true) "QuickJS-ng (in n0te)" else "QuickJS-ng fehlt",
                    st?.bytes?.takeIf { it > 0 }?.let { "belegt " + uniffi.n0te_ffi.ytdlpSizeText(it.toULong()) },
                ).joinToString(" · ")
                Text(line, color = Ui.Chalk, fontSize = 14.sp)
                Text("yt-dlp wird wöchentlich geprüft und wenn eine Seite sich geändert hat. Bild und Ton fügt Android selbst zusammen.", color = Ui.Muted, fontSize = 12.sp)
                val t = VideoDl.tools
                if (t != null) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(if (t.second > 0) "yt-dlp wird geladen … ${t.first * 100 / t.second} %" else "yt-dlp wird geladen …", color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                        Btn("Abbrechen", BtnKind.QUIET) { VideoDl.stopTools() }
                    }
                } else Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn(if (st?.ready == true) "Aktualisieren" else "Laden") { VideoDl.loadTools() }
                    if ((st?.bytes ?: 0L) > 0L) Btn("Entfernen", BtnKind.QUIET) { VideoDl.removeTools() }
                }
            }
        }
        Card("Qualität beim Herunterladen", "Womit „Video herunterladen“ beginnt") {
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                uniffi.n0te_ffi.ytdlpQualities().forEach { (k, l) -> Choice(l, Settings.videoQuality == k) { Settings.set("video_quality", k); tick++ } }
            }
        }
        Card("Videos abgleichen und sichern", "Welche Videodateien zu deinen anderen Geräten und in die Cloud gehen (Notizen und Adressen gleichen sich immer ab; Gäste bekommen nie Videodateien)") {
            val root = N0te.root.absolutePath
            val p = uniffi.n0te_ffi.videoSyncGet(root)
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                uniffi.n0te_ffi.videoSyncOptions().forEach { (k, l) -> Choice(l, p == k) { uniffi.n0te_ffi.videoSyncSet(root, k); tick++ } }
            }
            Text(when (p) {
                "all" -> "Jede heruntergeladene oder eingefügte Videodatei geht zu deinen Geräten und in die Cloud"
                "none" -> "Videodateien bleiben auf dem Gerät, auf dem sie sind"
                else -> "Nur Videos, bei denen „Sichern und abgleichen“ an ist (im Menü des Videos)"
            }, color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
        }
    }

    /** A titled group of settings. */
    @Composable
    private fun Card(title: String, sub: String? = null, boxed: Boolean = true, content: @Composable () -> Unit) {
        Column(Modifier.widthIn(max = 820.dp).fillMaxWidth()) {
            Caption(title, Modifier.padding(start = 4.dp, bottom = 4.dp))
            if (sub != null) Text(sub, color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
            if (boxed) Column(Modifier.fillMaxWidth().group().padding(vertical = 8.dp)) { content() } else content()
        }
    }

    /** What the handwriting search's recogniser is doing (its model is loaded once, over Wi-Fi). */
    private fun handwritingNote(): String = when (Handwriting.state) {
        Handwriting.State.READY -> "Die Erkennung läuft auf dem Tablet, offline. Gefunden wird es in der Gliederung (Suchen) und auf dem Laptop"
        Handwriting.State.LOADING -> "Die Erkennung lädt (etwa 20 MB, einmalig, über WLAN) …"
        Handwriting.State.FAILED -> "Laden fehlgeschlagen: ${Handwriting.error ?: "unbekannt"} · zum erneuten Versuch aus- und einschalten"
        else -> "Lädt einmal die Erkennung (etwa 20 MB, über WLAN), dann offline auf dem Tablet"
    }

    @Composable
    private fun Toggle(key: String, title: String, sub: String?, value: Boolean) {
        Row(
            Modifier.fillMaxWidth().clickable {
                Settings.set(key, !value); tick++
                if (key == "handwriting_search" && !value) Handwriting.check(fetch = true)
                // pkg2 T: what goes to the own devices changed.
                if (key == "web_sync_marks" || key == "web_sync_history") Browser.changed()
                // pkg2 Q: the PDF export prints the lines too.
                if (key == "web_sources") uniffi.n0te_ffi.webSourcesShown(!value)
                // pkg2 K: the blocker's switches reach the pages at once.
                if (key.startsWith("web_block_")) WebBlock.configure(this@SettingsActivity)
            }.padding(horizontal = 16.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(Modifier.weight(1f)) {
                Text(title, color = Ui.Chalk, fontSize = 15.sp)
                if (sub != null) Text(sub, color = Ui.Muted, fontSize = 12.sp)
            }
            Switch(value)
        }
    }

    @Composable
    private fun SliderRow(key: String, title: String, value: Float, min: Float, max: Float, show: (Float) -> String, sub: String?, onChange: () -> Unit = {}) {
        var v by remember(key) { mutableStateOf(value) }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text(show(v), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont)
            }
            N0Slider(v, { v = it; Settings.set(key, it); onChange() }, min..max)
            if (sub != null) Text(sub, color = Ui.Muted, fontSize = 12.sp)
        }
    }

    /**
     * How far a jump from the outline zooms in (Settings.jumpZoom): a slider from "Aus" to the
     * whole page, and above it a small screen showing the page as the jump leaves it.
     */
    @Composable
    private fun JumpZoomSetting() {
        var v by remember { mutableStateOf(Settings.jumpZoom) }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
            // The screen's own shape, 160 dp tall.
            val conf = androidx.compose.ui.platform.LocalConfiguration.current
            val aspect = (conf.screenWidthDp.toFloat() / conf.screenHeightDp.coerceAtLeast(1)).coerceIn(0.4f, 2.5f)
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                JumpZoomSample(v, Modifier.height(160.dp).width((160 * aspect).dp))
            }
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 8.dp)) {
                Text("Mindestens so groß", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text(if (v <= 0f) "Aus: Zoom bleibt" else "%.0f %% der ganzen Seite".format(v * 100f), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont)
            }
            // The far left is "Aus" (a jump keeps the zoom).
            N0Slider(v, { x -> v = if (x < 0.2f) 0f else x; Settings.set("jump_zoom", v) }, 0f..1f)
        }
    }

    /**
     * The jump's live sample: a screen (the tablet's shape) with pages far zoomed out (dashed, as
     * before the jump) and the page jumped to at the top as big as [want] makes it (core jump_zoom).
     */
    @Composable
    private fun JumpZoomSample(want: Float, modifier: Modifier) {
        val accent = Ui.Red; val border = Ui.Border; val muted = Ui.Muted; val elevated = Ui.Elevated
        androidx.compose.foundation.Canvas(modifier.clip(RoundedCornerShape(8.dp)).background(elevated)) {
            val sw = size.width; val sh = size.height
            val pad = 10.dp.toPx()
            // Page points → sample pixels when the whole A4 page fits; far out a quarter of that.
            val fit = minOf((sw - 2 * pad) / 595f, (sh - 2 * pad) / 842f)
            val far = 0.25f * fit
            // The page as the jump leaves it (core jump_zoom).
            val k = uniffi.n0te_ffi.jumpZoom(want, sw - 2 * pad, sh - 2 * pad, 595f, 842f, far)
            val pw = 595f * k; val ph = 842f * k
            val dash = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(6f, 5f))
            // Far out before: small pages one below the other (dashed).
            val fw = 595f * far; val fh = 842f * far
            var y = pad
            while (y < sh) {
                drawRect(muted, androidx.compose.ui.geometry.Offset((sw - fw) / 2, y), androidx.compose.ui.geometry.Size(fw, fh), style = androidx.compose.ui.graphics.drawscope.Stroke(1.dp.toPx(), pathEffect = dash))
                y += fh + 6.dp.toPx()
            }
            // After: the page jumped to, at the top (its lines and a heading).
            val x0 = (sw - pw) / 2
            drawRect(Color.White, androidx.compose.ui.geometry.Offset(x0, pad), androidx.compose.ui.geometry.Size(pw, ph))
            drawRect(accent, androidx.compose.ui.geometry.Offset(x0 + pw * 0.08f, pad + ph * 0.06f), androidx.compose.ui.geometry.Size(pw * 0.4f, maxOf(2f, ph * 0.025f)))
            var ly = pad + ph * 0.14f
            while (ly < minOf(sh, pad + ph * 0.95f)) {
                drawLine(border, androidx.compose.ui.geometry.Offset(x0 + pw * 0.08f, ly), androidx.compose.ui.geometry.Offset(x0 + pw * 0.92f, ly), 1.dp.toPx())
                ly += maxOf(4.dp.toPx(), ph * 0.06f)
            }
            drawRect(accent, androidx.compose.ui.geometry.Offset(x0, pad), androidx.compose.ui.geometry.Size(pw, ph), style = androidx.compose.ui.graphics.drawscope.Stroke(1.5f.dp.toPx()))
        }
    }

    /** Values as people read them: a share in percent, page points in millimetres. */
    private val PERCENT: (Float) -> String = { "%.0f %%".format(it * 100f) }
    private val MM: (Float) -> String = { "%.0f mm".format(it * 0.3528f) }
    private val MM1: (Float) -> String = { "%.1f mm".format(it * 0.3528f) }
}

