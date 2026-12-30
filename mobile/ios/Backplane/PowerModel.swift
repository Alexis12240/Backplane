import CoreGraphics
import Foundation

// What the Power and 3D models panels say and what a map over the plot shows, without the screen (DataPower.swift draws the panels, NetMapView.swift
// the map): the desktop's rules (native/gpui/src/screens/mgmt_power.rs, netmap.rs, mgmt_models.rs) and Android's PowerModel.kt. The hub decides the
// numbers, the steps, the colours and the shapes.
typealias JObject = [String: Any]

enum Power {
    // the hub's JSON
    static func str(_ o: JObject?, _ k: String) -> String { o?[k] as? String ?? "" }
    static func some(_ o: JObject?, _ k: String) -> Double? { (o?[k] as? NSNumber)?.doubleValue }
    static func num(_ o: JObject?, _ k: String) -> Double { some(o, k) ?? 0 }
    static func int(_ o: JObject?, _ k: String) -> Int { (o?[k] as? NSNumber)?.intValue ?? 0 }
    static func flag(_ o: JObject?, _ k: String) -> Bool { o?[k] as? Bool ?? false }
    static func obj(_ o: JObject?, _ k: String) -> JObject? { o?[k] as? JObject }
    static func objs(_ o: JObject?, _ k: String) -> [JObject] { o?[k] as? [JObject] ?? [] }
    static func strs(_ o: JObject?, _ k: String) -> [String] { (o?[k] as? [Any])?.compactMap { $0 as? String } ?? [] }
    static func nums(_ v: Any?) -> [Double] { (v as? [Any])?.compactMap { ($0 as? NSNumber)?.doubleValue } ?? [] }

    private static func fixed(_ v: Double, _ places: Int) -> String { String(format: "%.\(places)f", locale: Locale(identifier: "en_US_POSIX"), v) }
    /// Three significant digits, without an exponent or trailing zeros: 0.0123, 4.5, 120.
    static func three(_ v: Double) -> String {
        if v == 0 || !v.isFinite { return "0" }
        var t = fixed(v, min(9, max(0, 2 - Int(floor(log10(abs(v)))))))
        if t.contains(".") { while t.hasSuffix("0") { t.removeLast() }; if t.hasSuffix(".") { t.removeLast() } }
        return t
    }
    static func whole(_ v: Double) -> String { fixed(v, 0) }
    /// A value in its unit or, under one, in thousandths: "1.2 V", "35 mV".
    static func unit(_ v: Double, _ u: String) -> String { abs(v) < 1 && v != 0 ? "\(three(v * 1000)) m\(u)" : "\(three(v)) \(u)" }
    /// The share of the limit, whole percents; under one, "<1%".
    static func percent(_ load: Double) -> String { load > 0 && load < 0.01 ? "<1%" : whole(load * 100) + "%" }

