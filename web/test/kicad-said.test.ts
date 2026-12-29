import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { interpolate, read } from "../src/i18n-format";

const of = (lang: string) => Object.fromEntries(readFileSync(join(import.meta.dir, `../../i18n/${lang}.msg`), "utf8").split("\n").filter((l) => l.startsWith("kicad.said.")).map((l) => { const i = l.indexOf(" = "); return [l.slice(0, i), l.slice(i + 3)]; }));
const en = Object.entries(of("en")).sort((a, b) => b[1].length - a[1].length), es = of("es");
const say = (text: string) => { const m = read(text, en); return m ? interpolate(es[m.key], m.vars) : text; };

test("what a board's calculation says is said in Spanish", () => {
  expect(say("track [+5V] on F.Cu from (1.5, 2) to (3, 4.25)")).toBe("pista [+5V] en F.Cu de (1.5, 2) a (3, 4.25)");
  expect(say("U1.1 and U2.8 are not joined by copper on GND")).toBe("U1.1 y U2.8 no están unidos por cobre en GND");
  expect(say("U1.1 and U2.8 are not joined by copper on GND (the net has a zone with no fill: fill zones and save)")).toBe("U1.1 y U2.8 no están unidos por cobre en GND (la red tiene una zona sin rellenar: rellena las zonas y guarda)");
  expect(say("something else")).toBe("something else");
});
test("every one of them reads back as itself", () => {
  for (const [key, text] of en) expect(read(text.replace(/\{(\w+)\}/g, "x$1"), en)?.key).toBe(key);
});
