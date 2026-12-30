// The map of a net the hub solved (native/host/src/kicad/copper_map.rs), or of the board's temperature (thermal.rs), painted over the board: filled outlines by layer and colour step. The hub
// decides the steps, the colours and the shapes; here is only the paint, and what the marks say.
import { t } from "../i18n";
import { inUnit, threeDigits } from "../units";

export interface NetMapMark {
  /** Micrometres, as the plot. */
  at: [number, number];
  pad?: string;
  source?: boolean;
  amps?: number | null;
  volts?: number;
  /** The board under a part, °C. */
  celsius?: number;
  /** The densest current, A/mm², or the hottest point, °C. */
  peak?: number;
  layer?: number;
  /** Of a simulated case: the part at fault; or one past its limit, with the value (`over`), the limit and their unit. */
  fault?: boolean;
  over?: number;
  limit?: number;
  unit?: string;
  /** A wire's number: it stands over the wire, with no ring. */
  over_wire?: boolean;
}

export interface NetMap {
  /** Empty for the temperature, which is the whole board's. */
  net: string;
  /** The simulated case it is of, a whole circuit: its volts are those each point is at. */
  case?: string;
  kind: "voltage" | "current" | "temperature";
  /** Where each colour begins: volts, A/mm² or °C. So many that they read as one ramp. */
  steps: number[];
  /** The legend's numbers, each with its place on the ramp: 0 at its foot, 1 at its top. */
  ticks: Array<[number, number]>;
  colors: { dark: string[]; light: string[] };
  peak: number;
  /** How solid the paint is; less than 1 for a map that covers the board. */
  opacity?: number;
  ambient_c?: number;
  /** Front to back; a layer's steps are painted in their order, each `[step, outlines as x y x y...]`. The temperature is a picture of the board
   * instead: a PNG in base64, and its left, top, right and bottom in micrometres. */
  layers: Array<{ layer: number; name: string; steps: Array<[number, number[][]]>; png?: string; box?: [number, number, number, number]; pic?: HTMLImageElement }>;
  marks: NetMapMark[];
  /** What the numbers are in when the kind alone does not say: amps along a schematic's wires, which have no copper to be dense in. */
  unit?: string;
  /** Of a case: the same for each sheet of the schematic, whose file is `sheet`. */
  sheets?: NetMap[];
  sheet?: string;
  /** Whether it is the root sheet, which a plot of no named file is. */
  main?: boolean;
}

/** What a map paints on a plot: itself on the live board, a case's map of the sheet on that sheet of the schematic, nothing on Gerbers or a comparison. */
export function mapOn(map: NetMap | null, key: string): NetMap | null {
  const m = /^(?:([015])\|([^|]*)\||blood:)(.*)$/s.exec(key);
  if (!map || !m || key.includes("|diff\n")) return null;
  const [, kind, root, file] = m;
  if (kind ? kind !== "1" : file!.endsWith(".kicad_pcb")) return map;
  return map.sheets?.find((s) => file ? s.sheet === file || s.sheet === `${root}/${file}` : s.main) ?? null;
}

/** The map's layers in the order to paint them: the back first, the lifted one last, hidden ones not at all. A map that lets the board through is
 * painted of the topmost alone, or two would mix into a colour of neither. */
export function mapLayers(map: NetMap, hidden: (layer: number) => boolean, lift: number): NetMap["layers"] {
  const seen = map.layers.filter((l) => !hidden(l.layer)).reverse();
  const order = [...seen.filter((l) => l.layer !== lift), ...seen.filter((l) => l.layer === lift)];
  return (map.opacity ?? 1) < 1 ? order.slice(-1) : order;
}

/** The map with its pictures read, ready to paint. */
export async function readPictures(map: NetMap): Promise<NetMap> {
  await Promise.all(map.layers.filter((l) => l.png).map(async (l) => {
    l.pic = new Image();
    l.pic.src = "data:image/png;base64," + l.png;
    await l.pic.decode();
  }));
  return map;
}

