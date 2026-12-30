package dev.backplane.mobile

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

// The Power and 3D models panels on the phone (DataMgmt.kt hosts them) and the hub's maps over the plot (DataViewer.kt), as the desktop draws them
// (native/gpui/src/screens/mgmt_power.rs, mgmt_models.rs, netmap.rs). What they say is worked out in PowerModel.kt; the numbers are the hub's.

/** What is open in the Power panel and the map on show: kept over a change of tab, so a case picked beside the board is on the schematic too. */
object PowerState {
    /** "net", "ref" or "case", and its name */
    var sel by mutableStateOf<Pair<String, String>?>(null)
    var want by mutableStateOf<Power.Want?>(null); private set
    private var plain by mutableStateOf<NetMap?>(null)
    /** how the board warms, over the temperature's map while it is on; `way` is how far the bar is, 0 to 1 */
    var film by mutableStateOf<HeatFilm?>(null); private set
    var filming by mutableStateOf(false); private set
    var way by mutableStateOf(0.0)
    var playing by mutableStateOf(false)
    var speed by mutableStateOf(1.0)
    private val played by derivedStateOf { val f = film; val m = plain; if (f != null && m?.kind == "temperature") f.over(m) else null }
    val map: NetMap? get() = played ?: plain
    var asking by mutableStateOf(false); private set
    var said by mutableStateOf("")
    /** the board they are of, by its digest */
    var board = ""
    private var of: JSONObject? = null
    /** the entry pressed while the hub was still working it out: shown when it is ready, unless something else is looked at first */
    var next by mutableStateOf("")
    fun clearMap() { next = ""; want = null; plain = null; asking = false; of = null; closeFilm() }
    fun closeFilm() { film = null; filming = false; playing = false; way = 0.0; filmAsk++ }
    private var filmAsk = 0
    fun clear() { clearMap(); sel = null; said = "" }
    /** A press on a map's button: that map, or none when it is the one on. */
    suspend fun toggle(w: Power.Want, d: JSONObject) { next = ""; closeFilm(); if (want == w) { clearMap(); return }; want = w; ask(d) }
    /** The panel's data came anew: the map is asked for again (the one on show stays until then), or goes when what it is of has gone. */
    suspend fun follow(d: JSONObject) { val w = want ?: return; if (of === d || (w.case.isNotEmpty() && Power.working(d))) return; if (!Power.has(d, w)) { clearMap(); return }; ask(d)
        if ((film?.of ?: return) != Power.str(d.optJSONObject("thermal"), "id")) askFilm() }
    /** The film over the temperature's map, or away with it. `still`: it opens at its end and waits (the system asks for no motion). */
    suspend fun film(d: JSONObject, still: Boolean) {
        next = ""
        if (film != null || filming) { closeFilm(); return }
        val w = Power.Want("", "", "temperature")
        filming = true
        if (want != w) { want = w; ask(d); if (want != w || !filming) return }
        if (!askFilm()) return
        way = if (still) 1.0 else 0.0; playing = !still
    }
    private suspend fun askFilm(): Boolean {
        val n = ++filmAsk
        filming = true; said = ""
        val r = runCatching { DataClient.powerFilm() }
        if (n != filmAsk) return false
        filming = false
        val f = r.getOrNull()?.let { HeatFilm.read(it) }
        if (f == null) { closeFilm(); r.exceptionOrNull()?.let { said = Tr.t(it.message ?: "") }; return false }
        film = f; return true
    }
    /** Play or stop; at its end it starts over. */
    fun play() { if (!playing && way >= 1) way = 0.0; playing = !playing }
    fun step(seconds: Double) { way = minOf(1.0, way + seconds / HeatFilm.PLAYS * speed); if (way >= 1) playing = false }
    private suspend fun ask(d: JSONObject) {
        val w = want ?: return
        of = d; asking = true; said = ""
        val r = runCatching { DataClient.powerMap(w.net, w.case, w.kind) }
        if (want != w || of !== d) return
        asking = false
        r.onSuccess { v -> plain = NetMap.read(v) }.onFailure { clearMap(); said = Tr.t(it.message ?: "") }
    }
}

