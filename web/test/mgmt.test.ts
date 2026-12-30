import { describe, expect, test } from "bun:test";
import { buildBomUndoParams, filterBomLines, findingRefs, heatEstimate, inUnit, isBomWriteCurrent, isChecksFixCurrent, loadPercent, mgmtPanelsOf, modelFile, modelSearchUrl, powerChange, powerNumbers, shownStarts, startAsk, startOn } from "../src/mgmt-model";

describe("Management strip pure model", () => {
  test("what the Power panel offers first: lit by its own map, and asking whose request it names", () => {
    const fault = { id: "fault", state: "ready", case: "Short", kind: "voltage" } as const;
    expect([startOn(fault, { net: "", case: "Short", kind: "voltage" }), startOn(fault, { net: "", case: "Fine", kind: "voltage" }), startOn(fault, null)]).toEqual([true, false, false]);
    expect(startOn({ id: "heat", state: "ready", kind: "temperature" }, { net: "", kind: "temperature" })).toBe(true);
    const d = { ask: "nets", cases: { ask: "cases" }, heat: { ask: "heat" } };
    expect((["cases", "heat", "nets"] as const).map((ask) => startAsk(d, { id: "fault", state: "ask", ask }))).toEqual(["cases", "heat", "nets"]);
  });


  test("filterBomLines and findingRefs", () => {
    const lines = [
      { id: "R1", refs: ["R1", "R2"], value: "10k", footprint: "R_0603", mpn: "RC0603", dnp: false },
      { id: "C1", refs: ["C1"], value: "100n", footprint: "C_0402", mpn: "", dnp: true },
    ];
    expect(filterBomLines(lines, "0603 10k").map((l) => l.id)).toEqual(["R1"]);
    expect(filterBomLines(lines, "dnp").map((l) => l.id)).toEqual(["C1"]);
    expect(findingRefs("GND · SW3.1 · R4 · SW3.2")).toEqual(["SW3", "R4"]);
  });

  test("Power: a tab of its own, numbers in units of their size, none for a net not worked out", () => {
    expect(mgmtPanelsOf({ panels: [{ id: "power", label: "Power" }, { id: "later", label: "Later" }] } as never).map((p) => p.id)).toEqual(["power"]);
    expect([0, 0.0123456, 0.00004, 1, 12.34, 250].map((v) => inUnit(v, "V"))).toEqual(["0 V", "12.3 mV", "0.04 mV", "1 V", "12.3 V", "250 V"]);
    expect([0, 0.004, 0.42, 1.5].map(loadPercent)).toEqual(["0%", "<1%", "42%", "150%"]);
    const r = { net: "P", status: "computed", drop_mv: 12.5, loss_w: 0.25, load: 0.5 } as const;
    expect(powerNumbers(r)).toEqual(["12.5 mV", "250 mW", "50%"]);
    expect(powerNumbers({ ...r, status: "not_computed" })).toBeNull();
    expect(powerNumbers({ net: "P", status: "error" })).toBeNull();
  });

  test("3D models: a tab of its own, a file by its name, a search only with a part number", () => {
    expect(mgmtPanelsOf({ panels: [{ id: "models", label: "3D models" }] } as never).map((p) => p.id)).toEqual(["models"]);
    expect(["${KICAD10_3DMODEL_DIR}/A.3dshapes/B.step", "C:\\x\\y.stp", "z.wrl"].map(modelFile)).toEqual(["B.step", "y.stp", "z.wrl"]);
    expect(modelSearchUrl({ mpn: "SM02B-SRSS-TB", mfr: "JST" } as never)).toContain("JST%20SM02B-SRSS-TB");
    expect(modelSearchUrl({ mpn: "", mfr: "JST" } as never)).toBeNull();
  });

  test("Heat: whole degrees marked as an estimate, none while a number is missing", () => {
    expect(heatEstimate({ ref: "U1", status: "estimated", junction_c: 36.75 })).toBe("≈ 37 °C");
    expect(heatEstimate({ ref: "U1", status: "missing_data", missing: ["power"] })).toBeNull();
    expect(heatEstimate({ ref: "U1", status: "error", reason: "no part U1 on the board" })).toBeNull();
  });

  test("Power: what changed against another version, with its sign", () => {
    const r = (drop_mv: number, loss_w: number, load: number) => ({ net: "P", change: { drop_mv, loss_w, load, tone: "" as const } });
    expect(powerChange(r(12, -0.003, 0.5))).toEqual(["+12 mV", "−3 mW", "+50pp"]);
    expect(powerChange(r(1200, 0, -0.004))).toEqual(["+1.2 V", "=", "−0.4pp"]);
    expect(powerChange(r(0, 0, 0))).toBe("same");
    expect(powerChange({ net: "P" })).toBeNull();
  });

  test("delayed BOM edit is discarded after switching project or editor part, and Undo sends original project/refs", () => {
    const startA = { watchGen: 1, editGen: 1, project: "/proj/A", editId: "R1" };
    // Still on project A, same editor -> applies
    expect(isBomWriteCurrent(startA, { watchGen: 1, editGen: 1, project: "/proj/A", editId: "R1" })).toBe(true);
    // Switched to project B and selected a different part -> stale save discarded
    expect(isBomWriteCurrent(startA, { watchGen: 2, editGen: 2, project: "/proj/B", editId: "C4" })).toBe(false);
    // Switched editor to another part in same project -> stale save discarded
    expect(isBomWriteCurrent(startA, { watchGen: 1, editGen: 2, project: "/proj/A", editId: "R2" })).toBe(false);
    // Closed and reopened same part (editGen bumped) -> stale save discarded
    expect(isBomWriteCurrent(startA, { watchGen: 1, editGen: 3, project: "/proj/A", editId: "R1" })).toBe(false);

    // Undo record binds its original project and refs, independent of any other open editor refs
    const undo = { project: "/proj/A", editId: "R1", refs: ["R1", "R2"], field: "mpn", was: "OLD-MPN" };
    expect(buildBomUndoParams(undo)).toEqual({
      project: "/proj/A",
      refs: ["R1", "R2"],
      field: "mpn",
      value: "OLD-MPN",
    });
  });

  test("delayed Checks Fix is discarded after switching threads within the same project or switching projects", () => {
    const start = { watchGen: 1, project: "/proj/A", threadId: "t1", threadGen: 5 };
    // Same thread & generation -> allowed to send
    expect(isChecksFixCurrent(start, { watchGen: 1, project: "/proj/A", threadId: "t1", threadGen: 5 })).toBe(true);
    // Switched to t2 within the SAME project -> discarded, t2 receives no message
    expect(isChecksFixCurrent(start, { watchGen: 1, project: "/proj/A", threadId: "t2", threadGen: 6 })).toBe(false);
    // Switched away and back to t1 (threadGen bumped) -> stale fix discarded
    expect(isChecksFixCurrent(start, { watchGen: 1, project: "/proj/A", threadId: "t1", threadGen: 7 })).toBe(false);
    // Switched project -> discarded
    expect(isChecksFixCurrent(start, { watchGen: 2, project: "/proj/B", threadId: "t1", threadGen: 5 })).toBe(false);
  });
});

test("an entry only the desktop can play, or a newer hub's, is left out", () => {
  const all = [{ id: "run", state: "ready" }, { id: "film", state: "ready" }] as unknown as Parameters<typeof shownStarts>[0];
  expect(shownStarts(all).map((s) => s.id)).toEqual(["film"]);
  expect(shownStarts(undefined)).toEqual([]);
});
