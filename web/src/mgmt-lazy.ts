// The management strip and its panels (mgmt.ts, the plan's canvas and what they draw) are a chunk of their own, /assets/mgmt.js, fetched
// when a thread's project is first watched: a page without a project beside it never downloads them. A failed fetch is tried again with the next
// thread, and with the connection's return.
import { t } from "./i18n";
import type { MgmtCallbacks, MgmtStrip as Strip } from "./mgmt";

type Make = (panelSlot: HTMLElement, stripSlot: HTMLElement, cb: MgmtCallbacks) => Strip;
type Load = (attempt: number) => Promise<{ makeStrip: Make }>;

let attempts = 0;
let loaded: Promise<Make> | null = null;
/** Each try has a name of its own (viewers/viewer-lazy.ts). */
const fetchChunk: Load = (attempt) => import(/* @vite-ignore */ ["", "assets", "mgmt.js"].join("/") + (attempt ? `#${attempt}` : ""));

export class MgmtStrip {
  private strip: Strip | null = null;
  /** What the strip is to watch once it is here. */
  private want = "";
  /** The panel asked for before the strip was here. */
  private opening = "";
  private places: [Comment, Comment];

  constructor(private panelSlot: HTMLElement, private stripSlot: HTMLElement, private cb: MgmtCallbacks, private load: Load = fetchChunk) {
    this.places = [document.createComment("mgmt panel"), document.createComment("mgmt strip")];
    panelSlot.append(this.places[0]);
    stripSlot.append(this.places[1]);
    cb.hub.onState((s) => { if (s === "connected" && this.want && !this.strip) void this.watchProject(this.want); });
  }

  async watchProject(path: string): Promise<void> {
    if (this.strip) return this.strip.watchProject(path);
    this.want = path;
    if (!loaded) {
      const p = this.load(attempts++).then((m) => m.makeStrip);
      loaded = p;
      p.catch(() => { if (loaded === p) loaded = null; });
    }
    let make: Make;
    try { make = await loaded; } catch (e) { console.warn(t("viewer.reload.page", "This part of the page did not load. Reload the page to use it."), e); return; }
    if (!this.strip) {
      this.strip = make(this.panelSlot, this.stripSlot, this.cb);
      // each at the place it was given when the page was laid out
      for (const [i, slot] of [this.panelSlot, this.stripSlot].entries()) if (slot.lastElementChild) this.places[i].replaceWith(slot.lastElementChild);
    }
    if (this.opening) { this.strip.showPanel(this.opening); this.opening = ""; }
    // (another thread was picked meanwhile, or none)
    if (this.want === path) await this.strip.watchProject(path);
  }
  clear(): void { this.want = ""; this.opening = ""; this.strip?.clear(); }
  handleInfo(info: Record<string, unknown>): void { this.strip?.handleInfo(info); }
  openTab(id: string): void { this.strip?.openTab(id); }
  /** Opens a panel now, or as soon as it is here. */
  showPanel(id: string): void { if (this.strip) this.strip.showPanel(id); else this.opening = id; }
  openId(): string { return this.strip?.openId() ?? ""; }
  getTabs(): Array<{ id: string; label: string }> { return this.strip?.getTabs() ?? []; }
  isOpen(): boolean { return this.strip?.isOpen() ?? false; }
  closePanel(): void { this.strip?.closePanel(); }
}
