import SwiftUI

// The Power and 3D models panels on the phone (DataMgmt.swift hosts them), as the desktop draws them (native/gpui/src/screens/mgmt_power.rs,
// mgmt_models.rs) and Android (DataPower.kt). What they say is worked out in PowerModel.swift; the numbers are the hub's.

/// What is open in the Power panel and the map on show: kept over a change of tab, so a case picked beside the board is on the schematic too.
@Observable @MainActor
final class PowerState {
    enum Row: Equatable { case net(String), part(String), fault(String) }
    var sel: Row?
    private(set) var want: Power.Want?
    private var plain: NetMap?
    private var played: NetMap?
    var map: NetMap? { played ?? plain }
    /// how the board warms, over the temperature's map while it is on; `way` is how far the bar is, 0 to 1
    private(set) var film: HeatFilm?
    private(set) var filming = false
    private(set) var way = 0.0
    private(set) var playing = false
    var speed = 1.0
    @ObservationIgnored private var filmAsk = 0
    @ObservationIgnored private var ticking: Task<Void, Never>?
    private(set) var asking = false
    var said = ""
    @ObservationIgnored private var board = ""
    @ObservationIgnored private var asked = 0
    /// the hub's news the map was asked with
    @ObservationIgnored private var of: Data?

    /// the entry pressed while the hub was still working it out: shown when it is ready, unless something else is looked at first
    var next = ""
    func clearMap() { next = ""; closeFilm(); want = nil; plain = nil; asking = false; of = nil; asked += 1 }
    func clear() { clearMap(); sel = nil; said = "" }
    /// Another board: the last one's map goes.
    func show(board digest: String) { if !digest.isEmpty, digest != board { clear(); board = digest } }
    /// A press on a map's button: that map, or none when it is the one on.
    func toggle(_ w: Power.Want, _ client: DataClient) { next = ""; closeFilm(); if want == w { clearMap() } else { want = w; ask(client) } }
    /// The panel's data came anew: the map is asked for again (the one on show stays until then), or goes when what it is of has gone.
    func follow(_ d: JObject, _ client: DataClient) {
        guard let w = want, of != client.mgmtRaw("power") else { return }
        if !w.cas.isEmpty, Power.working(d) { return }
        if !Power.has(d, w) { clearMap(); return }
        ask(client)
        if let film, film.of != Power.str(Power.obj(d, "thermal"), "id") { askFilm(client, opens: false) }
    }
    func closeFilm() { stop(); film = nil; played = nil; filming = false; way = 0; filmAsk += 1 }
    /// The film over the temperature's map, or away with it.
    func toggleFilm(_ client: DataClient) {
        next = ""
        if film != nil || filming { closeFilm(); return }
        let w = Power.Want(kind: "temperature")
        if want != w { want = w; ask(client) }
        askFilm(client, opens: true)
    }
    private func askFilm(_ client: DataClient, opens: Bool) {
        filmAsk += 1; filming = true; said = ""
        let n = filmAsk
        Task {
            do {
                let v = try await client.powerFilm()
                guard n == filmAsk else { return }
                guard let f = HeatFilm(v) else { closeFilm(); return }
                film = f; filming = false; join()
                // it opens at its end and waits when the system asks for less motion
                if opens { let still = UIAccessibility.isReduceMotionEnabled; seek(still ? 1 : 0); if !still { play() } } else { seek(way) }
            } catch { if n == filmAsk { closeFilm(); said = Tr.t(error.localizedDescription) } }
        }
    }
    private func join() { if let film, let plain, plain.kind == "temperature" { played = NetMap(plain, film: film) } else { played = nil } }
    private func seek(_ to: Double) { way = min(1, max(0, to)); film?.go(way) }
    /// The person moves the bar.
    func drag(_ to: Double) { stop(); seek(to) }
    func stop() { ticking?.cancel(); ticking = nil; playing = false }
    /// Play or stop; at its end it starts over. It ticks only while it plays.
    func play() {
        if playing { stop(); return }
        if way >= 1 { seek(0) }
        playing = true
        ticking = Task { [weak self] in
            var last = Date()
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 33_000_000)
                guard let self, !Task.isCancelled else { return }
                let now = Date()
                self.seek(self.way + min(0.1, now.timeIntervalSince(last)) / HeatFilm.plays * self.speed); last = now
                if self.way >= 1 { self.stop(); return }
            }
        }
    }
    private func ask(_ client: DataClient) {
        guard let w = want else { return }
        of = client.mgmtRaw("power"); asked += 1; asking = true; said = ""
        let n = asked
        Task {
            do {
                let v = try await client.powerMap(w)
                guard n == asked else { return }
                plain = NetMap(v); asking = false; join()
            } catch { if n == asked { clearMap(); said = Tr.t(error.localizedDescription) } }
        }
    }
}

private func ink(_ tone: String, _ plain: Color) -> Color {
    switch tone { case "ok": BackplaneDesign.ok; case "warn": BackplaneDesign.warn; case "bad": BackplaneDesign.bad; case "faint": BackplaneDesign.faint; case "dim": BackplaneDesign.dim; default: plain }
}
/// A sentence of the hub's, in the person's language.
private func told(_ o: JObject?, _ k: String) -> String { let words = Power.str(o, k); return Tr.t(words) }
/// One of a list's rows, by its name.
private struct Item: Identifiable { let id: String; let o: JObject }
private func items(_ rows: [JObject], _ k: String) -> [Item] { rows.map { Item(id: Power.str($0, k), o: $0) } }

