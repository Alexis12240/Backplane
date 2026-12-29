import { describe, expect, mock, test } from "bun:test";
import type { NetMap } from "../src/viewers/net-map";

mock.module("virtual:i18n", () => ({ CATALOGS: {} }));
const { mapOn, mapLayers, mapTicks, mapValue, markText, mapWires, placeName, placeOver } = await import("../src/viewers/net-map");

const map: NetMap = {
  net: "P", kind: "voltage", steps: [0, 0.01], ticks: [[0, 0], [0.01, 0.8]], colors: { dark: ["#000001", "#000002"], light: ["#000003", "#000004"] }, peak: 0.012,
  layers: [12, 11, 5].map((layer) => ({ layer, name: `L${layer}`, steps: [] })), marks: [],
};

const warm: NetMap = { ...map, net: "", kind: "temperature", steps: [40, 45], peak: 53.4, opacity: 0.72, ambient_c: 30 };

describe("a net's map over the board", () => {
  test("it is of the live board alone", () => {
    expect(["0|/p|", "5|/p|/p/b.kicad_pcb", "blood:/p/b.kicad_pcb"].map(k => mapOn(map, k))).toEqual([map, map, map]);
    expect(["1|/p|", "blood:/p/b.kicad_sch", "0|/p|diff\nHEAD", ""].map(k => mapOn(map, k))).toEqual([null, null, null, null]);
  });
  test("a case has a map of each sheet, in amps", () => {
    const sheet: NetMap = { ...map, kind: "current", unit: "A", case: "x", sheet: "/p/b.kicad_sch", main: true }, all: NetMap = { ...map, case: "x", sheets: [sheet] };
    expect(["1|/p|", "1|/p|/p/b.kicad_sch", "1|/p|b.kicad_sch", "blood:/p/b.kicad_sch"].map(k => mapOn(all, k))).toEqual([sheet, sheet, sheet, sheet]);
    expect(["1|/p|/p/other.kicad_sch", "1|/p|diff\nHEAD"].map(k => mapOn(all, k))).toEqual([null, null]);
    expect(mapOn(all, "0|/p|")).toBe(all);
    expect(mapValue(sheet, 0.25)).toBe("250 mA");
    expect(mapWires({ ...sheet, layers: [{ layer: 14, name: "Wires", steps: [[0, [[0, 1, 9, 1, 9, 2, 0, 2], [0, 0, 1, 1, 0, 1]]]] }] })).toEqual([[0, 1, 9, 2]]);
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
  test("names do not cover each other or the rings", () => {
    const taken: Array<[number, number, number, number]> = [];
    expect(placeName(100, 100, 50, 16, 400, taken)).toEqual([113, 92]);
    expect(placeName(380, 50, 50, 16, 400, taken)).toEqual([317, 42]);
    expect([placeOver(200, 200, 50, 16, 400, taken), placeOver(200, 200, 50, 16, 400, taken)]).toEqual([[175, 178], [175, 206]]);
    for (let i = 0; i < 12; i++) placeName(100 + i, 100 + i * 5 % 7, 120, 16, 400, taken);
    taken.forEach((a, i) => taken.slice(i + 1).forEach(b => expect(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]).toBe(true)));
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
