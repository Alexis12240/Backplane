import { describe, expect, test } from "bun:test";
import { mapFits, mapLayers, mapTicks, mapValue, markText, type NetMap } from "../src/viewers/net-map";

const map: NetMap = {
  net: "P", kind: "voltage", steps: [0, 0.01], ticks: [[0, 0], [0.01, 0.8]], colors: { dark: ["#000001", "#000002"], light: ["#000003", "#000004"] }, peak: 0.012,
  layers: [12, 11, 5].map((layer) => ({ layer, name: `L${layer}`, steps: [] })), marks: [],
};

const warm: NetMap = { ...map, net: "", kind: "temperature", steps: [40, 45], peak: 53.4, opacity: 0.72, ambient_c: 30 };

describe("a net's map over the board", () => {
  test("it is of the live board alone", () => {
    expect(["0|/p/b.kicad_pcb", "5|/p/b.kicad_pcb", "blood:/p/b.kicad_pcb"].map(mapFits)).toEqual([true, true, true]);
    expect(["1|/p/b.kicad_sch", "blood:/p/b.kicad_sch", "0|/p/b.kicad_pcb|diff\nHEAD", ""].map(mapFits)).toEqual([false, false, false, false]);
  });
  test("the back is painted first, a lifted layer last, a hidden one not at all", () => {
    expect(mapLayers(map, () => false, 255).map((l) => l.layer)).toEqual([5, 11, 12]);
    expect(mapLayers(map, () => false, 5).map((l) => l.layer)).toEqual([11, 12, 5]);
    expect(mapLayers(map, (l) => l === 12, 255).map((l) => l.layer)).toEqual([5, 11]);
  });
  test("the legend's ramp begins at zero, or at all that is less", () => {
    expect(mapTicks(map)).toEqual([{ at: 0, text: "0 V" }, { at: 0.8, text: "10 mV" }]);
    expect(mapTicks({ ...map, kind: "current", ticks: [[0.05, 0], [4.04, 1]] }).map((k) => k.text)).toEqual(["≤ 0.05 A/mm²", "4.04 A/mm²"]);
  });
  test("a mark says what the map is of", () => {
    const load = { at: [0, 0] as [number, number], pad: "U1.4", source: false, amps: 0.25, volts: 0.012 };
    expect(markText(map, load)).toBe("U1.4 12 mV");
    expect(markText({ ...map, kind: "current" }, load)).toBe("U1.4 250 mA");
    expect(markText(map, { ...load, source: true })).toBe("U1.4");
    expect(markText({ ...map, kind: "current" }, { at: [0, 0], peak: 57.14, layer: 5 })).toBe("57.1 A/mm²");
    expect(mapValue(map, 1.5)).toBe("1.5 V");
  });
  test("the board's temperature is painted of the topmost face alone, and said to be an estimate", () => {
    expect(mapLayers(warm, () => false, 255).map((l) => l.layer)).toEqual([12]);
    expect(mapLayers(warm, (l) => l === 12, 255).map((l) => l.layer)).toEqual([11]);
    expect(mapLayers(warm, () => false, 5).map((l) => l.layer)).toEqual([5]);
    expect(markText(warm, { at: [0, 0], pad: "U1", celsius: 51.6 })).toBe("U1 ≈ 52 °C");
    expect(markText(warm, { at: [0, 0], peak: 53.4, layer: 12 })).toBe("≈ 53 °C");
    expect(mapTicks({ ...warm, ticks: [[40, 0]] })[0].text).toBe("40 °C");
    expect(mapValue(warm, 45)).toBe("45 °C");
  });
});
