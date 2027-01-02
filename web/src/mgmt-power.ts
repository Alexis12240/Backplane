// The 3D models and Power panels of the management strip (mgmt.ts): what a board's nets, parts and simulated cases come to, as the hub
// worked it out. A chunk of its own (/assets/mgmt-power.js) with its own words, fetched when one of the two panels is first opened.
// @ts-ignore virtual module injected by web/build.ts
import { CATALOGS } from "virtual:i18n";
import { addWords, t, trs } from "./i18n";
import type { Family } from "./methods";
import type { MgmtCallbacks } from "./mgmt";
import { makeIcon } from "./rail";
import {
  formatUtcDay,
  heatEstimate,
  inUnit,
  limitEnd,
  modelFile,
  modelSearchUrl,
  powerChange,
  powerNumbers,
  refsFit,
  shownStarts,
  startAsk,
  startOn,
  threeDigits,
  type BoardHeat,
  type HeatNeed,
  type HeatRow,
  type ModelGrade,
  type ModelRow,
  type ModelsInfo,
  type PartPlace,
  type PowerAdvice,
  type PowerInfo,
  type PowerRow,
  type PowerStart,
} from "./mgmt-model";
import { readPictures, type NetMap } from "./viewers/net-map";
import { riskOf, type HeatFilm } from "./viewers/heat-film";

addWords(CATALOGS);

/** The words for what an estimate needs. */
function heatNeeds(): Record<HeatNeed, string> {
  return {
    ambient: t("gpui.mgmt.heat.need.ambient", "air temperature"),
    power: t("gpui.mgmt.heat.need.power", "power"),
    resistance: t("gpui.mgmt.heat.need.resistance", "thermal resistance"),
  };
}

/** What the strip lends its board panels. */
export interface BoardPanelsHost {
  cb: MgmtCallbacks;
  panelEl: HTMLElement;
  /** The project on show, and a number that changes with it: an answer of another one is dropped. */
  readonly project: string;
  readonly watchGen: number;
  data<T>(id: string): T | null;
  render(): void;
}

export class BoardPanels {
  private powerNet = "";
  private heatPart = "";
  private powerCase = "";
  private modelRow = "";
  /** A changed part goes down the list, out of the poor ones: the list goes with it once. */
  private modelFollow = false;
  /** What the models panel is doing or says of its last change, and in what tone. */
  private modelNote: { text: string; tone: string; busy?: boolean } | null = null;
  /** The versions to compare with are listed. */
  private powerPick = false;
  private powerStatus = "";
  /** The map asked for (one at a time), and the panel data it was asked with: other data is another board or other currents. */
  private powerMap: { net: string; case?: string; kind: NetMap["kind"]; of: unknown } | null = null;

  constructor(private host: BoardPanelsHost) {}

  private get cb(): MgmtCallbacks { return this.host.cb; }
  private get panelEl(): HTMLElement { return this.host.panelEl; }
  private get project(): string { return this.host.project; }
  private get watchGen(): number { return this.host.watchGen; }
  private getPanelData<T>(id: string): T | null { return this.host.data<T>(id); }
  private render(): void { this.host.render(); }

  /** No project on show. */
  clear(): void {
    this.powerStatus = "";
    this.setPowerMap(null);
  }

  /** Another project: nothing of the last one stays open. */
  leave(): void {
    this.powerNet = this.heatPart = this.powerCase = "";
    this.powerPick = false;
    this.clear();
  }

  /** The hub said something new: the map and the awaited picture go with it. */
  follow(): void {
    this.keepPowerMap();
    this.showNextStart();
  }

  private makeEmpty(text: string): HTMLElement {
    const el = document.createElement("div");
    el.className = "bp-mgmt-note bp-mgmt-faint";
    el.textContent = text;
    return el;
  }

  // ---- 3D models panel ----
  renderModels(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "bp-mgmt-body";
    const d = this.getPanelData<ModelsInfo>("models");
    if (!d || !d.board) {
      wrap.appendChild(this.makeEmpty(d ? t("gpui.mgmt.power.noboard", "This project has no board.") : t("gpui.mgmt.models.reading", "Looking at the parts' 3D models…")));
      return wrap;
    }
    const span = (cls: string, text: string): HTMLElement => {
      const el = document.createElement("span");
      el.className = cls;
      el.textContent = text;
      return el;
    };
    const busy = this.modelNote?.busy === true;
    const button = (id: string, label: string, press: () => void): HTMLElement => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-mgmt-btn";
      btn.disabled = busy;
      btn.setAttribute("data-testid", id);
      btn.textContent = label;
      btn.addEventListener("click", press);
      return btn;
    };
    const say = (note: typeof this.modelNote): void => { this.modelNote = note; this.render(); };
    const change = (method: Family<"mgmt.models">, params: Record<string, unknown>): void => {
      const gen = this.watchGen;
      say({ text: t("gpui.mgmt.models.busy", "KiCad is changing the board…"), tone: "dim", busy: true });
      void this.cb.hub.rpc<{ changed?: number; saved?: boolean; format_upgrade?: string | null }>(method, { project: this.project, thread: this.cb.getThreadId(), ...params }).then((r) => {
        if (gen !== this.watchGen) return;
        say(r.saved ? { text: t("gpui.mgmt.models.done", "{n} parts changed, board saved", { n: r.changed ?? 0 }), tone: "dim" }
          : { text: t("gpui.mgmt.models.unsaved", "Changed in KiCad, not saved yet: save the board there."), tone: "warn" });
        this.modelFollow = true;
        this.render();
      }).catch((e) => {
        if (gen === this.watchGen) say({ text: e instanceof Error ? e.message : String(e), tone: "bad" });
      });
    };
    const rows = d.rows ?? [];
    const poor = d.badge?.n ?? 0;

