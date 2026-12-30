package dev.backplane.mobile

import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.roundToInt

// What the Power and 3D models panels say and what a map over the plot shows, without the screen (DataPower.kt draws it): the desktop's rules
// (native/gpui/src/screens/mgmt_power.rs, netmap.rs, mgmt_models.rs) and the web's (web/src/viewers/net-map.ts). The hub decides the numbers, the
// steps, the colours and the shapes.

object Power {
    /** Three significant digits, without an exponent or trailing zeros: 0.0123, 4.5, 120. */
    fun three(v: Double): String {
        if (v == 0.0 || !v.isFinite()) return "0"
        val t = String.format(Locale.ROOT, "%.${(2 - floor(log10(abs(v))).toInt()).coerceIn(0, 9)}f", v)
        return if ('.' in t) t.trimEnd('0').trimEnd('.') else t
    }
    fun whole(v: Double): String = String.format(Locale.ROOT, "%.0f", v)
    /** A value in its unit or, under one, in thousandths: "1.2 V", "35 mV". */
    fun unit(v: Double, u: String): String = if (abs(v) < 1 && v != 0.0) "${three(v * 1000)} m$u" else "${three(v)} $u"
    /** The share of the limit, whole percents; under one, "<1%". */
    fun percent(load: Double): String = if (load > 0 && load < 0.01) "<1%" else whole(load * 100) + "%"
    fun num(o: JSONObject?, k: String): Double = o?.optDouble(k, 0.0)?.takeIf { it.isFinite() } ?: 0.0
    /** A number that is there, else null. */
    fun some(o: JSONObject?, k: String): Double? = o?.optDouble(k)?.takeIf { it.isFinite() }
    fun str(o: JSONObject?, k: String): String = if (o == null || o.isNull(k)) "" else o.optString(k)

    /** A row's volts lost, watts and share of the limit; null when the hub has none for it. */
    fun numbers(r: JSONObject?): List<String>? {
        if (str(r, "status") != "computed") return null
        return listOf(unit((some(r, "drop_mv") ?: return null) / 1000, "V"), unit(some(r, "loss_w") ?: return null, "W"), percent(some(r, "load") ?: return null))
    }
    private fun signed(v: Double, words: (Double) -> String): String = if (v == 0.0) "=" else (if (v > 0) "+" else "−") + words(abs(v))
    /** What changed in them since the version compared with; the share in points. */
    fun changes(r: JSONObject): List<String>? {
        val c = r.optJSONObject("change") ?: return null
        return listOf(signed((some(c, "drop_mv") ?: return null) / 1000) { unit(it, "V") }, signed(some(c, "loss_w") ?: return null) { unit(it, "W") }, signed(some(c, "load") ?: return null) { three(it * 100) + "pp" })
    }
    /** A part's estimate as shown, whole degrees. */
    fun estimate(r: JSONObject): String? = if (str(r, "status") == "estimated") some(r, "junction_c")?.let { "≈ ${whole(it)} °C" } else null
    /** The words for a number an estimate needs, by the hub's id. */
    fun need(id: String): String = when (id) { "ambient" -> Msg.gpui_mgmt_heat_need_ambient; "power" -> Msg.gpui_mgmt_heat_need_power; else -> Msg.gpui_mgmt_heat_need_resistance }
    fun lacks(r: JSONObject): String = Msg.gpui_mgmt_heat_lacks(Mgmt.strs(r.optJSONArray("missing")).joinToString(", ") { need(it) })
    /** What may happen to a kind of part past its limit; the hub names the kind. */
    fun riskOf(kind: String): String = when (kind) {
        "electrolytic" -> Msg.gpui_mgmt_thermal_risk_electrolytic; "tantalum" -> Msg.gpui_mgmt_thermal_risk_tantalum; "ceramic" -> Msg.gpui_mgmt_thermal_risk_ceramic
        "resistor" -> Msg.gpui_mgmt_thermal_risk_resistor; "plastic" -> Msg.gpui_mgmt_thermal_risk_plastic; "chip", "power" -> Msg.gpui_mgmt_thermal_risk_chip; else -> ""
    }
    /** A part past its limit in words: what it is over, what may happen, and to check its own limit when only its kind's is known. */
    fun risk(r: JSONObject): String {
        val typical = r.optBoolean("typical")
        val (ref, t, c) = Triple(str(r, "ref"), whole(num(r, "celsius")), whole(num(r, "limit_c")))
        return listOf(if (typical) Msg.gpui_mgmt_thermal_over_typical(ref, t, c) else Msg.gpui_mgmt_thermal_over(ref, t, c), riskOf(str(r, "of")), if (typical) Msg.gpui_mgmt_thermal_check else "").filter { it.isNotEmpty() }.joinToString(" ")
    }
    /** One limit of a simulated case: the value, against the least or the most it may be. */
    fun limit(l: JSONObject): String {
        val v = num(l, "value"); val u = str(l, "unit")
        val least = some(l, "least")?.takeIf { v < it || some(l, "most") == null }
        return if (least != null) Msg.gpui_mgmt_cases_limit_least(str(l, "what"), unit(v, u), unit(least, u)) else Msg.gpui_mgmt_cases_limit_most(str(l, "what"), unit(v, u), unit(num(l, "most"), u))
    }
    fun day(at: Long): String = java.text.SimpleDateFormat("yyyy-MM-dd", Locale.ROOT).apply { timeZone = java.util.TimeZone.getTimeZone("UTC") }.format(java.util.Date(at * 1000))