    /// A row's volts lost, watts and share of the limit; nil when the hub has none for it.
    static func numbers(_ r: JObject?) -> [String]? {
        guard str(r, "status") == "computed", let drop = some(r, "drop_mv"), let loss = some(r, "loss_w"), let load = some(r, "load") else { return nil }
        return [unit(drop / 1000, "V"), unit(loss, "W"), percent(load)]
    }
    private static func signed(_ v: Double, _ words: (Double) -> String) -> String { v == 0 ? "=" : (v > 0 ? "+" : "−") + words(abs(v)) }
    /// What changed in them since the version compared with; the share in points.
    static func changes(_ r: JObject) -> [String]? {
        guard let c = obj(r, "change"), let drop = some(c, "drop_mv"), let loss = some(c, "loss_w"), let load = some(c, "load") else { return nil }
        return [signed(drop / 1000) { unit($0, "V") }, signed(loss) { unit($0, "W") }, signed(load) { three($0 * 100) + "pp" }]
    }
    /// A part's estimate as shown, whole degrees.
    static func estimate(_ r: JObject) -> String? { str(r, "status") == "estimated" ? some(r, "junction_c").map { "≈ \(whole($0)) °C" } : nil }
    /// The words for a number an estimate needs, by the hub's id.
    static func need(_ id: String) -> String { switch id { case "ambient": Tr.k("gpui.mgmt.heat.need.ambient"); case "power": Tr.k("gpui.mgmt.heat.need.power"); default: Tr.k("gpui.mgmt.heat.need.resistance") } }
    static func lacks(_ r: JObject) -> String { Tr.gpui_mgmt_heat_lacks(what: strs(r, "missing").map(need).joined(separator: ", ")) }
    /// What may happen to a kind of part past its limit; the hub names the kind.
    static func riskOf(_ kind: String) -> String {
        switch kind {
        case "electrolytic": Tr.k("gpui.mgmt.thermal.risk.electrolytic")
        case "tantalum": Tr.k("gpui.mgmt.thermal.risk.tantalum")
        case "ceramic": Tr.k("gpui.mgmt.thermal.risk.ceramic")
        case "resistor": Tr.k("gpui.mgmt.thermal.risk.resistor")
        case "plastic": Tr.k("gpui.mgmt.thermal.risk.plastic")
        case "chip", "power": Tr.k("gpui.mgmt.thermal.risk.chip")
        default: ""
        }
    }
    /// A part past its limit in words: what it is over, what may happen, and to check its own limit when only its kind's is known.
    static func risk(_ r: JObject) -> String {
        let typical = flag(r, "typical"), ref = str(r, "ref"), t = whole(num(r, "celsius")), c = whole(num(r, "limit_c"))
        return [typical ? Tr.gpui_mgmt_thermal_over_typical(ref: ref, t: t, c: c) : Tr.gpui_mgmt_thermal_over(ref: ref, t: t, c: c), riskOf(str(r, "of")), typical ? Tr.k("gpui.mgmt.thermal.check") : ""]
            .filter { !$0.isEmpty }.joined(separator: " ")
    }
    /// One limit of a simulated case: the value, against the least or the most it may be.
    static func limit(_ l: JObject) -> String {
        let v = num(l, "value"), u = str(l, "unit"), what = str(l, "what")
        if let least = some(l, "least"), v < least || some(l, "most") == nil { return Tr.gpui_mgmt_cases_limit_least(what: what, value: unit(v, u), limit: unit(least, u)) }
        return Tr.gpui_mgmt_cases_limit_most(what: what, value: unit(v, u), limit: unit(num(l, "most"), u))
    }
    static func day(_ at: Int) -> String {
        let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.timeZone = TimeZone(identifier: "UTC"); f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date(timeIntervalSince1970: Double(at)))
    }

    /// What a map is asked of: a net, a simulated case, or neither (the board's temperature).
    struct Want: Equatable { var net = ""; var cas = ""; var kind: String }
    /// The cases are still being worked out: the hub tells the nets first.
    static func working(_ d: JObject) -> Bool { int(obj(d, "cases"), "working") > 0 }
    /// Whether the panel's data still has what the map is of.
    static func has(_ d: JObject, _ w: Want) -> Bool {
        if !w.cas.isEmpty { return objs(obj(d, "cases"), "rows").contains { str($0, "case") == w.cas } }
        if w.kind == "temperature" { return str(obj(d, "thermal"), "status") == "estimated" }
        return objs(d, "rows").contains { str($0, "net") == w.net && str($0, "status") == "computed" }
    }
    /// The entries a phone can show: a board at work (`run`) is played on the desktop alone, and a newer hub may tell of others.
    static func starts(_ d: JObject) -> [JObject] { objs(d, "starts").filter { ["fault", "voltage", "current", "heat", "film"].contains(str($0, "id")) } }
    /// What an entry of `starts` shows.
    static func wantOf(_ s: JObject) -> Want { Want(net: str(s, "net"), cas: str(s, "case"), kind: str(s, "kind")) }
    /// The hub's request an entry with nothing to show yet sends the agent.
    static func startAsk(_ d: JObject, _ s: JObject) -> String {
        switch str(s, "ask") { case "cases": str(obj(d, "cases"), "ask"); case "heat": str(obj(d, "heat"), "ask"); default: str(d, "ask") }
    }
    /// An entry's title, and what it says of itself.
    static func startWords(_ s: JObject) -> (title: String, under: String) {
        let title = switch str(s, "id") {
        case "fault": Tr.k("gpui.mgmt.start.fault")
        case "voltage": Tr.k("gpui.mgmt.start.voltage")
        case "current": Tr.k("gpui.mgmt.start.current")
        case "heat": Tr.k("gpui.mgmt.start.heat")
        default: Tr.k("gpui.mgmt.thermal.film")
        }
        let past = int(s, "past"), state = str(s, "state")
        if state == "working" { return (title, Tr.k("gpui.mgmt.thermal.film.working")) }
        if state != "ready" { return (title, Tr.k("gpui.mgmt.start.ask")) }
        if past > 0 { return (title, "\(str(s, "case")): \(Tr.gpui_mgmt_cases_past(n: past))") }
        if let p = obj(s, "part") { return (title, Tr.gpui_mgmt_thermal_part(ref: str(p, "ref"), c: whole(num(p, "celsius")))) }
        if let c = some(s, "c") { return (title, "≈ \(whole(c)) °C") }
        return (title, str(s, "case") + str(s, "net"))
    }
}