    const head = document.createElement("div");
    head.className = "bp-mgmt-head";
    head.appendChild(span("bp-dim bp-mgmt-flex1", poor ? t("gpui.mgmt.models.poor", "{n} parts to improve", { n: poor }) : t("gpui.mgmt.models.good", "Every part has a 3D model")));
    if (d.fills) head.appendChild(button("mgmt-models-fill", t("gpui.mgmt.models.fill", "Use KiCad's on {n}", { n: d.fills }), () => change("mgmt.models.fill", {})));
    wrap.appendChild(head);
    if (this.modelNote) {
      const note = document.createElement("div");
      note.className = `bp-mgmt-note bp-tone-${this.modelNote.tone}`;
      note.setAttribute("data-testid", "mgmt-models-note");
      note.textContent = this.modelNote.text;
      wrap.appendChild(note);
    }
    const listEl = document.createElement("div");
    listEl.className = "bp-mgmt-rows";
    listEl.setAttribute("data-testid", "mgmt-models-rows");
    const words: Record<ModelGrade, string> = {
      none: t("gpui.mgmt.models.none", "No 3D model"),
      missing: t("gpui.mgmt.models.missing", "3D model not found: drawn as a box"),
      simple: t("gpui.mgmt.models.simple", "Too simple to look like the part"),
      generic: t("gpui.mgmt.models.generic", "KiCad's model of the package"),
      own: t("gpui.mgmt.models.own", "A model of their own"),
    };
    let last = "";
    for (const r of rows) {
      if (r.grade !== last) {
        last = r.grade;
        const sub = document.createElement("div");
        sub.className = "bp-mgmt-row-line bp-power-head bp-dim";
        const warn = r.grade !== "generic" && r.grade !== "own";
        sub.append(span(`bp-mgmt-flex1${warn ? " bp-tone-warn" : ""}`, words[r.grade]), span("bp-power-num", String(d.counts?.[r.grade] ?? "")));
        listEl.appendChild(sub);
      }
      const active = this.modelRow === r.id;
      const row = document.createElement("div");
      row.className = "bp-mgmt-row" + (active ? " active" : "");
      row.setAttribute("data-testid", `mgmt-models-row-${r.id}`);
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line";
      line.append(span("bp-models-refs", refsFit(r.refs)), span("bp-mgmt-flex1 bp-models-what bp-dim", r.mpn || (r.values ?? []).join(", ") || modelFile(r.footprint.split(":").pop() ?? "")));
      if (r.offer) line.appendChild(span("bp-models-offer", t("gpui.mgmt.models.better", "better one here")));
      row.appendChild(line);
      line.addEventListener("click", () => {
        this.modelRow = active ? "" : r.id;
        if (!busy) this.modelNote = null;
        if (!active) {
          const gen = this.watchGen;
          void this.cb.hub.rpc<{ probe?: string; look?: PartPlace }>("mgmt.models.show", { project: this.project, refs: r.refs }).then((x) => {
            if (gen !== this.watchGen) return;
            if (x.probe) this.cb.onProbe?.(x.probe);
            if (x.look) this.cb.onLook?.(x.look);
          }).catch(() => { /* lighting them is a help, not the point */ });
        }
        this.render();
      });
      if (active) row.appendChild(this.modelDetail(r, d.folder ?? "", span, button, change, say));
      listEl.appendChild(row);
    }
    // the panel is built anew each time: the list stays where it was scrolled to, or goes with a changed part
    const was = this.panelEl.querySelector("[data-testid=mgmt-models-rows]")?.scrollTop ?? 0;
    const open = listEl.querySelector(".bp-mgmt-row.active");
    const follow = this.modelFollow && !!open;
    if (follow) this.modelFollow = false;
    queueMicrotask(() => {
      listEl.scrollTop = was;
      if (follow) open?.scrollIntoView({ block: "nearest" });
    });
    if (d.more) listEl.appendChild(this.makeEmpty(t("gpui.mgmt.models.more", "{n} more kinds of part", { n: d.more })));
    wrap.appendChild(listEl);
    return wrap;
  }

  /** A pressed row: what its parts have now, how the last model fitted, and the ways to a better one. */
  private modelDetail(
    r: ModelRow,
    folder: string,
    span: (cls: string, text: string) => HTMLElement,
    button: (id: string, label: string, press: () => void) => HTMLElement,
    change: (method: Family<"mgmt.models">, params: Record<string, unknown>) => void,
    say: (note: { text: string; tone: string; busy?: boolean } | null) => void,
  ): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-detail bp-dim";
    box.setAttribute("data-testid", "mgmt-models-detail");
    box.appendChild(span("", r.footprint));
    if (r.model) {
      const now = span("", r.faces ? t("gpui.mgmt.models.now", "Now: {file}, {n} faces", { file: modelFile(r.model), n: r.faces }) : t("gpui.mgmt.models.now.file", "Now: {file}", { file: modelFile(r.model) }));
      now.title = r.model;
      box.appendChild(now);
    }
    if (r.offer) {
      box.appendChild(span("bp-models-found", r.offer.from === "library"
        ? t("gpui.mgmt.models.found.library", "KiCad's library has {file}, {n} faces", { file: modelFile(r.offer.path), n: r.offer.faces ?? 0 })
        : t("gpui.mgmt.models.found.project", "In the project's folder: {file}, {n} faces", { file: modelFile(r.offer.path), n: r.offer.faces ?? 0 })));
    }
    if (r.back && r.fit) {
      const [w, l, h] = r.fit.model;
      const sizes = { w, l, h, pw: r.fit.part[0], pl: r.fit.part[1] };
      box.appendChild(r.fit.ok
        ? span("", t("gpui.mgmt.models.fits", "The model is {w} × {l} × {h} mm and fits the footprint ({pw} × {pl} mm). Check that pin 1 is at the right end.", sizes))
        : span("bp-tone-warn", t("gpui.mgmt.models.misfit", "The model is {w} × {l} × {h} mm, the footprint {pw} × {pl} mm: it may be another package.", sizes)));
    }
    const refs = r.refs;
    const acts = document.createElement("div");
    acts.className = "bp-heat-acts bp-models-acts";
    const offer = r.offer;
    if (offer) acts.appendChild(button("mgmt-models-use", offer.from === "library" ? t("gpui.mgmt.models.use.library", "Use KiCad's") : t("gpui.mgmt.models.use.project", "Use this file"), () => change("mgmt.models.set", { refs, path: offer.path })));
    const upload = this.cb.uploadFile;
    if (upload) {
      acts.appendChild(button("mgmt-models-file", t("gpui.mgmt.models.choose", "Choose a file…"), () => {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = ".step,.stp,.wrl";
        input.addEventListener("change", () => {
          const file = input.files?.[0];
          if (!file) return;
          const gen = this.watchGen;
          say({ text: t("gpui.mgmt.models.sending", "Sending {file}…", { file: file.name }), tone: "dim", busy: true });
          void upload(file).then((path) => { if (gen === this.watchGen) change("mgmt.models.set", { refs, path }); })
            .catch((e) => { if (gen === this.watchGen) say({ text: e instanceof Error ? e.message : String(e), tone: "bad" }); });
        });
        input.click();
      }));
    }
    const ask = r.ask;
    if (ask && r.grade !== "own") acts.appendChild(button("mgmt-models-ask", t("gpui.mgmt.models.ask", "Ask the agent for the maker's"), () => this.cb.onSendText(ask)));
    const url = r.grade === "own" ? null : modelSearchUrl(r);
    if (url) acts.appendChild(button("mgmt-models-search", t("gpui.mgmt.models.search", "Search the web"), () => { window.open(url, "_blank", "noopener"); }));
    if (r.back && r.model) acts.appendChild(button("mgmt-models-turn", t("gpui.mgmt.models.turn", "Turn 90°"), () => change("mgmt.models.turn", { refs })));
    if (r.back) acts.appendChild(button("mgmt-models-back", t("gpui.mgmt.models.back", "Put back"), () => change("mgmt.models.back", { refs })));
    box.appendChild(acts);
    if (!r.offer && r.grade !== "own") {
      box.appendChild(span("bp-mgmt-faint", r.mpn ? t("gpui.mgmt.models.how", "A STEP file named with {mpn} in {folder} is offered here by itself.", { mpn: r.mpn, folder })
        : t("gpui.mgmt.models.nompn", "No part number: with one in the BOM the maker's model can be looked for.")));
    }
    return box;
  }

  // ---- Power panel ----
  renderPower(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "bp-mgmt-body";
    const d = this.getPanelData<PowerInfo>("power");
    if (!d) {
      wrap.appendChild(this.makeEmpty(t("gpui.mgmt.power.reading", "Reading the board's copper…")));
      return wrap;
    }
    if (!d.board) {
      wrap.appendChild(this.makeEmpty(t("gpui.mgmt.power.noboard", "This project has no board.")));
      return wrap;
    }
    const span = (cls: string, text: string): HTMLElement => {
      const el = document.createElement("span");
      el.className = cls;
      el.textContent = text;
      return el;
    };
    const send = (method: Family<"mgmt.power">, of: { net: string } | { ref: string } | { case: string } | { rev: string }): void => {
      const gen = this.watchGen;
      this.powerStatus = "";
      void this.cb.hub.rpc<{ probe?: string }>(method, { project: this.project, ...of }).then((r) => {
        if (gen === this.watchGen && r.probe) this.cb.onProbe?.(r.probe);
      }).catch((e) => {
        if (gen !== this.watchGen) return;
        this.powerStatus = e instanceof Error ? e.message : String(e);
        this.render();
      });
    };
    const rows = d.rows ?? [];

    const head = document.createElement("div");
    head.className = "bp-mgmt-head";
    head.appendChild(span("bp-dim bp-mgmt-flex1", t("gpui.mgmt.power.nets", "{n} nets", { n: rows.length + (d.more ?? 0) })));
    const cmp = document.createElement("button");
    cmp.type = "button";
    cmp.className = "bp-mgmt-btn" + (this.powerPick || d.against ? " active" : "");
    cmp.setAttribute("data-testid", "mgmt-power-compare");
    cmp.textContent = t("gpui.mgmt.power.compare", "Compare");
    cmp.title = t("gpui.mgmt.power.compare.tip", "The same loads on an earlier version of the board");
    cmp.addEventListener("click", () => {
      this.powerPick = !this.powerPick;
      // the hub looks for new commits
      if (this.powerPick) void this.cb.hub.rpc("mgmt.watch", { project: this.project }).catch(() => {});
      this.render();
    });
    head.appendChild(cmp);
    const ask = d.ask;
    if (ask) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-mgmt-btn";
      btn.setAttribute("data-testid", "mgmt-power-ask");
      btn.textContent = t("gpui.mgmt.power.ask", "Ask the agent");
      btn.addEventListener("click", () => this.cb.onSendText(ask));
      head.appendChild(btn);
    }
    wrap.appendChild(head);
    if (this.powerStatus) {
      const err = document.createElement("div");
      err.className = "bp-mgmt-note bp-tone-bad";
      err.textContent = this.powerStatus;
      wrap.appendChild(err);
    }

    if (this.powerPick) wrap.appendChild(this.powerVersions(d, span, (rev) => send("mgmt.power.compare", { rev })));
    const against = d.against;
    if (against) {
      const box = document.createElement("div");
      box.className = "bp-mgmt-note bp-power-against bp-dim";
      box.setAttribute("data-testid", "mgmt-power-against");
      box.append(
        span("bp-mgmt-flex1", t("gpui.mgmt.power.compare.with", "Against “{label}” ({day}), with the same loads", { label: against.label, day: formatUtcDay(against.at) })),
        against.error
          ? span("bp-tone-bad", t("gpui.mgmt.power.compare.unread", "The board could not be read in that version."))
          : span("", t("gpui.mgmt.power.compare.tally", "{worse} worse, {better} better", { worse: against.worse ?? 0, better: against.better ?? 0 })),
      );
      wrap.appendChild(box);
    }

    const listEl = document.createElement("div");
    listEl.className = "bp-mgmt-rows";
    listEl.setAttribute("data-testid", "mgmt-power-rows");
    if (rows.length === 0) {
      listEl.appendChild(this.makeEmpty(t("gpui.mgmt.power.none", "No net worked out yet. Ask the agent, or ask it about one net and its currents.")));
    } else {
      const names = document.createElement("div");
      names.className = "bp-mgmt-row-line bp-power-head bp-dim";
      const load = span("bp-power-load", t("gpui.mgmt.power.load", "Load"));
      load.title = t("gpui.mgmt.power.load.tip", "Current in the most loaded track or via, against its limit for a 10 °C rise");
      names.append(
        span("bp-mgmt-flex1", t("gpui.mgmt.power.net", "Net")),
        span("bp-power-num", t("gpui.mgmt.power.drop", "Drop")),
        span("bp-power-num", t("gpui.mgmt.power.loss", "Loss")),
        load,
      );
      listEl.appendChild(names);
    }
    for (const r of rows) {
      const active = this.powerNet === r.net;
      const tone = r.tone ? ` bp-tone-${r.tone}` : "";
      const row = document.createElement("div");
      row.className = "bp-mgmt-row" + (active ? " active" : "");
      row.setAttribute("data-testid", `mgmt-power-row-${r.net}`);
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line";
      line.appendChild(span("bp-mgmt-flex1", r.net));
      const n = powerNumbers(r);
      if (n) line.append(span("bp-power-num", n[0]), span("bp-power-num", n[1]), span(`bp-power-load${tone}`, n[2]));
      else line.appendChild(span(tone.trim(), r.status === "error" ? t("gpui.mgmt.power.failed", "Error") : t("gpui.mgmt.power.notcomputed", "Not worked out")));
      row.appendChild(line);
      if (r.was) {
        const sub = document.createElement("div");
        sub.className = "bp-mgmt-row-sub bp-dim";
        const c = powerChange(r);
        const hue = r.change?.tone ? ` bp-tone-${r.change.tone}` : "";
        sub.appendChild(span("bp-mgmt-flex1", ""));
        if (Array.isArray(c)) sub.append(span(`bp-power-num${hue}`, c[0]), span(`bp-power-num${hue}`, c[1]), span(`bp-power-load${hue}`, c[2]));
        else sub.appendChild(span("bp-mgmt-faint", c ? t("gpui.mgmt.power.compare.same", "No change") : t("gpui.mgmt.power.compare.not", "Not compared")));
        row.appendChild(sub);
      }
      if (active) row.appendChild(this.powerDetail(r, span, () => send("mgmt.power.forget", { net: r.net })));
      const press = r.was ? [line, line.nextElementSibling as HTMLElement] : [line];
      for (const el of press) el.addEventListener("click", () => {
        this.powerNet = active ? "" : r.net;
        this.heatPart = "";
        this.powerCase = "";
        this.setPowerMap(null);
        // the net is selected in KiCad and lit in the viewers
        if (!active) send("mgmt.power.show", { net: r.net });
        this.render();
      });
      listEl.appendChild(row);
    }
    // what a fault does stands over the nets once there is a case; until then it is an offer at the foot
    const cases = d.cases;
    if (cases?.rows?.length) {
      const top = document.createElement("div");
      this.renderCases(top, cases, span, send);
      listEl.prepend(...top.childNodes);
    }
    if (d.thermal) this.renderThermal(listEl, d.thermal, span);
    if (d.heat) this.renderHeat(listEl, d.heat, span, send, d.thermal?.status === "estimated");
    if (cases && !cases.rows?.length) this.renderCases(listEl, cases, span, send);
    if (d.advice) listEl.prepend(this.renderAdvice(d.advice, span, send));
    const starts = shownStarts(d.starts);
    if (starts.length) listEl.prepend(this.renderStarts(d, starts, span, send));
    wrap.appendChild(listEl);
    return wrap;
  }

  /** What to improve, the worst first: what is wrong, what to do, and by which source. A press shows where; the button asks the agent to do it. */
  private renderAdvice(
    a: PowerAdvice,
    span: (cls: string, text: string) => HTMLElement,
    send: (method: Family<"mgmt.power">, of: { net: string } | { ref: string }) => void,
  ): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-starts";
    box.setAttribute("data-testid", "mgmt-power-advice");
    box.appendChild(span("", t("gpui.mgmt.advice.title", "What to improve")));
    if (!a.rows?.length) box.appendChild(span("bp-mgmt-faint", a.working ? t("gpui.mgmt.advice.working", "Looking for what to improve…") : t("gpui.mgmt.advice.none", "Nothing to improve, by what is known of this board")));
    for (const r of a.rows ?? []) {
      const row = document.createElement("div");
      row.className = "bp-power-advice";
      row.setAttribute("data-testid", `mgmt-advice-${r.id}`);
      const place = document.createElement("button");
      place.type = "button";
      place.className = "bp-power-start-words";
      place.append(span(`bp-power-start-under bp-tone-${r.tone}`, trs(r.say)), span("", trs(r.do)), span("bp-power-start-under bp-mgmt-faint", trs(r.source)));
      place.addEventListener("click", () => { if (r.ref) send("mgmt.power.show", { ref: r.ref }); else if (r.net) send("mgmt.power.show", { net: r.net }); });
      const ask = document.createElement("button");
      ask.type = "button";
      ask.className = "bp-mgmt-btn";
      ask.textContent = t("gpui.mgmt.power.ask", "Ask the agent");
      ask.addEventListener("click", () => this.cb.onSendText(r.ask));
      row.append(place, ask);
      box.appendChild(row);
    }
    if (a.more) box.appendChild(span("bp-mgmt-faint", t("gpui.mgmt.advice.more", "and {n} more", { n: a.more })));
    return box;
  }

  /** What there is to see, at the head of the panel: a press shows it, or asks the agent for it. */
  private renderStarts(
    d: PowerInfo,
    starts: PowerStart[],
    span: (cls: string, text: string) => HTMLElement,
    send: (method: Family<"mgmt.power">, of: { net: string } | { case: string }) => void,
  ): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-starts";
    box.setAttribute("data-testid", "mgmt-power-starts");
    box.appendChild(span("", t("gpui.mgmt.start.title", "What do you want to see?")));
    for (const s of starts) {
      const busy = s.state === "working" || (s.id === "film" && this.filmAsked === "");
      const next = this.startNext === s.id;
      const on = next || startOn(s, this.powerMap);
      const [icon, title] = {
        fault: ["circle-alert", t("gpui.mgmt.start.fault", "What happens if something fails")],
        voltage: ["zap", t("gpui.mgmt.start.voltage", "Voltage on the board")],
        current: ["gauge", t("gpui.mgmt.start.current", "Current on the board")],
        heat: ["sun", t("gpui.mgmt.start.heat", "How hot it gets")],
        film: ["play", t("gpui.mgmt.thermal.film", "Watch it warm up")],
      }[s.id];
      const under = busy ? t("gpui.mgmt.thermal.film.working", "Working it out…")
        : s.state !== "ready" ? t("gpui.mgmt.start.ask", "Not simulated yet. Press to ask the agent.")
        : s.past ? `${s.case}: ${t("gpui.mgmt.cases.past", "{n} past their limits", { n: s.past })}`
        : s.kind === "film" ? t("gpui.mgmt.start.film.how", "In 3D, minute by minute")
        : s.kind === "temperature" ? (s.part ? t("gpui.mgmt.thermal.part", "Hottest part: {ref}, ≈ {c} °C", { ref: s.part.ref, c: Math.round(s.part.celsius) }) : `≈ ${Math.round(s.c ?? 0)} °C`)
        : s.case ?? s.net ?? "";
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-power-start" + (on ? " active" : "") + (s.state === "ready" ? "" : " faint");
      btn.setAttribute("data-testid", `mgmt-start-${s.id}`);
      btn.setAttribute("aria-pressed", String(on));
      btn.disabled = busy && s.state !== "working";
      const words = document.createElement("span");
      words.className = "bp-power-start-words";
      words.append(span("", title), span(`bp-power-start-under${s.state === "ready" && s.tone ? ` bp-tone-${s.tone}` : ""}`, under));
      btn.append(makeIcon(icon), words);
      btn.addEventListener("click", () => {
        if (s.state === "ask") { const text = startAsk(d, s); if (text) this.cb.onSendText(text); return; }
        if (s.state === "working") {
          // kept, and shown as soon as it is worked out
          this.powerCase = this.powerNet = this.heatPart = "";
          this.setPowerMap(null);
          this.startNext = next ? "" : s.id;
          this.render();
          return;
        }
        if (!s.kind) return;
        if (s.kind === "film") {
          // it plays on the 3D page, where a flat map would only be a light left on in this list
          this.powerCase = this.powerNet = "";
          this.setPowerMap(null);
          return this.askFilm();
        }
        this.powerCase = on ? "" : s.case ?? "";
        this.powerNet = on ? "" : s.net ?? "";
        this.heatPart = "";
        this.setPowerMap(on ? null : { net: s.net ?? "", ...(s.case ? { case: s.case } : {}), kind: s.kind });
        if (!on) {
          this.cb.onNeedBoard?.(Boolean(s.case));
          if (s.case) send("mgmt.power.show", { case: s.case });
          else if (s.net) send("mgmt.power.show", { net: s.net });
        }
        this.render();
      });
      box.appendChild(btn);
    }
    return box;
  }

  /** The simulated cases: the circuit as it should be, and with each fault. A press paints the case over the board. */
  private renderCases(
    listEl: HTMLElement,
    d: NonNullable<PowerInfo["cases"]>,
    span: (cls: string, text: string) => HTMLElement,
    send: (method: Family<"mgmt.power">, of: { case: string }) => void,
  ): void {
    const head = document.createElement("div");
    head.className = "bp-mgmt-head";
    head.appendChild(span("bp-dim bp-mgmt-flex1", t("gpui.mgmt.cases.title", "Simulated cases")));
    const button = (id: string, label: string, act: () => void, on = false): HTMLElement => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-mgmt-btn" + (on ? " active" : "");
      btn.setAttribute("data-testid", id);
      btn.textContent = label;
      btn.addEventListener("click", act);
      return btn;
    };
    const ask = d.ask;
    if (ask) head.appendChild(button("mgmt-case-ask", t("gpui.mgmt.power.ask", "Ask the agent"), () => this.cb.onSendText(ask)));
    listEl.appendChild(head);
    if (!d.rows?.length) listEl.appendChild(this.makeEmpty(d.working ? t("gpui.mgmt.thermal.film.working", "Working it out…") : t("gpui.mgmt.cases.none", "No case yet: how the circuit works, and what each fault does to it.")));
    for (const r of d.rows ?? []) {
      const active = this.powerCase === r.case;
      const row = document.createElement("div");
      row.className = "bp-mgmt-row" + (active ? " active" : "");
      row.setAttribute("data-testid", `mgmt-case-row-${r.case}`);
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line";
      line.append(span("bp-mgmt-flex1", r.case), span(r.tone ? `bp-tone-${r.tone}` : "bp-dim", r.past ? t("gpui.mgmt.cases.past", "{n} past their limits", { n: r.past }) : r.limits?.length ? t("gpui.mgmt.cases.fine", "Within limits") : ""));
      row.appendChild(line);
      line.addEventListener("click", () => {
        const kind = this.powerMap?.case && this.powerMap.kind === "current" ? "current" : "voltage"; // from case to case the same map stays
        this.powerCase = active ? "" : r.case;
        this.powerNet = this.heatPart = "";
        this.setPowerMap(active ? null : { net: "", case: r.case, kind });
        if (!active) send("mgmt.power.show", { case: r.case });
        this.render();
      });
      if (active) {
        const box = document.createElement("div");
        box.className = "bp-power-detail bp-dim";
        const say = (text: string, cls = ""): void => { const el = document.createElement("div"); el.className = cls; el.textContent = text; box.appendChild(el); };
        const cells = (cls: string, first: string, rest: string[]): void => {
          const el = document.createElement("div");
          el.className = "bp-mgmt-row-line" + cls;
          el.append(span("bp-mgmt-flex1", first), ...rest.map((x) => span("bp-power-num bp-case-num", x)));
          box.appendChild(el);
        };
        if (r.stale) say(t("gpui.mgmt.cases.stale", "The schematic changed after this was simulated. Ask the agent to simulate it again."), "bp-tone-warn");
        const bar = document.createElement("div");
        bar.className = "bp-power-map";
        bar.append(span("", t("gpui.mgmt.power.map", "Map")));
        for (const [kind, label] of [["voltage", t("gpui.mgmt.power.map.voltage", "Voltage")], ["current", t("gpui.mgmt.power.map.current", "Current")]] as const) {
          const on = this.powerMap?.case === r.case && this.powerMap.kind === kind;
          const btn = button(`mgmt-case-map-${kind}`, label, () => { this.setPowerMap(on ? null : { net: "", case: r.case, kind }); this.render(); }, on);
          btn.setAttribute("aria-pressed", String(on));
          bar.append(btn);
        }
        if (r.film) {
          const busy = this.filmAsked === r.case;
          const film = button("mgmt-case-film", busy ? t("gpui.mgmt.thermal.film.working", "Working it out…") : t("gpui.mgmt.thermal.film", "Watch it warm up"), () => { this.setPowerMap(null); this.askFilm(r.case); });
          (film as HTMLButtonElement).disabled = busy;
          bar.append(film);
        }
        box.appendChild(bar);
        for (const l of r.limits ?? []) {
          const end = limitEnd(l), has = { what: l.what, value: inUnit(l.value, l.unit), limit: inUnit(end.limit, l.unit) };
          say(end.least ? t("gpui.mgmt.cases.limit.least", "{what}: {value}, at least {limit}", has) : t("gpui.mgmt.cases.limit.most", "{what}: {value}, at most {limit}", has), l.over ? "bp-tone-bad" : "");
          say(l.source, "bp-mgmt-faint");
        }
        const beside = (r.nets ?? []).some((n) => typeof n.was === "number");
        const both = [t("gpui.mgmt.cases.was", "Without fault"), t("gpui.mgmt.cases.now", "With fault")];
        cells(" bp-power-head", t("gpui.mgmt.cases.volts", "Voltage"), beside ? both : [""]);
        for (const n of r.nets ?? []) cells("", n.net, [...(beside ? [n.was == null ? "" : inUnit(n.was, "V")] : []), inUnit(n.volts, "V")]);
        cells(" bp-power-head", t("gpui.mgmt.cases.amps", "Current"), beside ? both : [""]);
        for (const p of r.parts ?? []) cells("", p.ref, [...(beside ? [p.was_amps == null ? "" : inUnit(p.was_amps, "A")] : []), inUnit(p.amps, "A")]);
        cells(" bp-power-head", t("gpui.mgmt.cases.watts", "Power"), beside ? both : [""]);
        for (const p of (r.parts ?? []).filter((x) => x.watts > 0 || (x.was_watts ?? 0) > 0)) cells("", p.ref, [...(beside ? [p.was_watts == null ? "" : inUnit(p.was_watts, "W")] : []), inUnit(p.watts, "W")]);
        if (r.copper) say(t("gpui.mgmt.power.most", "Most loaded: {what}, {amps} of {limit}", { what: trs(r.copper.what), amps: inUnit(r.copper.amps, "A"), limit: inUnit(r.copper.limit_amps, "A") }));
        if (r.copper_over) say(t("gpui.mgmt.power.over", "{n} over their limit", { n: r.copper_over }), "bp-tone-warn");
        for (const l of r.left_out ?? []) say(t("gpui.mgmt.cases.left", "{net} is not drawn: {why}", { net: l.net, why: trs(l.why) }), "bp-tone-warn");
        if (r.note) say(r.note);
        say(t("gpui.mgmt.cases.assumed", "Simulated, not measured: steady state, with the parts that have a model. A part past its limit is shown as if it still worked."), "bp-mgmt-faint");
        box.appendChild(button("mgmt-case-forget", t("common.remove", "Remove"), () => send("mgmt.power.forget", { case: r.case })));
        row.appendChild(box);
      }
      listEl.appendChild(row);
    }
  }

  /** The whole board's estimated temperature, with its map. */
  private renderThermal(listEl: HTMLElement, b: BoardHeat, span: (cls: string, text: string) => HTMLElement): void {
    const head = document.createElement("div");
    head.className = "bp-mgmt-head";
    head.appendChild(span("bp-dim bp-mgmt-flex1", t("gpui.mgmt.thermal.title", "Board temperature")));
    const box = document.createElement("div");
    box.className = "bp-thermal bp-dim";
    box.setAttribute("data-testid", "mgmt-thermal");
    const say = (text: string, cls = ""): void => { box.appendChild(span(cls, text)); };
    if (b.status === "estimated") {
      const on = this.powerMap?.kind === "temperature";
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-mgmt-btn" + (on ? " active" : "");
      btn.setAttribute("aria-pressed", String(on));
      btn.setAttribute("data-testid", "mgmt-power-map-temperature");
      btn.textContent = t("gpui.mgmt.power.map", "Map");
      btn.addEventListener("click", () => { this.setPowerMap(on ? null : { net: "", kind: "temperature" }); this.render(); });
      const film = document.createElement("button");
      film.type = "button";
      film.className = "bp-mgmt-btn";
      film.setAttribute("data-testid", "mgmt-power-film");
      film.textContent = this.filmAsked === "" ? t("gpui.mgmt.thermal.film.working", "Working it out…") : t("gpui.mgmt.thermal.film", "Watch it warm up");
      film.disabled = this.filmAsked === "";
      film.addEventListener("click", () => this.askFilm());
      head.append(film, btn);
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line bp-thermal-hottest";
      line.append(span("bp-mgmt-flex1", t("gpui.mgmt.thermal.hottest", "Hottest point of the board")), span("bp-power-num", `≈ ${Math.round(b.hottest_c ?? 0)} °C`));
      box.appendChild(line);
      if (b.hottest_part) say(t("gpui.mgmt.thermal.part", "Hottest part: {ref}, ≈ {c} °C", { ref: b.hottest_part.ref, c: Math.round(b.hottest_part.celsius) }));
      for (const r of b.risks ?? []) {
        const of = { ref: r.ref, t: Math.round(r.celsius), c: r.limit_c };
        const over = r.typical ? t("gpui.mgmt.thermal.over.typical", "{ref} ≈ {t} °C: over the {c} °C its kind usually stands.", of) : t("gpui.mgmt.thermal.over", "{ref} ≈ {t} °C: over its limit of {c} °C.", of);
        const check = r.typical ? t("gpui.mgmt.thermal.check", "Check its datasheet.") : "";
        say([over, riskOf(r.of), check].filter(Boolean).join(" "), "bp-tone-warn");
      }
      const [lo, hi] = b.range_c ?? [0, 0];
      say(t("gpui.mgmt.thermal.range", "Between {lo} and {hi} °C, by how well still air cools it", { lo: Math.round(lo), hi: Math.round(hi) }));
      say(t("gpui.mgmt.thermal.air", "Air at {c} °C", { c: threeDigits(b.ambient_c ?? 0) }));
      say(t("gpui.mgmt.thermal.heat", "Heat in: {parts} from parts, {copper} from copper. Out by both faces: {out}", { parts: inUnit(b.parts_w ?? 0, "W"), copper: inUnit(b.copper_w ?? 0, "W"), out: inUnit(b.out_w ?? 0, "W") }));
      const left = [...(b.left_out ?? []), ...(b.left_out_more ? [`+${b.left_out_more}`] : [])];
      if (left.length) say(t("gpui.mgmt.thermal.left", "Not counted, no power known: {what}", { what: left.join(", ") }), "bp-tone-warn");
      if (b.guessed?.length) say(t("gpui.mgmt.thermal.film.nomass", "No 3D model, so their size is a guess: {what}", { what: b.guessed.join(", ") }), "bp-mgmt-faint");
      for (const w of b.warnings ?? []) say(trs(w), "bp-tone-warn");
      say(t("gpui.mgmt.thermal.assumed", "Estimate, not a measurement: still air, and no heatsink, fan or enclosure. Each kind of part has typical materials."), "bp-mgmt-faint");
    } else if (b.status === "error") say(trs(b.reason ?? ""), "bp-tone-bad");
    else { const need = heatNeeds(); say(t("gpui.mgmt.heat.lacks", "Missing: {what}", { what: (b.missing ?? []).map((m) => need[m]).join(", ") }), "bp-mgmt-faint"); }
    listEl.append(head, box);
  }

  /** The parts' estimated temperatures, under the nets. `beside`: the board's own estimate is above them. */
  private renderHeat(
    listEl: HTMLElement,
    heat: NonNullable<PowerInfo["heat"]>,
    span: (cls: string, text: string) => HTMLElement,
    send: (method: Family<"mgmt.power">, of: { ref: string }) => void,
    beside: boolean,
  ): void {
    const rows = heat.rows ?? [];
    const button = (id: string, label: string, press: () => void): HTMLElement => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bp-mgmt-btn";
      btn.setAttribute("data-testid", id);
      btn.textContent = label;
      btn.addEventListener("click", press);
      return btn;
    };
    const head = document.createElement("div");
    head.className = "bp-mgmt-head";
    head.appendChild(span("bp-dim bp-mgmt-flex1", t("gpui.mgmt.heat.parts", "Estimated temperature: {n} parts", { n: rows.length + (heat.more ?? 0) })));
    const ask = heat.ask;
    if (ask) head.appendChild(button("mgmt-heat-ask", t("gpui.mgmt.power.ask", "Ask the agent"), () => this.cb.onSendText(ask)));
    listEl.appendChild(head);
    if (rows.length === 0) {
      listEl.appendChild(this.makeEmpty(t("gpui.mgmt.heat.none", "No part estimated yet. Ask the agent, or ask it about one part.")));
      return;
    }
    const names = document.createElement("div");
    names.className = "bp-mgmt-row-line bp-power-head bp-dim";
    const est = span("bp-power-num", t("gpui.mgmt.heat.junction", "Estimate"));
    est.title = t("gpui.mgmt.heat.junction.tip", "Junction temperature once it has settled: an estimate, not a measurement");
    names.append(span("bp-mgmt-flex1", t("gpui.mgmt.heat.part", "Part")), span("bp-power-num", t("gpui.mgmt.heat.watts", "Power")), est);
    listEl.appendChild(names);
    const need = heatNeeds();
    for (const r of rows) {
      const active = this.heatPart === r.ref;
      const tone = r.tone ? ` bp-tone-${r.tone}` : "";
      const row = document.createElement("div");
      row.className = "bp-mgmt-row" + (active ? " active" : "");
      row.setAttribute("data-testid", `mgmt-heat-row-${r.ref}`);
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line";
      const shown = heatEstimate(r);
      if (shown) line.append(span("bp-mgmt-flex1", r.ref), span("bp-power-num", inUnit(r.watts ?? 0, "W")), span(`bp-power-num${tone}`, shown));
      else {
        const lacks = (r.missing ?? []).map((m) => need[m]).join(", ");
        line.append(span("bp-heat-ref", r.ref), span(`bp-mgmt-flex1 bp-heat-lacks${tone}`, r.status === "error" ? t("gpui.mgmt.power.failed", "Error") : t("gpui.mgmt.heat.lacks", "Missing: {what}", { what: lacks })));
      }
      row.appendChild(line);
      if (active) {
        const box = this.heatDetail(r, need, span);
        const acts = document.createElement("div");
        acts.className = "bp-heat-acts";
        const find = r.ask;
        if (find) acts.appendChild(button("mgmt-heat-find", t("gpui.mgmt.power.ask", "Ask the agent"), () => this.cb.onSendText(find)));
        acts.appendChild(button("mgmt-heat-forget", t("common.remove", "Remove"), () => send("mgmt.power.forget", { ref: r.ref })));
        box.appendChild(acts);
        row.appendChild(box);
      }
      line.addEventListener("click", () => {
        this.heatPart = active ? "" : r.ref;
        this.powerNet = "";
        if (this.powerCase) this.setPowerMap(null);
        this.powerCase = "";
        // the part is selected in KiCad and lit in the viewers
        if (!active) send("mgmt.power.show", { ref: r.ref });
        this.render();
      });
      listEl.appendChild(row);
    }
    // beside the board's own figure, a part's can read cooler than the map
    if (beside && rows.some((r) => r.status === "estimated")) {
      const note = document.createElement("div");
      note.className = "bp-thermal bp-dim";
      note.setAttribute("data-testid", "mgmt-heat-alone");
      note.appendChild(span("bp-mgmt-faint", t("gpui.mgmt.heat.alone", "Each part as if it were alone on the board: heat from the parts nearby and from the copper is not counted. Where the map shows more, go by the map.")));
      listEl.appendChild(note);
    }
  }

  /** A pressed part's three numbers with their sources (or that one is missing), its range, its limit, and what the estimate leaves out. */
  private heatDetail(r: HeatRow, need: Record<HeatNeed, string>, span: (cls: string, text: string) => HTMLElement): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-detail bp-dim";
    const say = (text: string, cls = ""): void => { box.appendChild(span(cls, text)); };
    if (r.reason) { say(trs(r.reason), "bp-tone-bad"); return box; }
    const given: Array<[HeatNeed, string | null, string | null]> = [
      ["ambient", r.ambient_c == null ? null : `${threeDigits(r.ambient_c)} °C`, null],
      ["power", r.watts == null ? null : inUnit(r.watts, "W"), r.watts_from ?? ""],
      ["resistance", r.rth_k_w == null ? null : `${threeDigits(r.rth_k_w)} K/W`, r.rth_from ?? ""],
    ];
    for (const [id, value, from] of given) {
      const el = document.createElement("div");
      el.className = "bp-mgmt-row-line";
      el.append(span("bp-mgmt-flex1", need[id]), value ? span("", value) : span("bp-tone-warn", t("gpui.mgmt.heat.gap", "missing")));
      box.appendChild(el);
      if (value && from !== null) say(from || t("gpui.mgmt.heat.nofrom", "source not given"), "bp-mgmt-faint");
    }
    if (r.status !== "estimated") return box;
    const [span2, rth] = [r.junction_range_c, r.rth_range];
    if (span2 && rth) say(t("gpui.mgmt.heat.range", "Between {lo} and {hi} °C, for {rlo} to {rhi} K/W", { lo: Math.round(span2[0]), hi: Math.round(span2[1]), rlo: threeDigits(rth[0]), rhi: threeDigits(rth[1]) }));
    const alone = r.no_range;
    if (alone) say(t("gpui.mgmt.heat.norange", "No range given: with {rth} K/W, 50 % more, it would be {c} °C", { rth: threeDigits(alone.rth_k_w), c: Math.round(alone.junction_c) }), alone.over_limit ? "bp-tone-warn" : "");
    const limit = threeDigits(r.limit_c ?? 0);
    if (r.over_limit === "yes") say(t("gpui.mgmt.heat.limit.yes", "Over its limit of {limit} °C", { limit }), "bp-tone-warn");
    else if (r.over_limit === "maybe") say(t("gpui.mgmt.heat.limit.maybe", "Over its limit of {limit} °C at the hot end of the range", { limit }), "bp-tone-warn");
    else if (r.over_limit === "no") say(t("gpui.mgmt.heat.limit.no", "{margin} °C under its limit of {limit} °C", { margin: threeDigits((r.limit_c ?? 0) - (r.junction_c ?? 0)), limit }));
    else say(t("gpui.mgmt.heat.limit.unknown", "No limit given, so it is not judged"));
    say(t("gpui.mgmt.heat.assumed", "Estimate, not a measurement: the inside of the part once its temperature has settled. Heat from the parts nearby is not counted."), "bp-mgmt-faint");
    return box;
  }

  /** Asks the hub for a net's map and hands it to the board views, or takes it away. */
  setPowerMap(want: { net: string; case?: string; kind: NetMap["kind"] } | null): void {
    this.startNext = "";
    if (!want) {
      if (this.powerMap) this.cb.onNetMap?.(null);
      this.powerMap = null;
      return;
    }
    const asked = { ...want, of: this.getPanelData<PowerInfo>("power") };
    this.powerMap = asked;
    this.powerStatus = "";
    void this.cb.hub.rpc<NetMap>("mgmt.power.map", { project: this.project, ...want }).then(readPictures).then((map) => {
      if (this.powerMap === asked) this.cb.onNetMap?.(map);
    }).catch((e) => {
      if (this.powerMap !== asked) return;
      this.setPowerMap(null);
      this.powerStatus = e instanceof Error ? e.message : String(e);
      this.render();
    });
  }

  /** The film of how the board warms: worked out by the hub when it is asked for, and played on the 3D board. `filmAsked`: the simulated case it is
   *  asked of, "" for the board as it was asked about. */
  private filmAsked: string | null = null;
  private filmOf: string[] = [];
  /** The temperature a film is of, by what it says: the panel's data comes again for other reasons, too. */
  private warmth(): string { const v = this.getPanelData<PowerInfo>("power")?.thermal; return v?.id ?? JSON.stringify(v ?? null); }
  private askFilm(named = ""): void {
    this.startNext = "";
    this.filmAsked = named;
    this.powerStatus = "";
    this.render();
    const of = this.warmth();
    void this.cb.hub.rpc<HeatFilm>("mgmt.power.film", { project: this.project, case: named }, 300_000).then((film) => {
      if (this.filmAsked !== named) return; // another was asked for since
      // asking can work the temperature out anew, and the film may come before that does
      const fits = [of, film.of ?? of];
      if (fits.includes(this.warmth())) { this.filmOf = fits; this.cb.onHeatFilm?.(film); }
    }).catch((e) => { this.powerStatus = e instanceof Error ? e.message : String(e); }).finally(() => { if (this.filmAsked === named) this.filmAsked = null; this.render(); });
  }

  /** The entry pressed while the hub was still working it out; anything else looked at first lets it go (`setPowerMap`). */
  private startNext = "";
  private showNextStart(): void {
    if (!this.startNext) return;
    const now = this.getPanelData<PowerInfo>("power")?.starts?.find((s) => s.id === this.startNext);
    if (!now || now.state === "working") return;
    this.startNext = "";
    this.render(); // (its light goes out first: a press on a lit one takes the map off)
    if (now.state === "ready") this.panelEl.querySelector<HTMLElement>(`[data-testid="mgmt-start-${now.id}"]`)?.click();
  }

  /** The map follows the panel: gone with it, and asked for again when the hub worked the nets out anew. */
  private keepPowerMap(): void {
    // a film of what the board no longer is goes
    if (this.filmOf.length && !this.filmOf.includes(this.warmth())) { this.filmOf = []; this.cb.onHeatFilm?.(null); }
    const on = this.powerMap;
    if (!on) return;
    const d = this.getPanelData<PowerInfo>("power");
    const has = on.case ? d?.cases?.rows?.some((r) => r.case === on.case) : on.kind === "temperature" ? d?.thermal?.status === "estimated" : d?.rows?.find((r) => r.net === on.net)?.status === "computed";
    if (!has) this.setPowerMap(null);
    else if (d !== on.of) this.setPowerMap({ net: on.net, case: on.case, kind: on.kind });
    else return;
    this.render();
  }

  /** The board's versions to compare with, newest first; the one in use, pressed again, stops the comparison. */
  private powerVersions(d: PowerInfo, span: (cls: string, text: string) => HTMLElement, pick: (rev: string) => void): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-versions";
    box.setAttribute("data-testid", "mgmt-power-versions");
    const item = (rev: string, active: boolean, ...parts: HTMLElement[]): void => {
      const el = document.createElement("div");
      el.className = "bp-mgmt-row" + (active ? " active" : "");
      const line = document.createElement("div");
      line.className = "bp-mgmt-row-line";
      line.append(...parts);
      el.appendChild(line);
      el.addEventListener("click", () => {
        this.powerPick = false;
        pick(rev);
        this.render();
      });
      box.appendChild(el);
    };
    if (d.against) item("", false, span("bp-mgmt-flex1", t("gpui.mgmt.power.compare.stop", "Stop comparing")));
    for (const v of d.versions ?? []) {
      const active = v.rev === d.against?.rev;
      item(active ? "" : v.rev, active, span("bp-mgmt-flex1", v.label), span("bp-dim", formatUtcDay(v.at)));
    }
    if (!d.versions?.length) box.appendChild(this.makeEmpty(t("gpui.mgmt.power.compare.none", "git has no earlier version of this board.")));
    return box;
  }

  /** A pressed net's loads, its most loaded piece, why it has no number, and what was assumed. */
  private powerDetail(r: PowerRow, span: (cls: string, text: string) => HTMLElement, forget: () => void): HTMLElement {
    const box = document.createElement("div");
    box.className = "bp-power-detail bp-dim";
    const say = (text: string, cls = ""): void => {
      const el = document.createElement("div");
      el.className = cls;
      el.textContent = text;
      box.appendChild(el);
    };
    say(t("gpui.mgmt.power.from", "From {source}, {amps} in all", { source: r.source ?? "", amps: inUnit(r.amps ?? 0, "A") }));
    if (r.status === "computed") {
      const bar = document.createElement("div");
      bar.className = "bp-power-map";
      bar.append(span("", t("gpui.mgmt.power.map", "Map")));
      for (const [kind, label] of [["voltage", t("gpui.mgmt.power.map.voltage", "Voltage")], ["current", t("gpui.mgmt.power.map.current", "Current")]] as const) {
        const on = this.powerMap?.net === r.net && this.powerMap.kind === kind;
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "bp-mgmt-btn" + (on ? " active" : "");
        btn.setAttribute("aria-pressed", String(on));
        btn.setAttribute("data-testid", `mgmt-power-map-${kind}`);
        btn.textContent = label;
        btn.addEventListener("click", () => { this.setPowerMap(on ? null : { net: r.net, kind }); this.render(); });
        bar.append(btn);
      }
      box.appendChild(bar);
    }
    if (r.reason) say(trs(r.reason), r.status === "error" ? "bp-tone-bad" : "");
    for (const l of r.loads ?? []) {
      const el = document.createElement("div");
      el.className = "bp-mgmt-row-line";
      el.append(span("bp-mgmt-flex1", l.pad), span("", inUnit(l.amps, "A")), span("bp-power-num bp-power-was", typeof l.was_mv === "number" ? `${inUnit(l.was_mv / 1000, "V")} →` : ""), span("bp-power-num", inUnit(l.drop_mv / 1000, "V")));
      box.appendChild(el);
    }
    if (r.hot) say(t("gpui.mgmt.power.hot", "With the copper at {c} °C: {drop}, {loss}", { c: threeDigits(r.hot.copper_c), drop: inUnit(r.hot.drop_mv / 1000, "V"), loss: inUnit(r.hot.loss_w, "W") }));
    if (r.more_loads) say(t("gpui.mgmt.power.moreloads", "{n} more loads", { n: r.more_loads }));
    const m = r.most_loaded;
    if (m) say(t("gpui.mgmt.power.most", "Most loaded: {what}, {amps} of {limit}", { what: trs(m.what), amps: inUnit(m.amps, "A"), limit: inUnit(m.limit_amps, "A") }));
    const then = r.was ? powerNumbers(r.was) : null;
    if (then) say(t("gpui.mgmt.power.compare.before", "Before: {drop}, {loss}, load {load}", { drop: then[0], loss: then[1], load: then[2] }));
    else if (r.was?.reason) say(t("gpui.mgmt.power.compare.reason", "In that version: {reason}", { reason: trs(r.was.reason) }));
    if (r.over) say(t("gpui.mgmt.power.over", "{n} over their limit", { n: r.over }), "bp-tone-warn");
    for (const w of r.warnings ?? []) say(trs(w), "bp-tone-warn");
    say(t("gpui.mgmt.power.assumed", "Assumes copper at {c} °C and {um} µm on via walls.", { c: threeDigits(r.copper_c ?? 20), um: threeDigits(r.plating_um ?? 20) }), "bp-mgmt-faint");
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "bp-mgmt-btn";
    btn.setAttribute("data-testid", "mgmt-power-forget");
    btn.textContent = t("common.remove", "Remove");
    btn.addEventListener("click", forget);
    box.appendChild(btn);
    return box;
  }
}
