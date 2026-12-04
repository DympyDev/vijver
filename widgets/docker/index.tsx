// Docker: your containers through the docker CLI (Docker Desktop, or any engine the
// CLI is set up for), running first, with start and stop on hover. When the engine
// isn't running, a click starts Docker Desktop. Checked only while it's in the
// sidebar (the widget runs only then), every `interval` seconds and right after an
// action. Collapsed, the badge is the number running.
//
// It runs `docker` (permissions.exec), so Vijver asks you first.

import { effect, host, signal, Text, token, View } from "nsh";
import { Label } from "vijver/ui";

type Settings = { all?: boolean; rows?: number; interval?: number };
type Container = { id: string; name: string; state: string; status: string; project: string };
type Status = "checking" | "ok" | "stopped" | "missing" | "permission";
type Exec = { code: number; stdout: string; stderr: string; timedOut: boolean };

const PAD = 10;
const HEADER = 16;
const ROW = 28;
const GAP = 2;

const docker = (...args: string[]) => host.call("exec", { program: "docker", args }) as Promise<Exec>;

/** Docker's durations, compact: "30 seconds" → "30s", "About an hour" → "1h". */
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

/** "Up 30 seconds" → "30s", "Up 2 hours (Paused)" → "2h", "Exited (0) 3 days ago" → "Exited". */
const short = (status: string) => (status.startsWith("Up ") ? compact(status.slice(3).split(" (")[0]) : status.split(" (")[0]);

/** Compose containers without their project prefix ("shop-api-1" → "api-1"). */
function display(c: Container): string {
  for (const sep of ["-", "_"]) {
    const prefix = c.project + sep;
    if (c.project && c.name.length > prefix.length && c.name.startsWith(prefix)) return c.name.slice(prefix.length);
  }
  return c.name;
}

const label = (labels: string, key: string) =>
  labels.split(",").map((kv) => kv.split("=")).find(([k]) => k === key)?.[1] ?? "";

function parse(stdout: string): Container[] {
  const out: Container[] = [];
  for (const line of stdout.split("\n")) {
    if (!line.trim()) continue;
    try {
      const j = JSON.parse(line);
      out.push({
        id: String(j.ID ?? "").slice(0, 12),
        name: String(j.Names ?? ""),
        state: String(j.State ?? ""),
        status: String(j.Status ?? ""),
        project: label(String(j.Labels ?? ""), "com.docker.compose.project"),
      });
    } catch {
      // Not a container line.
    }
  }
  // Running first, then by name.
  return out.sort((a, b) => Number(a.state !== "running") - Number(b.state !== "running") || a.name.localeCompare(b.name));
}

const dotColor = (state: string) =>
  state === "running"
    ? token("status-good")
    : state === "paused" || state === "restarting"
      ? token("status-warning")
      : state === "dead"
        ? token("status-danger")
        : token("card-control-hover");

function Dot(props: { color: string }) {
  return <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: props.color }} />;
}