/** A colour of the hub's tones; `plain` for none. */
@Composable private fun ink(tone: String, plain: Color): Color = when (tone) { "ok" -> dok; "warn" -> dwarn; "bad" -> dcs.error; "faint" -> dfaint; "dim" -> dcs.onSurfaceVariant; else -> plain }
@Composable private fun Say(t: String, c: Color = dcs.onSurfaceVariant) = DText(t, c, 12)
/** A section's title and its buttons. */
@Composable private fun Head(title: String, buttons: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().background(dcs.surfaceVariant).padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        DText(title, dcs.onSurfaceVariant, 12, Modifier.weight(1f), bold = true, lines = 2)
        buttons()
    }
    DLine()
}
@Composable private fun Detail(tag: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth().background(dcs.surfaceVariant).padding(start = 20.dp, end = 12.dp, top = 8.dp, bottom = 8.dp).testTag(tag), verticalArrangement = Arrangement.spacedBy(4.dp), content = content)
    DLine()
}
/** A pressed row and its accent at the edge. */
@Composable private fun Press(on: Boolean, tag: String, click: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).background(if (on) dcs.surfaceVariant else dcs.background).clickable(onClick = click).testTag(tag)) {
        Box(Modifier.width(2.dp).fillMaxHeight().background(if (on) dcs.primary else Color.Transparent))
        Column(Modifier.weight(1f).heightIn(min = 44.dp).padding(horizontal = 10.dp, vertical = 8.dp), verticalArrangement = Arrangement.Center, content = content)
    }
    DLine()
}
private val WIDE = listOf(76.dp, 76.dp, 52.dp)
@Composable private fun Cell(t: String, w: Dp, c: Color, size: Int = 12) = androidx.compose.material3.Text(streamed(t), Modifier.width(w), color = c, fontFamily = BpMono, fontSize = size.sp, maxLines = 1, softWrap = false, textAlign = TextAlign.End)
@Composable private fun Line(name: String, c: Color = dcs.onSurface, size: Int = 13, cells: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { DMono(name, c, size, Modifier.weight(1f)); cells() }
private val MAPS get() = listOf("voltage" to Msg.gpui_mgmt_power_map_voltage, "current" to Msg.gpui_mgmt_power_map_current)

@Composable
internal fun PowerPanel() {
    val d = DataClient.mgmtData("power")
    if (d == null) { DText(Msg.gpui_mgmt_power_reading, dcs.onSurfaceVariant, 13, Modifier.padding(12.dp)); return }
    if (Power.str(d, "board").isEmpty()) { DText(Msg.gpui_mgmt_power_noboard, dcs.onSurfaceVariant, 13, Modifier.padding(12.dp)); return }
    val scope = rememberCoroutineScope()
    var picking by remember(DataClient.mgmtDigest) { mutableStateOf(false) }
    LaunchedEffect(d) { PowerState.follow(d) }
    val still = motionOff()
    LaunchedEffect(PowerState.playing) { // only while it plays
        var last = 0L
        while (PowerState.playing) withFrameNanos { now -> if (last != 0L) PowerState.step(minOf(.1, (now - last) / 1e9)); last = now }
    }
    // one of the hub's requests (to fill the panel in, or to find a missing number), sent as the person's message in this thread
    val ask = { text: String -> val tid = DataClient.viewerThread; if (text.isNotEmpty() && tid.isNotEmpty()) { DataClient.send(tid, text); PowerState.said = Msg.android_mgmt_sent } }
    val run = { what: suspend () -> Unit -> scope.launch { runCatching { what() }.onFailure { PowerState.said = Tr.t(it.message ?: "") } }; Unit }
    val forget = { of: String, name: String -> PowerState.sel = null; PowerState.clearMap(); run { DataClient.powerCall("forget", of, name) } }
    val map = { w: Power.Want -> run { PowerState.toggle(w, d) } }
    val press = { of: String, name: String ->
        val w = PowerState.want
        if (PowerState.sel == of to name) { PowerState.clear(); DataClient.lightRefs = emptyList(); DataClient.lightNets = emptyList() }
        else {
            PowerState.sel = of to name
            if (of == "case") { if (w?.case != name) map(Power.Want("", name, w?.takeIf { it.case.isNotEmpty() }?.kind ?: "voltage")) }
            // the board's temperature stays while its parts are looked at
            else if (of == "net" || w?.kind != "temperature") PowerState.clearMap()
            DataClient.lightRefs = if (of == "ref") listOf(name) else emptyList()
            DataClient.lightNets = if (of == "net") listOf(name) else emptyList()
            if (of != "case") DataClient.goToRefs++
            run { DataClient.powerCall("show", of, name) }
        }
    }
    val sel = PowerState.sel; val want = PowerState.want
    val rows = Mgmt.objs(d.optJSONArray("rows")); val against = d.optJSONObject("against")
    val cases = d.optJSONObject("cases"); val faults = (cases?.optJSONArray("rows")?.length() ?: 0) > 0
    val start = { st: JSONObject -> val w = Power.wantOf(st)
        when {
            Power.str(st, "state") == "ask" -> ask(Power.startAsk(d, st))
            Power.str(st, "state") != "ready" -> { val id = Power.str(st, "id"); val again = PowerState.next == id; PowerState.clear(); if (!again) PowerState.next = id }
            w.kind == "film" -> run { PowerState.film(d, still) }
            else -> { PowerState.sel = if (want == w && PowerState.film == null) null else if (w.case.isNotEmpty()) "case" to w.case else if (w.net.isNotEmpty()) "net" to w.net else null
                map(w); if (PowerState.sel != null) run { DataClient.powerCall("show", if (w.case.isNotEmpty()) "case" else "net", w.case + w.net) } }
        } }
    LaunchedEffect(d) { // the one pressed too early
        val st = Power.starts(d).firstOrNull { Power.str(it, "id") == PowerState.next } ?: return@LaunchedEffect
        if (Power.str(st, "state") != "working") { PowerState.next = ""; if (Power.str(st, "state") == "ready") start(st) }
    }
    LazyColumn(Modifier.fillMaxSize().testTag("mgmt.power.rows")) {
        val starts = Power.starts(d)
        if (starts.isNotEmpty()) item(key = "starts") {
            Head(Msg.gpui_mgmt_start_title)
            starts.forEach { st -> val (title, under) = Power.startWords(st); val film = Power.str(st, "kind") == "film"
                Press(PowerState.next == Power.str(st, "id") || if (film) PowerState.film != null else want == Power.wantOf(st) && PowerState.film == null, "mgmt.start.${Power.str(st, "id")}", { start(st) }) {
                    DText(title, dcs.onSurface, 14, lines = 1)
                    DText(if (film && PowerState.filming) Msg.gpui_mgmt_thermal_film_working else under, if (Power.str(st, "state") == "ready") ink(Power.str(st, "tone"), dcs.onSurfaceVariant) else dfaint, 12, lines = 2)
                }
            }
        }
        // what to improve: a press shows where, the button asks the agent to do it
        d.optJSONObject("advice")?.let { a -> val all = Mgmt.objs(a.optJSONArray("rows"))
            item(key = "advice") {
                Head(Msg.gpui_mgmt_advice_title)
                if (all.isEmpty()) Say(if (a.optBoolean("working")) Msg.gpui_mgmt_advice_working else Msg.gpui_mgmt_advice_none, dfaint)
                all.forEach { r -> val of = if (Power.str(r, "ref").isNotEmpty()) "ref" else "net"
                    Press(false, "mgmt.advice.${Power.str(r, "id")}", { if (Power.str(r, of).isNotEmpty()) run { DataClient.powerCall("show", of, Power.str(r, of)) } }) {
                        DText(Tr.t(Power.str(r, "say")), ink(Power.str(r, "tone"), dcs.onSurfaceVariant), 12)
                        DText(Tr.t(Power.str(r, "do")), dcs.onSurface, 14)
                        DText(Tr.t(Power.str(r, "source")), dfaint, 11)
                        DBtn(Msg.gpui_mgmt_power_ask, false, modifier = Modifier.testTag("mgmt.advice.ask.${Power.str(r, "id")}"), small = true) { ask(Power.str(r, "ask")) }
                    }
                }
                if (a.optInt("more") > 0) Say(Msg.gpui_mgmt_advice_more(a.optInt("more")), dfaint)
            }
        }
        item(key = "top") {
            Head(Msg.gpui_mgmt_power_nets(rows.size + d.optInt("more"))) {
                DBtn(Msg.gpui_mgmt_power_compare, picking || against != null, modifier = Modifier.testTag("mgmt.power.compare"), small = true) {
                    picking = !picking; if (picking) run { DataClient.mgmtWatch(DataClient.mgmtProject) } // the hub looks for new commits
                }
                if (Power.str(d, "ask").isNotEmpty()) DBtn(Msg.gpui_mgmt_power_ask, false, modifier = Modifier.testTag("mgmt.power.ask"), small = true) { ask(Power.str(d, "ask")) }
            }
            if (picking) Versions(d) { rev -> picking = false; run { DataClient.powerCall("compare", "rev", rev) } }
            against?.let { Against(it) }
            if (PowerState.asking) Say2(Msg.gpui_mgmt_thermal_film_working)
            if (PowerState.said.isNotEmpty()) Say2(PowerState.said)
        }
        // what a fault does stands over the nets once there is a case; until then it is an offer at the foot
        if (faults) cases(cases!!, sel, want, press, map, forget, ask)
        if (rows.isEmpty()) item(key = "none") { DText(Msg.gpui_mgmt_power_none, dfaint, 13, Modifier.padding(12.dp)); DLine() }
        else item(key = "columns") {
            Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) { Line(Msg.gpui_mgmt_power_net, dcs.onSurfaceVariant, 11) {
                Cell(Msg.gpui_mgmt_power_drop, WIDE[0], dcs.onSurfaceVariant, 11); Cell(Msg.gpui_mgmt_power_loss, WIDE[1], dcs.onSurfaceVariant, 11); Cell(Msg.gpui_mgmt_power_load, WIDE[2], dcs.onSurfaceVariant, 11) } }
            DLine()
        }
        rows.forEach { r -> val net = Power.str(r, "net"); val on = sel == "net" to net
            item(key = "net:$net") {
                Press(on, "mgmt.power.row.$net", { press("net", net) }) {
                    val n = Power.numbers(r); val tone = ink(Power.str(r, "tone"), dcs.onSurface)
                    Line(net) {
                        if (n != null) { Cell(n[0], WIDE[0], dcs.onSurface); Cell(n[1], WIDE[1], dcs.onSurface); Cell(n[2], WIDE[2], tone) }
                        else DText(if (Power.str(r, "status") == "error") Msg.gpui_mgmt_power_failed else Msg.gpui_mgmt_power_notcomputed, tone, 12, lines = 1)
                    }
                    if (r.optJSONObject("was") != null) { val c = Power.changes(r)
                        if (c != null && c.any { it != "=" }) { val t = ink(Power.str(r.optJSONObject("change"), "tone"), dcs.onSurfaceVariant); Line("") { c.forEachIndexed { i, x -> Cell(x, WIDE[i], t, 11) } } }
                        else DText(if (c != null) Msg.gpui_mgmt_power_compare_same else Msg.gpui_mgmt_power_compare_not, dfaint, 11, Modifier.align(Alignment.End), lines = 1)
                    }
                }
                if (on) NetDetail(r, want?.takeIf { it.net == net }?.kind, { map(Power.Want(net, "", it)) }) { forget("net", net) }
            }
        }
        d.optJSONObject("thermal")?.let { t -> item(key = "thermal") { Thermal(t, want?.kind == "temperature" && PowerState.film == null, { map(Power.Want("", "", "temperature")) }) { run { PowerState.film(d, still) } } } }
        d.optJSONObject("heat")?.let { h -> heat(h, Power.str(d.optJSONObject("thermal"), "status") == "estimated", sel, press, forget, ask) }
        if (!faults && cases != null) cases(cases, null, null, press, map, forget, ask)
    }
}
@Composable private fun Say2(t: String) { DText(t, dcs.onSurfaceVariant, 12, Modifier.padding(horizontal = 12.dp, vertical = 6.dp)); DLine() }

