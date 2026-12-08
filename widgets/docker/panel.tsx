// Docker flyout panel: containers grouped by Compose project (like Docker Desktop),
// with Start / Stop / Restart actions (per container and per project), live CPU/RAM,
// and clickable exposed host ports that open in the browser.

import { effect, host, openUrl, Scroll, signal, Text, token, View } from "nsh";
import { Label, Segmented } from "vijver/ui";

type Settings = { all?: boolean };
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
type Totals = { cpuPct: number; memBytes: number; memLimit: number; hasStats: boolean };
type Snapshot = {
  at?: number;
  status?: string;
  containers?: Container[];
  stats?: Record<string, ContainerStat>;
  totals?: Totals;
};
type Group = { key: string; title: string; isProject: boolean; containers: Container[]; running: number };
type Exec = { code: number; stdout: string; stderr: string; timedOut: boolean };

const PAD = 12;
const HEADER = 46;
const GROUP_HEADER = 28;
const ROW_BASE = 46;
const ROW_WITH_PORTS = 68;
const ROW_GAP = 4;
const GROUP_GAP = 10;
const MIN_H = 140;
const MAX_H = 540;

const docker = (...args: string[]) => host.call("exec", { program: "docker", args }) as Promise<Exec>;

function compact(text: string): string {
  const t = text.trim().toLowerCase();
  if (t.startsWith("less than a second")) return "<1s";
  const units: Record<string, string> = { second: "s", minute: "m", hour: "h", day: "d", week: "w", month: "mo", year: "y" };
  const words = t.split(/\s+/);
  let n: string, u: string;
  if (words[0] === "about" && (words[1] === "a" || words[1] === "an")) [n, u] = ["1", words[2] ?? ""];
  else if (/^\d+$/.test(words[0] ?? "")) [n, u] = [words[0], words[1] ?? ""];
  else return text;
  const unit = units[u.replace(/s$/, "")];
  return unit ? `${n}${unit}` : text;
}

const shortStatus = (status: string) =>
  status.startsWith("Up ") ? `Up ${compact(status.slice(3).split(" (")[0])}` : status.split(" (")[0];

function displayName(c: Container): string {
  if (c.project && c.service) return c.service;
  for (const sep of ["-", "_"]) {
    const prefix = c.project + sep;
    if (c.project && c.name.length > prefix.length && c.name.startsWith(prefix)) return c.name.slice(prefix.length);
  }
  return c.name;
}

function parseLabel(labels: string, key: string): string {
  for (const part of labels.split(",")) {
    const eq = part.indexOf("=");
    if (eq > 0 && part.slice(0, eq) === key) return part.slice(eq + 1);
  }
  return "";
}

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
      // Ignore malformed line.
    }
  }
  return out.sort((a, b) => Number(a.state !== "running") - Number(b.state !== "running") || a.name.localeCompare(b.name));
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

function formatCpu(pct: number): string {
  if (pct < 0.05) return "0%";
  if (pct < 10) return `${pct.toFixed(1)}%`;
  return `${Math.round(pct)}%`;
}

const dotColor = (state: string) =>
  state === "running"
    ? token("status-good")
    : state === "paused" || state === "restarting"
      ? token("status-warning")
      : state === "dead"
        ? token("status-danger")
        : token("card-control-hover");

function groupContainers(list: Container[]): Group[] {
  const byProject = new Map<string, Container[]>();
  const standalone: Container[] = [];
  for (const c of list) {
    if (c.project) {
      const arr = byProject.get(c.project) ?? [];
      arr.push(c);
      byProject.set(c.project, arr);
    } else {
      standalone.push(c);
    }
  }
  const groups: Group[] = [];
  for (const [project, items] of byProject.entries()) {
    groups.push({
      key: `project:${project}`,
      title: project,
      isProject: true,
      containers: items,
      running: items.filter((c) => c.state === "running").length,
    });
  }
  // Projects with running containers first, then alphabetical.
  groups.sort((a, b) => Number(b.running > 0) - Number(a.running > 0) || a.title.localeCompare(b.title));
  if (standalone.length > 0) {
    groups.push({
      key: "standalone",
      title: "Standalone",
      isProject: false,
      containers: standalone,
      running: standalone.filter((c) => c.state === "running").length,
    });
  }
  return groups;
}