enum Models {
    /// A grade's words, and whether its parts want a better model.
    static func grade(_ g: String) -> (words: String, poor: Bool) {
        switch g {
        case "none": (Tr.k("gpui.mgmt.models.none"), true)
        case "missing": (Tr.k("gpui.mgmt.models.missing"), true)
        case "simple": (Tr.k("gpui.mgmt.models.simple"), true)
        case "generic": (Tr.k("gpui.mgmt.models.generic"), false)
        default: (Tr.k("gpui.mgmt.models.own"), false)
        }
    }
    static func file(_ path: String) -> String { path.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? path }
    /// What a row is called beside its references: the part number, else its values, else its footprint.
    static func what(_ r: JObject) -> String {
        let mpn = Power.str(r, "mpn"); if !mpn.isEmpty { return mpn }
        let v = Power.strs(r, "values"); if !v.isEmpty { return v.joined(separator: ", ") }
        return Power.str(r, "footprint").split(separator: ":").last.map(String.init) ?? ""
    }
    /// The open row's buttons, by what the hub says of it. A file of the person's own is on the computer: it is chosen there.
    static func buttons(_ r: JObject) -> [String] {
        let own = Power.str(r, "grade") == "own", back = Power.flag(r, "back")
        var v: [String] = []
        if Power.obj(r, "offer") != nil { v.append("use") }
        if !own && !Power.str(r, "ask").isEmpty { v.append("ask") }
        if !own && !Power.str(r, "mpn").isEmpty { v.append("search") }
        if back && !Power.str(r, "model").isEmpty { v.append("turn") }
        if back { v.append("back") }
        return v
    }
}

/// A map the hub worked out (`mgmt.power.map`): a net's copper, a case's circuit or the board's temperature, in the plot's micrometres.
final class NetMap {
    struct Step { let color: Int; let rings: [[CGPoint]] }
    /// `png`, `box`: the temperature's picture, and its left, top, right and bottom.
    struct Layer { let layer: Int; let steps: [Step]; let png: Data?; let box: CGRect? }
    /// `bad`: at fault or past its limit. `overWire`: a wire's number, over the wire and with no ring.
    struct Mark { let at: CGPoint; let text: String; let bad: Bool; let fault: Bool; let source: Bool; let overWire: Bool
        /// the pad or the part
        var name = ""
    }

