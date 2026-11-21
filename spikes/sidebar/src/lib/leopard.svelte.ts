// Spike B: LeopardWM workspace model fed by `lwm query workspaces` + `lwm subscribe`.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Win = { hwnd: number; title: string; exe: string; floating: boolean };
export type Workspace = { index: number; name: string | null; windows: number[] };

type Info = { hwnd: number; title: string; exe: string; alive: boolean };

class LeopardState {
  monitorId = $state<number | null>(null);
  monitorName = $state("");
  active = $state(0);
  focused = $state<number | null>(null);
  workspaces = $state<Workspace[]>([]);
  windows = $state<Record<number, Win>>({});
  floating = new Set<number>();
  log = $state<string[]>([]);
  status = $state("starting");

  private note(line: string) {
    this.log = [line, ...this.log].slice(0, 12);
  }

  async snapshot() {
    const records = await invoke<any[]>("lwm_snapshot");
    const begin = records.find((r) => r.type === "workspace_snapshot_begin");
    const recs = records.flatMap((r) => (r.type === "workspace_snapshot_chunk" ? r.records : []));
    const monitorName = begin?.focused_monitor_device_name ?? recs.find((r) => r.kind === "monitor")?.monitor_device_name;
    const monitor = recs.find((r) => r.kind === "monitor" && r.monitor_device_name === monitorName);
    this.monitorName = monitorName ?? "";
    this.monitorId = monitor?.monitor_id ?? null;
    this.active = monitor?.active_workspace_index ?? 0;
    const ws: Workspace[] = recs
      .filter((r) => r.kind === "workspace" && r.monitor_device_name === monitorName)
      .map((r) => ({ index: r.workspace_index, name: r.name, windows: [] }));
    this.floating.clear();
    for (const r of recs) {
      if (r.kind !== "window" || r.monitor_device_name !== monitorName) continue;
      ws.find((w) => w.index === r.workspace_index)?.windows.push(r.hwnd);
      if (r.is_floating) this.floating.add(r.hwnd);
    }
    this.workspaces = ws;
    await this.resolve(ws.flatMap((w) => w.windows));
    this.status = `snapshot ok (${recs.length} records)`;
  }

  private async resolve(hwnds: number[]) {
    const missing = hwnds.filter((h) => !this.windows[h]);
    if (!missing.length) return;
    const infos = await invoke<Info[]>("window_infos", { hwnds: missing });
    const next = { ...this.windows };
    for (const i of infos)
      next[i.hwnd] = { hwnd: i.hwnd, title: i.title, exe: i.exe.split("\\").pop() ?? "", floating: this.floating.has(i.hwnd) };
    this.windows = next;
  }

  private resnapTimer: number | undefined;
  private resnap() {
    clearTimeout(this.resnapTimer);
    this.resnapTimer = setTimeout(() => this.snapshot().catch((e) => (this.status = String(e))), 150);
  }

  handle(e: any) {
    this.note(`${e.type}${e.workspace_index !== undefined ? " ws" + e.workspace_index : ""}${e.new_index !== undefined ? " →" + e.new_index : ""}`);
    if (e.monitor !== undefined && this.monitorId !== null && e.monitor !== this.monitorId) return;
    switch (e.type) {
      case "workspace_changed":
        this.active = e.new_index;
        break;
      case "focused_window_changed":
        this.focused = e.hwnd ?? null;
        if (e.hwnd && !this.windows[e.hwnd])
          this.windows = { ...this.windows, [e.hwnd]: { hwnd: e.hwnd, title: e.title, exe: e.executable, floating: false } };
        break;
      case "layout_changed": {
        const tiled: number[] = e.columns.flatMap((c: any) => c.window_ids);
        const ws = this.workspaces.map((w) => {
          if (w.index === e.workspace_index)
            return { ...w, windows: [...tiled, ...w.windows.filter((h) => this.floating.has(h) && !tiled.includes(h))] };
          // A window that showed up here was moved away from wherever it was.
          return { ...w, windows: w.windows.filter((h) => !tiled.includes(h)) };
        });
        this.workspaces = ws;
        this.resolve(tiled);
        break;
      }
      default:
        // workspace_state and anything unknown: just take a fresh snapshot.
        this.resnap();
    }
  }

  async start() {
    await listen("lwm-event", (ev) => this.handle(ev.payload));
    await listen<string>("lwm-status", (ev) => (this.status = ev.payload));
    await this.snapshot();
  }

  focusWorkspace(index: number) {
    return invoke("lwm_workspace", { index });
  }

  async focusWindow(hwnd: number, workspace: number) {
    const ok = await invoke<boolean>("focus_window", { hwnd, workspace: workspace === this.active ? null : workspace });
    this.note(`focus ${hwnd}: ${ok ? "foreground ok" : "SetForegroundWindow refused"}`);
  }
}

export const leopard = new LeopardState();
