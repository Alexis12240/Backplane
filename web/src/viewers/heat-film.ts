/** How the board warms over time (`mgmt.power.film`, kicad/thermal.rs `film`), drawn on the 3D board, with its bar: play, the instant, what
 * happens by then in words, and the scale. The hub decides the instants, the colours, the numbers on the scale and what happens. */
import { t } from "../i18n";

export interface HeatFilm {
  /** The `id` of the board's temperature it leads to. */
  of?: string;
  ambient_c: number; high: number; ticks: number[]; colors: string[];
  at: number[]; x0: number; y0: number; pitch: number; nx: number; ny: number; scale: number; faces: string;
  hottest: number[]; parts: Record<string, number[]>;
  /** Each part's layers from the board up, °C, at each instant, and how high it stands, mm. */
  bodies?: Record<string, { back: boolean; high: number; t: number[][] }>;
  /** `typical`: the limit is its kind's (`of`), not its own. */
  events: Array<{ at: number; kind: string; ref: string; limit_c?: number; of?: string; typical?: boolean }>; no_mass: string[];
}

/** The two instants `s` is between, and how far it is from the first to the second. */
export function between(at: number[], s: number): [number, number, number] {
  if (at.length < 2) return [0, 0, 0];
  let i = 0;
  while (i < at.length - 2 && at[i + 1] <= s) i++;
  return [i, i + 1, Math.min(1, Math.max(0, (s - at[i]) / (at[i + 1] - at[i])))];
}
export const valueAt = (at: number[], v: number[], s: number): number => { const [i, j, f] = between(at, s); return v[i] + (v[j] - v[i]) * f; };
/** A part's row for the shader (solid3d.ts uPartHeat): its height (under 0 on the back) and its six layers' rises over the air, K. */
export function partRow(film: HeatFilm, ref: string, s: number): number[] {
  const b = film.bodies?.[ref], [i, j, f] = between(film.at, s);
  if (b) return [b.back ? -b.high : b.high, ...b.t[i].map((v, k) => v + (b.t[j][k] - v) * f - film.ambient_c)];
  const all = film.parts[ref];
  return [1, ...Array<number>(6).fill(all ? valueAt(film.at, all, s) - film.ambient_c : -1)];
}
/** What may happen to a part past its limit, by its kind (kicad/thermal_parts.rs `Kind`). */
export function riskOf(kind = ""): string {
  switch (kind) {
    case "electrolytic": return t("gpui.mgmt.thermal.risk.electrolytic", "It may dry out, lose capacitance or vent.");
    case "tantalum": return t("gpui.mgmt.thermal.risk.tantalum", "It no longer stands its full voltage and may short.");
    case "ceramic": return t("gpui.mgmt.thermal.risk.ceramic", "It may lose capacitance, or crack and short.");
    case "resistor": return t("gpui.mgmt.thermal.risk.resistor", "Its value may drift, or it may burn open.");
    case "plastic": return t("gpui.mgmt.thermal.risk.plastic", "The plastic may soften and the contacts loosen.");
    case "chip": case "power": return t("gpui.mgmt.thermal.risk.chip", "It may shut down, misbehave or fail for good.");
    default: return "";
  }
}
/** Most happens at first, so the bar's way (0 to 1) is the root of the time. */
export const secondsAt = (at: number[], way: number): number => way * way * at[at.length - 1];
export const clock = (s: number): string => s < 60 ? `${Math.round(s)} s` : `${Math.floor(s / 60)} min ${String(Math.floor(s % 60)).padStart(2, "0")} s`;
/** The faces' cells, instant by instant. */
export function cells(faces: string): Uint16Array {
  const b = Uint8Array.from(atob(faces), (c) => c.charCodeAt(0));
  const v = new DataView(b.buffer), out = new Uint16Array(b.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = v.getUint16(i * 2, true);
  return out;
}
/** What has happened by `s`, the last of it; before anything has, nothing. */
export function saying(film: HeatFilm, s: number): string {
  const e = film.events.filter((e) => e.at <= s).at(-1);
  if (!e) return "";
  if (e.kind !== "limit") return t("gpui.mgmt.thermal.film.warms", "{ref} warms first", { ref: e.ref });
  const c = e.limit_c ?? 0;
  const over = e.typical ? t("gpui.mgmt.thermal.film.typical", "{ref} is over what its kind usually stands, {c} °C.", { ref: e.ref, c }) : t("gpui.mgmt.thermal.film.limit", "{ref} is over its limit, {c} °C.", { ref: e.ref, c });
  return `${over} ${riskOf(e.of)}`.trim();
}

/** How long the whole film plays, s, and how many times faster it can go. */
const PLAYS = 14;
const SPEEDS = [0.5, 1, 2, 4];

/** How far the board turns to each side while the film plays, radians: enough to see that it is solid. */
const SWAY = 0.28;
export const turned = (way: number): number => SWAY * Math.sin(way * 2 * Math.PI);

/** The bar under the 3D board. `show` draws an instant; `close` puts the board back as it was. */
export function filmBar(film: HeatFilm, show: (s: number) => void, close: () => void, sway: (by: number) => void = () => {}): { el: HTMLElement; stop: () => void } {
  const make = <K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, id = ""): HTMLElementTagNameMap[K] => {
    const e = document.createElement(tag);
    e.className = cls;
    if (id) e.setAttribute("data-testid", id);
    return e;
  };
  const el = make("div", "bp-v-film", "viewer-heat-film");
  const play = make("button", "bp-v-btn is-primary", "heat-film-play"), shut = make("button", "bp-v-btn", "heat-film-close");
  play.type = shut.type = "button";
  shut.textContent = t("common.close", "Close");
  const pace = make("button", "bp-v-btn bp-v-film-pace", "heat-film-speed");
  pace.type = "button";
  let speed = 1;
  const paced = (): void => {
    pace.textContent = `${speed}×`;
    pace.title = t("gpui.mgmt.thermal.film.speed", "Speed");
    pace.setAttribute("aria-label", `${pace.title} ${speed}×`);
  };
  paced();
  pace.addEventListener("click", () => { speed = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length]; paced(); });
  const way = make("input", "bp-v-film-way", "heat-film-time");
  way.type = "range"; way.min = "0"; way.max = "1000";
  way.setAttribute("aria-label", t("gpui.mgmt.thermal.film.time", "Simulated time"));
  const when = make("b", "bp-v-film-when", "heat-film-clock"), hot = make("span", ""), said = make("span", "bp-v-film-said", "heat-film-said");
  const scale = make("div", "bp-v-film-scale");
  const ramp = make("div", "bp-v-film-ramp");
  ramp.style.background = `linear-gradient(90deg, ${film.colors.join(", ")})`;
  scale.append(ramp);
  for (const c of film.ticks) {
    const n = make("span", "");
    n.textContent = `${Math.round(c)}°`;
    n.style.left = `${(c - film.ambient_c) / (film.high - film.ambient_c) * 100}%`;
    scale.append(n);
  }
  const top = make("div", "bp-v-film-row"), under = make("div", "bp-v-film-row"), notes = make("div", "bp-v-film-note");
  top.append(play, pace, way, shut);
  under.append(when, hot, said, scale);
  notes.textContent = t("gpui.mgmt.thermal.film.note", "Estimate, not a measurement. Limits are typical of each kind of part: check the datasheet.")
    + (film.no_mass.length ? " " + t("gpui.mgmt.thermal.film.nomass", "No 3D model, so their size is a guess: {what}", { what: film.no_mass.join(", ") }) : "");
  el.append(top, under, notes);

  let at = 0, frame = 0, last = 0;
  const set = (w: number): void => {
    at = Math.min(1, Math.max(0, w));
    const s = secondsAt(film.at, at);
    way.value = String(Math.round(at * 1000));
    when.textContent = clock(s);
    hot.textContent = t("gpui.mgmt.thermal.film.hottest", "Hottest point {c} °C", { c: Math.round(valueAt(film.at, film.hottest, s)) });
    said.textContent = saying(film, s);
    show(s);
  };
  const label = (): void => { play.textContent = frame ? t("gpui.mgmt.thermal.film.pause", "Pause") : t("gpui.mgmt.thermal.film.play", "Play"); };
  const stop = (): void => { cancelAnimationFrame(frame); frame = 0; label(); };
  const tick = (now: number): void => {
    const was = at;
    set(at + Math.min(0.1, (now - last) / 1000) / PLAYS * speed);
    sway(turned(at) - turned(was));
    last = now;
    if (at < 1) frame = requestAnimationFrame(tick); else stop();
  };
  const go = (): void => { if (at >= 1) set(0); last = performance.now(); frame = requestAnimationFrame(tick); label(); };
  play.addEventListener("click", () => { if (frame) stop(); else go(); });
  way.addEventListener("input", () => { stop(); set(Number(way.value) / 1000); });
  shut.addEventListener("click", () => { stop(); close(); });
  // a person who asked for less motion starts at the end and moves the bar
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) { set(1); label(); } else { set(0); go(); }
  return { el, stop };
}