    /** What a map is asked of: a net, a simulated case, or neither (the board's temperature). */
    data class Want(val net: String, val case: String, val kind: String)
    /** The cases are still being worked out: the hub tells the nets first. */
    fun working(d: JSONObject?): Boolean = (some(d?.optJSONObject("cases"), "working") ?: 0.0) > 0
    /** Whether the panel's data still has what the map is of. */
    fun has(d: JSONObject, w: Want): Boolean = when {
        w.case.isNotEmpty() -> Mgmt.objs(d.optJSONObject("cases")?.optJSONArray("rows")).any { str(it, "case") == w.case }
        w.kind == "temperature" -> str(d.optJSONObject("thermal"), "status") == "estimated"
        else -> Mgmt.objs(d.optJSONArray("rows")).any { str(it, "net") == w.net && str(it, "status") == "computed" }
    }
    /** The entries a phone can show: a board at work (`run`) is played on the desktop alone, and a newer hub may tell of others. */
    fun starts(d: JSONObject): List<JSONObject> = Mgmt.objs(d.optJSONArray("starts")).filter { str(it, "id") in setOf("fault", "voltage", "current", "heat", "film") }
    /** What an entry of `starts` shows. */
    fun wantOf(s: JSONObject): Want = Want(str(s, "net"), str(s, "case"), str(s, "kind"))
    /** The hub's request an entry with nothing to show yet sends the agent. */
    fun startAsk(d: JSONObject, s: JSONObject): String = when (str(s, "ask")) { "cases" -> str(d.optJSONObject("cases"), "ask"); "heat" -> str(d.optJSONObject("heat"), "ask"); else -> str(d, "ask") }
    /** An entry's title, and what it says of itself. */
    fun startWords(s: JSONObject): Pair<String, String> {
        val title = when (str(s, "id")) { "fault" -> Msg.gpui_mgmt_start_fault; "voltage" -> Msg.gpui_mgmt_start_voltage; "current" -> Msg.gpui_mgmt_start_current; "heat" -> Msg.gpui_mgmt_start_heat; else -> Msg.gpui_mgmt_thermal_film }
        val past = s.optInt("past"); val part = s.optJSONObject("part")
        return title to when {
            str(s, "state") == "working" -> Msg.gpui_mgmt_thermal_film_working
            str(s, "state") != "ready" -> Msg.gpui_mgmt_start_ask
            past > 0 -> "${str(s, "case")}: ${Msg.gpui_mgmt_cases_past(past)}"
            part != null -> Msg.gpui_mgmt_thermal_part(str(part, "ref"), whole(num(part, "celsius")))
            some(s, "c") != null -> "≈ ${whole(num(s, "c"))} °C"
            else -> str(s, "case") + str(s, "net")
        }
    }
}