export function mapValue(map: NetMap, v: number): string {
  if (map.kind === "temperature") return `${threeDigits(v)} °C`;
  return map.kind === "voltage" ? inUnit(v, "V") : map.unit === "A" ? inUnit(v, "A") : `${threeDigits(v)} A/mm²`;
}

/** What stands beside the legend's ramp: the foot of one that does not begin at zero holds all that is less, too. */
export function mapTicks(map: NetMap): Array<{ at: number; text: string }> {
  return map.ticks.map(([v, at]) => ({ at, text: (at === 0 && v > 0 && map.kind !== "temperature" ? "≤ " : "") + mapValue(map, v) }));
}

/** What a mark says: the pad, and at a load the volts lost on the way to it or the amps it draws; a part, and how hot the board is under it. */
export function markText(map: NetMap, m: NetMapMark): string {
  if (m.fault) return t("gpui.mgmt.cases.fault", "Fault: {what}", { what: m.pad ?? "" });
  if (typeof m.over === "number") return `${m.pad ?? ""} ${inUnit(m.over, m.unit ?? "")} ${m.over < (m.limit ?? 0) ? "<" : ">"} ${inUnit(m.limit ?? 0, m.unit ?? "")}`;
  if (map.kind === "temperature") return `${m.pad ?? ""} ≈ ${Math.round(m.celsius ?? m.peak ?? 0)} °C`.trim();
  if (typeof m.peak === "number") return mapValue(map, m.peak);
  if (m.source) return m.pad ?? "";
  return `${m.pad ?? ""} ${map.kind === "voltage" ? inUnit(m.volts ?? 0, "V") : inUnit(m.amps ?? 0, "A")}`.trimStart();
}

type Box = [number, number, number, number];
/** Where a name goes beside its ring: to the right, or the left near the edge, else the nearest free height up or down on either side.
 * `taken`: the rings and the names already there; the name joins them. */
export function placeName(x: number, y: number, w: number, h: number, width: number, taken: Box[]): [number, number] {
  const right = x + 13, left = x - 13 - w, sides = right + w > width ? [left, right] : [right, left];
  const free = (a: number, b: number) => a >= 0 && a + w <= width && !taken.some(t => a < t[2] && a + w > t[0] && b < t[3] && b + h > t[1]);
  let at: [number, number] = [sides[0]!, y - h / 2];
  search: for (let k = 0; k < 60; k++) for (const side of sides) {
    const top = y - h / 2 + (h + 2) / 2 * Math.ceil(k / 2) * (k % 2 ? -1 : 1);
    if (free(side, top)) { at = [side, top]; break search; }
  }
  taken.push([at[0], at[1], at[0] + w, at[1] + h]);
  return at;
}
/** Where a wire's number goes: over the middle of the wire, or under it, else as a name. */
export function placeOver(x: number, y: number, w: number, h: number, width: number, taken: Box[]): [number, number] {
  const a = x - w / 2, b = [y - h - 6, y + 6].find(b => a >= 0 && a + w <= width && !taken.some(t => a < t[2] && a + w > t[0] && b < t[3] && b + h > t[1]));
  if (b === undefined) return placeName(x, y, w, h, width, taken);
  taken.push([a, b, a + w, b + h]);
  return [a, b];
}
/** The box of each outline of a sheet but the arrows. */
export function mapWires(map: NetMap): Box[] {
  return map.layers.flatMap(l => l.steps).flatMap(s => s[1]).filter(r => r.length > 6).map(r => {
    const xs = r.filter((_, i) => i % 2 === 0), ys = r.filter((_, i) => i % 2 === 1);
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  });
}
const paths = new WeakMap<object, Path2D>();
function pathOf(step: [number, number[][]]): Path2D {
  let p = paths.get(step);
  if (p) return p;
  p = new Path2D();
  for (const r of step[1]) {
    p.moveTo(r[0], r[1]);
    for (let i = 2; i + 1 < r.length; i += 2) p.lineTo(r[i], r[i + 1]);
    p.closePath();
  }
  paths.set(step, p);
  return p;
}

