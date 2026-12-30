/** The film's numbers, without its words: what the 3D view reads (solid3d.ts). heat-film.ts has the bar. */
export interface HeatFilm {
  /** The `id` of the board's temperature it leads to. */
  of?: string;
  /** The simulated case it is of. */
  case?: string;
  ambient_c: number; high: number; ticks: number[]; colors: string[];
  at: number[]; x0: number; y0: number; pitch: number; nx: number; ny: number; scale: number; faces: string;
  hottest: number[]; parts: Record<string, number[]>;
  /** Each part's layers from the board up, °C, at each instant, and how high it stands, mm. */
  bodies?: Record<string, { back: boolean; high: number; t: number[][] }>;
  /** `typical`: the limit is its kind's (`of`), not its own. */
  events: Array<{ at: number; kind: string; ref: string; limit_c?: number; of?: string; typical?: boolean }>; no_mass: string[];
  /** The watts are the mean of so many seconds of the circuit at work. */
  mean_of?: number;
}

/** How long the whole film plays, s. */
export const PLAYS = 14;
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
/** The faces' cells, instant by instant. */
export function cells(faces: string): Uint16Array {
  const b = Uint8Array.from(atob(faces), (c) => c.charCodeAt(0));
  const v = new DataView(b.buffer), out = new Uint16Array(b.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = v.getUint16(i * 2, true);
  return out;
}
