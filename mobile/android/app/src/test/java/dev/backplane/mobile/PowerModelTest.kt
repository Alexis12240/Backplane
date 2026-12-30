package dev.backplane.mobile

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** The Power panel's numbers and maps: the same cases as the desktop's tests (native/gpui/src/screens/mgmt_power.rs, netmap.rs, mgmt_models.rs). */
class PowerModelTest {
    private fun o(s: String) = JSONObject(s)

    @Test fun numbersReadInUnitsOfTheirSize() {
        for ((v, t) in listOf(0.0 to "0 V", 0.0123456 to "12.3 mV", 0.00004 to "0.04 mV", 1.0 to "1 V", 12.34 to "12.3 V", 250.0 to "250 V")) assertEquals(t, Power.unit(v, "V"))
        assertEquals(listOf("0%", "<1%", "42%", "150%"), listOf(0.0, 0.004, 0.42, 1.5).map(Power::percent))
        assertEquals(listOf("12.5 mV", "250 mW", "50%"), Power.numbers(o("""{"status":"computed","drop_mv":12.5,"loss_w":0.25,"load":0.5}""")))
        assertNull(Power.numbers(o("""{"status":"error","drop_mv":12.5,"loss_w":0.25,"load":0.5}""")))
        assertNull(Power.numbers(o("""{"status":"computed","drop_mv":null,"loss_w":0.25,"load":0.5}""")))
    }
    @Test fun aChangeHasItsSign() {
        assertEquals(listOf("+12 mV", "−3 mW", "+50pp"), Power.changes(o("""{"change":{"drop_mv":12,"loss_w":-0.003,"load":0.5}}""")))
        assertEquals(listOf("+1.2 V", "=", "−0.4pp"), Power.changes(o("""{"change":{"drop_mv":1200,"loss_w":0,"load":-0.004}}""")))
        assertNull(Power.changes(o("""{"was":{}}""")))
    }
    @Test fun anEstimateIsWholeDegreesAndMarked() {
        assertEquals("≈ 37 °C", Power.estimate(o("""{"status":"estimated","junction_c":36.75}""")))
        assertNull(Power.estimate(o("""{"status":"missing_data"}""")))
        assertEquals("2026-12-29", Power.day(1798502400))
    }
    @Test fun aMapGoesWithWhatItIsOf() {
        val d = o("""{"rows":[{"net":"VCC","status":"computed"},{"net":"A","status":"error"}],"cases":{"rows":[{"case":"short"}]},"thermal":{"status":"missing"}}""")
        assertEquals(listOf(true, false, true, false, false), listOf(Power.Want("VCC", "", "voltage"), Power.Want("A", "", "voltage"), Power.Want("", "short", "current"), Power.Want("", "open", "current"), Power.Want("", "", "temperature")).map { Power.has(d, it) })
    }

