import CoreGraphics
import Foundation
// The Power panel's numbers and maps: the same cases as Android's PowerModelTest.kt and the desktop's tests (mgmt_power.rs, netmap.rs, mgmt_models.rs).
func o(_ s: String) -> JObject { try! JSONSerialization.jsonObject(with: Data(s.utf8)) as! JObject }

for (v, t) in [(0.0, "0 V"), (0.0123456, "12.3 mV"), (0.00004, "0.04 mV"), (1.0, "1 V"), (12.34, "12.3 V"), (250.0, "250 V")] { precondition(Power.unit(v, "V") == t, "\(v)") }
precondition([0.0, 0.004, 0.42, 1.5].map(Power.percent) == ["0%", "<1%", "42%", "150%"])
precondition(Power.numbers(o(#"{"status":"computed","drop_mv":12.5,"loss_w":0.25,"load":0.5}"#)) == ["12.5 mV", "250 mW", "50%"])
precondition(Power.numbers(o(#"{"status":"error","drop_mv":12.5,"loss_w":0.25,"load":0.5}"#)) == nil)
precondition(Power.numbers(o(#"{"status":"computed","drop_mv":null,"loss_w":0.25,"load":0.5}"#)) == nil)
precondition(Power.changes(o(#"{"change":{"drop_mv":12,"loss_w":-0.003,"load":0.5}}"#)) == ["+12 mV", "−3 mW", "+50pp"])
precondition(Power.changes(o(#"{"change":{"drop_mv":1200,"loss_w":0,"load":-0.004}}"#)) == ["+1.2 V", "=", "−0.4pp"])
precondition(Power.changes(o(#"{"was":{}}"#)) == nil)
precondition(Power.estimate(o(#"{"status":"estimated","junction_c":36.75}"#)) == "≈ 37 °C")
precondition(Power.estimate(o(#"{"status":"missing_data"}"#)) == nil)
precondition(Power.day(1798502400) == "2026-12-29")

// a map goes with what it is of
let panel = o(#"{"rows":[{"net":"VCC","status":"computed"},{"net":"A","status":"error"}],"cases":{"rows":[{"case":"short"}]},"thermal":{"status":"missing"}}"#)
let wants = [Power.Want(net: "VCC", kind: "voltage"), Power.Want(net: "A", kind: "voltage"), Power.Want(cas: "short", kind: "current"), Power.Want(cas: "open", kind: "current"), Power.Want(kind: "temperature")]
precondition(wants.map { Power.has(panel, $0) } == [true, false, true, false, false])

// what there is to see says what a press does
let offers = o(#"{"ask":"nets","cases":{"ask":"cases"},"heat":{"ask":"heat"}}"#)
precondition(["cases", "heat", "nets"].allSatisfy { Power.startAsk(offers, o(#"{"state":"ask","ask":"\#($0)"}"#)) == $0 })
precondition(Power.wantOf(o(#"{"id":"fault","case":"Short","kind":"voltage"}"#)) == Power.Want(cas: "Short", kind: "voltage"))
precondition(Power.startWords(o(#"{"id":"voltage","state":"ready","net":"VCC","kind":"voltage"}"#)).under == "VCC")

// a map is read back to front, and painted on its own plot only
let text = ##"{"net":"","case":"short","kind":"voltage","opacity":1,"steps":[0,5],"ticks":[[0,0],[5,1]],"colors":{"dark":["#000004","#fcfdbf"],"light":["#010203","#040506"]},"layers":[{"layer":0,"name":"F.Cu","steps":[[0,[[0,0,10,0,10,10]]],[1,[[0,0,20,0,20,5,0,5]]]]},{"layer":31,"name":"B.Cu","steps":[]}],"marks":[{"at":[1,2],"pad":"J1.1","source":true},{"at":[3,4],"pad":"U3.1","volts":0.5},{"at":[5,6],"pad":"C1","fault":true},{"at":[7,8],"pad":"U3","over":2,"limit":1,"unit":"A"}],"sheets":[{"sheet":"pic.kicad_sch","main":true,"net":"","kind":"voltage","steps":[1],"colors":{"dark":["#000000"],"light":["#ffffff"]},"layers":[],"marks":[]},{"sheet":"sub/a.kicad_sch","net":"","kind":"voltage","steps":[1],"colors":{"dark":["#000000"],"light":["#ffffff"]},"layers":[],"marks":[]}]}"##
let map = NetMap(o(text))!
precondition(map.layers.map(\.layer) == [31, 0] && map.dark[1] == 0xfcfdbf)
precondition([0, 1, 3].map { map.marks[$0].text } == ["J1.1", "U3.1 500 mV", "U3 2 A > 1 A"])
precondition(map.marks.map(\.bad) == [false, false, true, true])
precondition(map.legend().map(\.text) == ["0 V", "5 V"] && map.wires.count == 1) // the triangle is an arrow
precondition(NetMap(o(#"{"kind":"smell","steps":[1]}"#)) == nil)
precondition(NetMap(o(text.replacingOccurrences(of: "\"#000004\",", with: ""))) == nil) // a colour short
precondition(map.on("0|/p/board|") === map && map.on("1|/p|")?.sheet == "pic.kicad_sch" && map.on("1|/p|sub/a.kicad_sch")?.sheet == "sub/a.kicad_sch")
precondition(map.on("1|/p|other.kicad_sch") == nil && map.on("2|/p|") == nil && map.on("0|/p|diff\nx") == nil)
precondition(map.shown(off: 0, lift: 255).map(\.layer) == [31, 0] && map.shown(off: 0, lift: 31).map(\.layer) == [0, 31] && map.shown(off: 1, lift: 255).map(\.layer) == [31])
precondition(NetMap(o(text.replacingOccurrences(of: "\"opacity\":1", with: "\"opacity\":0.6")))!.shown(off: 0, lift: 255).map(\.layer) == [0])

precondition([0, 1].map(map.back) == [true, false]) // the front is told first and painted last
precondition([##"{"cases":{"rows":[],"working":2}}"##, ##"{"cases":{"rows":[]}}"##, "{}"].map { Power.working(o($0)) } == [true, false, false]) // the nets come before the cases

// a film of two instants, on a board of two cells by one: the front's cells, then the back's, as little-endian u16
let filmText = ##"{"of":"7","ambient_c":30,"high":130,"ticks":[30,80,130],"colors":["#000000","#ffffff"],"at":[0,100],"x0":1,"y0":2,"pitch":0.5,"nx":2,"ny":1,"scale":0.01,"faces":"AAAAAAAAAAAQJwAAiBMAAA==","hottest":[30,130],"parts":{"U3":[30,130]},"no_mass":["U3"],"events":[{"at":10,"kind":"warms","ref":"U3"},{"at":70,"kind":"limit","ref":"U3","limit_c":100,"of":"plastic","typical":false}]}"##
let film = HeatFilm(o(filmText))!
precondition(film.seconds(0.5) == 25 && abs(film.hottest(50) - 80) < 1e-9 && film.box == CGRect(x: 1000, y: 2000, width: 1000, height: 500))
precondition(film.pixels(0, back: false) == [0, 0, 0, 255, 0, 0, 0, 255] && film.pixels(100, back: false) == [255, 255, 255, 255, 0, 0, 0, 255])
precondition(film.pixels(100, back: true)[0] == 128) // the back's cell, half way
precondition(film.saying(5).isEmpty && !film.saying(20).isEmpty && !film.over(20) && film.over(80))
precondition(HeatFilm.clock(59.4) == "59 s" && HeatFilm.clock(185.9) == "3 min 05 s")
let warm = NetMap(NetMap(o(##"{"kind":"temperature","opacity":0.7,"steps":[30],"colors":{"dark":["#000000"],"light":["#000000"]},"layers":[],"marks":[{"at":[1,2],"pad":"U3","celsius":130},{"at":[3,4],"peak":130}]}"##))!, film: film)
precondition(warm.legend().map(\.text) == ["30 °C", "80 °C", "130 °C"] && warm.on("0|/p|") === warm)
precondition(film.marks(warm, 50).map(\.text) == ["U3 ≈ 80 °C"] && !film.marks(warm, 50)[0].bad && film.marks(warm, 80)[0].bad)
precondition(HeatFilm(o(filmText.replacingOccurrences(of: "\"nx\":2", with: "\"nx\":3"))) == nil)

// names do not lie over each other
var taken: [CGRect] = []
let size = CGSize(width: 40, height: 16)
for _ in 0..<5 { _ = NetMap.placeName(CGPoint(x: 50, y: 50), size, width: 200, taken: &taken) }
for i in taken.indices { for j in 0..<i { precondition(taken[i].intersection(taken[j]).isEmpty) } }
var none: [CGRect] = []
precondition(NetMap.placeName(CGPoint(x: 200, y: 50), size, width: 200, taken: &none).minX == 147) // near the edge: to the left
none = []
precondition(NetMap.placeOver(CGPoint(x: 50, y: 50), size, width: 200, taken: &none).origin == CGPoint(x: 30, y: 28))

// a model's row has the buttons that can do something
precondition(Models.what(o(#"{"footprint":"L:SOT-23","values":["1k","2k"]}"#)) == "1k, 2k" && Models.what(o(#"{"footprint":"L:SOT-23"}"#)) == "SOT-23")
precondition(Models.file("${X}/a.3dshapes/b.step") == "b.step")
precondition(Models.buttons(o(#"{"grade":"missing","offer":{"from":"library"}}"#)) == ["use"])
precondition(Models.buttons(o(#"{"grade":"generic","mpn":"LM358","ask":"x"}"#)) == ["ask", "search"])
precondition(Models.buttons(o(#"{"grade":"own","mpn":"LM358","ask":"x","back":true,"model":"m.step"}"#)) == ["turn", "back"])
print("PowerModel passed")