/** The board's versions to compare with, newest first; the one in use, pressed again, stops the comparison. */
@Composable private fun Versions(d: JSONObject, pick: (String) -> Unit) {
    val used = Power.str(d.optJSONObject("against"), "rev"); val all = Mgmt.objs(d.optJSONArray("versions"))
    if (used.isNotEmpty()) Press(false, "mgmt.power.stop", { pick("") }) { DText(Msg.gpui_mgmt_power_compare_stop, dcs.primary, 13, lines = 1) }
    all.forEachIndexed { i, v -> val rev = Power.str(v, "rev")
        Press(rev == used, "mgmt.power.version.$i", { pick(if (rev == used) "" else rev) }) {
            Row(verticalAlignment = Alignment.CenterVertically) { DText(Power.str(v, "label"), dcs.onSurface, 13, Modifier.weight(1f), lines = 1); DMono(Power.day(v.optLong("at")), dcs.onSurfaceVariant, 11) }
        }
    }
    if (all.isEmpty()) Say2(Msg.gpui_mgmt_power_compare_none)
}
@Composable private fun Against(a: JSONObject) {
    Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp).testTag("mgmt.power.against")) {
        Say(Msg.gpui_mgmt_power_compare_with(Power.str(a, "label"), Power.day(a.optLong("at"))))
        if (Power.str(a, "error").isEmpty()) DText(Msg.gpui_mgmt_power_compare_tally(a.optInt("worse"), a.optInt("better")), dcs.onSurface, 12) else Say(Msg.gpui_mgmt_power_compare_unread, dcs.error)
    }
    DLine()
}
@Composable private fun Maps(on: String?, tag: String, pick: (String) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    DText(Msg.gpui_mgmt_power_map, dcs.onSurfaceVariant, 12, Modifier.weight(1f), lines = 1)
    MAPS.forEach { (kind, label) -> DBtn(label, on == kind, modifier = Modifier.testTag("$tag.$kind"), small = true) { pick(kind) } }
}
@Composable private fun ColumnScope.Foot(tag: String, remove: () -> Unit, more: @Composable RowScope.() -> Unit = {}) =
    Row(Modifier.align(Alignment.End), horizontalArrangement = Arrangement.spacedBy(6.dp)) { more(); DBtn(Msg.common_remove, false, modifier = Modifier.testTag(tag), small = true, onClick = remove) }
@Composable private fun most(m: JSONObject?) { if (m != null) Say(Msg.gpui_mgmt_power_most(Tr.t(Power.str(m, "what")), Power.unit(Power.num(m, "amps"), "A"), Power.unit(Power.num(m, "limit_amps"), "A"))) }

