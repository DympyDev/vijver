// Claude Code: recent sessions and what they're doing, from Claude Code's own session
// files on this PC (nothing is sent anywhere), read by the backend
// (vijver-claude.exe). With Exact states on, Claude Code's hooks tell it exactly,
// approvals included. Click a session to bring its window to the front, bring up the
// Claude app, or resume it in a terminal; a line says why when that isn't possible.
// Collapsed, the badge counts the sessions waiting for you.

import { effect, host, signal, Text, token, View } from "nsh";
import { Label } from "vijver/ui";

type Settings = { idle?: boolean };
type Session = { id: string; title: string; project: string; branch: string; state: string };
type State = { available: boolean; sessions: Session[] };

const PAD = 10;
const HEADER = 16;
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

export default function ClaudeCode() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const state = signal<State | null>(null);
  host.on("backend", (s) => state.set(s as State));

  const sessions = () => (state()?.sessions ?? []).filter((s) => settings().idle !== false || s.state !== "idle");
  const attention = () => sessions().filter((s) => waiting(s.state)).length;

  // The pulse moves only while a session pulses, so an idle card draws nothing.
  const step = signal(0);
  setInterval(() => {
    if (sessions().some((s) => pulses(s.state))) step.set((step() + 1) % STEPS);
    else if (step() !== 0) step.set(0);
  }, 1400 / STEPS);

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

  effect(() => {
    host.post("badge", attention() ? String(attention()) : null);
    const n = Math.max(sessions().length, 1);
    const err = error() ? 18 : 0;
    host.post("height", state() ? 2 + PAD + HEADER + 6 + n * ROW + (n - 1) * GAP + PAD + err : 48);
  });

  const empty = () => (!state() ? "Looking for Claude Code…" : !state()!.available ? "Claude Code isn't set up here" : "No recent sessions");

  return (
    <View style={{ flex: 1, padding: PAD, gap: 6 }}>
      <View style={{ height: HEADER, flexDirection: "row", justifyContent: "space-between", alignItems: "center", paddingHorizontal: 4 }}>
        <Label text="Claude Code" variant="caption" />
        <If when={attention() > 0}>
          <Text style={{ fontSize: 11, fontFamily: token("font"), color: token("accent") }}>{`${attention()} waiting`}</Text>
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