export default function DockerPanel() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const initial = (host.params.state as Snapshot | undefined) ?? {};
  const containers = signal<Container[]>(initial.containers ?? []);
  const stats = signal<Record<string, ContainerStat>>(initial.stats ?? {});
  const totals = signal<Totals>(initial.totals ?? { cpuPct: 0, memBytes: 0, memLimit: 0, hasStats: false });
  const hasRunning = (initial.containers ?? []).some((c) => c.state === "running");
  // "Stopped containers" (on by default) opens it on All; off, on Running.
  const filter = signal<"Running" | "All">(settings().all === false && hasRunning ? "Running" : "All");
  const collapsed = signal<Record<string, boolean>>({});
  const busy = signal<string[]>([]);
  const refreshing = signal(false);
  const error = signal("");

  // When this panel's own `docker ps` last ran: a snapshot from a card check that
  // started before it (an action's result not in it yet) is older news.
  let freshAt = 0;
  host.on("sync", (data) => {
    const snap = data as Snapshot | null;
    if (!snap || (snap.at ?? 0) < freshAt) return;
    if (Array.isArray(snap.containers)) containers.set(snap.containers);
    if (snap.stats) stats.set(snap.stats);
    if (snap.totals) totals.set(snap.totals);
  });

  const flash = (msg: string) => {
    error.set(msg);
    setTimeout(() => error() === msg && error.set(""), 4000);
  };

  const refreshNow = async () => {
    if (refreshing()) return;
    refreshing.set(true);
    try {
      freshAt = Date.now();
      const r = await docker("ps", "-a", "--no-trunc", "--format", "{{json .}}");
      if (r.code === 0) containers.set(parseContainers(r.stdout));
      host.post("sync", { refresh: true });
    } catch (e) {
      flash(String(e).replace(/^Error: /, ""));
    } finally {
      refreshing.set(false);
    }
  };

  // If the panel opened before the card finished its first poll, fetch right away.
  if (!initial.containers) refreshNow();

  // Open: the card keeps its live stats coming (it skips them when nobody sees them).
  host.post("sync", { open: true });
  setInterval(() => host.post("sync", { open: true }), 5000);

  const runAction = async (cmd: "start" | "stop" | "restart", ids: string[], label: string) => {
    if (ids.length === 0 || ids.some((id) => busy().includes(id))) return;
    busy.set([...busy(), ...ids]);
    error.set("");
    try {
      const r = await docker(cmd, ...ids);
      if (r.code !== 0) {
        flash(r.stderr.trim().split("\n")[0] || `Couldn't ${cmd} ${label}`);
      }
    } catch (e) {
      flash(String(e).replace(/^Error: /, ""));
    } finally {
      busy.set(busy().filter((id) => !ids.includes(id)));
      await refreshNow();
    }
  };

  const openPort = async (p: Port) => {
    // A browser speaks TCP; a UDP port has nothing to open.
    if (p.proto !== "tcp") return;
    const firstPort = p.host.split("-")[0];
    const scheme = firstPort === "443" || firstPort === "8443" ? "https" : "http";
    try {
      await openUrl(`${scheme}://localhost:${firstPort}`);
    } catch (e) {
      flash(String(e).replace(/^Error: /, ""));
    }
  };

  const toggleGroup = (key: string) => {
    const curr = collapsed();
    collapsed.set({ ...curr, [key]: !curr[key] });
  };

  const visible = () =>
    filter() === "Running" ? containers().filter((c) => c.state === "running") : containers();
  const groups = () => groupContainers(visible());
  const runningCount = () => containers().filter((c) => c.state === "running").length;
  const stoppedCount = () => containers().length - runningCount();

  // Dynamically size the panel height to its groups and rows, capped at MAX_H with Scroll.
  effect(() => {
    const gs = groups();
    const coll = collapsed();
    let contentH = 0;
    if (gs.length === 0) {
      contentH = 56;
    } else {
      for (let i = 0; i < gs.length; i++) {
        const g = gs[i];
        if (i > 0) contentH += GROUP_GAP;
        const showHeader = g.isProject || gs.length > 1;
        if (showHeader) contentH += GROUP_HEADER + 4;
        if (!coll[g.key]) {
          for (let j = 0; j < g.containers.length; j++) {
            const c = g.containers[j];
            if (j > 0) contentH += ROW_GAP;
            contentH += c.ports.length > 0 ? ROW_WITH_PORTS : ROW_BASE;
          }
        }
      }
    }
    const errH = error() ? 22 : 0;
    const total = HEADER + PAD * 2 + contentH + errH;
    host.post("height", Math.min(MAX_H, Math.max(MIN_H, total)));
  });

  const subtitle = () => {
    const r = runningCount();
    const s = stoppedCount();
    const t = totals();
    const parts = [`${r} running`];
    if (s > 0) parts.push(`${s} stopped`);
    if (r > 0 && t.hasStats) parts.push(`${formatCpu(t.cpuPct)} · ${formatBytes(t.memBytes)}`);
    return parts.join(" · ");
  };

  return (
    <View style={{ flex: 1 }}>
      {/* Header */}
      <View
        style={{
          height: HEADER,
          paddingHorizontal: PAD,
          flexDirection: "row",
          alignItems: "center",
          gap: 8,
          borderBottomWidth: 1,
          borderColor: token("panel-outline"),
        }}
      >
        <View style={{ flex: 1, gap: 1 }}>
          <Text style={{ fontSize: 13.5, fontWeight: "600", fontFamily: token("font"), color: token("panel-text") }}>Docker</Text>
          <Text style={{ numberOfLines: 1, fontSize: 11, fontFamily: token("font"), color: token("panel-text"), opacity: 0.6 }}>
            {subtitle()}
          </Text>
        </View>
        <Segmented
          options={["Running", "All"]}
          value={filter()}
          onChange={({ value }) => filter.set(value === "Running" ? "Running" : "All")}
          style={{ width: 124 }}
        />
        <IconButton glyph={refreshing() ? "…" : "↻"} title="Refresh" onPress={refreshNow} />
      </View>

      {/* Container list grouped by project */}
      <Scroll style={{ flex: 1 }}>
        <View style={{ padding: PAD, gap: GROUP_GAP }}>
          <If when={groups().length === 0}>
            <View style={{ height: 48, alignItems: "center", justifyContent: "center" }}>
              <Label text={containers().length > 0 ? "No running containers" : "No containers"} />
            </View>
          </If>

          <Each of={groups()} key={(g) => g.key}>
            {(g) => {
              const showHeader = () => g().isProject || groups().length > 1;
              const isCollapsed = () => Boolean(collapsed()[g().key]);
              const runningIds = () => g().containers.filter((c) => c.state === "running").map((c) => c.id);
              const stoppedIds = () => g().containers.filter((c) => c.state !== "running").map((c) => c.id);
              const groupBusy = () => g().containers.some((c) => busy().includes(c.id));
              return (
                <View style={{ gap: 4 }}>
                  <If when={showHeader()}>
                    <ProjectHeader
                      title={g().title}
                      running={g().running}
                      total={g().containers.length}
                      collapsed={isCollapsed()}
                      busy={groupBusy()}
                      canStart={stoppedIds().length > 0}
                      canStop={runningIds().length > 0}
                      onToggle={() => toggleGroup(g().key)}
                      onStart={() => runAction("start", stoppedIds(), g().title)}
                      onStop={() => runAction("stop", runningIds(), g().title)}
                      onRestart={() => runAction("restart", runningIds(), g().title)}
                    />
                  </If>

                  <If when={!isCollapsed()}>
                    <View style={{ gap: ROW_GAP, paddingLeft: showHeader() ? 8 : 0 }}>
                      <Each of={g().containers} key={(c) => c.id}>
                        {(c) => (
                          <ContainerItem
                            container={c()}
                            stat={stats()[c().id]}
                            busy={busy().includes(c().id)}
                            onStart={() => runAction("start", [c().id], displayName(c()))}
                            onStop={() => runAction("stop", [c().id], displayName(c()))}
                            onRestart={() => runAction("restart", [c().id], displayName(c()))}
                            onPort={openPort}
                          />
                        )}
                      </Each>
                    </View>
                  </If>
                </View>
              );
            }}
          </Each>
        </View>
      </Scroll>

      <If when={error()}>
        <View style={{ paddingHorizontal: PAD, paddingBottom: 8 }}>
          <Label text={error()} status="danger" />
        </View>
      </If>
    </View>
  );
}