/** What a pressed net says under itself: its loads, the most loaded piece, what is over, why there is no number, what was assumed. */
@Composable private fun NetDetail(r: JSONObject, on: String?, map: (String) -> Unit, remove: () -> Unit) = Detail("mgmt.power.detail") {
    val net = Power.str(r, "net"); val done = Power.str(r, "status") == "computed"
    if (done) Maps(on, "mgmt.power.map", map)
    Say(Msg.gpui_mgmt_power_from(Power.str(r, "source"), Power.unit(Power.num(r, "amps"), "A")))
    Power.str(r, "reason").takeIf { it.isNotEmpty() }?.let { Say(Tr.t(it), if (Power.str(r, "status") == "error") dcs.error else dcs.onSurface) }
    Mgmt.objs(r.optJSONArray("loads")).forEach { l -> Line(Power.str(l, "pad"), size = 12) {
        DMono(Power.unit(Power.num(l, "amps"), "A"), dcs.onSurfaceVariant, 11)
        Power.some(l, "was_mv")?.let { DMono("  ${Power.unit(it / 1000, "V")} →", dfaint, 11) }
        Cell(Power.unit(Power.num(l, "drop_mv") / 1000, "V"), WIDE[0], dcs.onSurface) } }
    r.optInt("more_loads").takeIf { it > 0 }?.let { Say(Msg.gpui_mgmt_power_moreloads(it)) }
    r.optJSONObject("hot")?.let { h -> Say(Msg.gpui_mgmt_power_hot(Power.three(Power.num(h, "copper_c")), Power.unit(Power.num(h, "drop_mv") / 1000, "V"), Power.unit(Power.num(h, "loss_w"), "W"))) }
    most(r.optJSONObject("most_loaded"))
    r.optJSONObject("was")?.let { w -> val n = Power.numbers(w)
        if (n != null) Say(Msg.gpui_mgmt_power_compare_before(n[0], n[1], n[2])) else Power.str(w, "reason").takeIf { it.isNotEmpty() }?.let { Say(Msg.gpui_mgmt_power_compare_reason(Tr.t(it))) } }
    r.optInt("over").takeIf { it > 0 }?.let { Say(Msg.gpui_mgmt_power_over(it), dwarn) }
    Mgmt.strs(r.optJSONArray("warnings")).forEach { Say(Tr.t(it), dwarn) }
    Say(Msg.gpui_mgmt_power_assumed(Power.three(Power.num(r, "copper_c")), Power.three(Power.num(r, "plating_um"))), dfaint)
    Foot("mgmt.power.forget.$net", remove)
}

/** The film's bar: play, how fast, the instant, and what has happened by then in words. The map over the board shows it. */
@Composable private fun FilmBar(film: HeatFilm) = Column(Modifier.fillMaxWidth().testTag("mgmt.power.film.bar"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
    val s = film.seconds(PowerState.way); val time = Msg.gpui_mgmt_thermal_film_time
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        DBtn(if (PowerState.playing) Msg.gpui_mgmt_thermal_film_pause else Msg.gpui_mgmt_thermal_film_play, true, modifier = Modifier.testTag("mgmt.power.film.play"), small = true) { PowerState.play() }
        val pace = Msg.gpui_mgmt_thermal_film_speed
        DBtn("${Power.three(PowerState.speed)}×", false, modifier = Modifier.testTag("mgmt.power.film.speed").semantics { contentDescription = pace }, small = true) { PowerState.speed = HeatFilm.SPEEDS[(HeatFilm.SPEEDS.indexOf(PowerState.speed) + 1) % HeatFilm.SPEEDS.size] }
        Spacer(Modifier.weight(1f))
        DBtn(Msg.common_close, false, modifier = Modifier.testTag("mgmt.power.film.close"), small = true) { PowerState.closeFilm() }
    }
    androidx.compose.material3.Slider(PowerState.way.toFloat(), { PowerState.playing = false; PowerState.way = it.toDouble() }, Modifier.fillMaxWidth().testTag("mgmt.power.film.time").semantics { contentDescription = time },
        colors = androidx.compose.material3.SliderDefaults.colors(thumbColor = dcs.primary, activeTrackColor = dcs.primary, inactiveTrackColor = dcs.outlineVariant))
    Line(HeatFilm.clock(s)) { DText(Msg.gpui_mgmt_thermal_film_hottest(Power.whole(film.hottest(s))), dcs.onSurface, 12, lines = 1) }
    // two lines kept for it, so that nothing below jumps as it speaks
    DText(film.saying(s), if (film.events.any { it.kind == "limit" && it.at <= s }) dwarn else dcs.onSurfaceVariant, 12, Modifier.heightIn(min = 34.dp))
    Say(Msg.gpui_mgmt_thermal_film_note, dfaint)
}

/** The whole board's estimated temperature, with its map: what it was worked out from, or what is missing. */
@Composable private fun Thermal(b: JSONObject, on: Boolean, map: () -> Unit, watch: () -> Unit) {
    val status = Power.str(b, "status")
    Head(Msg.gpui_mgmt_thermal_title) { if (status == "estimated") DBtn(Msg.gpui_mgmt_power_map, on, modifier = Modifier.testTag("mgmt.power.map.temperature"), small = true, onClick = map) }
    if (status == "estimated") Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp)) {
        val film = PowerState.film
        if (film != null) FilmBar(film) else DBtn(if (PowerState.filming) Msg.gpui_mgmt_thermal_film_working else Msg.gpui_mgmt_thermal_film, false, modifier = Modifier.testTag("mgmt.power.film"), small = true, busy = PowerState.filming, onClick = watch)
    }
    Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        when (status) {
            "estimated" -> {
                Line(Msg.gpui_mgmt_thermal_hottest) { DMono("≈ ${Power.whole(Power.num(b, "hottest_c"))} °C", dcs.onSurface, 13) }
                b.optJSONObject("hottest_part")?.let { Say(Msg.gpui_mgmt_thermal_part(Power.str(it, "ref"), Power.whole(Power.num(it, "celsius")))) }
                Mgmt.objs(b.optJSONArray("risks")).forEach { Say(Power.risk(it), dwarn) }
                b.optJSONArray("range_c")?.let { Say(Msg.gpui_mgmt_thermal_range(Power.whole(it.optDouble(0, 0.0)), Power.whole(it.optDouble(1, 0.0)))) }
                Say(Msg.gpui_mgmt_thermal_air(Power.three(Power.num(b, "ambient_c"))))
                Say(Msg.gpui_mgmt_thermal_heat(Power.unit(Power.num(b, "parts_w"), "W"), Power.unit(Power.num(b, "copper_w"), "W"), Power.unit(Power.num(b, "out_w"), "W")))
                val left = Mgmt.strs(b.optJSONArray("left_out")) + listOfNotNull(b.optInt("left_out_more").takeIf { it > 0 }?.let { "+$it" })
                if (left.isNotEmpty()) Say(Msg.gpui_mgmt_thermal_left(left.joinToString(", ")), dwarn)
                val guess = Mgmt.strs(b.optJSONArray("guessed")); if (guess.isNotEmpty()) Say(Msg.gpui_mgmt_thermal_film_nomass(guess.joinToString(", ")), dfaint)
                Mgmt.strs(b.optJSONArray("warnings")).forEach { Say(Tr.t(it), dwarn) }
                Say(Msg.gpui_mgmt_thermal_assumed, dfaint)
            }
            "error" -> Say(Tr.t(Power.str(b, "reason")), dcs.error)
            else -> Say(Power.lacks(b), dfaint)
        }
    }
    DLine()
}

