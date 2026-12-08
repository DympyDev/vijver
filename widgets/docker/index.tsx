// Docker: live container stats (running count, CPU, RAM and network) on the sidebar card.
// Click the card to open the Containers panel beside the sidebar (grouped by Compose
// project, with Start/Stop/Restart actions and clickable exposed ports). When the engine
// isn't running, a click starts Docker Desktop. `docker ps` runs every `interval` seconds
// (it keeps the collapsed card's badge right); `docker stats` only while the card shows
// or its panel is open, and a container runs. CPU is a share of the whole machine.
//
// It runs `docker` (permissions.exec), so Vijver asks you first.

import { effect, host, signal, Text, token, View } from "nsh";
import { Label, Meter } from "vijver/ui";

type Settings = { all?: boolean; network?: boolean; interval?: number };
type Port = { host: string; target: string; proto: string; label: string };
type Container = {
  id: string;
  name: string;
  service: string;
  image: string;
  state: string;
  status: string;
  project: string;
  ports: Port[];
};
type ContainerStat = { cpu: number; memBytes: number; memLimit: number; rxBytes: number; txBytes: number };
type Totals = {
  cpuPct: number;
  memBytes: number;
  memLimit: number;
  rxBytes: number;
  txBytes: number;
  rxRate: number;
  txRate: number;
  hasStats: boolean;
};
type Snapshot = {
  /** When the card's `docker ps` for it ran. */
  at: number;
  status: Status;
  containers: Container[];
  stats: Record<string, ContainerStat>;
  totals: Totals;
};
type Status = "checking" | "ok" | "stopped" | "missing" | "permission";
type Exec = { code: number; stdout: string; stderr: string; timedOut: boolean };

const PAD = 10;
const HEADER = 16;
const STAT_ROW = 26;
const NET_ROW = 16;

const EMPTY_TOTALS: Totals = {
  cpuPct: 0,
  memBytes: 0,
  memLimit: 0,
  rxBytes: 0,
  txBytes: 0,
  rxRate: 0,
  txRate: 0,
  hasStats: false,
};

const docker = (...args: string[]) => host.call("exec", { program: "docker", args }) as Promise<Exec>;

function parseLabel(labels: string, key: string): string {
  for (const part of labels.split(",")) {
    const eq = part.indexOf("=");
    if (eq > 0 && part.slice(0, eq) === key) return part.slice(eq + 1);
  }
  return "";
}