object Models {
    /** A grade's words, and whether its parts want a better model. */
    fun grade(g: String): Pair<String, Boolean> = when (g) {
        "none" -> Msg.gpui_mgmt_models_none to true; "missing" -> Msg.gpui_mgmt_models_missing to true; "simple" -> Msg.gpui_mgmt_models_simple to true
        "generic" -> Msg.gpui_mgmt_models_generic to false; else -> Msg.gpui_mgmt_models_own to false
    }
    fun file(path: String): String = path.substringAfterLast('/').substringAfterLast('\\')
    /** What a row is called beside its references: the part number, else its values, else its footprint. */
    fun what(r: JSONObject): String = Power.str(r, "mpn").ifEmpty { Mgmt.strs(r.optJSONArray("values")).joinToString(", ") }.ifEmpty { Power.str(r, "footprint").substringAfterLast(':') }
    /** The open row's buttons, by what the hub says of it. A file of the person's own is on the computer: it is chosen there. */
    fun buttons(r: JSONObject): List<String> = buildList {
        val own = Power.str(r, "grade") == "own"; val back = r.optBoolean("back")
        if (r.optJSONObject("offer") != null) add("use")
        if (!own && Power.str(r, "ask").isNotEmpty()) add("ask")
        if (!own && Power.str(r, "mpn").isNotEmpty()) add("search")
        if (back && Power.str(r, "model").isNotEmpty()) add("turn")
        if (back) add("back")
    }
}

