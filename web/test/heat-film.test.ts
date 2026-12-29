import { expect, mock, test } from "bun:test";
import type { HeatFilm } from "../src/viewers/heat-film";

mock.module("virtual:i18n", () => ({ CATALOGS: {} }));
const { between, cells, clock, partRow, saying, secondsAt, turned, valueAt } = await import("../src/viewers/heat-film");

const at = [0, 10, 30, 100];
test("an instant is between its two neighbours, and past the ends it is the end", () => {
  expect(between(at, 0)).toEqual([0, 1, 0]);
  expect(between(at, 20)).toEqual([1, 2, 0.5]);
  expect(between(at, 100)).toEqual([2, 3, 1]);
  expect(between(at, 999)).toEqual([2, 3, 1]);
  expect(valueAt(at, [25, 35, 55, 125], 65)).toBe(90);
});
test("the bar gives the start more of its way, and ends at the end", () => {
  expect([0, 0.5, 1].map((w) => secondsAt(at, w))).toEqual([0, 25, 100]);
  expect([9.6, 65, 1800].map(clock)).toEqual(["10 s", "1 min 05 s", "30 min 00 s"]);
});
test("the faces are little-endian numbers", () => {
  expect([...cells(btoa(String.fromCharCode(1, 0, 0, 1, 255, 255)))]).toEqual([1, 256, 65535]);
});
test("the last thing that happened is what is said", () => {
  const film = { events: [{ at: 5, kind: "warms", ref: "U3" }, { at: 50, kind: "limit", ref: "U3", limit_c: 125, of: "chip" }, { at: 80, kind: "limit", ref: "C1", limit_c: 85, of: "electrolytic", typical: true }] } as HeatFilm;
  expect([0, 5, 60, 90].map((s) => saying(film, s))).toEqual(["", "U3 warms first", "U3 is over its limit, 125 °C. It may shut down, misbehave or fail for good.",
    "C1 is over what its kind usually stands, 85 °C. It may dry out, lose capacitance or vent."]);
});
test("a part has its layers' rises, on the back counted down, and one the film does not know is as it is", () => {
  const film = { ambient_c: 25, at: [0, 10], parts: { U1: [25, 65], C1: [25, 45] }, bodies: { U1: { back: true, high: 6, t: [[25, 25, 25, 25, 25, 25], [65, 55, 45, 45, 45, 35]] } } } as unknown as HeatFilm;
  expect(partRow(film, "U1", 5)).toEqual([-6, 20, 15, 10, 10, 10, 5]);
  expect(partRow(film, "C1", 10)).toEqual([1, 20, 20, 20, 20, 20, 20]);
  expect(partRow(film, "X", 5)[1]).toBe(-1);
});
test("the board turns to each side and ends where it was", () => {
  expect(turned(0.25)).toBeGreaterThan(0.2); expect(turned(0.75)).toBeLessThan(-0.2); expect(turned(1)).toBeCloseTo(0, 9);
});