    let net: String, cas: String, kind: String, opacity: Double, air: Double, amps: Bool
    let dark: [UInt32], light: [UInt32]
    /// each number beside the ramp and its place on it, 0 the foot
    let ticks: [(Double, Double)]
    /// back to front, as they are painted
    let layers: [Layer]
    let marks: [Mark], sheets: [NetMap], sheet: String, main: Bool
    /// how the board warms, played over the temperature's map
    let film: HeatFilm?
    /// Whether a layer is the board's back face: the hub tells the front first, and `layers` has it last.
    func back(_ i: Int) -> Bool { i != layers.count - 1 }
    /// The box of each outline of a sheet but the arrows: a name keeps off them.
    lazy var wires: [CGRect] = layers.flatMap(\.steps).flatMap(\.rings).filter { $0.count > 3 }.map { r in
        let xs = r.map(\.x), ys = r.map(\.y), x = xs.min()!, y = ys.min()!
        return CGRect(x: x, y: y, width: xs.max()! - x, height: ys.max()! - y)
    }

    /// nil: not a map this app knows how to paint.
    init?(_ v: JObject) {
        kind = Power.str(v, "kind")
        guard ["voltage", "current", "temperature"].contains(kind) else { return nil }
        func colours(_ k: String) -> [UInt32] { Power.strs(Power.obj(v, "colors"), k).compactMap { UInt32($0.drop(while: { $0 == "#" }), radix: 16) } }
        dark = colours("dark"); light = colours("light")
        let steps = (v["steps"] as? [Any])?.count ?? 0
        guard steps > 0, dark.count == steps, light.count == steps else { return nil }
        net = Power.str(v, "net"); cas = Power.str(v, "case"); amps = Power.str(v, "unit") == "A"; opacity = Power.some(v, "opacity") ?? 1; air = Power.num(v, "ambient_c")
        sheet = Power.str(v, "sheet"); main = Power.flag(v, "main")
        ticks = (v["ticks"] as? [Any] ?? []).map(Power.nums).filter { $0.count == 2 }.map { ($0[0], $0[1]) }
        layers = Power.objs(v, "layers").reversed().map { l in
            let b = Power.nums(l["box"])
            return Layer(layer: Power.int(l, "layer"), steps: (l["steps"] as? [[Any]] ?? []).compactMap { s in
                guard s.count > 1, let c = (s[0] as? NSNumber)?.intValue else { return nil }
                return Step(color: min(max(0, c), steps - 1), rings: (s[1] as? [Any] ?? []).map { r in let n = Power.nums(r); return stride(from: 0, to: n.count - 1, by: 2).map { CGPoint(x: n[$0], y: n[$0 + 1]) } })
            }, png: Data(base64Encoded: Power.str(l, "png")).flatMap { $0.isEmpty ? nil : $0 }, box: b.count == 4 ? CGRect(x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1]) : nil)
        }
        let (kindOf, inAmps) = (kind, amps)
        marks = Power.objs(v, "marks").compactMap { m in
            let at = Power.nums(m["at"]); guard at.count == 2 else { return nil }
            let pad = Power.str(m, "pad"), u = Power.str(m, "unit"), limit = Power.num(m, "limit"), fault = Power.flag(m, "fault"), source = Power.flag(m, "source")
            let over = Power.some(m, "over"), peak = Power.some(m, "peak")
            let text: String
            if fault { text = Tr.gpui_mgmt_cases_fault(what: pad) }
            else if let over { text = "\(pad) \(Power.unit(over, u)) \(over < limit ? "<" : ">") \(Power.unit(limit, u))" }
            else if kindOf == "temperature" { text = "\(pad) ≈ \(Power.whole(Power.some(m, "celsius") ?? peak ?? 0)) °C".trimmingCharacters(in: .whitespaces) }
            else if let peak { text = Self.say(kindOf, inAmps, peak) }
            else if source { text = pad }
            else { text = "\(pad) \(kindOf == "voltage" ? Power.unit(Power.num(m, "volts"), "V") : Power.unit(Power.num(m, "amps"), "A"))".trimmingCharacters(in: .whitespaces) }
            return Mark(at: CGPoint(x: at[0], y: at[1]), text: text, bad: fault || over != nil, fault: fault, source: source, overWire: Power.flag(m, "over_wire"), name: pad)
        }
        sheets = Power.objs(v, "sheets").compactMap { NetMap($0) }
        film = nil
    }
    /// The temperature's map with a film over it and the film's own scale: one scale for the whole of it, from the air's temperature.
    init(_ m: NetMap, film f: HeatFilm) {
        net = ""; cas = ""; kind = m.kind; opacity = m.opacity; air = f.air; amps = false
        dark = f.colors; light = f.colors; ticks = f.ticks.map { ($0, ($0 - f.air) / (f.high - f.air)) }
        layers = m.layers; marks = m.marks; sheets = []; sheet = ""; main = false; film = f
    }
    private static func say(_ kind: String, _ amps: Bool, _ v: Double) -> String {
        kind == "temperature" ? "\(Power.three(v)) °C" : kind == "voltage" ? Power.unit(v, "V") : amps ? Power.unit(v, "A") : "\(Power.three(v)) A/mm²"
    }

    /// The words beside the ramp: the foot of one that does not begin at zero holds all that is less, too.
    func legend() -> [(at: Double, text: String)] { ticks.map { (v, at) in (at, (at == 0 && v > 0 && kind != "temperature" ? "≤ " : "") + Self.say(kind, amps, v)) } }
    func head() -> String {
        switch kind {
        case "voltage": Tr.k(cas.isEmpty ? "gpui.mgmt.power.map.lost" : "gpui.mgmt.cases.at")
        case "current": Tr.k(amps ? "gpui.mgmt.cases.wires" : "gpui.mgmt.power.map.density")
        default: Tr.k("gpui.mgmt.power.map.temperature")
        }
    }
    func of() -> String { kind == "temperature" ? Tr.gpui_mgmt_thermal_air(c: Power.three(air)) : cas.isEmpty ? net : cas }

    /// What this map paints on a plot: itself on the live board, a case's map of the sheet on that sheet, nothing on Gerbers or a comparison.
    func on(_ key: String) -> NetMap? {
        if key.contains("|diff\n") { return nil }
        let p = key.split(separator: "|", maxSplits: 2, omittingEmptySubsequences: false).map(String.init)
        guard p.count == 3 else { return nil }
        if p[0] == "0" { return self }
        guard p[0] == "1" else { return nil }
        let root = p[1].hasSuffix("/") ? String(p[1].dropLast()) : p[1]
        return sheets.first { p[2].isEmpty ? $0.main : $0.sheet == p[2] || $0.sheet == root + "/" + p[2] }
    }
    /// The layers to paint, the back first and the lifted one last, hidden ones not at all; a map that lets the board through is painted of the
    /// topmost alone, or two would mix into a colour of neither.
    func shown(off: UInt32, lift: Int) -> [Layer] {
        let seen = layers.filter { !(0..<32).contains($0.layer) || off >> UInt32($0.layer) & 1 == 0 }
        let order = seen.filter { $0.layer != lift } + seen.filter { $0.layer == lift }
        return opacity < 1 ? Array(order.suffix(1)) : order
    }

    private static func free(_ r: CGRect, _ width: CGFloat, _ taken: [CGRect]) -> Bool {
        r.minX >= 0 && r.maxX <= width && !taken.contains { r.minX < $0.maxX && r.maxX > $0.minX && r.minY < $0.maxY && r.maxY > $0.minY }
    }
    /// Where a name goes beside its ring: to the right, or the left near the edge, else the nearest free height on either side; it joins `taken`.
    static func placeName(_ p: CGPoint, _ size: CGSize, width: CGFloat, taken: inout [CGRect]) -> CGRect {
        let ring: CGFloat = 13, right = p.x + ring, left = p.x - ring - size.width
        let sides = right + size.width > width ? [left, right] : [right, left]
        var at = CGRect(origin: CGPoint(x: sides[0], y: p.y - size.height / 2), size: size)
        search: for k in 0..<60 {
            for x in sides {
                let r = CGRect(origin: CGPoint(x: x, y: p.y - size.height / 2 + (size.height + 2) / 2 * CGFloat((k + 1) / 2) * (k % 2 == 1 ? -1 : 1)), size: size)
                if free(r, width, taken) { at = r; break search }
            }
        }
        taken.append(at)
        return at
    }
    /// Where a wire's number goes: over the middle of the wire, or under it, else as a name.
    static func placeOver(_ p: CGPoint, _ size: CGSize, width: CGFloat, taken: inout [CGRect]) -> CGRect {
        for y in [p.y - size.height - 6, p.y + 6] {
            let r = CGRect(origin: CGPoint(x: p.x - size.width / 2, y: y), size: size)
            if free(r, width, taken) { taken.append(r); return r }
        }
        return placeName(p, size, width: width, taken: &taken)
    }
}