/** Extract unique published host ports from Docker's `Ports` string. */
function parsePorts(raw: string): Port[] {
  if (!raw.trim()) return [];
  const seen = new Set<string>();
  const out: Port[] = [];
  for (const seg of raw.split(",")) {
    const s = seg.trim();
    const m = s.match(/(?:^|[\s:])(\d+(?:-\d+)?)->(\d+(?:-\d+)?)(?:\/(\w+))?$/);
    if (!m) continue;
    const [, hostPort, targetPort, proto = "tcp"] = m;
    const key = `${hostPort}->${targetPort}/${proto}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const suffix = proto !== "tcp" ? `/${proto}` : "";
    const label = hostPort === targetPort ? `:${hostPort}${suffix}` : `${hostPort}→${targetPort}${suffix}`;
    out.push({ host: hostPort, target: targetPort, proto, label });
  }
  return out.sort((a, b) => Number(a.host.split("-")[0]) - Number(b.host.split("-")[0]));
}

function parseContainers(stdout: string): Container[] {
  const out: Container[] = [];
  for (const line of stdout.split("\n")) {
    if (!line.trim()) continue;
    try {
      const j = JSON.parse(line);
      const labels = String(j.Labels ?? "");
      out.push({
        id: String(j.ID ?? "").slice(0, 12),
        name: String(j.Names ?? ""),
        service: parseLabel(labels, "com.docker.compose.service"),
        image: String(j.Image ?? ""),
        state: String(j.State ?? ""),
        status: String(j.Status ?? ""),
        project: parseLabel(labels, "com.docker.compose.project"),
        ports: parsePorts(String(j.Ports ?? "")),
      });
    } catch {
      // Not a container line.
    }
  }
  return out.sort((a, b) => Number(a.state !== "running") - Number(b.state !== "running") || a.name.localeCompare(b.name));
}

function parseBytes(raw: string): number {
  const m = raw.trim().match(/^([\d.]+)\s*([A-Za-z]+)$/);
  if (!m) return 0;
  const n = Number(m[1]);
  if (!Number.isFinite(n)) return 0;
  const u = m[2].toLowerCase();
  const mult: Record<string, number> = {
    b: 1,
    kb: 1e3,
    kib: 1024,
    mb: 1e6,
    mib: 1024 ** 2,
    gb: 1e9,
    gib: 1024 ** 3,
    tb: 1e12,
    tib: 1024 ** 4,
  };
  return n * (mult[u] ?? 1);
}

function parseStats(stdout: string): Record<string, ContainerStat> {
  const out: Record<string, ContainerStat> = {};
  for (const line of stdout.split("\n")) {
    if (!line.trim()) continue;
    try {
      const j = JSON.parse(line);
      const id = String(j.ID ?? "").slice(0, 12);
      if (!id) continue;
      const cpu = parseFloat(String(j.CPUPerc ?? "0").replace("%", "")) || 0;
      const [memUsed = "", memLim = ""] = String(j.MemUsage ?? "").split("/");
      const [netRx = "", netTx = ""] = String(j.NetIO ?? "").split("/");
      out[id] = {
        cpu,
        memBytes: parseBytes(memUsed),
        memLimit: parseBytes(memLim),
        rxBytes: parseBytes(netRx),
        txBytes: parseBytes(netTx),
      };
    } catch {
      // Ignore malformed line.
    }
  }
  return out;
}

function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return v >= 100 || i === 0 ? `${Math.round(v)} ${units[i]}` : `${v.toFixed(1)} ${units[i]}`;
}

function formatRate(bytesPerSec: number): string {
  if (bytesPerSec < 1024) return `${Math.round(bytesPerSec)} B/s`;
  if (bytesPerSec < 1024 ** 2) return `${Math.round(bytesPerSec / 1024)} KB/s`;
  return `${(bytesPerSec / 1024 ** 2).toFixed(1)} MB/s`;
}

function formatCpu(pct: number): string {
  if (pct < 0.05) return "0%";
  if (pct < 10) return `${pct.toFixed(1)}%`;
  return `${Math.round(pct)}%`;
}

function loadStatus(ratio: number): string {
  if (ratio >= 0.85) return "danger";
  if (ratio >= 0.65) return "warning";
  return "";
}

export default function Docker() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const status = signal<Status>("checking");
  const containers = signal<Container[]>([]);
  const stats = signal<Record<string, ContainerStat>>({});
  const totals = signal<Totals>(EMPTY_TOTALS);
  const error = signal("");
  const starting = signal(false);
  const hovered = signal(false);

  const running = () => containers().filter((c) => c.state === "running").length;
  const totalCount = () => containers().length;
  const showNet = () => settings().network !== false;

  // When this check's `docker ps` ran: the panel ignores a snapshot older than its own.
  let checkedAt = 0;
  const snapshot = (): Snapshot => ({
    at: checkedAt,
    status: status(),
    containers: containers(),
    stats: stats(),
    totals: totals(),
  });

  // Panels and sync are Vijver 0.11's: an older one refuses them, and that mustn't
  // break the checks.
  const post = (name: string, data?: unknown) => {
    try {
      host.post(name, data);
    } catch {
      // Not in this Vijver.
    }
  };

  // Stats cost a `docker stats` run (a second or two of CPU): only while someone sees
  // them, on the card (not with the sidebar collapsed) or in the panel (which says it's
  // open every few seconds).
  let visible = host.params.visible !== false;
  let panelUntil = 0;
  host.on("visible", (v) => {
    visible = v === true;
    if (visible) check();
  });
  const wantStats = () => visible || Date.now() < panelUntil;

  // The machine's CPU count, once: `docker stats` gives each container's CPU per core.
  let cpus = 0;

  // Previous network sample for rate computation.
  let prevNet: { at: number; rx: number; tx: number; key: string } | null = null;
  let timer = 0;
  let checking = false;
  // A refresh asked for during a check (the panel's action): run again after it.
  let again = false;

  const check = async () => {
    if (checking) {
      again = true;
      return;
    }
    checking = true;
    again = false;
    clearTimeout(timer);
    try {
      checkedAt = Date.now();
      const r = await docker("ps", "-a", "--no-trunc", "--format", "{{json .}}");
      if (r.code === 0) {
        const list = parseContainers(r.stdout);
        containers.set(list);
        status.set("ok");
        starting.set(false);
        const runningIds = list.filter((c) => c.state === "running").map((c) => c.id);
        if (runningIds.length > 0 && !wantStats()) {
          // Out of sight: the last stats stay, and the network rate starts over.
          prevNet = null;
        } else if (runningIds.length > 0) {
          if (!cpus) {
            const info = await docker("info", "--format", "{{.NCPU}}");
            cpus = Math.max(1, Number(info.stdout.trim()) || 1);
          }
          const sr = await docker("stats", "--no-stream", "--format", "{{json .}}");
          if (sr.code === 0) {
            const byId = parseStats(sr.stdout);
            stats.set(byId);
            let cpuPct = 0;
            let memBytes = 0;
            let memLimit = 0;
            let rxBytes = 0;
            let txBytes = 0;
            for (const s of Object.values(byId)) {
              cpuPct += s.cpu;
              memBytes += s.memBytes;
              if (s.memLimit > memLimit) memLimit = s.memLimit;
              rxBytes += s.rxBytes;
              txBytes += s.txBytes;
            }
            const now = Date.now();
            const key = runningIds.join(",");
            let rxRate = 0;
            let txRate = 0;
            if (prevNet && prevNet.key === key && now > prevNet.at) {
              const dt = (now - prevNet.at) / 1000;
              rxRate = Math.max(0, rxBytes - prevNet.rx) / dt;
              txRate = Math.max(0, txBytes - prevNet.tx) / dt;
            }
            prevNet = { at: now, rx: rxBytes, tx: txBytes, key };
            totals.set({ cpuPct: cpuPct / cpus, memBytes, memLimit, rxBytes, txBytes, rxRate, txRate, hasStats: true });
          }
        } else {
          prevNet = null;
          stats.set({});
          totals.set(EMPTY_TOTALS);
        }
        post("sync", snapshot());
      } else {
        prevNet = null;
        status.set("stopped");
        post("sync", snapshot());
      }
    } catch (e) {
      const why = String(e);
      status.set(/not found on PATH|isn't installed/.test(why) ? "missing" : /allow|consent|permission/i.test(why) ? "permission" : "stopped");
    } finally {
      checking = false;
      const every = Math.min(60, Math.max(2, Number(settings().interval ?? 5) || 5));
      timer = setTimeout(check, again ? 0 : (status() === "ok" ? every : Math.max(every, 5)) * 1000);
    }
  };
  check();

  // Refresh promptly when the flyout panel performs an action or asks for a refresh.
  host.on("sync", (data) => {
    const msg = data as { refresh?: boolean; open?: boolean } | null;
    if (msg?.open) {
      // The panel is open: stats keep coming while it says so.
      const fresh = Date.now() >= panelUntil;
      panelUntil = Date.now() + 15_000;
      if (fresh) check();
    }
    if (msg?.refresh) check();
  });

  const flash = (message: string) => {
    error.set(message);
    setTimeout(() => error() === message && error.set(""), 4000);
  };

  const startDocker = async () => {
    if (status() !== "stopped" || starting()) return;
    starting.set(true);
    try {
      const r = await docker("desktop", "start", "--detach");
      if (r.code !== 0) throw new Error(r.stderr.trim().split("\n")[0] || "docker desktop start failed");
    } catch (e) {
      starting.set(false);
      flash(`Start Docker Desktop yourself: ${String(e).replace(/^Error: /, "")}`);
    }
    setTimeout(check, 2000);
  };

  const openPanel = () => {
    if (status() === "ok") {
      post("panel", { action: "toggle", state: snapshot() });
    } else if (status() === "stopped") {
      startDocker();
    }
  };

  // ---------- size and badge ----------

  effect(() => {
    host.post("badge", status() === "ok" && running() ? String(running()) : null);
    const err = error() ? 18 : 0;
    if (status() !== "ok") {
      host.post("height", 48 + err);
    } else if (running() === 0) {
      // 2 border + 10 pad + 16 header + 6 gap + 20 body + 10 pad = 64
      host.post("height", 64 + err);
    } else {
      const net = showNet() ? 6 + NET_ROW : 0;
      // 2 border + 10 pad + 16 header + 8 gap + 26 cpu + 6 gap + 26 ram + net + 10 pad
      host.post("height", 2 + PAD + HEADER + 8 + STAT_ROW + 6 + STAT_ROW + net + PAD + err);
    }
  });

  // ---------- drawing ----------

  const message = () =>
    starting()
      ? "Starting Docker…"
      : ({ stopped: "Start Docker", missing: "No Docker found", permission: "Waiting for your OK", checking: "Checking Docker…", ok: "" } as const)[status()];

  const cpuRatio = () => Math.min(1, Math.max(0, totals().cpuPct / 100));
  const memRatio = () => (totals().memLimit > 0 ? Math.min(1, Math.max(0, totals().memBytes / totals().memLimit)) : 0);

  const netText = () => {
    const t = totals();
    if (!t.hasStats) return "—";
    if (t.rxRate + t.txRate >= 100) return `↓${formatRate(t.rxRate)} ↑${formatRate(t.txRate)}`;
    return `${formatBytes(t.rxBytes + t.txBytes)} I/O`;
  };

  const countLabel = () => {
    const r = running();
    const all = totalCount();
    return all > r ? `${r} / ${all} ›` : `${r} running ›`;
  };

  return (
    <View
      onPress={openPanel}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        flex: 1,
        padding: PAD,
        gap: 6,
        backgroundColor: hovered() && (status() === "ok" || status() === "stopped") ? token("card-control") : token("card-fill"),
      }}
    >
      <If
        when={status() === "ok"}
        else={
          <View style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 8 }}>
            <View
              style={{
                width: 8,
                height: 8,
                borderRadius: 4,
                backgroundColor: status() === "stopped" ? token("status-warning") : token("card-control-hover"),
              }}
            />
            <Label text={message()} variant="title" />
          </View>
        }
      >
        <View style={{ height: HEADER, flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
            <View
              style={{
                width: 6,
                height: 6,
                borderRadius: 3,
                backgroundColor: running() > 0 ? token("status-good") : token("card-control-hover"),
              }}
            />
            <Label text="Docker" variant="caption" />
          </View>
          <Text style={{ fontSize: 11, fontFamily: token("font"), color: token("card-text"), opacity: 0.7 }}>{countLabel()}</Text>
        </View>

        <If
          when={running() > 0}
          else={
            <View style={{ height: 20, justifyContent: "center" }}>
              <Text style={{ numberOfLines: 1, fontSize: 12, fontFamily: token("font"), color: token("card-text"), opacity: 0.65 }}>
                {totalCount() > 0 ? `${totalCount()} stopped · Click to open` : "No containers"}
              </Text>
            </View>
          }
        >
          <View style={{ marginTop: 2, gap: 6 }}>
            <View style={{ height: STAT_ROW, justifyContent: "space-between" }}>
              <View style={{ flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
                <Label text="CPU" variant="caption" />
                <Text style={{ fontSize: 11.5, fontWeight: "500", fontFamily: token("font"), color: token("card-text") }}>
                  {totals().hasStats ? formatCpu(totals().cpuPct) : "…"}
                </Text>
              </View>
              <Meter value={cpuRatio()} status={loadStatus(cpuRatio())} />
            </View>

            <View style={{ height: STAT_ROW, justifyContent: "space-between" }}>
              <View style={{ flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
                <Label text="RAM" variant="caption" />
                <Text style={{ fontSize: 11.5, fontWeight: "500", fontFamily: token("font"), color: token("card-text") }}>
                  {totals().hasStats ? formatBytes(totals().memBytes) : "…"}
                </Text>
              </View>
              <Meter value={memRatio()} status={loadStatus(memRatio())} />
            </View>

            <If when={showNet()}>
              <View style={{ height: NET_ROW, flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
                <Label text="Net" variant="caption" />
                <Text style={{ numberOfLines: 1, fontSize: 11, fontFamily: token("font"), color: token("card-text"), opacity: 0.75 }}>
                  {netText()}
                </Text>
              </View>
            </If>
          </View>
        </If>
      </If>

      <If when={error()}>
        <Label text={error()} status="danger" />
      </If>
    </View>
  );
}