private struct Say: View {
    let text: String; var color = BackplaneDesign.dim
    init(_ text: String, _ color: Color = BackplaneDesign.dim) { self.text = text; self.color = color }
    var body: some View { Text(streamed(text)).dui(12).foregroundStyle(color).fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading) }
}
/// A section's title and its buttons.
private struct Head<B: View>: View {
    let title: String
    @ViewBuilder let buttons: B
    var body: some View {
        HStack(spacing: 6) { Text(title).dui(12, weight: .semibold).foregroundStyle(BackplaneDesign.dim).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading); buttons }
            .padding(.horizontal, 12).padding(.vertical, 6).background(BackplaneDesign.panel)
        DLine()
    }
}
private struct Press<C: View>: View {
    let on: Bool; let id: String; let act: () -> Void
    @ViewBuilder let content: C
    var body: some View {
        Button(action: act) {
            VStack(alignment: .leading, spacing: 2) { content }.padding(.horizontal, 12).padding(.vertical, 8).frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .background(on ? BackplaneDesign.panel : BackplaneDesign.background).overlay(alignment: .leading) { if on { Rectangle().fill(BackplaneDesign.accent).frame(width: 2) } }.contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityIdentifier(id).accessibilityAddTraits(on ? .isSelected : [])
        DLine()
    }
}
private struct Detail<C: View>: View {
    let id: String
    @ViewBuilder let content: C
    var body: some View {
        VStack(alignment: .leading, spacing: 4) { content }.padding(.leading, 20).padding(.trailing, 12).padding(.vertical, 8).frame(maxWidth: .infinity, alignment: .leading)
            .background(BackplaneDesign.panel).accessibilityElement(children: .contain).accessibilityIdentifier(id)
        DLine()
    }
}
private let WIDE: [CGFloat] = [76, 76, 52]
private struct Cell: View {
    let text: String; let width: CGFloat; let color: Color; var size: CGFloat = 12
    init(_ text: String, _ width: CGFloat, _ color: Color = BackplaneDesign.text, _ size: CGFloat = 12) { self.text = text; self.width = width; self.color = color; self.size = size }
    var body: some View { Text(streamed(text)).dmono(size).foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.7).frame(width: width, alignment: .trailing) }
}
private struct Line<C: View>: View {
    let name: String; var color = BackplaneDesign.text; var size: CGFloat = 13
    @ViewBuilder let cells: C
    var body: some View { HStack(spacing: 0) { Text(streamed(name)).dmono(size).foregroundStyle(color).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading); cells } }
}
@MainActor private func note(_ s: String, _ c: Color = BackplaneDesign.dim) -> some View { Text(streamed(s)).dui(13).foregroundStyle(c).padding(12).frame(maxWidth: .infinity, alignment: .leading) }

/// The film's bar: play, how fast, the instant, and what has happened by then in words. The map over the board shows it.
private struct FilmBar: View {
    @Bindable var st: PowerState
    let film: HeatFilm
    var body: some View {
        let s = film.seconds(st.way), clock = HeatFilm.clock(s), pace = Power.three(st.speed) + "×"
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Button(Tr.k(st.playing ? "gpui.mgmt.thermal.film.pause" : "gpui.mgmt.thermal.film.play")) { st.play() }.buttonStyle(DButton(primary: true, compact: true)).accessibilityIdentifier("mgmt.power.film.play")
                Button(pace) { let i = HeatFilm.speeds.firstIndex(of: st.speed) ?? 0; st.speed = HeatFilm.speeds[(i + 1) % HeatFilm.speeds.count] }
                    .buttonStyle(DButton(compact: true)).accessibilityLabel(Tr.k("gpui.mgmt.thermal.film.speed")).accessibilityValue(pace).accessibilityIdentifier("mgmt.power.film.speed")
                Spacer(minLength: 0)
                Button(Tr.k("common.close")) { st.closeFilm() }.buttonStyle(DButton(compact: true)).accessibilityIdentifier("mgmt.power.film.close")
            }
            Slider(value: Binding(get: { st.way }, set: { st.drag($0) }), in: 0...1).tint(BackplaneDesign.accent)
                .accessibilityLabel(Tr.k("gpui.mgmt.thermal.film.time")).accessibilityValue(clock).accessibilityIdentifier("mgmt.power.film.time")
            Line(name: clock) { Text(Tr.gpui_mgmt_thermal_film_hottest(c: Power.whole(film.hottest(s)))).dui(12).foregroundStyle(BackplaneDesign.text).lineLimit(1) }
            // two lines kept for it, so that nothing below jumps as it speaks
            Say(film.saying(s), film.over(s) ? BackplaneDesign.warn : BackplaneDesign.dim).frame(minHeight: 32, alignment: .top)
            Say(Tr.k("gpui.mgmt.thermal.film.note"), BackplaneDesign.faint)
        }.accessibilityElement(children: .contain).accessibilityIdentifier("mgmt.power.film.bar")
    }
}

// MARK: Power
struct DataPowerPanel: View {
    @Bindable var client: DataClient
    let thread: String
    /// lights a net or a part in the drawing beside the panel (nil: nothing)
    let light: (DesignFocus?) -> Void
    @State private var picking = false
    private var st: PowerState { client.power }

    private func ask(_ text: String) { if !text.isEmpty, !thread.isEmpty { client.send(thread, text); st.said = Tr.k("android.mgmt.sent") } }
    private func run(_ what: @escaping () async throws -> Void) { Task { do { try await what() } catch { st.said = Tr.t(error.localizedDescription) } } }
    private func call(_ what: String, _ of: String, _ name: String) { run { try await client.powerCall(what, of, name) } }
    private func forget(_ of: String, _ name: String) { st.sel = nil; st.clearMap(); light(nil); call("forget", of, name) }
    private func press(_ row: PowerState.Row) {
        if st.sel == row { st.clear(); light(nil); return }
        st.sel = row
        switch row {
        case .net(let n): st.clearMap(); light(DesignFocus(name: "net", value: n)); call("show", "net", n)
        case .part(let n):
            // the board's temperature stays while its parts are looked at
            if st.want?.kind != "temperature" { st.clearMap() }
            light(DesignFocus(value: n)); call("show", "ref", n)
        case .fault(let n):
            light(nil)
            if st.want?.cas != n { st.toggle(Power.Want(cas: n, kind: st.want.flatMap { $0.cas.isEmpty ? nil : $0.kind } ?? "voltage"), client) }
            call("show", "case", n)
        }
    }