/** The parts' estimated temperatures. `beside`: the board's own estimate is above them, and can read hotter. */
private fun LazyListScope.heat(d: JSONObject, beside: Boolean, sel: Pair<String, String>?, press: (String, String) -> Unit, forget: (String, String) -> Unit, ask: (String) -> Unit) {
    val rows = Mgmt.objs(d.optJSONArray("rows"))
    item(key = "heat") {
        Head(Msg.gpui_mgmt_heat_parts(rows.size + d.optInt("more"))) { if (Power.str(d, "ask").isNotEmpty()) DBtn(Msg.gpui_mgmt_power_ask, false, modifier = Modifier.testTag("mgmt.heat.ask"), small = true) { ask(Power.str(d, "ask")) } }
        if (rows.isEmpty()) DText(Msg.gpui_mgmt_heat_none, dfaint, 13, Modifier.padding(12.dp))
        else { Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) { Line(Msg.gpui_mgmt_heat_part, dcs.onSurfaceVariant, 11) { Cell(Msg.gpui_mgmt_heat_watts, WIDE[0], dcs.onSurfaceVariant, 11); Cell(Msg.gpui_mgmt_heat_junction, WIDE[1], dcs.onSurfaceVariant, 11) } }; DLine() }
    }
    rows.forEach { r -> val part = Power.str(r, "ref"); val on = sel == "ref" to part
        item(key = "ref:$part") {
            Press(on, "mgmt.heat.row.$part", { press("ref", part) }) {
                val t = Power.estimate(r); val tone = ink(Power.str(r, "tone"), if (t != null) dcs.onSurface else dcs.onSurfaceVariant)
                if (t != null) Line(part) { Cell(Power.unit(Power.num(r, "watts"), "W"), WIDE[0], dcs.onSurface); Cell(t, WIDE[1], tone) }
                else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) { DMono(part, dcs.onSurface, 13); DText(if (Power.str(r, "status") == "error") Msg.gpui_mgmt_power_failed else Power.lacks(r), tone, 12, Modifier.weight(1f), lines = 2) }
            }
            if (on) HeatDetail(r, ask) { forget("ref", part) }
        }
    }
    // beside the board's own figure, a part's can read cooler than the map
    if (beside && rows.any { Power.str(it, "status") == "estimated" }) item(key = "alone") { DText(Msg.gpui_mgmt_heat_alone, dfaint, 12, Modifier.padding(horizontal = 12.dp, vertical = 8.dp)); DLine() }
}
@Composable private fun HeatDetail(r: JSONObject, ask: (String) -> Unit, remove: () -> Unit) = Detail("mgmt.heat.detail") {
    val part = Power.str(r, "ref"); val reason = Power.str(r, "reason")
    if (reason.isNotEmpty()) Say(Tr.t(reason), dcs.error)
    else listOf(Triple("ambient", Power.some(r, "ambient_c")?.let { "${Power.three(it)} °C" }, null), Triple("power", Power.some(r, "watts")?.let { Power.unit(it, "W") }, "watts_from"), Triple("resistance", Power.some(r, "rth_k_w")?.let { "${Power.three(it)} K/W" }, "rth_from")).forEach { (id, value, from) ->
        Row { DText(Power.need(id), dcs.onSurfaceVariant, 12, Modifier.weight(1f)); DMono(value ?: Msg.gpui_mgmt_heat_gap, if (value != null) dcs.onSurface else dwarn, 12) }
        if (value != null && from != null) Say(Power.str(r, from).ifEmpty { Msg.gpui_mgmt_heat_nofrom }, dfaint)
    }
    if (Power.str(r, "status") == "estimated") {
        val t = r.optJSONArray("junction_range_c"); val k = r.optJSONArray("rth_range")
        if (t != null && k != null) Say(Msg.gpui_mgmt_heat_range(Power.whole(t.optDouble(0, 0.0)), Power.whole(t.optDouble(1, 0.0)), Power.three(k.optDouble(0, 0.0)), Power.three(k.optDouble(1, 0.0))))
        r.optJSONObject("no_range")?.let { a -> Say(Msg.gpui_mgmt_heat_norange(Power.three(Power.num(a, "rth_k_w")), Power.whole(Power.num(a, "junction_c"))), if (a.optBoolean("over_limit")) dwarn else dcs.onSurfaceVariant) }
        val limit = Power.three(Power.num(r, "limit_c"))
        when (Power.str(r, "over_limit")) {
            "yes" -> Say(Msg.gpui_mgmt_heat_limit_yes(limit), dwarn); "maybe" -> Say(Msg.gpui_mgmt_heat_limit_maybe(limit), dwarn)
            "no" -> Say(Msg.gpui_mgmt_heat_limit_no(Power.three(Power.num(r, "limit_c") - Power.num(r, "junction_c")), limit)); else -> Say(Msg.gpui_mgmt_heat_limit_unknown)
        }
        Say(Msg.gpui_mgmt_heat_assumed, dfaint)
    }
    Foot("mgmt.heat.forget.$part", remove) { if (Power.str(r, "ask").isNotEmpty()) DBtn(Msg.gpui_mgmt_power_ask, false, modifier = Modifier.testTag("mgmt.heat.find.$part"), small = true) { ask(Power.str(r, "ask")) } }
}

