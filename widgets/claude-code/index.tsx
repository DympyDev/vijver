// Claude Code: what your sessions are doing, from Claude Code's own session files on
// this PC (nothing is sent anywhere), read by the backend (vijver-claude.exe). With
// Exact states on, Claude Code's hooks tell it exactly, approvals included.
//
// The card counts the sessions working and waiting for you, the sub-agents running, and
// today's tokens; a click opens the panel (panel.tsx) with every recent session, its
// sub-agents, tokens and model. Collapsed, the badge counts the sessions waiting for you.
// On a Vijver without panels (before 0.11) the card lists the sessions itself, as it
// always did.

import { effect, host, signal, Text, token, View } from "nsh";
import { Label } from "vijver/ui";

type Settings = { idle?: boolean };
type Tokens = { output: number; total: number };
type Session = { id: string; title: string; project: string; branch: string; state: string };
type Counts = { working: number; waiting: number; agents: number };
type State = { hooks?: { error?: string }; available: boolean; sessions: Session[]; counts?: Counts; usage?: Tokens };

const PAD = 10;
const HEADER = 16;
/** A count's row on the card. */
const STAT = 18;
const ROW = 40;
const GAP = 2;

const LABELS: Record<string, string> = {
  working: "Working",
  approval: "Needs approval",
  tool: "Tool or approval",
  done: "Your turn",
  idle: "Idle",
};
const waiting = (state: string) => state === "done" || state === "tool" || state === "approval";
const pulses = (state: string) => state === "working" || state === "tool" || state === "approval";

/** Pond's 1.4 s pulse, in 12 steps: 1 → 0.35 → 1. */
const STEPS = 12;
const pulseOpacity = (step: number) => 1 - 0.65 * (1 - Math.abs((2 * step) / STEPS - 1));