/// How the board warms from the air's temperature to its steady one (`mgmt.power.film`), played over the temperature's map: the web's rules
/// (web/src/viewers/heat-film.ts, heat-data.ts) and Android's HeatFilm. The hub decides the instants, the colours, the numbers on the scale and
/// what happens.
final class HeatFilm {
    /// `kind`: "warms", "limit" or "melts" (the film ends there; no `ref`: the board); `typical`: the limit is its kind's (`of`), not its own.
    struct Event { let at: Double; let kind: String; let ref: String; let limit: Double; let of: String; let typical: Bool }
    /// `of`: the `id` of the board's temperature it leads to. `at`: the instants, s. `box`: micrometres.
    let of: String, air: Double, high: Double, ticks: [Double], colors: [UInt32], at: [Double], nx: Int, ny: Int, box: CGRect, events: [Event]
    private let scale: Double, faces: [UInt8], hot: [Double], parts: [String: [Double]]

    /// How long the whole film plays, s, and how many times faster it can go.
    static let plays = 14.0
    static let speeds = [0.5, 1, 2, 4]

    /// nil: not a film this app can play.
    init?(_ v: JObject) {
        at = Power.nums(v["at"]); hot = Power.nums(v["hottest"]); nx = Power.int(v, "nx"); ny = Power.int(v, "ny")
        colors = Power.strs(v, "colors").compactMap { UInt32($0.drop(while: { $0 == "#" }), radix: 16) }
        air = Power.num(v, "ambient_c"); high = Power.num(v, "high"); scale = Power.num(v, "scale")
        guard !at.isEmpty, hot.count == at.count, (1...4096).contains(nx), (1...4096).contains(ny), colors.count > 1, high > air,
              let cells = Data(base64Encoded: Power.str(v, "faces")), cells.count == at.count * 4 * nx * ny else { return nil }
        faces = [UInt8](cells); of = Power.str(v, "of"); ticks = Power.nums(v["ticks"])
        let cell = Power.num(v, "pitch") * 1000, count = at.count
        box = CGRect(x: Power.num(v, "x0") * 1000, y: Power.num(v, "y0") * 1000, width: Double(nx) * cell, height: Double(ny) * cell)
        parts = (Power.obj(v, "parts") ?? [:]).mapValues { Power.nums($0) }.filter { $0.value.count == count }
        events = Power.objs(v, "events").map { Event(at: Power.num($0, "at"), kind: Power.str($0, "kind"), ref: Power.str($0, "ref"), limit: Power.num($0, "limit_c"), of: Power.str($0, "of"), typical: Power.flag($0, "typical")) }.sorted { $0.at < $1.at }
    }