/** A map the hub worked out (`mgmt.power.map`): a net's copper, a case's circuit or the board's temperature, in the plot's micrometres. */
class NetMap(
    val net: String, val case: String, val kind: String, val opacity: Float, val air: Double, val amps: Boolean,
    val dark: IntArray, val light: IntArray, /** each number beside the ramp and its place on it, 0 the foot */ val ticks: List<Pair<Double, Float>>,
    /** back to front, as they are painted */ val layers: List<Layer>, val marks: List<Mark>, val sheets: List<NetMap>, val sheet: String, val main: Boolean,
    /** how the board warms, played over the temperature's map */ val film: HeatFilm? = null,
) {
    class Step(val color: Int, val rings: List<FloatArray>)
    class Layer(val layer: Int, val steps: List<Step>, /** the temperature's picture, a PNG in base64, and its left, top, right and bottom */ val png: String, val box: FloatArray?)
    class Mark(val x: Float, val y: Float, val text: String, /** at fault or past its limit */ val bad: Boolean, val fault: Boolean, val source: Boolean, /** a wire's number: over the wire, with no ring */ val overWire: Boolean, /** the pad or the part */ val name: String = "")

    fun value(v: Double): String = say(kind, amps, v)
    /** The words beside the ramp: the foot of one that does not begin at zero holds all that is less, too. */
    fun legend(): List<Pair<Float, String>> = ticks.map { (v, at) -> at to (if (at == 0f && v > 0 && kind != "temperature") "≤ " else "") + value(v) }
    fun head(): String = when (kind) {
        "voltage" -> if (case.isNotEmpty()) Msg.gpui_mgmt_cases_at else Msg.gpui_mgmt_power_map_lost
        "current" -> if (amps) Msg.gpui_mgmt_cases_wires else Msg.gpui_mgmt_power_map_density
        else -> Msg.gpui_mgmt_power_map_temperature
    }
    fun of(): String = if (kind == "temperature") Msg.gpui_mgmt_thermal_air(Power.three(air)) else case.ifEmpty { net }

    /** What this map paints on a plot: itself on the live board, a case's map of the sheet on that sheet, nothing on Gerbers or a comparison. */
    fun on(key: String): NetMap? {
        if ("|diff\n" in key) return null
        val p = key.split('|', limit = 3); if (p.size < 3) return null
        return when (p[0]) {
            "0" -> this
            "1" -> sheets.firstOrNull { s -> if (p[2].isEmpty()) s.main else s.sheet == p[2] || s.sheet == p[1].trimEnd('/') + "/" + p[2] }
            else -> null
        }
    }
    /** The layers to paint, the back first and the lifted one last, hidden ones not at all; a map that lets the board through is painted of the
     *  topmost alone, or two would mix into a colour of neither. */
    fun shown(off: Int, lift: Int): List<Layer> {
        val seen = layers.filter { it.layer !in 0..31 || (off ushr it.layer) and 1 == 0 }
        val order = seen.filter { it.layer != lift } + seen.filter { it.layer == lift }
        return if (opacity < 1f) order.takeLast(1) else order
    }
    /** Whether a layer is the board's back face: the hub tells the front first, and `layers` has it last. */
    fun back(l: Layer): Boolean = l !== layers.last()
    /** The box of each outline of a sheet but the arrows: a name keeps off them. */
    val wires: List<FloatArray> by lazy { layers.flatMap { it.steps }.flatMap { it.rings }.filter { it.size > 6 }.map(::boxOf) }

    companion object {
        private fun say(kind: String, amps: Boolean, v: Double) = when { kind == "temperature" -> "${Power.three(v)} °C"; kind == "voltage" -> Power.unit(v, "V"); amps -> Power.unit(v, "A"); else -> "${Power.three(v)} A/mm²" }
        fun boxOf(r: FloatArray): FloatArray {
            val b = floatArrayOf(Float.MAX_VALUE, Float.MAX_VALUE, -Float.MAX_VALUE, -Float.MAX_VALUE)
            for (i in 0 until r.size - 1 step 2) { b[0] = minOf(b[0], r[i]); b[1] = minOf(b[1], r[i + 1]); b[2] = maxOf(b[2], r[i]); b[3] = maxOf(b[3], r[i + 1]) }
            return b
        }
        private fun nums(a: JSONArray?): FloatArray = FloatArray(a?.length() ?: 0) { a!!.optDouble(it).toFloat() }
        private fun arrays(a: JSONArray?): List<JSONArray> = (0 until (a?.length() ?: 0)).mapNotNull { a!!.optJSONArray(it) }
        private fun colours(v: JSONObject, k: String): IntArray = Mgmt.strs(v.optJSONObject("colors")?.optJSONArray(k)).mapNotNull { it.trimStart('#').toIntOrNull(16) }.toIntArray()

        /** null: not a map this app knows how to paint. */
        fun read(v: JSONObject): NetMap? {
            val kind = Power.str(v, "kind").takeIf { it == "voltage" || it == "current" || it == "temperature" } ?: return null
            val amps = Power.str(v, "unit") == "A"
            val steps = v.optJSONArray("steps")?.length() ?: 0
            val dark = colours(v, "dark"); val light = colours(v, "light")
            if (steps == 0 || dark.size != steps || light.size != steps) return null
            val layers = Mgmt.objs(v.optJSONArray("layers")).reversed().map { l ->
                Layer(l.optInt("layer"), arrays(l.optJSONArray("steps")).map { s -> Step(s.optInt(0).coerceIn(0, steps - 1), arrays(s.optJSONArray(1)).map(::nums)) }, Power.str(l, "png"), nums(l.optJSONArray("box")).takeIf { it.size == 4 })
            }
            val marks = Mgmt.objs(v.optJSONArray("marks")).mapNotNull { m ->
                val at = nums(m.optJSONArray("at")); if (at.size < 2) return@mapNotNull null
                val pad = Power.str(m, "pad"); val over = Power.some(m, "over"); val peak = Power.some(m, "peak"); val u = Power.str(m, "unit")
                val limit = Power.num(m, "limit"); val fault = m.optBoolean("fault"); val source = m.optBoolean("source")
                val text = when {
                    fault -> Msg.gpui_mgmt_cases_fault(pad)
                    over != null -> "$pad ${Power.unit(over, u)} ${if (over < limit) "<" else ">"} ${Power.unit(limit, u)}"
                    kind == "temperature" -> "$pad ≈ ${Power.whole(Power.some(m, "celsius") ?: peak ?: 0.0)} °C".trim()
                    peak != null -> say(kind, amps, peak)
                    source -> pad
                    else -> "$pad ${if (kind == "voltage") Power.unit(Power.num(m, "volts"), "V") else Power.unit(Power.num(m, "amps"), "A")}".trimStart()
                }
                Mark(at[0], at[1], text, fault || over != null, fault, source, m.optBoolean("over_wire"), pad)
            }
            return NetMap(Power.str(v, "net"), Power.str(v, "case"), kind, v.optDouble("opacity", 1.0).toFloat(), Power.num(v, "ambient_c"), amps, dark, light,
                arrays(v.optJSONArray("ticks")).map { it.optDouble(0) to it.optDouble(1).toFloat() }, layers, marks,
                Mgmt.objs(v.optJSONArray("sheets")).mapNotNull(::read), Power.str(v, "sheet"), v.optBoolean("main"))
        }

        private fun free(a: Float, b: Float, w: Float, h: Float, width: Float, taken: List<FloatArray>) =
            a >= 0 && a + w <= width && taken.none { a < it[2] && a + w > it[0] && b < it[3] && b + h > it[1] }
        /** Where a name goes beside its ring: to the right, or the left near the edge, else the nearest free height on either side; it joins `taken`.
         *  `ring`: how far from the middle of the ring it stands. */
        fun placeName(x: Float, y: Float, w: Float, h: Float, width: Float, ring: Float, taken: MutableList<FloatArray>): Pair<Float, Float> {
            val right = x + ring; val left = x - ring - w
            val sides = if (right + w > width) listOf(left, right) else listOf(right, left)
            var at = sides[0] to y - h / 2
            search@ for (k in 0 until 60) for (side in sides) {
                val top = y - h / 2 + (h + 2) / 2 * ((k + 1) / 2) * (if (k % 2 == 1) -1 else 1)
                if (free(side, top, w, h, width, taken)) { at = side to top; break@search }
            }
            taken.add(floatArrayOf(at.first, at.second, at.first + w, at.second + h))
            return at
        }
        /** Where a wire's number goes: over the middle of the wire, or under it, else as a name. */
        fun placeOver(x: Float, y: Float, w: Float, h: Float, width: Float, ring: Float, taken: MutableList<FloatArray>): Pair<Float, Float> {
            val a = x - w / 2; val gap = ring / 2
            val b = listOf(y - h - gap, y + gap).firstOrNull { free(a, it, w, h, width, taken) } ?: return placeName(x, y, w, h, width, ring, taken)
            taken.add(floatArrayOf(a, b, a + w, b + h))
            return a to b
        }
    }
}