function ProjectHeader(props: {
  title: string;
  running: number;
  total: number;
  collapsed: boolean;
  busy: boolean;
  canStart: boolean;
  canStop: boolean;
  onToggle: () => void;
  onStart: () => void;
  onStop: () => void;
  onRestart: () => void;
}) {
  const hovered = signal(false);
  return (
    <View
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        height: GROUP_HEADER,
        flexDirection: "row",
        alignItems: "center",
        gap: 6,
        paddingLeft: 4,
        paddingRight: 2,
        borderRadius: 6,
        backgroundColor: hovered() ? token("card-control") : token("panel-fill"),
      }}
    >
      <View onPress={props.onToggle} style={{ flex: 1, height: GROUP_HEADER, flexDirection: "row", alignItems: "center", gap: 6 }}>
        <Text style={{ fontSize: 11, fontFamily: token("font"), color: token("panel-text"), opacity: 0.55 }}>
          {props.collapsed ? "▸" : "▾"}
        </Text>
        <Text style={{ numberOfLines: 1, flex: 1, fontSize: 12.5, fontWeight: "600", fontFamily: token("font"), color: token("panel-text") }}>
          {props.title}
        </Text>
        <Text
          style={{
            fontSize: 11,
            fontFamily: token("font"),
            color: props.running > 0 ? token("status-good") : token("panel-text"),
            opacity: props.running > 0 ? 0.9 : 0.45,
          }}
        >
          {`${props.running}/${props.total}`}
        </Text>
      </View>

      <View style={{ flexDirection: "row", alignItems: "center", gap: 3 }}>
        <If when={props.busy}>
          <Text style={{ fontSize: 11, paddingHorizontal: 4, fontFamily: token("font"), color: token("panel-text"), opacity: 0.6 }}>…</Text>
        </If>
        <If when={!props.busy && props.canStart}>
          <IconButton glyph="▶" title="Start group" onPress={props.onStart} />
        </If>
        <If when={!props.busy && props.canStop}>
          <IconButton glyph="↻" title="Restart group" onPress={props.onRestart} />
          <IconButton glyph="■" title="Stop group" danger onPress={props.onStop} />
        </If>
      </View>
    </View>
  );
}