    var body: some View {
        let _ = client.mgmtRev
        if let d = client.mgmtObject("power") {
            if Power.str(d, "board").isEmpty { note(Tr.k("gpui.mgmt.power.noboard")) } else { list(d) }
        } else { note(Tr.k("gpui.mgmt.power.reading")) }
    }

    private func list(_ d: JObject) -> some View {
        let rows = Power.objs(d, "rows"), cases = Power.obj(d, "cases"), faults = !Power.objs(cases, "rows").isEmpty, against = Power.obj(d, "against")
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                starts(d)
                if let a = Power.obj(d, "advice") { advice(a) }
                Head(title: Tr.gpui_mgmt_power_nets(n: rows.count + Power.int(d, "more"))) {
                    Button(Tr.k("gpui.mgmt.power.compare")) {
                        picking.toggle()
                        if picking { Task { await client.mgmtWatch(client.mgmtProject) } } // the hub looks for new commits
                    }.buttonStyle(DButton(primary: picking || against != nil, compact: true)).accessibilityIdentifier("mgmt.power.compare")
                    asks(d, "mgmt.power.ask")
                }
                if picking { versions(d) }
                if let a = against { compared(a) }
                if st.asking { note(Tr.k("gpui.mgmt.thermal.film.working")); DLine() }
                if !st.said.isEmpty { note(st.said).accessibilityIdentifier("mgmt.power.said"); DLine() }
                // what a fault does stands over the nets once there is a case; until then it is an offer at the foot
                if faults, let cases { faultList(cases) }
                if rows.isEmpty { note(Tr.k("gpui.mgmt.power.none"), BackplaneDesign.faint); DLine() } else { nets(rows) }
                if let t = Power.obj(d, "thermal") { thermal(t) }
                if let h = Power.obj(d, "heat") { heat(h, beside: Power.str(Power.obj(d, "thermal"), "status") == "estimated") }
                if !faults, let cases { faultList(cases) }
            }
        }
        .accessibilityIdentifier("mgmt.power.rows")
        .onAppear { st.follow(d, client); startNext(d) }
        .onDisappear { st.stop() }
        .onChange(of: client.mgmtRaw("power")) { _, _ in if let d = client.mgmtObject("power") { st.follow(d, client); startNext(d) } }
        .onChange(of: client.mgmtDigest) { _, _ in picking = false }
    }
    /// What there is to see, at the head of the panel: a press shows it, or asks the agent for it.
    @ViewBuilder private func starts(_ d: JObject) -> some View {
        let all = items(Power.starts(d), "id")
        if !all.isEmpty { Head(title: Tr.k("gpui.mgmt.start.title")) { EmptyView() } }
        ForEach(all) { s in
            let words = Power.startWords(s.o), film = Power.str(s.o, "kind") == "film", ready = Power.str(s.o, "state") == "ready"
            Press(on: st.next == s.id || (film ? st.film != nil : st.want == Power.wantOf(s.o) && st.film == nil), id: "mgmt.start.\(s.id)", act: { start(d, s.o) }) {
                Text(words.title).dui(14).foregroundStyle(BackplaneDesign.text).lineLimit(1)
                Text(streamed(film && st.filming ? Tr.k("gpui.mgmt.thermal.film.working") : words.under)).dui(12).multilineTextAlignment(.leading).lineLimit(2)
                    .foregroundStyle(ready ? ink(Power.str(s.o, "tone"), BackplaneDesign.dim) : BackplaneDesign.faint)
            }
        }
    }
    /// What to improve: a press shows where, the button asks the agent to do it.
    @ViewBuilder private func advice(_ a: JObject) -> some View {
        let all = items(Power.objs(a, "rows"), "id")
        Head(title: Tr.k("gpui.mgmt.advice.title")) { EmptyView() }
        if all.isEmpty { Say(Tr.k((a["working"] as? Bool) == true ? "gpui.mgmt.advice.working" : "gpui.mgmt.advice.none"), BackplaneDesign.faint) }
        ForEach(all) { r in
            let of = Power.str(r.o, "ref").isEmpty ? "net" : "ref"
            let say = Power.str(r.o, "say"), fix = Power.str(r.o, "do"), source = Power.str(r.o, "source")
            Press(on: false, id: "mgmt.advice.\(r.id)", act: { if !Power.str(r.o, of).isEmpty { call("show", of, Power.str(r.o, of)) } }) {
                Text(streamed(Tr.t(say))).dui(12).multilineTextAlignment(.leading).foregroundStyle(ink(Power.str(r.o, "tone"), BackplaneDesign.dim))
                Text(streamed(Tr.t(fix))).dui(14).multilineTextAlignment(.leading).foregroundStyle(BackplaneDesign.text)
                Text(streamed(Tr.t(source))).dui(11).multilineTextAlignment(.leading).foregroundStyle(BackplaneDesign.faint)
            }
            asks(r.o, "mgmt.advice.ask.\(r.id)").padding(.horizontal, 12).padding(.vertical, 6)
        }
        if Power.int(a, "more") > 0 { Say(Tr.gpui_mgmt_advice_more(n: String(Power.int(a, "more"))), BackplaneDesign.faint) }
    }
    /// The one pressed too early.
    private func startNext(_ d: JObject) {
        guard let s = Power.starts(d).first(where: { Power.str($0, "id") == st.next }), Power.str(s, "state") != "working" else { return }
        st.next = ""
        if Power.str(s, "state") == "ready" { start(d, s) }
    }
    private func start(_ d: JObject, _ s: JObject) {
        let w = Power.wantOf(s), state = Power.str(s, "state")
        if state == "ask" { ask(Power.startAsk(d, s)); return }
        if state != "ready" {
            let id = Power.str(s, "id"), again = st.next == id
            st.clear(); if !again { st.next = id }
            return
        }
        if w.kind == "film" { st.toggleFilm(client); return }
        let off = st.want == w && st.film == nil
        st.sel = off ? nil : !w.cas.isEmpty ? .fault(w.cas) : !w.net.isEmpty ? .net(w.net) : nil
        st.toggle(w, client)
        if st.sel != nil { call("show", w.cas.isEmpty ? "net" : "case", w.cas + w.net) }
    }
    @ViewBuilder private func asks(_ d: JObject, _ id: String) -> some View {
        let text = Power.str(d, "ask")
        if !text.isEmpty { Button(Tr.k("gpui.mgmt.power.ask")) { ask(text) }.buttonStyle(DButton(compact: true)).accessibilityIdentifier(id) }
    }

    /// The board's versions to compare with, newest first; the one in use, pressed again, stops the comparison.
    @ViewBuilder private func versions(_ d: JObject) -> some View {
        let used = Power.str(Power.obj(d, "against"), "rev"), all = items(Power.objs(d, "versions"), "rev")
        let pick = { (rev: String) in picking = false; call("compare", "rev", rev) }
        if !used.isEmpty { Press(on: false, id: "mgmt.power.stop", act: { pick("") }) { Text(Tr.k("gpui.mgmt.power.compare.stop")).dui(13).foregroundStyle(BackplaneDesign.accent) } }
        ForEach(all) { v in
            let label = Power.str(v.o, "label"), day = Power.day(Power.int(v.o, "at"))
            Press(on: v.id == used, id: "mgmt.power.version.\(v.id)", act: { pick(v.id == used ? "" : v.id) }) {
                HStack { Text(streamed(label)).dui(13).foregroundStyle(BackplaneDesign.text).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading); Text(day).dmono(11).foregroundStyle(BackplaneDesign.dim) }
            }
        }
        if all.isEmpty { note(Tr.k("gpui.mgmt.power.compare.none")); DLine() }
    }
    @ViewBuilder private func compared(_ a: JObject) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Say(Tr.gpui_mgmt_power_compare_with(label: Power.str(a, "label"), day: Power.day(Power.int(a, "at"))))
            if Power.str(a, "error").isEmpty { Say(Tr.gpui_mgmt_power_compare_tally(worse: Power.int(a, "worse"), better: Power.int(a, "better")), BackplaneDesign.text) }
            else { Say(Tr.k("gpui.mgmt.power.compare.unread"), BackplaneDesign.bad) }
        }.padding(.horizontal, 12).padding(.vertical, 6).accessibilityIdentifier("mgmt.power.against")
        DLine()
    }
    private func maps(_ id: String, _ of: @escaping (String) -> Power.Want) -> some View {
        HStack(spacing: 6) {
            Text(Tr.k("gpui.mgmt.power.map")).dui(12).foregroundStyle(BackplaneDesign.dim).frame(maxWidth: .infinity, alignment: .leading)
            ForEach(["voltage", "current"], id: \.self) { kind in
                Button(kind == "voltage" ? Tr.k("gpui.mgmt.power.map.voltage") : Tr.k("gpui.mgmt.power.map.current")) { st.toggle(of(kind), client) }
                    .buttonStyle(DButton(primary: st.want == of(kind), compact: true)).accessibilityIdentifier("\(id).\(kind)")
            }
        }
    }
    private func foot(_ of: String, _ name: String, _ more: JObject? = nil) -> some View {
        HStack(spacing: 6) { Spacer(minLength: 0); if let more { asks(more, "mgmt.power.find") }
            Button(Tr.k("common.remove")) { forget(of, name) }.buttonStyle(DButton(compact: true)).accessibilityIdentifier("mgmt.power.forget") }
    }
    @ViewBuilder private func most(_ m: JObject?) -> some View {
        if let m { Say(Tr.gpui_mgmt_power_most(what: told(m, "what"), amps: Power.unit(Power.num(m, "amps"), "A"), limit: Power.unit(Power.num(m, "limit_amps"), "A"))) }
    }

    // MARK: nets
    @ViewBuilder private func nets(_ rows: [JObject]) -> some View {
        Line(name: Tr.k("gpui.mgmt.power.net"), color: BackplaneDesign.dim, size: 11) {
            Cell(Tr.k("gpui.mgmt.power.drop"), WIDE[0], BackplaneDesign.dim, 11); Cell(Tr.k("gpui.mgmt.power.loss"), WIDE[1], BackplaneDesign.dim, 11); Cell(Tr.k("gpui.mgmt.power.load"), WIDE[2], BackplaneDesign.dim, 11)
        }.padding(.horizontal, 12).padding(.vertical, 4)
        DLine()
        ForEach(items(rows, "net")) { r in
            Press(on: st.sel == .net(r.id), id: "mgmt.power.row.\(r.id)", act: { press(.net(r.id)) }) { netRow(r.id, r.o) }
            if st.sel == .net(r.id) { netDetail(r.id, r.o) }
        }
    }
    @ViewBuilder private func netRow(_ net: String, _ r: JObject) -> some View {
        let tone = ink(Power.str(r, "tone"), BackplaneDesign.text), failed = Power.str(r, "status") == "error"
        Line(name: net) {
            if let n = Power.numbers(r) { Cell(n[0], WIDE[0]); Cell(n[1], WIDE[1]); Cell(n[2], WIDE[2], tone) }
            else { Text(failed ? Tr.k("gpui.mgmt.power.failed") : Tr.k("gpui.mgmt.power.notcomputed")).dui(12).foregroundStyle(tone) }
        }
        if Power.obj(r, "was") != nil {
            let c = Power.changes(r)
            if let c, c.contains(where: { $0 != "=" }) {
                let t = ink(Power.str(Power.obj(r, "change"), "tone"), BackplaneDesign.dim)
                Line(name: "") { Cell(c[0], WIDE[0], t, 11); Cell(c[1], WIDE[1], t, 11); Cell(c[2], WIDE[2], t, 11) }
            } else { Text(c == nil ? Tr.k("gpui.mgmt.power.compare.not") : Tr.k("gpui.mgmt.power.compare.same")).dui(11).foregroundStyle(BackplaneDesign.faint).frame(maxWidth: .infinity, alignment: .trailing) }
        }
    }
    /// What a pressed net says under itself: its loads, the most loaded piece, what is over, why there is no number, what was assumed.
    private func netDetail(_ net: String, _ r: JObject) -> some View {
        let reason = Power.str(r, "reason"), more = Power.int(r, "more_loads"), over = Power.int(r, "over"), failed = Power.str(r, "status") == "error"
        return Detail(id: "mgmt.power.detail") {
            if Power.str(r, "status") == "computed" { maps("mgmt.power.map") { Power.Want(net: net, kind: $0) } }
            Say(Tr.gpui_mgmt_power_from(source: Power.str(r, "source"), amps: Power.unit(Power.num(r, "amps"), "A")))
            if !reason.isEmpty { Say(Tr.t(reason), failed ? BackplaneDesign.bad : BackplaneDesign.text) }
            ForEach(Array(Power.objs(r, "loads").enumerated()), id: \.offset) { _, l in
                let amps = Power.unit(Power.num(l, "amps"), "A")
                Line(name: Power.str(l, "pad"), size: 12) {
                    Text(streamed(amps)).dmono(11).foregroundStyle(BackplaneDesign.dim)
                    if let w = Power.some(l, "was_mv") { Text(streamed("  \(Power.unit(w / 1000, "V")) →")).dmono(11).foregroundStyle(BackplaneDesign.faint) }
                    Cell(Power.unit(Power.num(l, "drop_mv") / 1000, "V"), WIDE[0])
                }
            }
            if more > 0 { Say(Tr.gpui_mgmt_power_moreloads(n: more)) }
            if let h = Power.obj(r, "hot") { Say(Tr.gpui_mgmt_power_hot(c: Power.three(Power.num(h, "copper_c")), drop: Power.unit(Power.num(h, "drop_mv") / 1000, "V"), loss: Power.unit(Power.num(h, "loss_w"), "W"))) }
            most(Power.obj(r, "most_loaded"))
            before(Power.obj(r, "was"))
            if over > 0 { Say(Tr.gpui_mgmt_power_over(n: over), BackplaneDesign.warn) }
            ForEach(Power.strs(r, "warnings"), id: \.self) { Say(Tr.t($0), BackplaneDesign.warn) }
            Say(Tr.gpui_mgmt_power_assumed(c: Power.three(Power.num(r, "copper_c")), um: Power.three(Power.num(r, "plating_um"))), BackplaneDesign.faint)
            foot("net", net)
        }
    }
    @ViewBuilder private func before(_ w: JObject?) -> some View {
        if let n = Power.numbers(w) { Say(Tr.gpui_mgmt_power_compare_before(drop: n[0], loss: n[1], load: n[2])) }
        else if !Power.str(w, "reason").isEmpty { Say(Tr.gpui_mgmt_power_compare_reason(reason: told(w, "reason"))) }
    }

    // MARK: temperature
    /// The whole board's estimated temperature, with its map: what it was worked out from, or what is missing.
    @ViewBuilder private func thermal(_ b: JObject) -> some View {
        let status = Power.str(b, "status"), want = Power.Want(kind: "temperature")
        Head(title: Tr.k("gpui.mgmt.thermal.title")) {
            if status == "estimated" { Button(Tr.k("gpui.mgmt.power.map")) { st.toggle(want, client) }.buttonStyle(DButton(primary: st.want == want && st.film == nil, compact: true)).accessibilityIdentifier("mgmt.power.map.temperature") }
        }
        VStack(alignment: .leading, spacing: 4) {
            if status == "estimated" {
                if let film = st.film { FilmBar(st: st, film: film) }
                else { Button(Tr.k(st.filming ? "gpui.mgmt.thermal.film.working" : "gpui.mgmt.thermal.film")) { st.toggleFilm(client) }.buttonStyle(DButton(compact: true)).accessibilityIdentifier("mgmt.power.film") }
            }
            if status == "estimated" { boardHeat(b) } else if status == "error" { Say(told(b, "reason"), BackplaneDesign.bad) } else { Say(Power.lacks(b), BackplaneDesign.faint) }
        }.padding(.horizontal, 12).padding(.vertical, 8)
        DLine()
    }
    @ViewBuilder private func boardHeat(_ b: JObject) -> some View {
        let range = Power.nums(b["range_c"]), more = Power.int(b, "left_out_more"), left = Power.strs(b, "left_out") + (more > 0 ? ["+\(more)"] : []), guess = Power.strs(b, "guessed")
        Line(name: Tr.k("gpui.mgmt.thermal.hottest")) { Text(streamed("≈ \(Power.whole(Power.num(b, "hottest_c"))) °C")).dmono(13).foregroundStyle(BackplaneDesign.text) }
        if let p = Power.obj(b, "hottest_part") { Say(Tr.gpui_mgmt_thermal_part(ref: Power.str(p, "ref"), c: Power.whole(Power.num(p, "celsius")))) }
        ForEach(items(Power.objs(b, "risks"), "ref")) { Say(Power.risk($0.o), BackplaneDesign.warn) }
        if range.count == 2 { Say(Tr.gpui_mgmt_thermal_range(lo: Power.whole(range[0]), hi: Power.whole(range[1]))) }
        Say(Tr.gpui_mgmt_thermal_air(c: Power.three(Power.num(b, "ambient_c"))))
        Say(Tr.gpui_mgmt_thermal_heat(parts: Power.unit(Power.num(b, "parts_w"), "W"), copper: Power.unit(Power.num(b, "copper_w"), "W"), out: Power.unit(Power.num(b, "out_w"), "W")))
        Group {
            if !left.isEmpty { Say(Tr.gpui_mgmt_thermal_left(what: left.joined(separator: ", ")), BackplaneDesign.warn) }
            if !guess.isEmpty { Say(Tr.gpui_mgmt_thermal_film_nomass(what: guess.joined(separator: ", ")), BackplaneDesign.faint) }
            ForEach(Power.strs(b, "warnings"), id: \.self) { Say(Tr.t($0), BackplaneDesign.warn) }
            Say(Tr.k("gpui.mgmt.thermal.assumed"), BackplaneDesign.faint)
        }
    }
    /// The parts' estimated temperatures. `beside`: the board's own estimate is above them, and can read hotter.
    @ViewBuilder private func heat(_ d: JObject, beside: Bool) -> some View {
        let rows = items(Power.objs(d, "rows"), "ref")
        Head(title: Tr.gpui_mgmt_heat_parts(n: rows.count + Power.int(d, "more"))) { asks(d, "mgmt.heat.ask") }
        if rows.isEmpty { note(Tr.k("gpui.mgmt.heat.none"), BackplaneDesign.faint) } else {
            Line(name: Tr.k("gpui.mgmt.heat.part"), color: BackplaneDesign.dim, size: 11) { Cell(Tr.k("gpui.mgmt.heat.watts"), WIDE[0], BackplaneDesign.dim, 11); Cell(Tr.k("gpui.mgmt.heat.junction"), WIDE[1], BackplaneDesign.dim, 11) }.padding(.horizontal, 12).padding(.vertical, 4)
            DLine()
        }
        ForEach(rows) { r in
            Press(on: st.sel == .part(r.id), id: "mgmt.heat.row.\(r.id)", act: { press(.part(r.id)) }) {
                if let t = Power.estimate(r.o) { Line(name: r.id) { Cell(Power.unit(Power.num(r.o, "watts"), "W"), WIDE[0]); Cell(t, WIDE[1], ink(Power.str(r.o, "tone"), BackplaneDesign.text)) } }
                else { HStack(spacing: 8) { Text(streamed(r.id)).dmono(13).foregroundStyle(BackplaneDesign.text); Say(Power.str(r.o, "status") == "error" ? Tr.k("gpui.mgmt.power.failed") : Power.lacks(r.o), ink(Power.str(r.o, "tone"), BackplaneDesign.dim)) } }
            }
            if st.sel == .part(r.id) { heatDetail(r.id, r.o) }
        }
        // beside the board's own figure, a part's can read cooler than the map
        if beside && rows.contains(where: { Power.str($0.o, "status") == "estimated" }) { Say(Tr.k("gpui.mgmt.heat.alone"), BackplaneDesign.faint).padding(.horizontal, 12).padding(.vertical, 8); DLine() }
    }
    private func given(_ id: String, _ value: String?, _ from: String?) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack { Say(Power.need(id)); Text(streamed(value ?? Tr.k("gpui.mgmt.heat.gap"))).dmono(12).foregroundStyle(value == nil ? BackplaneDesign.warn : BackplaneDesign.text) }
            if value != nil, let from { Say(from.isEmpty ? Tr.k("gpui.mgmt.heat.nofrom") : from, BackplaneDesign.faint) }
        }
    }
    private func heatDetail(_ part: String, _ r: JObject) -> some View {
        let reason = Power.str(r, "reason")
        return Detail(id: "mgmt.heat.detail") {
            if !reason.isEmpty { Say(Tr.t(reason), BackplaneDesign.bad) } else {
                given("ambient", Power.some(r, "ambient_c").map { "\(Power.three($0)) °C" }, nil)
                given("power", Power.some(r, "watts").map { Power.unit($0, "W") }, Power.str(r, "watts_from"))
                given("resistance", Power.some(r, "rth_k_w").map { "\(Power.three($0)) K/W" }, Power.str(r, "rth_from"))
            }
            if Power.str(r, "status") == "estimated" { estimated(r) }
            foot("ref", part, r)
        }
    }
    @ViewBuilder private func estimated(_ r: JObject) -> some View {
        let t = Power.nums(r["junction_range_c"]), k = Power.nums(r["rth_range"]), limit = Power.three(Power.num(r, "limit_c"))
        if t.count == 2, k.count == 2 { Say(Tr.gpui_mgmt_heat_range(lo: Power.whole(t[0]), hi: Power.whole(t[1]), rlo: Power.three(k[0]), rhi: Power.three(k[1]))) }
        if let a = Power.obj(r, "no_range") { Say(Tr.gpui_mgmt_heat_norange(rth: Power.three(Power.num(a, "rth_k_w")), c: Power.whole(Power.num(a, "junction_c"))), Power.flag(a, "over_limit") ? BackplaneDesign.warn : BackplaneDesign.dim) }
        switch Power.str(r, "over_limit") {
        case "yes": Say(Tr.gpui_mgmt_heat_limit_yes(limit: limit), BackplaneDesign.warn)
        case "maybe": Say(Tr.gpui_mgmt_heat_limit_maybe(limit: limit), BackplaneDesign.warn)
        case "no": Say(Tr.gpui_mgmt_heat_limit_no(margin: Power.three(Power.num(r, "limit_c") - Power.num(r, "junction_c")), limit: limit))
        default: Say(Tr.k("gpui.mgmt.heat.limit.unknown"))
        }
        Say(Tr.k("gpui.mgmt.heat.assumed"), BackplaneDesign.faint)
    }

    // MARK: simulated cases: the circuit as it should be, and with each fault
    @ViewBuilder private func faultList(_ d: JObject) -> some View {
        let rows = items(Power.objs(d, "rows"), "case")
        Head(title: Tr.k("gpui.mgmt.cases.title")) { asks(d, "mgmt.case.ask") }
        if rows.isEmpty { note(Tr.k(Power.int(d, "working") > 0 ? "gpui.mgmt.thermal.film.working" : "gpui.mgmt.cases.none"), BackplaneDesign.faint); DLine() }
        ForEach(rows) { r in
            let past = Power.int(r.o, "past"), judged = !Power.objs(r.o, "limits").isEmpty
            Press(on: st.sel == .fault(r.id), id: "mgmt.case.row.\(r.id)", act: { press(.fault(r.id)) }) {
                HStack(spacing: 8) {
                    Text(streamed(r.id)).dui(13).foregroundStyle(BackplaneDesign.text).multilineTextAlignment(.leading).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                    Text(past > 0 ? Tr.gpui_mgmt_cases_past(n: past) : judged ? Tr.k("gpui.mgmt.cases.fine") : "").dui(12).foregroundStyle(ink(Power.str(r.o, "tone"), BackplaneDesign.dim)).lineLimit(1)
                }
            }
            if st.sel == .fault(r.id) { faultDetail(r.id, r.o) }
        }
    }
    private func faultDetail(_ name: String, _ r: JObject) -> some View {
        let nets = Power.objs(r, "nets"), parts = Power.objs(r, "parts"), beside = nets.contains { Power.some($0, "was") != nil }, over = Power.int(r, "copper_over"), says = Power.str(r, "note")
        return Detail(id: "mgmt.case.detail") {
            maps("mgmt.case.map") { Power.Want(cas: name, kind: $0) }
            if Power.flag(r, "stale") { Say(Tr.k("gpui.mgmt.cases.stale"), BackplaneDesign.warn) }
            ForEach(Array(Power.objs(r, "limits").enumerated()), id: \.offset) { _, l in
                Say(Power.limit(l), Power.flag(l, "over") ? BackplaneDesign.bad : BackplaneDesign.dim); Say(Power.str(l, "source"), BackplaneDesign.faint)
            }
            table(Tr.k("gpui.mgmt.cases.volts"), items(nets, "net"), "volts", "was", "V", beside)
            table(Tr.k("gpui.mgmt.cases.amps"), items(parts, "ref"), "amps", "was_amps", "A", beside)
            table(Tr.k("gpui.mgmt.cases.watts"), items(parts.filter { Power.num($0, "watts") > 0 || Power.num($0, "was_watts") > 0 }, "ref"), "watts", "was_watts", "W", beside)
            Group {
                most(Power.obj(r, "copper"))
                if over > 0 { Say(Tr.gpui_mgmt_power_over(n: over), BackplaneDesign.warn) }
                ForEach(items(Power.objs(r, "left_out"), "net")) { Say(Tr.gpui_mgmt_cases_left(net: $0.id, why: told($0.o, "why")), BackplaneDesign.warn) }
                if !says.isEmpty { Say(Tr.t(says)) }
                Say(Tr.k("gpui.mgmt.cases.assumed"), BackplaneDesign.faint)
                foot("case", name)
            }
        }
    }
    @ViewBuilder private func table(_ title: String, _ rows: [Item], _ key: String, _ was: String, _ u: String, _ beside: Bool) -> some View {
        Line(name: title, color: BackplaneDesign.dim, size: 11) {
            if beside { Cell(Tr.k("gpui.mgmt.cases.was"), 88, BackplaneDesign.dim, 11); Cell(Tr.k("gpui.mgmt.cases.now"), 88, BackplaneDesign.dim, 11) }
        }.padding(.top, 4)
        DLine()
        ForEach(rows) { p in
            Line(name: p.id, size: 12) {
                if beside { Cell(Power.some(p.o, was).map { Power.unit($0, u) } ?? "", 88, BackplaneDesign.dim) }
                Cell(Power.unit(Power.num(p.o, key), u), 88)
            }
        }
    }
}