/** How the board warms from the air's temperature to its steady one (`mgmt.power.film`), played over the temperature's map: the web's rules
 *  (web/src/viewers/heat-film.ts, heat-data.ts). The hub decides the instants, the colours, the numbers on the scale and what happens. */
class HeatFilm(
    /** the `id` of the board's temperature it leads to */ val of: String, val air: Double, val high: Double, val ticks: List<Double>, val colors: IntArray,
    /** the instants, s */ val at: DoubleArray, val nx: Int, val ny: Int, /** left, top, right and bottom, um */ val box: FloatArray, private val scale: Double,
    private val faces: ByteArray, private val hottest: DoubleArray, private val parts: Map<String, DoubleArray>, val events: List<Event>, val noMass: List<String>,
) {
    /** `kind`: "warms", "limit" or "melts" (the film ends there; no `ref`: the board); `typical`: the limit is its kind's (`of`), not its own. */
    class Event(val at: Double, val kind: String, val ref: String, val limit: Double, val of: String, val typical: Boolean)
    /** Most happens at first, so the bar's way (0 to 1) is the root of the time. */
    fun seconds(way: Double): Double = way * way * at.last()
    /** The two instants `s` is between, and how far it is from the first to the second. */
    private fun between(s: Double): Triple<Int, Int, Double> {
        if (at.size < 2) return Triple(0, 0, 0.0)
        var i = 0
        while (i < at.size - 2 && at[i + 1] <= s) i++
        return Triple(i, i + 1, ((s - at[i]) / (at[i + 1] - at[i])).coerceIn(0.0, 1.0))
    }
    private fun value(v: DoubleArray, s: Double): Double { val (i, j, f) = between(s); return v[i] + (v[j] - v[i]) * f }
    fun hottest(s: Double): Double = value(hottest, s)
    /** What has happened by `s`, the last of it; before anything has, nothing. */
    fun saying(s: Double): String {
        val e = events.lastOrNull { it.at <= s } ?: return ""
        if (e.kind == "melts") return if (e.ref.isEmpty()) Msg.gpui_mgmt_thermal_film_melts_board(Power.three(e.limit)) else Msg.gpui_mgmt_thermal_film_melts(e.ref, Power.three(e.limit))
        if (e.kind != "limit") return Msg.gpui_mgmt_thermal_film_warms(e.ref)
        val c = Power.three(e.limit)
        return "${if (e.typical) Msg.gpui_mgmt_thermal_film_typical(e.ref, c) else Msg.gpui_mgmt_thermal_film_limit(e.ref, c)} ${Power.riskOf(e.of)}".trim()
    }
    /** The parts' temperatures at `s` where the map has them named; one past its limit by then is marked so. */
    fun marks(map: NetMap, s: Double): List<NetMap.Mark> = map.marks.mapNotNull { m ->
        val v = parts[m.name] ?: return@mapNotNull null
        NetMap.Mark(m.x, m.y, "${m.name} ≈ ${Power.whole(value(v, s))} °C", events.any { it.kind == "limit" && it.ref == m.name && it.at <= s }, false, false, false, m.name)
    }
    /** A face at `s`, a colour for each cell, row by row. */
    fun pixels(s: Double, back: Boolean): IntArray {
        val (i, j, f) = between(s); val n = nx * ny; val face = if (back) n else 0
        fun cell(k: Int) = (faces[k * 2].toInt() and 255) or ((faces[k * 2 + 1].toInt() and 255) shl 8)
        return IntArray(n) { k ->
            val a = cell(i * 2 * n + face + k); val b = cell(j * 2 * n + face + k)
            val q = ((a + (b - a) * f) * scale / (high - air)).coerceIn(0.0, 1.0) * (colors.size - 1)
            val c = q.toInt().coerceAtMost(colors.size - 2); val t = q - c
            fun part(shift: Int): Int { val x = (colors[c] ushr shift) and 255; val y = (colors[c + 1] ushr shift) and 255; return (x + (y - x) * t).roundToInt() shl shift }
            (255 shl 24) or part(16) or part(8) or part(0)
        }
    }
    /** The temperature's map with this film over it and the film's own scale: one scale for the whole of it, from the air's temperature. */
    fun over(map: NetMap): NetMap = NetMap("", "", map.kind, map.opacity, air, false, colors, colors, ticks.map { it to ((it - air) / (high - air)).toFloat() }, map.layers, map.marks, emptyList(), "", false, this)

    companion object {
        /** How long the whole film plays, s, and how many times faster it can go. */
        const val PLAYS = 14.0
        val SPEEDS = listOf(0.5, 1.0, 2.0, 4.0)
        fun clock(s: Double): String = if (s < 60) "${s.roundToInt()} s" else "${(s / 60).toInt()} min ${(s % 60).toInt().toString().padStart(2, '0')} s"
        private fun nums(a: JSONArray?): DoubleArray = DoubleArray(a?.length() ?: 0) { a!!.optDouble(it, 0.0) }
        /** null: not a film this app can play. */
        fun read(v: JSONObject): HeatFilm? {
            val at = nums(v.optJSONArray("at")); val hottest = nums(v.optJSONArray("hottest")); val nx = v.optInt("nx"); val ny = v.optInt("ny")
            val colors = Mgmt.strs(v.optJSONArray("colors")).mapNotNull { it.trimStart('#').toIntOrNull(16) }.toIntArray()
            val faces = runCatching { java.util.Base64.getDecoder().decode(Power.str(v, "faces")) }.getOrNull() ?: return null
            val air = Power.num(v, "ambient_c"); val high = Power.num(v, "high")
            if (at.isEmpty() || hottest.size != at.size || nx <= 0 || ny <= 0 || colors.size < 2 || high <= air || faces.size.toLong() != at.size * 4L * nx * ny) return null
            val x = Power.num(v, "x0") * 1000; val y = Power.num(v, "y0") * 1000; val cell = Power.num(v, "pitch") * 1000
            val parts = v.optJSONObject("parts"); val names = parts?.keys()?.asSequence()?.toList() ?: emptyList()
            return HeatFilm(Power.str(v, "of"), air, high, nums(v.optJSONArray("ticks")).toList(), colors, at, nx, ny,
                floatArrayOf(x.toFloat(), y.toFloat(), (x + nx * cell).toFloat(), (y + ny * cell).toFloat()), Power.num(v, "scale"), faces, hottest,
                names.associateWith { nums(parts!!.optJSONArray(it)) }.filterValues { it.size == at.size },
                Mgmt.objs(v.optJSONArray("events")).map { Event(Power.num(it, "at"), Power.str(it, "kind"), Power.str(it, "ref"), Power.num(it, "limit_c"), Power.str(it, "of"), it.optBoolean("typical")) }.sortedBy { it.at },
                Mgmt.strs(v.optJSONArray("no_mass")))
        }
    }
}
