// What the viewer pane draws of a board's maps and of its film: the map's paint and legend, and the film's bar. A chunk of its own
// (/assets/board-maps.js) with its own words, fetched when the first map or film is asked for.
// @ts-ignore virtual module injected by web/build.ts
import { CATALOGS } from "virtual:i18n";
import { addWords, t } from "../i18n";
import { threeDigits } from "../units";
import { mapTicks, type NetMap } from "./net-map";

export { mapLayers, mapOn, paintNetMap } from "./net-map";
export { filmBar } from "./heat-film";

addWords(CATALOGS);

/** The legend: what the colours are of, and the ramp of them with its numbers, the highest at the top. */
export function netMapLegend(map: NetMap, light: boolean): HTMLElement {
  const box = document.createElement("div");
  box.className = "bp-v-netmap";
  box.setAttribute("data-testid", "viewer-net-map");
  const line = (cls: string, text: string): void => {
    const el = document.createElement("div");
    el.className = cls;
    el.textContent = text;
    box.appendChild(el);
  };
  line("bp-v-netmap-title", map.kind === "temperature" ? t("gpui.mgmt.power.map.temperature", "Estimated temperature") : map.kind === "voltage" ? (map.case ? t("gpui.mgmt.cases.at", "Volts at each point") : t("gpui.mgmt.power.map.lost", "Volts lost")) : map.unit === "A" ? t("gpui.mgmt.cases.wires", "Current in each wire") : t("gpui.mgmt.power.map.density", "Current density"));
  line("bp-v-netmap-net", map.kind === "temperature" ? t("gpui.mgmt.thermal.air", "Air at {c} °C", { c: threeDigits(map.ambient_c ?? 0) }) : map.case ?? map.net);
  const colors = light ? map.colors.light : map.colors.dark;
  const scale = document.createElement("div"), ramp = document.createElement("div");
  scale.className = "bp-v-netmap-scale";
  ramp.className = "bp-v-netmap-ramp";
  ramp.style.background = colors.length > 1 ? `linear-gradient(to top, ${colors.join(",")})` : colors[0];
  if (map.opacity !== undefined) ramp.style.opacity = String(map.opacity);
  scale.append(ramp);
  for (const k of mapTicks(map)) {
    const tick = document.createElement("div");
    tick.className = "bp-v-netmap-tick";
    tick.style.bottom = `${k.at * 100}%`;
    tick.textContent = k.text;
    scale.append(tick);
  }
  box.append(scale);
  return box;
}
