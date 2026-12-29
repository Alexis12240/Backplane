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
}

/** Whether a plot is the live board, which a map is of: not a schematic, Gerbers or a comparison. */
export function mapFits(key: string): boolean {
  return /^[05]\|/.test(key) ? !key.includes("|diff\n") : key.startsWith("blood:") && key.endsWith(".kicad_pcb");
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
  return map.kind === "voltage" ? inUnit(v, "V") : `${threeDigits(v)} A/mm²`;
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
  return `${m.pad ?? ""} ${map.kind === "voltage" ? inUnit(m.volts ?? 0, "V") : inUnit(m.amps ?? 0, "A")}`;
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

  // the source, the loads and the peak: a ring each, its name beside it, moved down past the names already there
  ctx.save();
  const plain = light ? "#1b1d21" : "#eef1f5", bad = light ? "#c93434" : "#f06a6a", plate = light ? "rgba(255,255,255,0.88)" : "rgba(12,14,18,0.86)";
  ctx.font = "11px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.textBaseline = "middle";
  const taken: Array<[number, number, number, number]> = [];
  for (const m of map.marks) {
    const x = (m.at[0] - cx) * scale + halfW, y = (m.at[1] - cy) * scale + halfH;
    if (x < -20 || y < -20 || x > halfW * 2 + 20 || y > halfH * 2 + 20) continue;
    const ink = m.fault || typeof m.over === "number" ? bad : plain;
    ctx.beginPath();
    ctx.arc(x, y, m.fault ? 9 : 5, 0, Math.PI * 2);
    ctx.fillStyle = m.source ? ink : plate;
    if (!m.fault) ctx.fill();
    ctx.lineWidth = 2;
    ctx.strokeStyle = ink;
    ctx.stroke();
    const text = markText(map, m);
    const w = ctx.measureText(text).width + 8;
    const left = x + 10 + w > halfW * 2 ? x - 10 - w : x + 10;
    let top = y - 8;
    for (const b of taken) if (left < b[2] && left + w > b[0] && top < b[3] && top + 16 > b[1]) top = b[3] + 2;
    taken.push([left, top, left + w, top + 16]);
    ctx.fillStyle = plate;
    ctx.fillRect(left, top, w, 16);
    ctx.fillStyle = ink;
    ctx.fillText(text, left + 4, top + 8.5);
  }
  ctx.restore();
}
