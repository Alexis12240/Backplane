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
    @Test fun aModelRowHasTheButtonsThatCanDoSomething() {
        assertEquals("1k, 2k", Models.what(o("""{"footprint":"L:SOT-23","values":["1k","2k"]}"""))); assertEquals("SOT-23", Models.what(o("""{"footprint":"L:SOT-23"}""")))
        assertEquals("b.step", Models.file("\${X}/a.3dshapes/b.step"))
        assertEquals(listOf("use"), Models.buttons(o("""{"grade":"missing","offer":{"from":"library"}}""")))
        assertEquals(listOf("ask", "search"), Models.buttons(o("""{"grade":"generic","mpn":"LM358","ask":"x"}""")))
        assertEquals(listOf("turn", "back"), Models.buttons(o("""{"grade":"own","mpn":"LM358","ask":"x","back":true,"model":"m.step"}""")))
        assertNotNull(Models.grade("none"))
    }
}