function ContainerItem(props: {
  container: Container;
  stat?: ContainerStat;
  busy: boolean;
  onStart: () => void;
  onStop: () => void;
  onRestart: () => void;
  onPort: (p: Port) => void;
}) {
  const hovered = signal(false);
  const c = () => props.container;
  const isRunning = () => c().state === "running";

  const meta = () => {
    const parts = [shortStatus(c().status)];
    const st = props.stat;
    if (isRunning() && st) {
      parts.push(formatCpu(st.cpu));
      parts.push(formatBytes(st.memBytes));
    }
    return parts.join(" · ");
  };

  const portsShown = () => c().ports.slice(0, 4);
  const extraPorts = () => Math.max(0, c().ports.length - 4);

  return (
    <View
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        paddingHorizontal: 8,
        paddingVertical: 6,
        gap: 4,
        borderRadius: 8,
        backgroundColor: hovered() ? token("card-control-hover") : token("card-control"),
      }}
    >
      {/* Top row: dot, name, action buttons */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7 }}>
        <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: dotColor(c().state) }} />
        <View style={{ flex: 1, gap: 1 }}>
          <Text style={{ numberOfLines: 1, fontSize: 12.5, fontWeight: "500", fontFamily: token("font"), color: token("panel-text") }}>
            {displayName(c())}
          </Text>
          <Text style={{ numberOfLines: 1, fontSize: 10.5, fontFamily: token("font"), color: token("panel-text"), opacity: 0.55 }}>
            {meta()}
          </Text>
        </View>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 3 }}>
          <If when={props.busy}>
            <Text style={{ fontSize: 11, paddingHorizontal: 6, fontFamily: token("font"), color: token("panel-text"), opacity: 0.6 }}>…</Text>
          </If>
          <If when={!props.busy && isRunning()}>
            <IconButton glyph="↻" title="Restart" onPress={props.onRestart} />
            <IconButton glyph="■" title="Stop" danger onPress={props.onStop} />
          </If>
          <If when={!props.busy && !isRunning()}>
            <IconButton glyph="▶" title="Start" accent onPress={props.onStart} />
          </If>
        </View>
      </View>

      {/* Exposed ports */}
      <If when={portsShown().length > 0}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 4, paddingLeft: 15 }}>
          <Each of={portsShown()} key={(p) => p.label}>
            {(p) => <PortPill port={p()} onPress={() => props.onPort(p())} />}
          </Each>
          <If when={extraPorts() > 0}>
            <Text style={{ fontSize: 10.5, fontFamily: token("font"), color: token("panel-text"), opacity: 0.5 }}>
              {`+${extraPorts()}`}
            </Text>
          </If>
        </View>
      </If>
    </View>
  );
}

function PortPill(props: { port: Port; onPress: () => void }) {
  const hovered = signal(false);
  return (
    <View
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        height: 18,
        paddingHorizontal: 6,
        justifyContent: "center",
        borderRadius: 5,
        backgroundColor: hovered() ? token("accent") : token("card-control-selected"),
      }}
    >
      <Text
        style={{
          fontSize: 10.5,
          fontWeight: "500",
          fontFamily: token("font"),
          color: hovered() ? token("on-accent") : token("panel-text"),
        }}
      >
        {props.port.label}
      </Text>
    </View>
  );
}

function IconButton(props: { glyph: string; title?: string; danger?: boolean; accent?: boolean; onPress: () => void }) {
  const hovered = signal(false);
  const bg = () => {
    if (!hovered()) return token("card-control-selected");
    if (props.danger) return token("status-danger");
    if (props.accent) return token("accent");
    return token("card-control-hover");
  };
  const fg = () => {
    if (hovered() && (props.accent || props.danger)) return token("on-accent");
    return token("panel-text");
  };
  return (
    <View
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        width: 24,
        height: 22,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: 6,
        backgroundColor: bg(),
      }}
    >
      <Text style={{ fontSize: 11, fontWeight: "500", fontFamily: token("font"), color: fg() }}>{props.glyph}</Text>
    </View>
  );
}