/** The simulated cases: the circuit as it should be, and with each fault. */
private fun LazyListScope.cases(d: JSONObject, sel: Pair<String, String>?, want: Power.Want?, press: (String, String) -> Unit, map: (Power.Want) -> Unit, forget: (String, String) -> Unit, ask: (String) -> Unit) {
    val rows = Mgmt.objs(d.optJSONArray("rows"))
    item(key = "cases") {
        Head(Msg.gpui_mgmt_cases_title) { if (Power.str(d, "ask").isNotEmpty()) DBtn(Msg.gpui_mgmt_power_ask, false, modifier = Modifier.testTag("mgmt.case.ask"), small = true) { ask(Power.str(d, "ask")) } }
        if (rows.isEmpty()) { DText(if (Power.some(d, "working") != null) Msg.gpui_mgmt_thermal_film_working else Msg.gpui_mgmt_cases_none, dfaint, 13, Modifier.padding(12.dp)); DLine() }
    }
    rows.forEach { r -> val name = Power.str(r, "case"); val on = sel == "case" to name
        item(key = "case:$name") {
            Press(on, "mgmt.case.row.$name", { press("case", name) }) {
                val past = r.optInt("past")
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    DText(name, dcs.onSurface, 13, Modifier.weight(1f), lines = 2)
                    DText(if (past > 0) Msg.gpui_mgmt_cases_past(past) else if ((r.optJSONArray("limits")?.length() ?: 0) > 0) Msg.gpui_mgmt_cases_fine else "", ink(Power.str(r, "tone"), dcs.onSurfaceVariant), 12, lines = 1)
                }
            }
            if (on) CaseDetail(r, want?.takeIf { it.case == name }?.kind, { map(Power.Want("", name, it)) }) { forget("case", name) }
        }
    }
}
@Composable private fun CaseDetail(r: JSONObject, on: String?, map: (String) -> Unit, remove: () -> Unit) = Detail("mgmt.case.detail") {
    Maps(on, "mgmt.case.map", map)
    if (r.optBoolean("stale")) Say(Msg.gpui_mgmt_cases_stale, dwarn)
    Mgmt.objs(r.optJSONArray("limits")).forEach { l -> Say(Power.limit(l), if (l.optBoolean("over")) dcs.error else dcs.onSurfaceVariant); Say(Power.str(l, "source"), dfaint) }
    val nets = Mgmt.objs(r.optJSONArray("nets")); val parts = Mgmt.objs(r.optJSONArray("parts")); val beside = nets.any { Power.some(it, "was") != null }
    @Composable fun table(title: String, rows: List<JSONObject>, id: String, key: String, before: String, u: String) {
        Spacer(Modifier.height(4.dp))
        Line(title, dcs.onSurfaceVariant, 11) { if (beside) { Cell(Msg.gpui_mgmt_cases_was, 88.dp, dcs.onSurfaceVariant, 11); Cell(Msg.gpui_mgmt_cases_now, 88.dp, dcs.onSurfaceVariant, 11) } }
        DLine()
        rows.forEach { p -> Line(Power.str(p, id), size = 12) { if (beside) Cell(Power.some(p, before)?.let { Power.unit(it, u) }.orEmpty(), 88.dp, dcs.onSurfaceVariant); Cell(Power.unit(Power.num(p, key), u), 88.dp, dcs.onSurface) } }
    }
    table(Msg.gpui_mgmt_cases_volts, nets, "net", "volts", "was", "V")
    table(Msg.gpui_mgmt_cases_amps, parts, "ref", "amps", "was_amps", "A")
    table(Msg.gpui_mgmt_cases_watts, parts.filter { Power.num(it, "watts") > 0 || Power.num(it, "was_watts") > 0 }, "ref", "watts", "was_watts", "W")
    most(r.optJSONObject("copper"))
    r.optInt("copper_over").takeIf { it > 0 }?.let { Say(Msg.gpui_mgmt_power_over(it), dwarn) }
    Mgmt.objs(r.optJSONArray("left_out")).forEach { Say(Msg.gpui_mgmt_cases_left(Power.str(it, "net"), Tr.t(Power.str(it, "why"))), dwarn) }
    Power.str(r, "note").takeIf { it.isNotEmpty() }?.let { Say(Tr.t(it)) }
    Say(Msg.gpui_mgmt_cases_assumed, dfaint)
    Foot("mgmt.case.forget", remove)
}