    private val case = """{"net":"","case":"short","kind":"voltage","opacity":1,"steps":[0,5],"ticks":[[0,0],[5,1]],"colors":{"dark":["#000004","#fcfdbf"],"light":["#010203","#040506"]},
        "layers":[{"layer":0,"name":"F.Cu","steps":[[0,[[0,0,10,0,10,10]]],[1,[[0,0,20,0,20,5,0,5]]]]},{"layer":31,"name":"B.Cu","steps":[]}],
        "marks":[{"at":[1,2],"pad":"J1.1","source":true},{"at":[3,4],"pad":"U3.1","volts":0.5},{"at":[5,6],"pad":"C1","fault":true},{"at":[7,8],"pad":"U3","over":2,"limit":1,"unit":"A"}],
        "sheets":[{"sheet":"pic.kicad_sch","main":true,"net":"","kind":"voltage","steps":[1],"colors":{"dark":["#000000"],"light":["#ffffff"]},"layers":[],"marks":[]},
                  {"sheet":"sub/a.kicad_sch","net":"","kind":"voltage","steps":[1],"colors":{"dark":["#000000"],"light":["#ffffff"]},"layers":[],"marks":[]}]}"""
    @Test fun aMapIsReadBackToFront() {
        val m = NetMap.read(o(case))!!
        assertEquals(listOf(31, 0), m.layers.map { it.layer })
        assertEquals(0xfcfdbf, m.dark[1])
        assertEquals("J1.1", m.marks[0].text); assertEquals("U3.1 500 mV", m.marks[1].text); assertEquals("U3 2 A > 1 A", m.marks[3].text)
        assertEquals(listOf(false, false, true, true), m.marks.map { it.bad })
        assertEquals(listOf(0f to "0 V", 1f to "5 V"), m.legend())
        assertEquals(1, m.wires.size) // the triangle is an arrow
        assertNull(NetMap.read(o("""{"kind":"smell","steps":[1]}""")))
        assertNull(NetMap.read(o(case.replace("\"#000004\",", "")))) // a colour short
    }
    @Test fun aMapIsPaintedOnItsOwnPlotOnly() {
        val m = NetMap.read(o(case))!!
        assertEquals(m, m.on("0|/p/board|"))
        assertEquals("pic.kicad_sch", m.on("1|/p|")?.sheet)
        assertEquals("sub/a.kicad_sch", m.on("1|/p|sub/a.kicad_sch")?.sheet)
        assertNull(m.on("1|/p|other.kicad_sch")); assertNull(m.on("2|/p|")); assertNull(m.on("0|/p|diff\nx"))
    }
    @Test fun hiddenLayersAreNotPaintedAndTheLiftedOneIsLast() {
        val m = NetMap.read(o(case))!!
        assertEquals(listOf(31, 0), m.shown(0, 255).map { it.layer })
        assertEquals(listOf(0, 31), m.shown(0, 31).map { it.layer })
        assertEquals(listOf(true, false), m.layers.map(m::back)) // the front is told first and painted last
        assertEquals(listOf(31), m.shown(1, 255).map { it.layer })
        assertEquals(listOf(0), NetMap.read(o(case.replace("\"opacity\":1", "\"opacity\":0.6")))!!.shown(0, 255).map { it.layer })
    }
    @Test fun namesDoNotLieOverEachOther() {
        val taken = mutableListOf<FloatArray>()
        val at = List(5) { NetMap.placeName(50f, 50f, 40f, 16f, 200f, 13f, taken) }
        assertEquals(5, at.toSet().size)
        for (i in taken.indices) for (j in 0 until i) { val (a, b) = taken[i] to taken[j]; assertEquals(false, a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]) }
        assertEquals(147f, NetMap.placeName(200f, 50f, 40f, 16f, 200f, 13f, mutableListOf()).first, 0f) // near the edge: to the left
        assertEquals(30f to 28f, NetMap.placeOver(50f, 50f, 40f, 16f, 200f, 12f, mutableListOf()))
    }
    @Test fun whatThereIsToSeeSaysWhatAPressDoes() {
        val d = o("""{"ask":"nets","cases":{"ask":"cases"},"heat":{"ask":"heat"}}""")
        assertEquals(listOf("cases", "heat", "nets"), listOf("cases", "heat", "nets").map { Power.startAsk(d, o("""{"state":"ask","ask":"$it"}""")) })
        assertEquals(Power.Want("", "Short", "voltage"), Power.wantOf(o("""{"id":"fault","case":"Short","kind":"voltage"}""")))
        assertEquals(1, Power.starts(o("""{"starts":[{"id":"run","state":"ready"},{"id":"film","state":"ready"}]}""")).size)
        assertEquals("VCC", Power.startWords(o("""{"id":"voltage","state":"ready","net":"VCC","kind":"voltage"}""")).second)
        assertEquals(true, Power.startWords(o("""{"id":"fault","state":"ready","case":"Short","kind":"voltage","past":3}""")).second.startsWith("Short: 3"))
    }
    @Test fun theNetsComeBeforeTheCases() {
        assertEquals(listOf(true, false, false), listOf("""{"cases":{"rows":[],"working":2}}""", """{"cases":{"rows":[]}}""", "{}").map { Power.working(o(it)) })
    }
    // two instants of a board of two cells by one: the front's cells, then the back's, as little-endian u16
    private val film = """{"of":"7","ambient_c":30,"high":130,"ticks":[30,80,130],"colors":["#000000","#ffffff"],"at":[0,100],"x0":1,"y0":2,"pitch":0.5,"nx":2,"ny":1,"scale":0.01,
        "faces":"AAAAAAAAAAAQJwAAiBMAAA==","hottest":[30,130],"parts":{"U3":[30,130]},"no_mass":["U3"],
        "events":[{"at":10,"kind":"warms","ref":"U3"},{"at":70,"kind":"limit","ref":"U3","limit_c":100,"of":"plastic","typical":false}]}"""
    @Test fun aFilmIsReadAndPlayed() {
        val f = HeatFilm.read(o(film))!!
        assertEquals(25.0, f.seconds(.5), 0.0); assertEquals(80.0, f.hottest(50.0), 1e-9)
        assertEquals(listOf(1000f, 2000f, 2000f, 2500f), f.box.toList())
        assertEquals(listOf(0xff000000.toInt(), 0xff000000.toInt()), f.pixels(0.0, false).toList())
        assertEquals(listOf(0xffffffff.toInt(), 0xff000000.toInt()), f.pixels(100.0, false).toList())
        assertEquals(0xff808080.toInt(), f.pixels(100.0, true)[0]) // the back's cell, half way
        assertEquals(listOf("", "U3", "U3"), listOf(5.0, 20.0, 80.0).map { f.saying(it).take(2) }); assertEquals(true, "100 °C" in f.saying(80.0))
        assertEquals("59 s", HeatFilm.clock(59.4)); assertEquals("3 min 05 s", HeatFilm.clock(185.9))
        val m = f.over(NetMap.read(o("""{"kind":"temperature","opacity":0.7,"steps":[30],"colors":{"dark":["#000000"],"light":["#000000"]},"layers":[],"marks":[{"at":[1,2],"pad":"U3","celsius":130},{"at":[3,4],"peak":130}]}"""))!!)
        assertEquals(listOf(0f to "30 °C", .5f to "80 °C", 1f to "130 °C"), m.legend()); assertEquals(m, m.on("0|/p|"))
        assertEquals(listOf("U3 ≈ 80 °C" to false), f.marks(m, 50.0).map { it.text to it.bad }); assertEquals(true, f.marks(m, 80.0)[0].bad)
        assertNull(HeatFilm.read(o(film.replace("\"nx\":2", "\"nx\":3"))))
    }
    @Test fun aModelRowHasTheButtonsThatCanDoSomething() {
        assertEquals("1k, 2k", Models.what(o("""{"footprint":"L:SOT-23","values":["1k","2k"]}"""))); assertEquals("SOT-23", Models.what(o("""{"footprint":"L:SOT-23"}""")))
        assertEquals("b.step", Models.file("\${X}/a.3dshapes/b.step"))
        assertEquals(listOf("use"), Models.buttons(o("""{"grade":"missing","offer":{"from":"library"}}""")))
        assertEquals(listOf("ask", "search"), Models.buttons(o("""{"grade":"generic","mpn":"LM358","ask":"x"}""")))
        assertEquals(listOf("turn", "back"), Models.buttons(o("""{"grade":"own","mpn":"LM358","ask":"x","back":true,"model":"m.step"}""")))
        assertNotNull(Models.grade("none"))
    }
}
