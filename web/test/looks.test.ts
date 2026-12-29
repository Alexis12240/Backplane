// What a part's surfaces are made of, off the wire (native/host/src/kicad/pcb3d/looks.rs).
import { expect, test } from "bun:test";
import { decodeLooks } from "../src/viewers/mesh-worker";

test("each triangle has its colour's look, and one not named has none", () => {
  const looks = new Uint8Array([4, 3, 2, 1, 0, 0x4f, 0xff, 0, 0, 0, 0x30, 0x80]);
  const colors = new Uint32Array([0xff, 0x01020304, 0xff, 0x123456]);
  expect([...decodeLooks(looks, colors)!]).toEqual([0x8030, 0x4f00, 0x8030, 0]);
});
test("a frame of an older hub, or one cut short, has none", () => {
  const colors = new Uint32Array([1]);
  expect(decodeLooks(undefined, colors)).toBeUndefined();
  expect(decodeLooks(new Uint8Array(0), colors)).toBeUndefined();
  expect(decodeLooks(new Uint8Array(7), colors)).toBeUndefined();
});