/** 950, 12.3k, 171k, 1.2M, 88M. */
function tokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 1 : 0)}M`;
}

export default function ClaudeCode() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const state = signal<State | null>(null);
  host.on("backend", (s) => state.set(s as State));

  // Vijver 0.11 has panels (and tells a widget where it runs); before, the card lists.
  const panels = host.params.surface !== undefined;

  const sessions = () => (state()?.sessions ?? []).filter((s) => settings().idle !== false || s.state !== "idle");
  const counts = (): Counts => state()?.counts ?? { working: 0, waiting: sessions().filter((s) => waiting(s.state)).length, agents: 0 };
  const usage = () => state()?.usage ?? { output: 0, total: 0 };

  // The pulse moves only while a session pulses, so an idle card draws nothing.
  const step = signal(0);
  setInterval(() => {
    if ((state()?.sessions ?? []).some((s) => pulses(s.state))) step.set((step() + 1) % STEPS);
    else if (step() !== 0) step.set(0);
  }, 1400 / STEPS);

  const transient = signal("");
  const error = () => transient() || (state()?.hooks?.error ? "Hooks failed · see Diagnostics" : "");
  const flash = (message: string) => {
    transient.set(message);
    setTimeout(() => error() === message && transient.set(""), 4000);
  };
  const open = async (id: string) => {
    try {
      await host.call("backend.call", { method: "open", params: { id } });
      transient.set("");
    } catch (e) {
      flash(String(e).replace(/^Error: /, ""));
    }
  };
  const togglePanel = () => {
    try {
      host.post("panel", "toggle");
    } catch {
      // Not in this Vijver.
    }
  };

  effect(() => {
    host.post("badge", counts().waiting ? String(counts().waiting) : null);
    const err = error() ? 18 : 0;
    if (!state()) {
      host.post("height", 48);
    } else if (panels) {
      host.post("height", 2 + PAD + HEADER + 6 + (state()!.available ? 4 * STAT : STAT) + PAD + err);
    } else {
      const n = Math.max(sessions().length, 1);
      host.post("height", 2 + PAD + HEADER + 6 + n * ROW + (n - 1) * GAP + PAD + err);
    }
  });

  const empty = () => (!state() ? "Looking for Claude Code…" : !state()!.available ? "Claude Code isn't set up here" : "No recent sessions");
  const hovered = signal(false);

  if (panels) {
    return (
      <View
        onPress={togglePanel}
        onMouseEnter={() => hovered.set(true)}
        onMouseLeave={() => hovered.set(false)}
        style={{ flex: 1, padding: PAD, gap: 6, backgroundColor: hovered() ? token("card-control") : "transparent" }}
      >
        <View style={{ height: HEADER, flexDirection: "row", justifyContent: "space-between", alignItems: "center", paddingHorizontal: 4 }}>
          <Label text="Claude Code" variant="caption" />
          <Text style={{ fontSize: 13, fontFamily: token("font"), color: token("card-text"), opacity: hovered() ? 0.9 : 0.45 }}>›</Text>
        </View>
        <If when={!state() || !state()!.available}>
          <View style={{ height: STAT, justifyContent: "center", paddingHorizontal: 4 }}>
            <Label text={empty()} />
          </View>
        </If>
        <If when={!!state() && state()!.available}>
          <View style={{ paddingHorizontal: 4 }}>
            <Stat label="Working" value={String(counts().working)} dim={counts().working === 0} pulse={counts().working > 0 ? pulseOpacity(step()) : 1} />
            <Stat label="Sub-agents" value={String(counts().agents)} dim={counts().agents === 0} pulse={counts().agents > 0 ? pulseOpacity(step()) : 1} />
            <Stat label="Waiting for you" value={String(counts().waiting)} dim={counts().waiting === 0} highlight={counts().waiting > 0} />
            <Stat label="Today" value={`${tokens(usage().output)} out · ${tokens(usage().total)}`} />
          </View>
        </If>
        <If when={error()}>
          <Label text={error()} status="danger" />
        </If>
      </View>
    );
  }

  return (
    <View style={{ flex: 1, padding: PAD, gap: 6 }}>
      <View style={{ height: HEADER, flexDirection: "row", justifyContent: "space-between", alignItems: "center", paddingHorizontal: 4 }}>
        <Label text="Claude Code" variant="caption" />
        <If when={counts().waiting > 0}>
          <Text style={{ fontSize: 11, fontFamily: token("font"), color: token("accent") }}>{`${counts().waiting} waiting`}</Text>
        </If>
      </View>
      <If when={sessions().length === 0}>
        <View style={{ height: ROW, justifyContent: "center", paddingHorizontal: 4 }}>
          <Label text={empty()} />
        </View>
      </If>
      <View style={{ gap: GAP }}>
        <Each of={sessions()} key={(s) => s.id}>
          {(s) => <SessionRow session={s()} opacity={pulses(s().state) ? pulseOpacity(step()) : 1} onPress={() => open(s().id)} />}
        </Each>
      </View>
      <If when={error()}>
        <Label text={error()} status="danger" />
      </If>
    </View>
  );
}

/** A row: what it counts, and the count (in the accent when it asks for you). */
function Stat(props: { label: string; value: string; dim?: boolean; highlight?: boolean; pulse?: number }) {
  return (
    <View style={{ height: STAT, flexDirection: "row", alignItems: "center", gap: 8 }}>
      <Text style={{ numberOfLines: 1, flex: 1, fontSize: 11.5, fontFamily: token("font"), color: token("card-text"), opacity: 0.65 }}>{props.label}</Text>
      <Text
        style={{
          numberOfLines: 1,
          fontSize: 12.5,
          fontWeight: "500",
          fontFamily: token("font"),
          fontVariant: ["tabular-nums"],
          color: props.highlight ? token("accent") : token("card-text"),
          opacity: props.dim ? 0.4 : (props.pulse ?? 1),
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

function SessionRow(props: { session: Session; opacity: number; onPress: () => void }) {
  const hovered = signal(false);
  const s = () => props.session;
  const dot = () =>
    s().state === "working" || s().state === "done"
      ? token("accent")
      : s().state === "approval" || s().state === "tool"
        ? token("status-warning")
        : token("card-control-hover");
  const where = () => [s().project, s().branch].filter((x) => x).map((x) => ` · ${x}`).join("");
  return (
    <View
      onPress={props.onPress}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      style={{
        height: ROW,
        flexDirection: "row",
        alignItems: "center",
        gap: 9,
        paddingLeft: 8,
        paddingRight: 6,
        borderRadius: 8,
        backgroundColor: hovered() ? token("card-control-hover") : token("card-control"),
      }}
    >
      <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: dot(), opacity: props.opacity }} />
      <View style={{ flex: 1, gap: 2 }}>
        <Text style={{ numberOfLines: 1, fontSize: 12.5, fontWeight: "500", fontFamily: token("font"), color: token("card-text") }}>{s().title}</Text>
        <View style={{ flexDirection: "row" }}>
          <Text
            style={{
              numberOfLines: 1,
              fontSize: 10.5,
              fontFamily: token("font"),
              color: waiting(s().state) ? token("accent") : token("card-text"),
              opacity: waiting(s().state) ? 1 : 0.55,
            }}
          >
            {LABELS[s().state] ?? "Idle"}
          </Text>
          <Text style={{ numberOfLines: 1, flex: 1, fontSize: 10.5, fontFamily: token("font"), color: token("card-text"), opacity: 0.55 }}>{where()}</Text>
        </View>
      </View>
    </View>
  );
}