// ---- 3D models: the board's parts by how well their 3D model shows them, the worst first
@Composable
internal fun ModelsPanel() {
    val d = DataClient.mgmtData("models")
    if (d == null) { DText(Msg.gpui_mgmt_models_reading, dcs.onSurfaceVariant, 13, Modifier.padding(12.dp)); return }
    if (Power.str(d, "board").isEmpty()) { DText(Msg.gpui_mgmt_power_noboard, dcs.onSurfaceVariant, 13, Modifier.padding(12.dp)); return }
    val scope = rememberCoroutineScope(); val uri = androidx.compose.ui.platform.LocalUriHandler.current
    var sel by remember(DataClient.mgmtDigest) { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    // what the last change came to, and its tone: plain, a warning, an error
    var note by remember(DataClient.mgmtDigest) { mutableStateOf("" to 0) }
    val change = { what: String, p: JSONObject -> if (!busy) { busy = true; note = Msg.gpui_mgmt_models_busy to 0; scope.launch {
        runCatching { DataClient.modelsCall(what, p) }.onSuccess { r -> note = if (r.optBoolean("saved")) Msg.gpui_mgmt_models_done(r.optInt("changed")) to 0 else Msg.gpui_mgmt_models_unsaved to 1 }.onFailure { note = Tr.t(it.message ?: "") to 2 }
        busy = false } }; Unit }
    val rows = Mgmt.objs(d.optJSONArray("rows")); val poor = d.optJSONObject("badge")?.optInt("n") ?: 0; val fills = d.optInt("fills")
    LazyColumn(Modifier.fillMaxSize().testTag("mgmt.models.rows")) {
        item(key = "top") {
            Head(if (poor > 0) Msg.gpui_mgmt_models_poor(poor) else Msg.gpui_mgmt_models_good) { if (fills > 0) DBtn(Msg.gpui_mgmt_models_fill(fills), false, !busy, Modifier.testTag("mgmt.models.fill"), small = true) { change("fill", JSONObject()) } }
            if (note.first.isNotEmpty()) { DText(note.first, listOf(dcs.onSurfaceVariant, dwarn, dcs.error)[note.second], 12, Modifier.padding(horizontal = 12.dp, vertical = 6.dp).testTag("mgmt.models.note")); DLine() }
        }
        rows.forEachIndexed { i, r ->
            val id = Power.str(r, "id"); val g = Power.str(r, "grade"); val refs = Mgmt.strs(r.optJSONArray("refs")); val on = sel == id
            if (i == 0 || Power.str(rows[i - 1], "grade") != g) item(key = "grade:$g") { val (words, warn) = Models.grade(g)
                Row(Modifier.fillMaxWidth().background(dcs.surfaceVariant).padding(horizontal = 12.dp, vertical = 6.dp)) { DText(words, if (warn) dwarn else dcs.onSurfaceVariant, 12, Modifier.weight(1f), bold = true); DMono((d.optJSONObject("counts")?.optInt(g) ?: 0).toString(), dcs.onSurfaceVariant, 11) }
                DLine() }
            item(key = "row:$id") {
                Press(on, "mgmt.models.row.$id", {
                    sel = if (on) "" else id; if (!busy) note = "" to 0
                    DataClient.lightRefs = if (on) emptyList() else refs
                    if (!on) { DataClient.goToRefs++; scope.launch { runCatching { DataClient.modelsCall("show", JSONObject().put("refs", JSONArray(refs))) } } }
                }) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        DMono(Mgmt.refsFit(refs, 16), dcs.onSurface, 13, bold = true); DMono(Models.what(r), dcs.onSurfaceVariant, 12, Modifier.weight(1f))
                        if (r.optJSONObject("offer") != null) DText(Msg.gpui_mgmt_models_better, dcs.primary, 12, lines = 1)
                    }
                }
                if (on) ModelDetail(r, Power.str(d, "folder"), busy) { a -> when (a) {
                    "use" -> change("set", JSONObject().put("refs", JSONArray(refs)).put("path", Power.str(r.optJSONObject("offer"), "path")))
                    "turn", "back" -> change(a, JSONObject().put("refs", JSONArray(refs)))
                    "ask" -> { val tid = DataClient.viewerThread; if (tid.isNotEmpty()) { DataClient.send(tid, Power.str(r, "ask")); note = Msg.android_mgmt_sent to 0 } }
                    "search" -> runCatching { uri.openUri("https://www.google.com/search?q=" + java.net.URLEncoder.encode(listOf(Power.str(r, "mfr"), Power.str(r, "mpn"), "STEP 3D model").filter { it.isNotEmpty() }.joinToString(" "), "UTF-8")) } // model names are English everywhere
                } }
            }
        }
        d.optInt("more").takeIf { it > 0 }?.let { item(key = "more") { DText(Msg.gpui_mgmt_models_more(it), dfaint, 12, Modifier.padding(12.dp)) } }
    }
}
@OptIn(ExperimentalLayoutApi::class)
@Composable private fun ModelDetail(r: JSONObject, folder: String, busy: Boolean, act: (String) -> Unit) = Detail("mgmt.models.detail") {
    Say(Power.str(r, "footprint"))
    val offer = r.optJSONObject("offer"); val mpn = Power.str(r, "mpn")
    Power.str(r, "model").takeIf { it.isNotEmpty() }?.let { m -> Say(if (Power.some(r, "faces") != null) Msg.gpui_mgmt_models_now(Models.file(m), r.optInt("faces")) else Msg.gpui_mgmt_models_now_file(Models.file(m))) }
    if (offer != null) { val f = Models.file(Power.str(offer, "path")); val n = offer.optInt("faces"); Say(if (Power.str(offer, "from") == "library") Msg.gpui_mgmt_models_found_library(f, n) else Msg.gpui_mgmt_models_found_project(f, n), dcs.onSurface) }
    val fit = r.optJSONObject("fit")
    if (r.optBoolean("back") && fit != null) {
        val m = List(3) { Power.three(fit.optJSONArray("model")?.optDouble(it, 0.0) ?: 0.0) }; val p = List(2) { Power.three(fit.optJSONArray("part")?.optDouble(it, 0.0) ?: 0.0) }
        if (fit.optBoolean("ok")) Say(Msg.gpui_mgmt_models_fits(m[0], m[1], m[2], p[0], p[1])) else Say(Msg.gpui_mgmt_models_misfit(m[0], m[1], m[2], p[0], p[1]), dwarn)
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Models.buttons(r).forEach { a -> DBtn(when (a) { "use" -> if (Power.str(offer, "from") == "library") Msg.gpui_mgmt_models_use_library else Msg.gpui_mgmt_models_use_project
            "ask" -> Msg.gpui_mgmt_models_ask; "search" -> Msg.gpui_mgmt_models_search; "turn" -> Msg.gpui_mgmt_models_turn; else -> Msg.gpui_mgmt_models_back }, a == "use", !busy, Modifier.testTag("mgmt.models.$a"), small = true) { act(a) } }
    }
    if (offer == null && Power.str(r, "grade") != "own") Say(if (mpn.isEmpty()) Msg.gpui_mgmt_models_nompn else Msg.gpui_mgmt_models_how(mpn, folder), dfaint)
}

// ---- the map over the plot
/** Where the flat plot stands: pixels = micrometres × scale + offset. */
data class PlotCam(val scale: Float, val x: Float, val y: Float)
private fun picture(px: IntArray, w: Int, h: Int): ImageBitmap = android.graphics.Bitmap.createBitmap(px, w, h, android.graphics.Bitmap.Config.ARGB_8888).asImageBitmap()
private fun decodePng(b64: String): ImageBitmap? = runCatching { val b = java.util.Base64.getDecoder().decode(b64); BitmapFactory.decodeByteArray(b, 0, b.size).asImageBitmap() }.getOrNull()

/** A map over the dimmed plot, with its source, loads and peak marked. Paint only: a touch goes through to the plot. `off`, `dim`, `lift`: the plot's layers. `legend`: the
 *  size of the legend in the upper right corner, which the names keep off. */
