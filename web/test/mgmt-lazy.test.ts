import { beforeAll, expect, test } from "bun:test";
import { MgmtStrip } from "../src/mgmt-lazy";

class Node0 { kids: Node0[] = []; constructor(public name = "") {} append(n: Node0) { this.kids.push(n); (n as { up?: Node0 }).up = this; } get lastElementChild() { return this.kids.filter((k) => !k.name.startsWith("#")).at(-1) ?? null; }
  replaceWith(n: Node0) { const up = (this as { up?: Node0 }).up!; up.kids = up.kids.filter((k) => k !== n); up.kids[up.kids.indexOf(this)] = n; } }
beforeAll(() => { (globalThis as { document?: unknown }).document ??= {}; (document as unknown as { createComment: unknown }).createComment = (t: string) => new Node0("#" + t); });

test("the strip is fetched with the first project, tried again after a failure, and stands where it was laid out", async () => {
  const panel = new Node0(), strip = new Node0(), watched: string[] = [];
  let tries = 0, state: (s: string) => void = () => {};
  const cb = { hub: { onState: (f: (s: string) => void) => { state = f; return () => {}; } } };
  const made = { watchProject: async (p: string) => { watched.push(p); }, clear: () => { watched.push("-"); }, isOpen: () => true };
  const load = async () => { if (++tries === 1) throw new Error("offline"); return { makeStrip: (a: Node0, b: Node0) => { a.append(new Node0("panel")); b.append(new Node0("strip")); return made; } }; };
  const lazy = new MgmtStrip(panel as never, strip as never, cb as never, load as never);
  panel.append(new Node0("later")); strip.append(new Node0("dock"));
  expect(tries).toBe(0);
  await lazy.watchProject("/a");
  expect([tries, lazy.isOpen(), lazy.getTabs().length]).toEqual([1, false, 0]);
  state("connected"); await Bun.sleep(1);
  expect(watched).toEqual(["/a"]);
  expect([panel.kids.map((k) => k.name), strip.kids.map((k) => k.name)]).toEqual([["panel", "later"], ["strip", "dock"]]);
  lazy.clear(); await lazy.watchProject("/b");
  expect(watched).toEqual(["/a", "-", "/b"]);
});
