import { expect, test } from "bun:test";
import { Solid3DViewer } from "../src/viewers/solid3d";

test("The camera goes to a part, and to the side of the board that it is on", () => {
  const v = Object.assign(Object.create(Solid3DViewer.prototype), { center: [50, -40, 0.8], radius: 80, pitch: 0.7, yaw: 0.6, dist: 200, target: [0, 0, 0], cbs: {}, scheduleDraw() {} });
  v.lookAt({ at: [61.4, -81.6], half: 4, back: false });
  expect([v.target, v.dist, v.pitch]).toEqual([[61.4, -81.6, 0.8], 36, 0.7]);
  v.lookAt({ at: [1, 2], half: 0.2, back: true });
  expect([v.dist, v.pitch]).toEqual([9, -0.8]);
});

test("A saved board keeps the view the person moved, and fits again after Fit", () => {
  const v = Object.assign(Object.create(Solid3DViewer.prototype), { center: [50, -40, 0.8], radius: 80, pitch: 0.7, yaw: 0.6, dist: 200, target: [0, 0, 0], cbs: {}, activeKey: "0|b", moved: "", gl: {}, scheduleDraw() {}, changed() {}, deleteBatch() {}, uploadBatch: () => null, canvas: { getBoundingClientRect: () => ({ width: 100, height: 100 }) } });
  const saved = () => v.onWorkerMessage({ kind: "solid", key: "0|b", center: [50, -40, 0.8], radius: 80, positions: new Float32Array(9) });
  v.lookAt({ at: [61, -81], half: 4, back: false }); saved();
  expect([v.target[0], v.dist]).toEqual([61, 36]);
  v.setView("fit"); saved();
  expect(v.target[0]).toBe(50);
});