    /// Most happens at first, so the bar's way (0 to 1) is the root of the time.
    func seconds(_ way: Double) -> Double { way * way * at[at.count - 1] }
    static func clock(_ s: Double) -> String {
        if s < 60 { return "\(Int(s.rounded())) s" }
        let rest = Int(s) % 60
        return "\(Int(s) / 60) min \(rest < 10 ? "0" : "")\(rest) s"
    }
    /// The two instants `s` is between, and how far it is from the first to the second.
    private func between(_ s: Double) -> (Int, Int, Double) {
        if at.count < 2 { return (0, 0, 0) }
        var i = 0
        while i < at.count - 2 && at[i + 1] <= s { i += 1 }
        return (i, i + 1, min(1, max(0, (s - at[i]) / (at[i + 1] - at[i]))))
    }
    private func value(_ v: [Double], _ s: Double) -> Double { let (i, j, f) = between(s); return v[i] + (v[j] - v[i]) * f }
    func hottest(_ s: Double) -> Double { value(hot, s) }
    func over(_ s: Double) -> Bool { events.contains { $0.kind == "limit" && $0.at <= s } }
    /// What has happened by `s`, the last of it; before anything has, nothing.
    func saying(_ s: Double) -> String {
        guard let e = events.last(where: { $0.at <= s }) else { return "" }
        if e.kind == "melts" { return e.ref.isEmpty ? Tr.gpui_mgmt_thermal_film_melts_board(c: Power.three(e.limit)) : Tr.gpui_mgmt_thermal_film_melts(ref: e.ref, c: Power.three(e.limit)) }
        if e.kind != "limit" { return Tr.gpui_mgmt_thermal_film_warms(ref: e.ref) }
        let c = Power.three(e.limit), first = e.typical ? Tr.gpui_mgmt_thermal_film_typical(ref: e.ref, c: c) : Tr.gpui_mgmt_thermal_film_limit(ref: e.ref, c: c)
        return "\(first) \(Power.riskOf(e.of))".trimmingCharacters(in: .whitespaces)
    }
    /// The parts' temperatures at `s` where the map has them named; one past its limit by then is marked so.
    func marks(_ map: NetMap, _ s: Double) -> [NetMap.Mark] {
        map.marks.compactMap { m in
            guard let v = parts[m.name] else { return nil }
            let past = events.contains { $0.kind == "limit" && $0.ref == m.name && $0.at <= s }
            return NetMap.Mark(at: m.at, text: "\(m.name) ≈ \(Power.whole(value(v, s))) °C", bad: past, fault: false, source: false, overWire: false, name: m.name)
        }
    }
    /// A face at `s`: red, green, blue and 255 for each cell, row by row.
    func pixels(_ s: Double, back: Bool) -> [UInt8] {
        let (i, j, f) = between(s), n = nx * ny, face = back ? n : 0, last = colors.count - 1
        let shades = colors.map { (Double($0 >> 16 & 255), Double($0 >> 8 & 255), Double($0 & 255)) }
        var out = [UInt8](repeating: 255, count: n * 4)
        faces.withUnsafeBufferPointer { b in
            for k in 0..<n {
                let p = (i * 2 * n + face + k) * 2, q = (j * 2 * n + face + k) * 2
                let from = Double(Int(b[p]) | Int(b[p + 1]) << 8), to = Double(Int(b[q]) | Int(b[q + 1]) << 8)
                let place = min(1, max(0, (from + (to - from) * f) * scale / (high - air))) * Double(last)
                let c = min(Int(place), last - 1), t = place - Double(c), x = shades[c], y = shades[c + 1]
                out[k * 4] = UInt8((x.0 + (y.0 - x.0) * t).rounded()); out[k * 4 + 1] = UInt8((x.1 + (y.1 - x.1) * t).rounded()); out[k * 4 + 2] = UInt8((x.2 + (y.2 - x.2) * t).rounded())
            }
        }
        return out
    }

    /// How far the bar is, 0 to 1, and who draws it.
    @MainActor private(set) var way = 0.0
    @MainActor var moved: (@MainActor () -> Void)?
    @MainActor func go(_ to: Double) { way = to; moved?() }
}