export interface MapCamera { cx: number; cy: number; scale: number; halfW: number; halfH: number; dpr: number }

export function paintNetMap(ctx: CanvasRenderingContext2D, map: NetMap, layers: NetMap["layers"], alpha: (layer: number) => number, cam: MapCamera, light: boolean): void {
  const { cx, cy, scale, halfW, halfH, dpr } = cam;
  const colors = light ? map.colors.light : map.colors.dark;
  const k = scale * dpr;
  ctx.save();
  ctx.setTransform(k, 0, 0, k, (halfW - cx * scale) * dpr, (halfH - cy * scale) * dpr);
  for (const l of layers) {
    ctx.globalAlpha = alpha(l.layer) * (map.opacity ?? 1);
    if (l.pic && l.box) {
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(l.pic, l.box[0], l.box[1], l.box[2] - l.box[0], l.box[3] - l.box[1]);
    }
    for (const step of l.steps) {
      ctx.fillStyle = colors[step[0]] ?? colors[colors.length - 1];
      ctx.fill(pathOf(step), "nonzero");
    }
  }
  ctx.restore();

  // the source, the loads and the peak: a ring each, its name beside it
  ctx.save();
  const plain = light ? "#1b1d21" : "#eef1f5", bad = light ? "#c93434" : "#f06a6a", plate = light ? "rgba(255,255,255,0.88)" : "rgba(12,14,18,0.86)";
  ctx.font = "11px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.textBaseline = "middle";
  const on = map.marks.map(m => ({ m, x: (m.at[0] - cx) * scale + halfW, y: (m.at[1] - cy) * scale + halfH, ink: m.fault || typeof m.over === "number" ? bad : plain }))
    .filter(p => p.x >= -20 && p.y >= -20 && p.x <= halfW * 2 + 20 && p.y <= halfH * 2 + 20)
    .sort((a, b) => Number(!!b.m.over_wire) - Number(!!a.m.over_wire)); // (the wires' numbers first: the rest goes where they and the wires leave room)
  const taken: Box[] = on.filter(p => !p.m.over_wire).map(({ m, x, y }) => { const r = m.fault ? 11 : 6; return [x - r, y - r, x + r, y + r]; });
  if (map.sheet) for (const [x0, y0, x1, y1] of mapWires(map)) taken.push([(x0 - cx) * scale + halfW, (y0 - cy) * scale + halfH, (x1 - cx) * scale + halfW, (y1 - cy) * scale + halfH]);
  const names = on.map(({ m, x, y }) => {
    const text = markText(map, m), w = ctx.measureText(text).width + 8;
    return { text, w, at: (m.over_wire ? placeOver : placeName)(x, y, w, 16, halfW * 2, taken) };
  });
  // a name that had to move away is tied to its ring; the ties lie under the rings, the rings under the names
  ctx.lineWidth = 1;
  on.forEach(({ m, x, y, ink }, i) => {
    const { w, at } = names[i]!, mid = at[1] + 8;
    if (Math.abs(mid - y) <= (m.over_wire ? 16 : 1)) return;
    ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(at[0] > x ? at[0] : at[0] + w, mid);
    ctx.strokeStyle = ink; ctx.stroke();
  });
  ctx.lineWidth = 2;
  for (const { m, x, y, ink } of on) {
    if (m.over_wire) continue;
    ctx.beginPath();
    ctx.arc(x, y, m.fault ? 9 : 5, 0, Math.PI * 2);
    ctx.fillStyle = m.source ? ink : plate;
    if (!m.fault) ctx.fill();
    ctx.strokeStyle = ink;
    ctx.stroke();
  }
  on.forEach(({ ink }, i) => {
    const { text, w, at } = names[i]!;
    ctx.fillStyle = plate;
    ctx.fillRect(at[0], at[1], w, 16);
    ctx.fillStyle = ink;
    ctx.fillText(text, at[0] + 4, at[1] + 8.5);
  });
  ctx.restore();
}