// MARK: 3D models: the board's parts by how well their 3D model shows them, the worst first
struct DataModelsPanel: View {
    @Bindable var client: DataClient
    let thread: String
    let light: (DesignFocus?) -> Void
    @Environment(\.openURL) private var openURL
    @State private var sel = ""
    @State private var busy = false
    @State private var said = ""
    @State private var tone = BackplaneDesign.dim

    private func say(_ s: String, _ c: Color = BackplaneDesign.dim) { said = s; tone = c }
    private func change(_ what: String, _ p: JObject) {
        guard !busy else { return }
        busy = true; say(Tr.k("gpui.mgmt.models.busy"))
        Task {
            do {
                let r = try await client.modelsCall(what, p, thread: thread)
                if Power.flag(r, "saved") { say(Tr.gpui_mgmt_models_done(n: Power.int(r, "changed"))) } else { say(Tr.k("gpui.mgmt.models.unsaved"), BackplaneDesign.warn) }
            } catch { say(Tr.t(error.localizedDescription), BackplaneDesign.bad) }
            busy = false
        }
    }
    private func act(_ a: String, _ r: JObject) {
        let refs = Power.strs(r, "refs")
        switch a {
        case "use": change("set", ["refs": refs, "path": Power.str(Power.obj(r, "offer"), "path")])
        case "turn", "back": change(a, ["refs": refs])
        case "ask": if !thread.isEmpty { client.send(thread, Power.str(r, "ask")); say(Tr.k("android.mgmt.sent")) }
        default:
            // model names are English everywhere
            var u = URLComponents(string: "https://www.google.com/search")!
            u.queryItems = [URLQueryItem(name: "q", value: [Power.str(r, "mfr"), Power.str(r, "mpn"), "STEP 3D model"].filter { !$0.isEmpty }.joined(separator: " "))]
            if let url = u.url { openURL(url) }
        }
    }

