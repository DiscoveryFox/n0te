package dev.n0bridge.n0te

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiSettingsEntry

/**
 * SETTINGS (1.0, r5/Einst5a–d): left where to (the search, the start page, eleven areas), in the
 * middle what (cards of the seven kinds of rows, built from the core's index), right why (what a
 * tapped row does, its choices big; in Stift the pen's display and a page to write on). Narrow
 * (a phone, split screen): one column at a time, the why under the tapped row.
 */
class SettingsActivity : ComponentActivity() {

    private var tick by mutableIntStateOf(0)
    private var area by mutableStateOf(lastArea)
    /** A topic of the area ("pencil", "news" …; "": the area itself). */
    private var topic by mutableStateOf(lastTopic)
    private var query by mutableStateOf("")
    /** Narrow: an area's page shows (else the list of areas). */
    private var opened by mutableStateOf(lastOpened)
    /** A question before something happens (reset an area, clear the history …). */
    private var asking by mutableStateOf<Ask?>(null)
    /** Einstellungen › Geräte: pairing open, the device tapped. */
    var pairing by mutableStateOf(false)
    /** The Werkstatt is open (Workshop.kt), in place of the settings. */
    var workshop by mutableStateOf(false)
    var device by mutableStateOf<String?>(null)
    /** Too narrow for the areas beside the page. */
    var slim = false
        private set
    /** Layout: the why shows under the row (no right column for it). */
    private var inline = false
    private var wide = false

    /** A question with its answer button. */
    class Ask(val title: String, val text: String, val yes: String, val danger: Boolean, val run: () -> Unit)

    companion object {
        /** The open area survives a design switch (the activity is re-created). */
        private var lastArea = "start"
        private var lastTopic = ""
        private var lastOpened = false
        /** Open at this area (0.53's section ids work too: "news", "diag", "input" …). */
        const val EXTRA_SECTION = "section"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Themes.applyWindow(this)
        if (savedInstanceState == null) intent.getStringExtra(EXTRA_SECTION)?.let { s ->
            val a = uniffi.n0te_ffi.settingsAreaOf(s)
            if (a.isNotEmpty()) go(a, when (s) { "news" -> "news"; "diag" -> "test_mode"; else -> "" })
            // A setting's own key ("hold_tiles"): its area and topic.
            else goTo(s)
        }
        PenNow.reset()
        formulaState = if (FormulaReader.loading) 1 else if (FormulaReader.installed()) 101 else 0
        SettingsPick.clear()
        Handwriting.onChange(handwritingListener)
        if (Settings.handwritingSearch) Handwriting.check(fetch = false)
        CloudUi.refresh()
        Looks.follow(null, this)
        setContent {
            if (workshop) Workshop(onClose = { saved -> workshop = false; if (saved != null) applyTheme(saved) else { Looks.follow(null, this); recreate() } })
            else Screen()
        }
    }

    private val handwritingListener: () -> Unit = { tick++ }

    override fun onDestroy() {
        // Else every settings screen opened stayed in Handwriting's listeners for good.
        Handwriting.offChange(handwritingListener)
        super.onDestroy()
    }

    /** Opens [a] (and its topic [t]), [pick] picked. */
    fun go(a: String, t: String = "", pick: String? = null) {
        area = a; topic = t; opened = true; query = ""
        lastArea = a; lastTopic = t; lastOpened = true
        SettingsPick.key = pick; SettingsPick.adhoc = null
        if (a != "devices") { pairing = false; device = null }
    }

    /** Where [key] is: its area, its topic, picked. */
    fun goTo(key: String) {
        val e = SettingsModel.entry(key) ?: return
        val inTopic = e.parent.isNotEmpty()
        // A topic opens itself; a piece of a topic opens its topic.
        if (e.kind == "next") go(e.area, key)
        else go(e.area, if (inTopic) e.parent else "", if (inTopic && e.kind == "block") null else key)
        if (key == "pair") pairing = true
    }

    /** Sets [key] (logged); a new look draws the screen anew. */
    fun set(key: String, raw: String) {
        if (SettingsModel.change(this, key, raw)) recreate()
        tick++
    }

    private fun applyTheme(t: Theme) {
        val old = Ui.theme
        if (old.id == t.id) return
        Settings.set("theme", t.id)
        Ui.theme = t
        Looks.follow(null, this)
        SettingsModel.record("theme", old.id, t.id, old.name, t.name)
        recreate()
    }

    @Composable
    private fun Screen() = N0teType {
        @Suppress("UNUSED_VARIABLE") val t = tick
        Backdrop()
        BoxWithConstraints(Modifier.fillMaxSize().ground().statusBarsPadding().navigationBarsPadding()) {
            val narrow = maxWidth < 720.dp
            slim = narrow
            wide = maxWidth >= 1080.dp
            val penSide = wide && area == "pen" && topic.isEmpty() && query.isBlank()
            inline = !wide || penSide
            SettingsPick.inline = inline
            BackHandler(enabled = topic.isNotEmpty() || (narrow && opened) || query.isNotEmpty()) {
                when {
                    query.isNotEmpty() -> query = ""
                    topic.isNotEmpty() -> { topic = ""; lastTopic = "" }
                    else -> { opened = false; lastOpened = false }
                }
            }
            if (narrow) {
                if (opened && query.isBlank()) Middle(Modifier.fillMaxSize(), back = true) else Nav(Modifier.fillMaxSize(), narrow = true)
            } else Row(Modifier.fillMaxSize()) {
                Nav(Modifier.width(256.dp).fillMaxHeight(), narrow = false)
                Middle(Modifier.weight(1f).fillMaxHeight(), back = false)
                val side = wide && query.isBlank() && area != "start"
                if (side) Box(Modifier.width(396.dp).fillMaxHeight().padding(top = 20.dp, end = 20.dp, bottom = 20.dp)) {
                    if (penSide) PenPane(Modifier.fillMaxSize()) else WhySide()
                }
            }
            TogetherLayer(Modifier.align(Alignment.BottomCenter).padding(bottom = 22.dp), null)
        }
        asking?.let { a -> AskDialog(a) }
    }

    // --- left: where to --------------------------------------------------------------------