export default function Docker() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const status = signal<Status>("checking");
  const containers = signal<Container[]>([]);
  const busy = signal<string[]>([]);
  const error = signal("");
  const starting = signal(false);

  const rows = () => Math.max(1, Math.round(Number(settings().rows ?? 6) || 6));
  const listed = () => containers().filter((c) => settings().all !== false || c.state === "running").slice(0, rows());
  const running = () => containers().filter((c) => c.state === "running").length;

  // ---------- checking ----------

  let timer = 0;
  const check = async () => {
    clearTimeout(timer);
    try {
      const r = await docker("ps", "-a", "--no-trunc", "--format", "{{json .}}");
      if (r.code === 0) {
        containers.set(parse(r.stdout));
        status.set("ok");
        starting.set(false);
      } else {
        // The CLI is there but can't reach an engine (Docker Desktop not started).
        status.set("stopped");
      }
    } catch (e) {
      const why = String(e);
      status.set(/not found on PATH|isn't installed/.test(why) ? "missing" : /allow|consent|permission/i.test(why) ? "permission" : "stopped");
    }
    const every = Math.min(60, Math.max(2, Number(settings().interval ?? 5) || 5));
    timer = setTimeout(check, (status() === "ok" ? every : Math.max(every, 5)) * 1000);
  };
  check();

  const flash = (message: string) => {
    error.set(message);
    setTimeout(() => error() === message && error.set(""), 4000);
  };

  const act = async (c: Container) => {
    if (busy().includes(c.id)) return;
    busy.set([...busy(), c.id]);
    error.set("");
    try {
      const r = await docker(c.state === "running" ? "stop" : "start", c.id);
      if (r.code !== 0) flash(r.stderr.trim().split("\n")[0] || `Couldn't ${c.state === "running" ? "stop" : "start"} ${display(c)}`);
    } catch (e) {
      flash(String(e));
    }
    busy.set(busy().filter((id) => id !== c.id));
    check();
  };

  const startDocker = async () => {
    if (status() !== "stopped" || starting()) return;
    starting.set(true);
    try {
      // Docker Desktop 4.37 and later.
      const r = await docker("desktop", "start", "--detach");
      if (r.code !== 0) throw new Error(r.stderr.trim().split("\n")[0] || "docker desktop start failed");
    } catch (e) {
      starting.set(false);
      flash(`Start Docker Desktop yourself: ${String(e).replace(/^Error: /, "")}`);
    }
    setTimeout(check, 2000);
  };

  // ---------- size and badge ----------

  effect(() => {
    host.post("badge", status() === "ok" && running() ? String(running()) : null);
    const n = Math.max(listed().length, 1);
    const err = error() ? 18 : 0;
    host.post("height", status() === "ok" ? 2 + PAD + HEADER + 6 + n * ROW + (n - 1) * GAP + PAD + err : 48 + err);
  });

  // ---------- drawing ----------

  const message = () =>
    starting()
      ? "Starting Docker…"
      : ({ stopped: "Start Docker", missing: "No Docker found", permission: "Waiting for your OK", checking: "Checking Docker…", ok: "" } as const)[status()];

  return (
    <View style={{ flex: 1, padding: PAD, gap: 6 }}>
      <If
        when={status() === "ok"}
        else={
          <View
            onPress={startDocker}
            style={{ height: ROW, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 4 }}
          >
            <Dot color={status() === "stopped" ? token("status-warning") : token("card-control-hover")} />
            <Label text={message()} variant="title" />
          </View>
        }
      >
        <View style={{ height: HEADER, flexDirection: "row", justifyContent: "space-between", alignItems: "center", paddingHorizontal: 4 }}>
          <Label text="Containers" variant="caption" />
          <Label text={`${running()} running`} variant="caption" />
        </View>
        <If when={listed().length === 0}>
          <View style={{ height: ROW, justifyContent: "center", paddingHorizontal: 4 }}>
            <Label text={containers().length ? "None running" : "No containers"} />
          </View>
        </If>
        <View style={{ gap: GAP }}>
          <Each of={listed()} key={(c) => c.id}>
            {(c) => <ContainerRow container={c()} busy={busy().includes(c().id)} onAct={() => act(c())} />}
          </Each>
        </View>
      </If>
      <If when={error()}>
        <Label text={error()} status="danger" />
      </If>
    </View>
  );
}

function ContainerRow(props: { container: Container; busy: boolean; onAct: () => void }) {
  const hovered = signal(false);
  const action = () => (props.busy ? "…" : props.container.state === "running" ? "Stop" : "Start");
  return (
    <View
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        height: ROW,
        flexDirection: "row",
        alignItems: "center",
        gap: 8,
        paddingLeft: 8,
        paddingRight: 6,
        borderRadius: 8,
        backgroundColor: hovered() ? token("card-control-hover") : token("card-control"),
      }}
    >
      <Dot color={dotColor(props.container.state)} />
      <Text style={{ numberOfLines: 1, flex: 1, fontSize: 13, fontFamily: token("font"), color: token("card-text") }}>
        {display(props.container)}
      </Text>
      <If
        when={hovered() || props.busy}
        else={
          <Text style={{ numberOfLines: 1, maxWidth: 64, fontSize: 11, fontFamily: token("font"), color: token("card-text"), opacity: 0.55 }}>
            {short(props.container.status)}
          </Text>
        }
      >
        <View
          onPress={props.onAct}
          style={{ height: 20, paddingHorizontal: 8, justifyContent: "center", borderRadius: 10, backgroundColor: token("card-control-selected") }}
        >
          <Text style={{ fontSize: 11, fontWeight: "500", fontFamily: token("font"), color: token("card-text") }}>{action()}</Text>
        </View>
      </If>
    </View>
  );
}
