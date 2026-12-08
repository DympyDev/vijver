// Claude Code's panel: every recent session (as the widget's settings choose them) with
// what it's doing, its sub-agents running, the model it last used, its tokens today and
// when it last did something. Click a session to bring its window to the front, bring up
// the Claude app, or resume it in a terminal, as the card did; a line says why when
// that isn't possible. The backend's state reaches the panel as it reaches the card.

import { effect, host, Scroll, signal, Text, token, View } from "nsh";
import { Label } from "vijver/ui";

type Settings = { idle?: boolean };
type Tokens = { output: number; total: number };
type Agent = { type: string; description: string };
type Session = {
  id: string;
  title: string;
  project: string;
  branch: string;
  state: string;
  updated: number;
  model?: string;
  tokens?: Tokens;
  agents?: Agent[];
};
type Counts = { working: number; waiting: number; agents: number };
type State = { available: boolean; sessions: Session[]; counts?: Counts; usage?: Tokens };

const PAD = 12;
const HEADER = 46;
const ITEM = 62;
const AGENT = 18;
const GAP = 6;

const LABELS: Record<string, string> = {
  working: "Working",
  approval: "Needs approval",
  tool: "Tool or approval",
  done: "Your turn",
  idle: "Idle",
};
const waiting = (state: string) => state === "done" || state === "tool" || state === "approval";
const pulses = (state: string) => state === "working" || state === "tool" || state === "approval";

const STEPS = 12;
const pulseOpacity = (step: number) => 1 - 0.65 * (1 - Math.abs((2 * step) / STEPS - 1));

function tokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 1 : 0)}M`;
}

/** "claude-opus-5-5-20261101" → "Opus 5.5"; anything else as it is. */
function model(id: string): string {
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{6,})?$/.exec(id);
  if (!m) return id;
  const name = m[1].charAt(0).toUpperCase() + m[1].slice(1);
  return m[3] ? `${name} ${m[2]}.${m[3]}` : `${name} ${m[2]}`;
}

/** "now", "4 min ago", "2 h ago". */
function ago(ms: number, now: number): string {
  const minutes = Math.floor(Math.max(0, now - ms) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.floor(minutes / 60)} h ago`;
}

export default function ClaudeCodePanel() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const state = signal<State | null>(null);
  host.on("backend", (s) => state.set(s as State));

  const sessions = () => (state()?.sessions ?? []).filter((s) => settings().idle !== false || s.state !== "idle");
  const counts = () => state()?.counts ?? { working: 0, waiting: 0, agents: 0 };

  // "4 min ago" moves on, and the pulse moves while something works.
  const now = signal(Date.now());
  setInterval(() => now.set(Date.now()), 30_000);
  const step = signal(0);
  setInterval(() => {
    if (sessions().some((s) => pulses(s.state) || (s.agents ?? []).length > 0)) step.set((step() + 1) % STEPS);
    else if (step() !== 0) step.set(0);
  }, 1400 / STEPS);

  const subtitle = () => {
    const c = counts();
    const u = state()?.usage;
    const parts = [`${c.working} working`, `${c.agents} ${c.agents === 1 ? "sub-agent" : "sub-agents"}`, `${c.waiting} waiting`];
    if (u) parts.push(`${tokens(u.output)} out today`);
    return parts.join(" · ");
  };

  const error = signal("");
  const open = async (id: string) => {
    try {
      await host.call("backend.call", { method: "open", params: { id } });
      error.set("");
    } catch (e) {
      const message = String(e).replace(/^Error: /, "");
      error.set(message);
      setTimeout(() => error() === message && error.set(""), 4000);
    }
  };

  // As tall as its sessions need, within what a panel may be.
  effect(() => {
    const list = sessions();
    const items = list.reduce((h, s) => h + ITEM + (s.agents ?? []).length * AGENT, 0) + Math.max(list.length - 1, 0) * GAP;
    const body = list.length ? items : 48;
    host.post("height", Math.min(680, Math.max(160, HEADER + PAD * 2 + body + (error() ? 22 : 0))));
  });

  const empty = () => (!state() ? "Looking for Claude Code…" : !state()!.available ? "Claude Code isn't set up here" : "No recent sessions");

  return (
    <View style={{ flex: 1 }}>
      <View
        style={{
          height: HEADER,
          paddingHorizontal: PAD,
          justifyContent: "center",
          gap: 1,
          borderBottomWidth: 1,
          borderColor: token("panel-outline"),
        }}
      >
        <Text style={{ fontSize: 13.5, fontWeight: "600", fontFamily: token("font"), color: token("panel-text") }}>Claude Code</Text>
        <Text style={{ numberOfLines: 1, fontSize: 11, fontFamily: token("font"), color: token("panel-text"), opacity: 0.6 }}>{subtitle()}</Text>
      </View>
      <Scroll style={{ flex: 1 }}>
        <View style={{ padding: PAD, gap: GAP }}>
          <If when={sessions().length === 0}>
            <View style={{ height: 48, alignItems: "center", justifyContent: "center" }}>
              <Label text={empty()} />
            </View>
          </If>
          <Each of={sessions()} key={(s) => s.id}>
            {(s) => <SessionItem session={s()} now={now()} pulse={pulseOpacity(step())} onPress={() => open(s().id)} />}
          </Each>
          <If when={error()}>
            <Label text={error()} status="danger" lines={2} />
          </If>
        </View>
      </Scroll>
    </View>
  );
}