    @Composable
    private fun Nav(modifier: Modifier, narrow: Boolean) {
        Column(modifier.verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 14.dp, top = 24.dp, bottom = 20.dp)) {
            Row(Modifier.height(36.dp).clip(RoundedCornerShape(10.dp)).clickable { finish() }.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                GlyphIcon(Glyph.BACK, Ui.Chalk, 21.dp)
                Text(Ui.word("settings", "Einstellungen"), color = Ui.Chalk, fontSize = 17.sp, fontWeight = FontWeight.Bold, fontFamily = Voice.titleFont)
            }
            SearchField(Modifier.padding(top = 18.dp, bottom = 10.dp))
            if (narrow && query.isNotBlank()) {
                Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) { Found() }
                return@Column
            }
            var group: String? = null
            SettingsModel.areas.forEach { a ->
                if (a.group != group) {
                    group = a.group
                    if (a.group.isNotEmpty()) Text(a.group, color = Ui.Muted, fontSize = 12.5.sp, modifier = Modifier.padding(start = 14.dp, end = 14.dp, top = 13.dp, bottom = 5.dp))
                    else if (a.id != "start") Spacer(Modifier.height(8.dp))
                }
                NavItem(a.icon, a.name, !narrow && area == a.id && query.isBlank()) { go(a.id) }
            }
        }
    }

    @Composable
    private fun NavItem(icon: String, name: String, on: Boolean, onClick: () -> Unit) {
        Row(
            Modifier.fillMaxWidth().height(45.dp).clip(Rows.shape(15f)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = onClick).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            GlyphIcon(glyph(icon), if (on) Ui.Red else Ui.Chalk.copy(alpha = 0.8f), 20.dp)
            Text(name, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.8f), fontSize = 15.sp, fontFamily = Voice.titleFont,
                fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }

    private fun glyph(icon: String): Glyph = runCatching { Glyph.valueOf(icon.uppercase()) }.getOrDefault(Glyph.SETTINGS)

    @Composable
    private fun SearchField(modifier: Modifier) {
        val shape = Rows.shape(21f)
        Row(
            modifier.fillMaxWidth().height(42.dp).clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).padding(start = 15.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            GlyphIcon(Glyph.SEARCH, Ui.Muted, 17.dp)
            Box(Modifier.weight(1f)) {
                if (query.isEmpty()) Text(Ui.word("search", "Suchen"), color = Ui.Muted, fontSize = 14.5.sp)
                androidx.compose.foundation.text.BasicTextField(query, { query = it }, singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 14.5.sp, fontFamily = Type.of(Ui.look.fontBody)),
                    cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
            }
            if (query.isNotEmpty()) Box(Modifier.size(30.dp).clip(CircleShape).clickable { query = "" }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp) }
        }
    }

    // --- the middle: what ------------------------------------------------------------------

    @Composable
    private fun Middle(modifier: Modifier, back: Boolean) {
        val searching = query.isNotBlank()
        val found = if (searching) search() else null
        val e = if (topic.isNotEmpty()) SettingsModel.entry(topic) else null
        val title = when {
            found != null -> "${found.hits.size + found.help.size} treffer"
            area == "start" -> if (attention()) "fast alles gut" else "alles gut"
            e != null -> e.name
            else -> SettingsModel.areas.firstOrNull { it.id == area }?.name ?: ""
        }
        val canReset = if (!searching && area != "start") resettable() else emptyList()
        Column(modifier) {
            Row(Modifier.fillMaxWidth().padding(start = if (back) 14.dp else 8.dp, end = 22.dp, top = 20.dp).height(44.dp), verticalAlignment = Alignment.CenterVertically) {
                if (back || topic.isNotEmpty()) Box(Modifier.size(40.dp).clip(CircleShape).clickable {
                    if (topic.isNotEmpty()) { topic = ""; lastTopic = "" } else { opened = false; lastOpened = false }
                }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.BACK, Ui.Chalk, 21.dp) }
                Heading(title, if (slim && title.length > 12) 21.sp else 28.sp, Modifier.weight(1f).padding(start = 4.dp), oneLine = true)
                when {
                    area == "start" && !searching -> Row(Modifier.clip(RoundedCornerShape(10.dp)).clickable { goTo("person_name") }.padding(6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(Settings.personName.ifEmpty { "Name geben" }, color = Ui.Muted, fontSize = 14.sp)
                    }
                    // Geraete6: "Gerät dazu" beside the area's name.
                    area == "devices" && topic.isEmpty() && !searching && !slim -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (canReset.isNotEmpty()) Box(Modifier.size(40.dp).clip(CircleShape).clickable(onClickLabel = "Zurücksetzen") { askReset(canReset) }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.UNDO, Ui.Muted, 17.dp) }
                        AddDevice(this@SettingsActivity)
                    }
                    canReset.isNotEmpty() && topic.isEmpty() -> Row(Modifier.clip(RoundedCornerShape(10.dp)).clickable { askReset(canReset) }.padding(6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlyphIcon(Glyph.UNDO, Ui.Muted, 17.dp)
                        Text("Zurücksetzen", color = Ui.Muted, fontSize = 14.sp)
                    }
                }
            }
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = if (back) 16.dp else 8.dp, end = 22.dp, top = 16.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                when {
                    found != null -> Found(found)
                    area == "start" -> StartPage()
                    else -> AreaPage(area, topic)
                }
            }
        }
    }

    // --- an area's page ---------------------------------------------------------------------

    @Composable
    private fun AreaPage(area: String, topic: String) {
        if (area == "about" && topic.isEmpty()) AboutHead()
        if (topic == "pencil") {
            // The pencil as it writes now, above its three sliders.
            Column(Modifier.fillMaxWidth().settingsBox().padding(horizontal = Rows.SIDE, vertical = 10.dp)) {
                PenSample(PenType.PENCIL, 0xFF111111.toInt(), Tools.widths[1], Modifier.fillMaxWidth().height(84.dp), alpha = PenType.PENCIL.inkAlpha(), version = tick)
            }
        }
        SettingsModel.cards(SettingsModel.entries, area, topic, SettingsModel::shows).forEach { (title, list) ->
            if (list.all { it.kind == "block" }) list.forEach { Block(it) }
            else SettingCard(title, rows = list.map { e -> @Composable { EntryRow(e) } })
        }
    }

    /** A row of the index, live: its control does what it says; tapping the row picks it. */
    @Composable
    fun EntryRow(e: FfiSettingsEntry, title: AnnotatedString? = null, sub: String? = null, lead: (@Composable () -> Unit)? = null, found: Boolean = false) {
        @Suppress("UNUSED_VARIABLE") val t = tick
        val key = e.key
        val raw = SettingsModel.raw(key) ?: ""
        val picked = SettingsPick.key == key
        val button = when (key) { "pen_button" -> 1; "pen_button2" -> 2; "pen_eraser_end" -> 3; else -> 0 }
        val lit = button > 0 && PenNow.using(button)
        val badge: @Composable () -> Unit = { RowBadge(button, lit || picked) }
        val penIcon: @Composable () -> Unit = { GlyphIcon(Glyph.PEN, Ui.Muted, 20.dp) }
        val lead2: (@Composable () -> Unit)? = lead ?: if (button > 0) badge else if (key == "pen_id") penIcon else null
        val pick: () -> Unit = { if (found) goTo(key) else { SettingsPick.key = if (picked && inline) null else key; SettingsPick.adhoc = null } }
        val value = SettingsModel.shown(e, raw)
        when (e.kind) {
            "switch" -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub ?: if (key == "web_block_ads") listsLine() else null, onPick = pick) { RowSwitch(raw == "1") { set(key, if (it) "1" else "0") } }
            "segments" -> {
                val c = SettingsModel.choices(e)
                SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = pick) { RowSegments(c.map { it.second }, c.indexOfFirst { it.first == raw }) { i -> set(key, c[i].first) } }
            }
            "select" -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = pick) {
                RowSelect(SettingsModel.choices(e), raw) { set(key, it) }
            }
            "counter" -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = pick) {
                val minus = SettingsModel.step(raw, -1, e.min, e.max, e.step)
                val plus = SettingsModel.step(raw, 1, e.min, e.max, e.step)
                RowCounter(value, onMinus = minus?.let { { set(key, it) } }, onPlus = plus?.let { { set(key, it) } })
            }
            "slider" -> {
                val range = sliderRange(e)
                var v by remember(key, raw) { mutableStateOf(raw.toFloatOrNull() ?: range.start) }
                // The value before the slider moved: the log keeps old › new once the finger lets go.
                var before by remember(key) { mutableStateOf<String?>(null) }
                val name = sliderName(e)
                val shown = SettingsModel.shownValue(key, e.kind, e.unit, SettingsModel.num(v), emptyList())
                val head = title ?: buildAnnotatedString { append(name); withStyle(SpanStyle(color = Ui.Muted, fontSize = 13.5.sp)) { append("   $shown") } }
                SettingRow(name, picked, lit, lead = lead2, title = head, sub = sub, onPick = pick) {
                    RowSlider(v, range, onDone = {
                        SettingsModel.changeFrom(this@SettingsActivity, key, before ?: raw, SettingsModel.num(v)); before = null; tick++
                    }) { x ->
                        if (before == null) before = raw
                        v = if (key == "jump_zoom" && x < 0.2f) 0f else x
                        // The pencil's look shows at once in its sample.
                        if (key.startsWith("pencil_")) { SettingsModel.apply(this@SettingsActivity, key, SettingsModel.num(v)); tick++ }
                    }
                }
                if (key == "jump_zoom" && !found) Box(Modifier.fillMaxWidth().padding(start = Rows.SIDE, end = Rows.SIDE, top = 4.dp, bottom = 14.dp), contentAlignment = Alignment.Center) {
                    val conf = androidx.compose.ui.platform.LocalConfiguration.current
                    val aspect = (conf.screenWidthDp.toFloat() / conf.screenHeightDp.coerceAtLeast(1)).coerceIn(0.4f, 2.5f)
                    JumpZoomSample(v, Modifier.height(140.dp).width((140 * aspect).dp))
                }
            }
            "next" -> {
                val (shownNext, dot) = nextValue(key)
                SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = { if (found) goTo(key) else go(e.area, key) }) { RowNext(shownNext, dot) }
            }
            "text" -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = pick) { RowNext(textValue(key)) }
            "button" -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub ?: buttonSub(key), onPick = pick) { ButtonFor(key) }
            else -> SettingRow(e.name, picked, lit, lead = lead2, title = title, sub = sub, onPick = { if (found) goTo(key) else pick() }) { if (found) RowNext("") }
        }
        if (picked && inline && !found) Column(Modifier.fillMaxWidth().background(Rows.picked).padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 18.dp, top = 4.dp)) { WhyFor(e) }
    }

    private fun sliderRange(e: FfiSettingsEntry): ClosedFloatingPointRange<Float> = when (e.key) {
        "spacing" -> 8f..40f
        "page_gap_v", "page_gap_h" -> 8f..120f
        else -> e.min..maxOf(e.max, e.min + 0.01f)
    }

    /** The paper's spacing says what it is for the paper chosen. */
    private fun sliderName(e: FfiSettingsEntry) = if (e.key == "spacing") when (Settings.defaultPaper) {
        FfiBackground.GRID -> "Kästchengröße"; FfiBackground.DOTS -> "Punktabstand"; else -> "Linienabstand"
    } else e.name

    /** What a topic row shows of its topic ("Rau, weich", the laser's colour …). */
    private fun nextValue(key: String): Pair<String, Color?> = when (key) {
        "pencil" -> "${if (Settings.pencilGrain >= 0.5f) "Rau" else "Glatt"}, ${if (Settings.pencilSoftness >= 0.5f) "weich" else "gleichmäßig"}" to null
        "laser" -> Laser.own.let { l ->
            when (l.trail) { "dot" -> "Nur Punkt"; "short" -> "Kurze Spur"; "long" -> "Lange Spur"; "keep" -> "Ganzer Weg"; "hover" -> "Bleibt beim Stift"; "hold" -> "Bleibt bis Taste"; else -> Laser.trailName(l.trail) } to Color(l.colour)
        }
        "format" -> Settings.newSize.let { (w, h) -> Formats.describe(w, h) } to null
        "hold_tiles" -> "" to null
        "folder_design_list" -> Settings.folderRules.lines().count { '\t' in it }.let { if (it == 0) "Noch keine" else "$it" } to null
        "web_quick" -> Browser.quickAll().size.let { if (it == 0) "Keine" else "$it" } to null
        "news" -> "Version ${Changelog.all.firstOrNull()?.version ?: ""}" to null
        "licenses" -> "${licenses().size}" to null
        "test_mode" -> (if (Diag.on) "An" else "Aus") to null
        else -> "" to null
    }

    private fun textValue(key: String): String = when (key) {
        "person_name" -> Settings.personName.ifEmpty { "Noch keiner" }
        "display_name" -> Settings.displayName
        "pen_id" -> PenNow.name()
        "web_home" -> Settings.webHome.ifEmpty { "Die Suchseite" }.let { WebLinks.shown(it).takeIf { _ -> Settings.webHome.isNotEmpty() } ?: it }
        "update_repo" -> Updater.repo
        "update_token" -> if (Settings.str("update_token", "").isBlank()) "Keins" else "••••••"
        else -> SettingsModel.raw(key) ?: ""
    }

    /** The state of the blocker's lists: "Geladen: EasyList, …", or that none is there yet. */
    @Composable
    private fun listsLine(): String = remember(tick) { WebBlock.lists(this) }

    /** The line under a button's name (what it is about now). */
    private fun buttonSub(key: String): String? = when (key) {
        "bar_share" -> Settings.bars.let { b -> b.bars.firstOrNull { it.id == b.active }?.name }
        "update_check" -> when (val st = Updater.state) {
            is Updater.State.Idle -> "Installiert: ${Updater.current(this)}"
            is Updater.State.Checking -> "Sucht …"
            is Updater.State.UpToDate -> "Aktuell: ${st.version}"
            is Updater.State.Downloading -> "Lädt ${st.release.version} …" + if (st.total > 0) " ${st.done * 100 / st.total} %" else ""
            is Updater.State.Ready -> "${st.release.version} ist bereit"
            is Updater.State.Installing -> "Wird installiert …"
            is Updater.State.Failed -> st.message
        }
        "web_block_off" -> "Aus auf ${Settings.webBlockOff.split(' ').count { it.isNotBlank() }} Seiten"
        "formula_reader" -> formulaLine
        else -> null
    }

    private var formulaState by mutableIntStateOf(0)
    private var formulaError by mutableStateOf<String?>(null)
    private val formulaLine: String? get() = when {
        FormulaReader.loading || formulaState in 1..100 -> null
        FormulaReader.installed() -> "Bereit · Pix2Text-MFR 1.5"
        formulaError != null -> "Ging nicht: $formulaError"
        else -> "Nicht geladen"
    }

    /** The bar whose editor is open ("": the one in use). */
    private var barEdit by mutableStateOf<String?>(null)

    @Composable
    private fun ButtonFor(key: String) {
        when (key) {
            "bar_share" -> RowButton("Teilen") { shareBar(this, Settings.bars.active) }
            "bar_load" -> { val load = barLoader { Settings.setBars(it); tick++ }; RowButton("Laden") { load() } }
            "formula_reader" -> {
                LaunchedEffect(formulaState in 1..100) { while (FormulaReader.loading) { formulaState = FormulaReader.progress().coerceIn(1, 100); kotlinx.coroutines.delay(500) } }
                when {
                    FormulaReader.loading || formulaState in 1..100 -> RowButton("Lädt … ${formulaState.coerceIn(0, 100)} %", BtnKind.QUIET) { FormulaReader.cancel() }
                    FormulaReader.installed() -> RowButton("Entfernen", BtnKind.QUIET) { FormulaReader.remove(); formulaState = 0; tick++ }
                    else -> RowButton("Laden (${FormulaReader.sizeMb} MB)", BtnKind.PRIMARY) {
                        formulaError = null; formulaState = 1
                        FormulaReader.install { err -> if (err == null) formulaState = 101 else { formulaError = err.message; formulaState = 0 }; tick++ }
                    }
                }
            }
            "update_check" -> {
                val ready = Updater.state as? Updater.State.Ready
                if (ready != null) RowButton("Installieren", BtnKind.PRIMARY) { Updater.install(this) }
                else RowButton("Suchen", enabled = Updater.state !is Updater.State.Checking && Updater.state !is Updater.State.Downloading) { Updater.check(this, manual = true) }
            }
            "workshop" -> RowButton("Öffnen") { workshop = true }
            "web_block_off" -> RowButton("Alle blockieren") { Settings.set("web_block_off", ""); WebBlock.configure(this); tick++ }
            "web_marks_clear" -> RowButton(Ui.word("delete", "Löschen"), BtnKind.DANGER) { askClear("marks") }
            "web_history_clear" -> RowButton(Ui.word("delete", "Löschen"), BtnKind.DANGER) { askClear("history") }
            "web_cookies_clear" -> RowButton(Ui.word("delete", "Löschen"), BtnKind.DANGER) { askClear("cookies") }
        }
    }

    private fun askClear(what: String) {
        asking = when (what) {
            "marks" -> Ask("Gemerkte Markierungen löschen?", "Die Markierungen aller Webseiten in allen Notizbüchern auf diesem Gerät gehen. Was gerade auf einer Seite markiert ist, bleibt bis zum Neuladen.", "Löschen", true) {
                uniffi.n0te_ffi.webMarksForget(WebMarks.dir(this), null, null); toast("Gemerkte Markierungen gelöscht")
            }
            "history" -> Ask("Verlauf löschen?", "Die Liste der besuchten Seiten auf diesem Gerät geht. Lesezeichen bleiben.", "Löschen", true) { Browser.clearHistory(); toast("Verlauf gelöscht") }
            else -> Ask("Cookies & Anmeldungen löschen?", "Webseiten melden dich ab und vergessen, was sie auf diesem Gerät gespeichert haben.", "Löschen", true) { Browser.clearData(this); toast("Cookies und Anmeldungen gelöscht") }
        }
    }

    fun toast(text: String) = android.widget.Toast.makeText(this, text, android.widget.Toast.LENGTH_SHORT).show()

    // --- right: why -------------------------------------------------------------------------

    @Composable
    private fun WhySide() {
        val shape = Rows.shape(24f)
        Column(Modifier.fillMaxSize().clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape).verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 22.dp)) {
            val e = SettingsPick.key?.let { SettingsModel.entry(it) }
            val adhoc = SettingsPick.adhoc
            when {
                area == "devices" && device != null -> DeviceWhy(this@SettingsActivity, device!!)
                e != null -> WhyFor(e)
                adhoc != null -> WhyBody(adhoc.first, adhoc.second)
                else -> {
                    val a = SettingsModel.areas.firstOrNull { it.id == area }
                    if (a != null) {
                        GlyphIcon(glyph(a.icon), Ui.Red, 40.dp)
                        Text(a.name, color = Ui.Chalk, fontSize = 19.sp, fontWeight = FontWeight.Bold, fontFamily = Voice.titleFont, modifier = Modifier.padding(top = 16.dp))
                        Text(a.about, color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.5.sp, lineHeight = 21.sp, modifier = Modifier.padding(top = 9.dp))
                        Text("Tippe auf eine Zeile: hier steht, was sie tut, und du kannst sie gleich ändern.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(top = 18.dp))
                    }
                }
            }
        }
    }

    /** What [e] does and its choices big. */
    @Composable
    fun WhyFor(e: FfiSettingsEntry) {
        @Suppress("UNUSED_VARIABLE") val t = tick
        val key = e.key
        val raw = SettingsModel.raw(key) ?: ""
        val button = when (key) { "pen_button" -> 1; "pen_button2" -> 2; "pen_eraser_end" -> 3; else -> 0 }
        val help = e.help + extraHelp(key)
        val badge: @Composable () -> Unit = { RowBadge(button, true) }
        WhyBody(if (key == "spacing") sliderName(e) else e.name, help, lead = if (button > 0) badge else null, key = key.takeIf { SettingsModel.syncs(e) }) {
            when (e.kind) {
                "switch" -> ChoiceTiles(listOf(Triple("1", "An", null), Triple("0", "Aus", null)), raw) { set(key, it) }
                "select", "segments" -> {
                    val icons = if (button > 0) mapOf("erase" to Glyph.ERASER, "mark" to Glyph.MARKER, "select" to Glyph.LASSO, "laser" to Glyph.LASER, "none" to Glyph.CLOSE) else emptyMap()
                    val words = if (button > 0) mapOf("laser" to "Laser") else emptyMap()
                    if (button > 0) Text("Was soll sie tun?", color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
                    ChoiceTiles(SettingsModel.choices(e).map { (v, l) -> Triple(v, words[v] ?: l, icons[v]) }, raw) { set(key, it) }
                }
                "counter" -> {
                    val minus = SettingsModel.step(raw, -1, e.min, e.max, e.step)
                    val plus = SettingsModel.step(raw, 1, e.min, e.max, e.step)
                    RowCounter(SettingsModel.shown(e, raw), onMinus = minus?.let { { set(key, it) } }, onPlus = plus?.let { { set(key, it) } })
                }
                "text" -> TextEditor(key)
                "button" -> ButtonFor(key)
                "next" -> Btn("Öffnen") { go(e.area, key) }
                else -> {}
            }
        }
    }

    /** What the app knows right now beyond the index's sentence. */
    private fun extraHelp(key: String): String = when (key) {
        "handwriting_search" -> "\n\n" + when (Handwriting.state) {
            Handwriting.State.READY -> "Die Erkennung ist geladen und läuft offline."
            Handwriting.State.LOADING -> "Die Erkennung lädt gerade (etwa 20 MB, einmalig) …"
            Handwriting.State.FAILED -> "Laden fehlgeschlagen: ${Handwriting.error ?: "unbekannt"}. Zum erneuten Versuch aus- und einschalten."
            else -> "Beim Einschalten lädt sie einmal über WLAN."
        }
        "update_check" -> "\n\nDie APK im Release muss mit demselben Schlüssel signiert sein wie diese App, sonst lehnt Android das Update ab."
        "pen_id" -> PenNow.deviceName.takeIf { it.isNotEmpty() }?.let { "\n\nErkannt als „$it“." } ?: "\n\nHalte deinen Stift über den Bildschirm, dann erkennt n0te ihn."
        else -> ""
    }

    /** Typing a short text (names, the start page, the repo, the token). */
    @Composable
    private fun TextEditor(key: String) {
        var text by remember(key) { mutableStateOf(when (key) { "pen_id" -> PenNow.device?.let { PenNow.names()[it] } ?: ""; else -> SettingsModel.raw(key) ?: "" }) }
        val hint = when (key) {
            "person_name" -> "z. B. Alex"; "display_name" -> "z. B. Tablet"; "pen_id" -> "Mein Stift"; "web_home" -> "https://…"
            "update_repo" -> "besitzer/repo"; "update_token" -> "github_pat_…"; else -> ""
        }
        val save = {
            when (key) {
                "web_home" -> {
                    if (text.isBlank()) { set(key, ""); toast("Startseite: die Suchseite") }
                    else uniffi.n0te_ffi.browserHomePage(text)?.let { u -> text = u; set(key, u); toast("Startseite gespeichert") } ?: toast("Keine Webadresse")
                }
                else -> { set(key, text); toast("Gespeichert") }
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (key == "pen_id" && PenNow.device == null) return@Column
            if (key == "update_token") SecretField(text, hint) { text = it } else Field(text, hint, mono = key == "update_repo") { text = it }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Speichern", BtnKind.PRIMARY) { save() }
                if (key == "web_home" && Settings.webHome.isNotEmpty()) Btn("Die Suchseite", BtnKind.QUIET) { text = ""; set(key, ""); toast("Startseite: die Suchseite") }
            }
            if (key == "person_name") Text(PersonName.PRIVACY, color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
        }
    }

    /** A field whose text shows as dots until the eye is tapped. */
    @Composable
    private fun SecretField(value: String, hint: String, onChange: (String) -> Unit) {
        var show by remember { mutableStateOf(false) }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(Modifier.weight(1f).clip(Rows.field).background(Ui.Black).border(1.dp, Ui.Border, Rows.field).padding(horizontal = 14.dp, vertical = 12.dp)) {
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

    // --- Zurücksetzen -----------------------------------------------------------------------

    /** The settings of this area (and its topics) that hold a value of their own. */
    private fun resettable(): List<FfiSettingsEntry> =
        SettingsModel.entries.filter { it.area == area && it.kind in SettingsModel.VALUE_KINDS && SettingsModel.changed(it.key) }

    private fun askReset(list: List<FfiSettingsEntry>) {
        val name = SettingsModel.areas.firstOrNull { it.id == area }?.name ?: ""
        asking = Ask("„$name“ zurücksetzen?", "${list.size} ${if (list.size == 1) "Einstellung bekommt ihre Vorgabe" else "Einstellungen bekommen ihre Vorgaben"} zurück. Jede Änderung kannst du auf der Startseite einzeln rückgängig machen.", "Zurücksetzen", true) {
            var again = false
            list.forEach { e ->
                val old = SettingsModel.raw(e.key) ?: return@forEach
                SettingsModel.reset(this, e.key)
                val now = SettingsModel.raw(e.key) ?: return@forEach
                if (old != now) SettingsModel.record(e.key, old, now, SettingsModel.shown(e, old), SettingsModel.shown(e, now))
                if (e.key == "plain_first") again = true
            }
            // pkg G: one tap on "Rückgängig" takes back one setting, not all of these.
            if (list.size > 1) Together.note = Together.note?.copy(undo = null)
            if (again) recreate()
        }
    }

    @Composable
    private fun AskDialog(a: Ask) {
        androidx.compose.ui.window.Dialog(onDismissRequest = { asking = null }) {
            N0teType {
                Column(Modifier.width(440.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Heading(a.title, 22.sp)
                    Text(a.text, color = Ui.Muted, fontSize = 14.sp, lineHeight = 20.sp)
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Btn("Abbrechen", BtnKind.QUIET) { asking = null }
                        Spacer(Modifier.weight(1f))
                        Btn(a.yes, if (a.danger) BtnKind.DANGER else BtnKind.PRIMARY) { asking = null; a.run(); tick++ }
                    }
                }
            }
        }
    }

    // --- the start page ---------------------------------------------------------------------

    /** Something wants a look (the heading says so). */
    private fun attention(): Boolean = SyncHub.startError != null || lamps().any { it.state == 2 }

    /** A lamp: icon, what, how it is, 0 off / 1 fine / 2 look here; where tapping goes. */
    private class Lamp(val glyph: Glyph, val label: String, val value: String, val state: Int, val goes: String)

    private fun lamps(): List<Lamp> {
        val devs = SyncHub.devices
        val d = devs.firstOrNull { it.online } ?: devs.firstOrNull()
        val devices = when {
            SyncHub.engine == null -> Lamp(Glyph.LAPTOP, "Sync", if (SyncHub.startError != null) "Startet nicht" else "Startet …", if (SyncHub.startError != null) 2 else 0, "devices")
            d == null -> Lamp(Glyph.LAPTOP, "Laptop", if (SyncHub.devicesKnown) "Noch keins" else "…", 0, "devices")
            else -> Lamp(Glyph.LAPTOP, d.name, if (d.online) "Verbunden" else "Nicht da", if (d.online) 1 else 0, "devices")
        }
        val accounts = CloudUi.status?.optJSONArray("accounts")
        var last = 0L
        var anyBackup = false
        if (accounts != null) for (i in 0 until accounts.length()) accounts.optJSONObject(i)?.let { a -> if (a.optBoolean("backup")) { anyBackup = true; last = maxOf(last, a.optLong("last_backup")) } }
        val backup = when {
            accounts == null || accounts.length() == 0 -> Lamp(Glyph.CLOUD, "Letztes Backup", "Keine Cloud", 0, "cloud")
            !anyBackup -> Lamp(Glyph.CLOUD, "Letztes Backup", "Aus", 0, "cloud")
            last == 0L -> Lamp(Glyph.CLOUD, "Letztes Backup", "Noch keins", 2, "cloud")
            else -> {
                val day = SettingsModel.whenText((last * 1000).toULong()).replaceFirstChar { it.uppercase() }
                val clock = java.text.SimpleDateFormat("HH:mm", java.util.Locale.GERMANY).format(java.util.Date(last * 1000))
                Lamp(Glyph.CLOUD, "Letztes Backup", "$day, $clock", if (System.currentTimeMillis() / 1000 - last < 3 * 86_400) 1 else 2, "cloud")
            }
        }
        val (who, lit) = FriendsLogic.lamp(Friends.over)
        val friends = Lamp(Glyph.PEOPLE, "${Ui.word("friends", "Freunde")} online", who, if (lit) 1 else 0, "friends")
        val version = Updater.current(this)
        val update = when (val st = Updater.state) {
            is Updater.State.UpToDate -> Lamp(Glyph.DOWN, "n0te $version", "Aktuell", 1, "about")
            is Updater.State.Ready -> Lamp(Glyph.DOWN, "n0te $version", "${st.release.version} bereit", 2, "about")
            is Updater.State.Downloading -> Lamp(Glyph.DOWN, "n0te $version", "Lädt ${st.release.version}", 1, "about")
            is Updater.State.Checking -> Lamp(Glyph.DOWN, "n0te $version", "Sucht …", 0, "about")
            else -> Lamp(Glyph.DOWN, "n0te $version", "Nicht geprüft", 0, "about")
        }
        return listOfNotNull(devices, backup, friends.takeIf { Friends.shipped }, update)
    }

    @Composable
    private fun StartPage() {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val two = maxWidth < 560.dp
            val stacked = maxWidth < 760.dp
            Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
                lamps().chunked(if (two) 2 else 4).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { line.forEach { l -> LampCard(l, Modifier.weight(1f)) } }
                }
                DesignStrip(two)
                if (stacked) { Often(); Recent() }
                else Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                    Box(Modifier.weight(1f)) { Often() }
                    Box(Modifier.weight(1f)) { Recent() }
                }
            }
        }
    }

    @Composable
    private fun LampCard(l: Lamp, modifier: Modifier) {
        Column(modifier.height(118.dp).settingsBox().clickable { if (l.goes == "friends") startActivity(android.content.Intent(this, FriendsActivity::class.java)) else go(l.goes) }.padding(horizontal = 17.dp, vertical = 16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(l.glyph, Ui.Chalk, 22.dp)
                Spacer(Modifier.weight(1f))
                // Green: fine (the one colour that means "in order" everywhere); the accent: look here.
                if (l.state > 0) Box(Modifier.size(9.dp).clip(CircleShape).background(if (l.state == 1) Color(0xFF3DDC84) else Ui.Red))
            }
            Spacer(Modifier.weight(1f))
            Text(l.label, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(l.value, color = Ui.Chalk, fontSize = 15.5.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }

    @Composable
    private fun DesignStrip(two: Boolean) {
        val now = Ui.theme
        val four = (listOf(now) + Themes.all.filter { it.id != now.id }).take(4)
        Column(Modifier.fillMaxWidth().settingsBox().padding(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                CardTitle("Design", Modifier.weight(1f))
                Row(Modifier.clip(RoundedCornerShape(8.dp)).clickable { go("design") }.padding(4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Alle ${Themes.all.size}", color = Ui.Muted, fontSize = 14.sp)
                    GlyphIcon(Glyph.FORWARD, Ui.Muted, 15.dp)
                }
            }
            four.chunked(if (two) 2 else 4).forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    line.forEach { t -> DesignTile(t, t.id == now.id, Modifier.weight(1f)) }
                    repeat((if (two) 2 else 4) - line.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }

    @Composable
    private fun DesignTile(t: Theme, on: Boolean, modifier: Modifier) {
        Column(modifier.clickable(enabled = !on) { applyTheme(t) }, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val shape = RoundedCornerShape(minOf(t.style.card, 16f).dp)
            Column(
                Modifier.fillMaxWidth().height(96.dp).clip(shape).background(Color(t.bg)).border(if (on) 2.dp else 1.dp, if (on) Ui.Red else Ui.Border, shape).padding(12.dp),
                verticalArrangement = Arrangement.SpaceBetween,
            ) {
                Text("Aa", color = Color(t.fg), fontSize = 21.sp, fontFamily = Type.of(t.look.fontHeading), fontWeight = FontWeight.Bold)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val r = RoundedCornerShape(minOf(t.style.button, 7f).dp)
                    Box(Modifier.width(34.dp).height(14.dp).clip(r).background(Color(t.accent)))
                    Box(Modifier.weight(1f).height(14.dp).clip(r).background(Color(t.surface)))
                }
            }
            Text(t.name, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.8f), fontSize = 13.5.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }

    @Composable
    private fun Often() {
        val list = SettingsModel.often(4)
        SettingCard("Oft gebraucht", rows = list.map { e ->
            @Composable { EntryRow(e, lead = { GlyphIcon(glyph(SettingsModel.areas.firstOrNull { it.id == e.area }?.icon ?: ""), Ui.Muted, 18.dp) }) }
        })
    }

    @Composable
    private fun Recent() {
        val changes = SettingsModel.changes().take(6)
        Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
            SettingCard("Zuletzt geändert", rows = if (changes.isEmpty()) listOf(@Composable { SettingRow("Noch nichts geändert") }) else changes.mapIndexed { i, c ->
                @Composable {
                    val name = if (c.key == "theme") "Design" else SettingsModel.entry(c.key)?.name ?: c.key
                    SettingRow(name, sub = "${c.was} › ${c.now}, ${SettingsModel.whenText(c.at)}", onPick = { goTo(c.key) }) {
                        Box(Modifier.size(36.dp).clip(CircleShape).clickable { if (SettingsModel.undo(this@SettingsActivity, i)) recreate(); tick++ }, contentAlignment = Alignment.Center) {
                            GlyphIcon(Glyph.UNDO, Ui.Red, 20.dp)
                        }
                    }
                }
            })
            Text("Etwas verstellt? Der Pfeil macht genau diese eine Änderung rückgängig.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 19.sp, modifier = Modifier.padding(horizontal = 4.dp))
        }
    }

    // --- search -----------------------------------------------------------------------------

    private fun search(): uniffi.n0te_ffi.FfiSettingsFound {
        val hidden = SettingsModel.entries.filter { !SettingsModel.shows(it) }.map { it.key }
        return uniffi.n0te_ffi.settingsSearch(query, SettingsModel.PLATFORM, false, hidden)
    }

    @Composable
    private fun Found(found: uniffi.n0te_ffi.FfiSettingsFound = search()) {
        if (found.hits.isNotEmpty()) SettingCard("Einstellungen", rows = found.hits.mapNotNull { h ->
            val e = SettingsModel.entry(h.key) ?: return@mapNotNull null
            @Composable {
                val title = buildAnnotatedString {
                    val n = e.name
                    if (h.markStart in 0 until h.markEnd && h.markEnd <= n.length) {
                        append(n.substring(0, h.markStart))
                        withStyle(SpanStyle(color = Ui.Red)) { append(n.substring(h.markStart, h.markEnd)) }
                        append(n.substring(h.markEnd))
                    } else append(n)
                }
                EntryRow(e, title = title, sub = e.path, found = true)
            }
        })
        if (found.help.isNotEmpty()) SettingCard("Hilfe", rows = found.help.map { q ->
            @Composable { SettingRow(q.question, sub = q.answer, onPick = { goTo(q.goes) }) { GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp) } }
        })
        if (found.hits.isEmpty() && found.help.isEmpty()) Text("Nichts gefunden. Versuch ein anderes Wort.", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.padding(horizontal = 4.dp))
        Text("Die Suche kennt auch andere Wörter: „löschen“, „Gummi“ oder „wegmachen“ finden dasselbe. Ändern kannst du gleich hier.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 19.sp, modifier = Modifier.padding(horizontal = 4.dp))
    }

    // --- pieces of their own (blocks) ---------------------------------------------------------

    @Composable
    private fun Block(e: FfiSettingsEntry) {
        when (e.key) {
            "devices" -> DevicesBlock(this, tick) { tick++ }
            "together" -> TogetherCard()
            "friends" -> FriendsBlock(this)
            "cloud" -> {
                LaunchedEffect(Unit) { CloudUi.error = null; CloudUi.refresh() }
                Column(verticalArrangement = Arrangement.spacedBy(18.dp)) { CloudSection(this@SettingsActivity) }
            }
            "theme" -> DesignPicker(decor = false) { t -> applyTheme(t) }
            "folder_design_block" -> FolderDesigns()
            "toolbar" -> { BarsList { barEdit = it ?: "" }; barEdit?.let { b -> BarEditorDialog(b.ifEmpty { null }) { barEdit = null; tick++ } } }
            "bar_rules" -> Column(verticalArrangement = Arrangement.spacedBy(18.dp)) { RulesCards { Settings.setBars(it) } }
            "laser_look" -> Column(Modifier.fillMaxWidth().settingsBox().padding(18.dp)) { LaserLookPicker { tick++ } }
            "pen_test" -> if (inline && !wide) PenPane(Modifier.fillMaxWidth(), fill = false)
            "hold_settings" -> HoldPiece()
            "format_picker" -> Column(Modifier.fillMaxWidth().settingsBox().padding(18.dp)) {
                val (w, h) = Settings.newSize
                FormatPicker(w, h) { nw, nh -> Settings.setNewSize(nw, nh); tick++ }
            }
            "web_reading_block" -> ReadingBlock()
            "video_downloads" -> VideoBlock()
            "web_quick_list" -> QuickList()
            "news_list" -> News()
            "licenses_list" -> Licenses()
            "test_mode_block" -> TestModeCard(this, tick) { tick++ }
            "measure_block" -> Measure()
            // Pieces drawn elsewhere: pairing in the device list, the own design in the picker,
            // the cloud's parts in its section.
            else -> {}
        }
    }

    /** Einstellungen › Finger & Gesten › Kacheln und Vorschau: package M's piece (Karte, Leiste
     * oder Ring, the tiles and their order, the pen, tried on its preview). */
    @Composable
    private fun HoldPiece() {
        HoldSettings()
    }

    /** "Was überall gleich ist" and "Zusammenarbeit" (pkg G, Geraete6). */
    @Composable
    private fun TogetherCard() {
        Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
            SettingCard("Was überall gleich ist", rows = remember { uniffi.n0te_ffi.togetherTopics(false) }.map { t ->
                @Composable {
                    SettingRow(t.name, sub = t.note.ifEmpty { null }, lead = { GlyphIcon(glyph(t.icon), Ui.Muted, 20.dp) }, under = slim) {
                        RowSegments(listOf("Überall gleich", "Je Gerät"), if (Together.topicSame(t.id)) 0 else 1, width = 232.dp) { i -> Together.setTopic(t.id, i == 0) }
                    }
                }
            })
            SettingCard("Zusammenarbeit", rows = listOf(
                @Composable { SettingRow("Anbieten, hier weiterzumachen", lead = { GlyphIcon(Glyph.SWAP, Ui.Muted, 20.dp) }) { RowSwitch(Together.state.continueOffer) { Together.setContinue(it) } } },
                @Composable { SettingRow("Kopiertes auf allen Geräten einfügen", lead = { GlyphIcon(Glyph.COPY, Ui.Muted, 20.dp) }) { RowSwitch(Together.state.clipEverywhere) { Together.setClipEverywhere(it) } } },
            ))
            Row(Modifier.padding(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(Glyph.INFO, Ui.Muted, 17.dp)
                Text("Änderst du etwas, das überall gleich ist, siehst du kurz „Gilt auf ${maxOf(SyncHub.devices.size + 1, 2)} Geräten“ mit Rückgängig.", color = Ui.Muted, fontSize = 13.5.sp, lineHeight = 19.sp)
            }
        }
    }

    /** Explains a row that isn't in the index (the browser's reading, the cloud's own rows). */
    private fun why(title: String, help: String) { SettingsPick.key = "adhoc:$title"; SettingsPick.adhoc = title to help }

    @Composable
    private fun ReadingBlock() {
        @Suppress("UNUSED_VARIABLE") val t = tick
        val look = uniffi.n0te_ffi.webReaderLook(Settings.webReaderLook)
        val setLook = { change: String -> Settings.set("web_reader_look", uniffi.n0te_ffi.webReaderLookWith(look.key, change).key); tick++ }
        val lookHelp = "Das Buch in der Adressleiste zeigt Artikel ruhig und sauber, in n0tes Schrift und Farben."
        SettingCard("Leseansicht", rows = listOf(
            @Composable { AdhocRow("Schriftgröße", lookHelp) { RowCounter("${look.px} px", onMinus = if (look.size > 0u) ({ setLook("smaller") }) else null, onPlus = if (look.size + 1u < look.steps) ({ setLook("bigger") }) else null) } },
            @Composable { AdhocRow("Schrift", lookHelp) { RowSelect(ReaderLabels.fonts, look.font) { setLook(it) } } },
            @Composable { AdhocRow("Breite", lookHelp) { RowSelect(ReaderLabels.widths, look.width) { setLook(it) } } },
            @Composable { AdhocRow("Farben", lookHelp) { RowSelect(ReaderLabels.themes, look.theme) { setLook(it) } } },
        ))
        val speeds = uniffi.n0te_ffi.webSaySpeeds()
        val speed = speeds.minByOrNull { kotlin.math.abs(it - Settings.webSaySpeed) } ?: 1f
        SettingCard("Vorlesen und Nachschlagen", rows = listOf(
            @Composable {
                AdhocRow("Vorlese-Tempo", "Mit den Stimmen des Tablets (Android-Sprachausgabe), auf dem Gerät; die Stimme wählst du beim Vorlesen.") {
                    RowSelect(speeds.map { SettingsModel.num(it) to uniffi.n0te_ffi.webSaySpeedLabel(it) }, SettingsModel.num(speed)) { v -> v.toFloatOrNull()?.let { Settings.set("web_say_speed", it) }; tick++ }
                }
            },
            @Composable {
                AdhocRow("Nachschlagen", "Fragt Wikipedia und Wiktionary direkt, nur wenn du „Nachschlagen“ tippst – kein n0te-Server.") {
                    RowSwitch(Settings.webLookup) { Settings.set("web_lookup", it); tick++ }
                }
            },
        ))
        val translateHelp = "Auf dem Tablet (ML Kit): jedes Sprachpaket einmal von Google, danach ohne Internet – der Text verlässt das Tablet nicht."
        SettingCard("Übersetzen", rows = listOf(
            @Composable {
                AdhocRow("Übersetzen in", translateHelp) {
                    RowSelect(uniffi.n0te_ffi.webTranslateLangs().take(12).map { it.code to it.name }, Settings.webTranslateTo) { Settings.set("web_translate_to", it); tick++ }
                }
            },
            @Composable { Column(Modifier.padding(vertical = 8.dp)) { Text("Sprachpakete auf dem Tablet", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = Rows.SIDE)); TranslatePacks(tick) { tick++ } } },
        ))
    }

    /** A row outside the index: its why is [help]. */
    @Composable
    private fun AdhocRow(name: String, help: String, sub: String? = null, control: @Composable () -> Unit) {
        val key = "adhoc:$name"
        val picked = SettingsPick.key == key
        SettingRow(name, picked, sub = sub, onPick = { if (picked && inline) SettingsPick.clear() else why(name, help) }, control = control)
        if (picked && inline) Column(Modifier.fillMaxWidth().background(Rows.picked).padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 18.dp)) { WhyBody(name, help) }
    }

    @Composable
    private fun VideoBlock() {
        LaunchedEffect(Unit) { VideoDl.refresh(this@SettingsActivity) }
        @Suppress("UNUSED_VARIABLE") val redraw = VideoDl.tick + tick
        val st = VideoDl.status
        val tools = VideoDl.tools
        val line = listOfNotNull(
            "yt-dlp " + (st?.version ?: "nicht geladen"),
            if (st?.qjs == true) "QuickJS-ng (in n0te)" else "QuickJS-ng fehlt",
            st?.bytes?.takeIf { it > 0 }?.let { "belegt " + uniffi.n0te_ffi.ytdlpSizeText(it.toULong()) },
        ).joinToString(" · ")
        val toolHelp = "„Video herunterladen“ im ⋮ des Browsers: Videos offline, für Notizen zum Video. yt-dlp kommt direkt von seinen Machern auf GitHub, nicht von n0te; es wird wöchentlich geprüft und wenn eine Seite sich geändert hat. Bild und Ton fügt Android selbst zusammen."
        val root = N0te.root.absolutePath
        val sync = uniffi.n0te_ffi.videoSyncGet(root)
        val rows = mutableListOf<@Composable () -> Unit>(
            @Composable {
                AdhocRow("yt-dlp", toolHelp, sub = if (tools != null) (if (tools.second > 0) "Wird geladen … ${tools.first * 100 / tools.second} %" else "Wird geladen …") else line) {
                    if (tools != null) RowButton("Abbrechen", BtnKind.QUIET) { VideoDl.stopTools() }
                    else RowButton(if (st?.ready == true) "Aktualisieren" else "Laden") { VideoDl.loadTools() }
                }
            },
        )
        if ((st?.bytes ?: 0L) > 0L && tools == null) rows += @Composable { AdhocRow("yt-dlp entfernen", toolHelp) { RowButton("Entfernen", BtnKind.QUIET) { VideoDl.removeTools() } } }
        rows += @Composable {
            AdhocRow("Qualität beim Herunterladen", "Womit „Video herunterladen“ beginnt.") {
                RowSelect(uniffi.n0te_ffi.ytdlpQualities().map { it[0] to it[1] }, Settings.videoQuality) { Settings.set("video_quality", it); tick++ }
            }
        }
        rows += @Composable {
            AdhocRow("Videos abgleichen und sichern", "Welche Videodateien zu deinen anderen Geräten und in die Cloud gehen. Notizen und Adressen gleichen sich immer ab; Gäste bekommen nie Videodateien.") {
                RowSelect(uniffi.n0te_ffi.videoSyncOptions().map { it[0] to it[1] }, sync) { uniffi.n0te_ffi.videoSyncSet(root, it); tick++ }
            }
        }
        SettingCard("Herunterladen", rows = rows)
    }

    @Composable
    private fun QuickList() {
        @Suppress("UNUSED_VARIABLE") val t = tick + Browser.came
        val tiles = Browser.quickAll()
        SettingCard("", rows = if (tiles.isEmpty()) listOf(@Composable { SettingRow("Noch keine", sub = "⋮ → „Zum Schnellzugriff …“ auf einer Seite") }) else tiles.map { q ->
            @Composable {
                SettingRow(q.title, sub = "${WebLinks.shown(q.url)} · ${QuickFit.scopeLabel(q.scope, q.label)}") {
                    Box(Modifier.size(36.dp).clip(CircleShape).clickable { Browser.unpin(q.key); tick++ }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 13.dp) }
                }
            }
        })
    }

    @Composable
    private fun News() {
        Changelog.all.forEachIndexed { i, e ->
            Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
                CardTitle("Version ${e.version} · ${e.date}" + if (i == 0) " · neueste" else "", Modifier.padding(start = 4.dp))
                Column(Modifier.fillMaxWidth().settingsBox().padding(horizontal = Rows.SIDE, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Heading(e.title, 19.sp)
                    e.items.forEach { ChangeItem(it) }
                }
            }
        }
    }

    private fun licenses(): List<String> = runCatching { assets.list("licenses")?.sorted().orEmpty() }.getOrDefault(emptyList())

    @Composable
    private fun Licenses() {
        val files = licenses()
        SettingCard("Schriften (SIL Open Font License)", rows = files.map { f ->
            @Composable {
                val name = f.removeSuffix(".txt").removeSuffix("-OFL").replace(Regex("([a-z])([A-Z])"), "$1 $2")
                AdhocRow(name, runCatching { assets.open("licenses/$f").bufferedReader().use { it.readText() } }.getOrDefault("")) { RowNext("") }
            }
        })
    }

    @Composable
    private fun Measure() {
        SettingCard("", rows = listOf(
            @Composable { AdhocRow("Schreib-Verzögerung", "Wie schnell die Schrift dem Stift folgt, gemessen auf diesem Tablet.") { RowButton("Testen") { startActivity(android.content.Intent(this, InkSpikeActivity::class.java)) } } },
            @Composable { AdhocRow("Rechentempo", "Wie schnell dieses Tablet die Seiten rechnet.") { RowButton("Messen", BtnKind.QUIET) { startActivity(android.content.Intent(this, MainActivity::class.java)) } } },
            @Composable { SettingRow("Dieses Tablet", sub = "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL} · Android ${android.os.Build.VERSION.RELEASE}") },
        ))
    }

    /** Über n0te's head: the wordmark and the version. */
    @Composable
    private fun AboutHead() {
        val version = runCatching { packageManager.getPackageInfo(packageName, 0).versionName }.getOrNull() ?: "?"
        Row(Modifier.fillMaxWidth().settingsBox().padding(horizontal = Rows.SIDE, vertical = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Wordmark(cell = 3.dp)
            Text("Version $version", color = Ui.Muted, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 16.dp))
        }
    }

    /**
     * How far a jump from the outline zooms in: a screen (the tablet's shape) with pages far
     * zoomed out (dashed, as before the jump) and the page jumped to at the top as big as [want]
     * makes it (core jump_zoom).
     */
    @Composable
    private fun JumpZoomSample(want: Float, modifier: Modifier) {
        val accent = Ui.Red; val border = Ui.Border; val muted = Ui.Muted; val elevated = Ui.Elevated
        androidx.compose.foundation.Canvas(modifier.clip(RoundedCornerShape(8.dp)).background(elevated)) {
            val sw = size.width; val sh = size.height
            val pad = 10.dp.toPx()
            val fit = minOf((sw - 2 * pad) / 595f, (sh - 2 * pad) / 842f)
            val far = 0.25f * fit
            val k = uniffi.n0te_ffi.jumpZoom(want, sw - 2 * pad, sh - 2 * pad, 595f, 842f, far)
            val pw = 595f * k; val ph = 842f * k
            val dash = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(6f, 5f))
            val fw = 595f * far; val fh = 842f * far
            var y = pad
            while (y < sh) {
                drawRect(muted, androidx.compose.ui.geometry.Offset((sw - fw) / 2, y), androidx.compose.ui.geometry.Size(fw, fh), style = androidx.compose.ui.graphics.drawscope.Stroke(1.dp.toPx(), pathEffect = dash))
                y += fh + 6.dp.toPx()
            }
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
}

/** Which row is picked (index rows by key; rows of their own carry their sentence), shared with CloudSettings. */
object SettingsPick {
    var key by mutableStateOf<String?>(null)
    var adhoc by mutableStateOf<Pair<String, String>?>(null)
    /** The why shows under the row (no right column for it). */
    var inline = false
    fun clear() { key = null; adhoc = null }
    /** A row of its own picked: [title] and what it does. */
    fun pick(title: String, help: String) {
        val k = "adhoc:$title"
        if (key == k && inline) clear() else { key = k; adhoc = title to help }
    }
}