    var body: some View {
        let _ = client.mgmtRev
        if let d = client.mgmtObject("models") {
            if Power.str(d, "board").isEmpty { note(Tr.k("gpui.mgmt.power.noboard")) } else { list(d) }
        } else { note(Tr.k("gpui.mgmt.models.reading")) }
    }
    private func list(_ d: JObject) -> some View {
        let rows = items(Power.objs(d, "rows"), "id"), poor = Power.int(Power.obj(d, "badge"), "n"), fills = Power.int(d, "fills"), more = Power.int(d, "more")
        let grades = rows.map { Power.str($0.o, "grade") }.reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                Head(title: poor > 0 ? Tr.gpui_mgmt_models_poor(n: poor) : Tr.k("gpui.mgmt.models.good")) {
                    if fills > 0 { Button(Tr.gpui_mgmt_models_fill(n: String(fills))) { change("fill", [:]) }.buttonStyle(DButton(compact: true)).disabled(busy).accessibilityIdentifier("mgmt.models.fill") }
                }
                if !said.isEmpty { note(said, tone).accessibilityIdentifier("mgmt.models.note"); DLine() }
                ForEach(grades, id: \.self) { g in
                    let words = Models.grade(g), n = String(Power.int(Power.obj(d, "counts"), g))
                    HStack { Text(words.words).dui(12, weight: .semibold).foregroundStyle(words.poor ? BackplaneDesign.warn : BackplaneDesign.dim).frame(maxWidth: .infinity, alignment: .leading); Text(n).dmono(11).foregroundStyle(BackplaneDesign.dim) }
                        .padding(.horizontal, 12).padding(.vertical, 6).background(BackplaneDesign.panel)
                    DLine()
                    ForEach(rows.filter { Power.str($0.o, "grade") == g }) { r in
                        row(r)
                        if sel == r.id { detail(r.o, Power.str(d, "folder")) }
                    }
                }
                if more > 0 { note(Tr.gpui_mgmt_models_more(n: more), BackplaneDesign.faint) }
            }
        }
        .accessibilityIdentifier("mgmt.models.rows")
        .onChange(of: client.mgmtDigest) { _, _ in sel = ""; said = "" }
    }
    private func row(_ r: Item) -> some View {
        let refs = Power.strs(r.o, "refs")
        return Press(on: sel == r.id, id: "mgmt.models.row.\(r.id)", act: {
            let on = sel != r.id
            sel = on ? r.id : ""; if !busy { said = "" }
            light(on ? refs.first.map { DesignFocus(value: $0) } : nil)
            if on { Task { _ = try? await client.modelsCall("show", ["refs": refs], thread: thread) } }
        }) {
            HStack(spacing: 8) {
                Text(streamed(Mgmt.refsFit(refs, max: 16))).dmono(13, bold: true).foregroundStyle(BackplaneDesign.text).lineLimit(1)
                Text(streamed(Models.what(r.o))).dmono(12).foregroundStyle(BackplaneDesign.dim).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                if Power.obj(r.o, "offer") != nil { Text(Tr.k("gpui.mgmt.models.better")).dui(12).foregroundStyle(BackplaneDesign.accent).lineLimit(1) }
            }
        }
    }
    private func words(_ a: String, _ r: JObject) -> String {
        switch a {
        case "use": Power.str(Power.obj(r, "offer"), "from") == "library" ? Tr.k("gpui.mgmt.models.use.library") : Tr.k("gpui.mgmt.models.use.project")
        case "ask": Tr.k("gpui.mgmt.models.ask")
        case "search": Tr.k("gpui.mgmt.models.search")
        case "turn": Tr.k("gpui.mgmt.models.turn")
        default: Tr.k("gpui.mgmt.models.back")
        }
    }
    private func detail(_ r: JObject, _ folder: String) -> some View {
        let model = Power.str(r, "model"), mpn = Power.str(r, "mpn"), offer = Power.obj(r, "offer")
        return Detail(id: "mgmt.models.detail") {
            Say(Power.str(r, "footprint"))
            if !model.isEmpty { Say(Power.some(r, "faces") == nil ? Tr.gpui_mgmt_models_now_file(file: Models.file(model)) : Tr.gpui_mgmt_models_now(file: Models.file(model), n: Power.int(r, "faces"))) }
            if let offer {
                let f = Models.file(Power.str(offer, "path")), n = Power.int(offer, "faces")
                Say(Power.str(offer, "from") == "library" ? Tr.gpui_mgmt_models_found_library(file: f, n: n) : Tr.gpui_mgmt_models_found_project(file: f, n: n), BackplaneDesign.text)
            }
            if Power.flag(r, "back"), let fit = Power.obj(r, "fit") { fits(fit) }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(Models.buttons(r), id: \.self) { a in Button(words(a, r)) { act(a, r) }.buttonStyle(DButton(primary: a == "use", compact: true)).disabled(busy).accessibilityIdentifier("mgmt.models.\(a)") }
                }
            }
            if offer == nil && Power.str(r, "grade") != "own" { Say(mpn.isEmpty ? Tr.k("gpui.mgmt.models.nompn") : Tr.gpui_mgmt_models_how(mpn: mpn, folder: folder), BackplaneDesign.faint) }
        }
    }
    @ViewBuilder private func fits(_ f: JObject) -> some View {
        let m = Power.nums(f["model"]).map(Power.three), p = Power.nums(f["part"]).map(Power.three)
        if m.count == 3, p.count == 2 {
            if Power.flag(f, "ok") { Say(Tr.gpui_mgmt_models_fits(w: m[0], l: m[1], h: m[2], pw: p[0], pl: p[1])) } else { Say(Tr.gpui_mgmt_models_misfit(w: m[0], l: m[1], h: m[2], pw: p[0], pl: p[1]), BackplaneDesign.warn) }
        }
    }
}
