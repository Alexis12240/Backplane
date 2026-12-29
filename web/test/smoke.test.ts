import { expect, test } from "bun:test";
import type { HeatFilm } from "../src/viewers/heat-data";
import { clockAt, smokeAt } from "../src/viewers/smoke";
const film = { ambient_c: 25, high: 100, ticks: [], colors: [], at: [0, 400], x0: 0, y0: 0, pitch: 1, nx: 1, ny: 1, scale: 1, faces: "", hottest: [25, 100], parts: {}, no_mass: [],
  bodies: { U3: { back: false, high: 4, t: [] }, C1: { back: true, high: 4, t: [] } },
  events: [{ at: 0, kind: "warms", ref: "U3" }, { at: 100, kind: "limit", ref: "U3" }, { at: 120, kind: "limit", ref: "U3" }, { at: 200, kind: "limit", ref: "C1" }, { at: 200, kind: "limit", ref: "R9" }] } as HeatFilm;
// U3's pins go farther down than its body stands up
const box = (ref: string) => ref === "R9" ? null : { low: [0, 0, -6], high: [4, 10, 4] };
test("a part smokes from its limit on, once, on the side it stands on, and only when it has come", () => {
  expect(smokeAt(film, 99, 1, 0, box).many).toBe(0);
  const s = smokeAt(film, 400, 1, 0, box);
  expect(s.many).toBe(1);
  expect([...s.at.slice(0, 3)]).toEqual([2, 5, 4]);
  expect(s.age[0]).toBeCloseTo(clockAt(film, 400) - clockAt(film, 100), 4);
  const under = smokeAt(film, 400, -1, 0, box);
  expect(under.many).toBe(1);
  expect(under.at[2]).toBe(-6);
});
test("the clock stands still with the bar and ends with the film", () => { expect(clockAt(film, 0)).toBe(0); expect(clockAt(film, 400)).toBeCloseTo(14, 5); });