@Composable
internal fun NetMapPaint(map: NetMap, cam: () -> PlotCam, off: Int, dim: Int, lift: Int, light: Boolean, legend: IntSize = IntSize.Zero, modifier: Modifier = Modifier, way: () -> Double = { PowerState.way }) {
    val pics = remember(map) { map.layers.associateWith { if (it.png.isEmpty()) null else decodePng(it.png) } }
    val paths = remember(map) { map.layers.associateWith { l -> l.steps.map { s -> s.color to Path().apply { s.rings.forEach { r -> if (r.size >= 6) { moveTo(r[0], r[1]); for (i in 2 until r.size - 1 step 2) lineTo(r[i], r[i + 1]); close() } } } } } }
    val measure = rememberTextMeasurer(cacheSize = 64)
    val style = TextStyle(fontFamily = BpMono, fontSize = 11.sp)
    val colours = if (light) map.light else map.dark
    val plain = if (light) Color(0xFF1B1D21) else Color(0xFFEEF1F5); val bad = if (light) Color(0xFFC93434) else Color(0xFFF06A6A)
    val plate = if (light) Color(0xE0FFFFFF) else Color(0xDB0C0E12)
    val veil = dcs.background.copy(alpha = if (map.sheet.isNotEmpty()) .43f else .72f)
    Canvas(modifier.fillMaxSize().clipToBounds().testTag("viewer.map")) {
        val c = cam(); if (c.scale <= 0f) return@Canvas
        drawRect(veil)
        val film = map.film; val now = film?.seconds(way()) ?: 0.0
        for (l in map.shown(off, lift)) {
            val a = map.opacity * if (l.layer in 0..31 && (dim ushr l.layer) and 1 == 1) .25f else 1f
            val pic = pics[l]; val b = l.box
            if (pic != null && b != null && film != null) {
                // the instant's colours, cut to the board by the still picture's own edge
                val to = Rect(b[0] * c.scale + c.x, b[1] * c.scale + c.y, b[2] * c.scale + c.x, b[3] * c.scale + c.y); val f = film.box
                clipRect(to.left, to.top, to.right, to.bottom) {
                    drawContext.canvas.saveLayer(to, Paint().apply { alpha = a })
                    drawImage(picture(film.pixels(now, map.back(l)), film.nx, film.ny), dstOffset = IntOffset((f[0] * c.scale + c.x).toInt(), (f[1] * c.scale + c.y).toInt()), dstSize = IntSize(((f[2] - f[0]) * c.scale).toInt() + 1, ((f[3] - f[1]) * c.scale).toInt() + 1), filterQuality = FilterQuality.Medium)
                    drawImage(pic, dstOffset = IntOffset(to.left.toInt(), to.top.toInt()), dstSize = IntSize(to.width.toInt() + 1, to.height.toInt() + 1), filterQuality = FilterQuality.Medium, blendMode = BlendMode.DstIn)
                    drawContext.canvas.restore()
                }
            }
            else if (pic != null && b != null) drawImage(pic, dstOffset = IntOffset((b[0] * c.scale + c.x).toInt(), (b[1] * c.scale + c.y).toInt()), dstSize = IntSize(((b[2] - b[0]) * c.scale).toInt().coerceAtLeast(1), ((b[3] - b[1]) * c.scale).toInt().coerceAtLeast(1)), alpha = a, filterQuality = FilterQuality.Medium)
            withTransform({ translate(c.x, c.y); scale(c.scale, c.scale, Offset.Zero) }) { paths[l]?.forEach { (step, p) -> drawPath(p, Color(0xFF000000.toInt() or colours[step]), alpha = a) } }
        }
        // a ring each, its name beside it; the wires' numbers first: the rest goes where they and the wires leave room
        val px = 1.dp.toPx(); val tall = 16 * px
        class At(val m: NetMap.Mark, val x: Float, val y: Float)
        val on = (film?.marks(map, now) ?: map.marks).map { At(it, it.x * c.scale + c.x, it.y * c.scale + c.y) }.filter { it.x >= -20 * px && it.y >= -20 * px && it.x <= size.width + 20 * px && it.y <= size.height + 20 * px }.sortedBy { !it.m.overWire }
        val taken = on.filter { !it.m.overWire }.mapTo(mutableListOf()) { val r = (if (it.m.fault) 11 else 6) * px; floatArrayOf(it.x - r, it.y - r, it.x + r, it.y + r) }
        if (legend.width > 0) taken.add(floatArrayOf(size.width - legend.width - 8 * px, 0f, size.width, legend.height + 8 * px))
        if (map.sheet.isNotEmpty()) map.wires.forEach { b -> taken.add(floatArrayOf(b[0] * c.scale + c.x, b[1] * c.scale + c.y, b[2] * c.scale + c.x, b[3] * c.scale + c.y)) }
        val names = on.map { p -> val t = measure.measure(p.m.text, style, softWrap = false, maxLines = 1); val w = t.size.width + 8 * px
            Triple(t, w, if (p.m.overWire) NetMap.placeOver(p.x, p.y, w, tall, size.width, 13 * px, taken) else NetMap.placeName(p.x, p.y, w, tall, size.width, 13 * px, taken)) }
        // a name that had to move away is tied to its ring; the ties lie under the rings, the rings under the names
        on.forEachIndexed { i, p -> val (_, w, at) = names[i]; val mid = at.second + tall / 2
            if (kotlin.math.abs(mid - p.y) > (if (p.m.overWire) 16 else 1) * px) drawLine(if (p.m.bad) bad else plain, Offset(p.x, p.y), Offset(if (at.first > p.x) at.first else at.first + w, mid), px) }
        on.forEach { p -> if (p.m.overWire) return@forEach; val r = (if (p.m.fault) 9 else 5) * px; val tone = if (p.m.bad) bad else plain
            if (!p.m.fault) drawCircle(if (p.m.source) tone else plate, r, Offset(p.x, p.y)); drawCircle(tone, r, Offset(p.x, p.y), style = Stroke(2 * px)) }
        on.forEachIndexed { i, p -> val (t, w, at) = names[i]
            drawRect(plate, Offset(at.first, at.second), Size(w, tall)); drawText(t, if (p.m.bad) bad else plain, Offset(at.first + 4 * px, at.second + (tall - t.size.height) / 2)) }
    }
}

/** What the map's colours mean: its ramp, foot down, with the hub's numbers beside it. */
@Composable
internal fun NetMapLegend(map: NetMap, light: Boolean, modifier: Modifier = Modifier) {
    val colours = if (light) map.light else map.dark; val tall = 104.dp
    Column(modifier.widthIn(max = 190.dp).clip(dShape).background(dcs.surfaceContainerHigh.copy(alpha = .94f)).border(BorderStroke(1.dp, dcs.outlineVariant), dShape).padding(horizontal = 8.dp, vertical = 6.dp).testTag("viewer.map.legend")) {
        DText(map.head(), dcs.onSurface, 12, bold = true, lines = 2)
        DText(map.of(), dcs.onSurfaceVariant, 11, lines = 2)
        Spacer(Modifier.height(8.dp))
        Row(Modifier.padding(bottom = 6.dp)) {
            // each colour's band runs on under the one above it, so no line shows between two
            Canvas(Modifier.size(14.dp, tall)) { colours.forEachIndexed { i, c -> drawRect(Color(0xFF000000.toInt() or c), Offset.Zero, Size(size.width, size.height * (1 - i.toFloat() / colours.size))) } }
            Box(Modifier.height(tall).padding(start = 6.dp)) { map.legend().forEach { (at, t) -> DMono(t, dcs.onSurface, 10, Modifier.offset(y = tall * (1 - at) - 7.dp)) } }
        }
    }
}