function SessionItem(props: { session: Session; now: number; pulse: number; onPress: () => void }) {
  const hovered = signal(false);
  const s = () => props.session;
  const dot = () =>
    s().state === "working" || s().state === "done"
      ? token("accent")
      : s().state === "approval" || s().state === "tool"
        ? token("status-warning")
        : token("card-control-hover");
  const where = () => [s().project, s().branch].filter((x) => x).map((x) => ` · ${x}`).join("");
  const details = () => {
    const parts = [ago(s().updated, props.now)];
    if (s().model) parts.push(model(s().model!));
    const t = s().tokens;
    if (t && t.total > 0) parts.push(`${tokens(t.output)} out · ${tokens(t.total)} total today`);
    return parts.join(" · ");
  };
  const text = (size: number, opacity: number, color = token("panel-text")) => ({
    numberOfLines: 1,
    fontSize: size,
    fontFamily: token("font"),
    color,
    opacity,
  });
  return (
    <View
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        paddingVertical: 8,
        paddingLeft: 10,
        paddingRight: 8,
        gap: 3,
        borderRadius: 10,
        backgroundColor: hovered() ? token("card-control-hover") : token("card-control"),
      }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: 9 }}>
        <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: dot(), opacity: pulses(s().state) ? props.pulse : 1 }} />
        <Text style={{ ...text(12.5, 1), flex: 1, fontWeight: "500" }}>{s().title}</Text>
      </View>
      <View style={{ flexDirection: "row", paddingLeft: 17 }}>
        <Text style={text(10.5, waiting(s().state) ? 1 : 0.6, waiting(s().state) ? token("accent") : token("panel-text"))}>{LABELS[s().state] ?? "Idle"}</Text>
        <Text style={{ ...text(10.5, 0.6), flex: 1 }}>{where()}</Text>
      </View>
      <Text style={{ ...text(10.5, 0.5), paddingLeft: 17 }}>{details()}</Text>
      <Each of={s().agents ?? []} key={(a) => `${a.type}:${a.description}`}>
        {(a) => (
          <View style={{ height: AGENT - 3, flexDirection: "row", alignItems: "center", gap: 7, paddingLeft: 17 }}>
            <View style={{ width: 6, height: 6, borderRadius: 3, backgroundColor: token("accent"), opacity: props.pulse }} />
            <Text style={{ ...text(10.5, 0.85), flex: 1 }}>{a().description ? `${a().type} · ${a().description}` : a().type}</Text>
          </View>
        )}
      </Each>
    </View>
  );
}
