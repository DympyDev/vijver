// A Vijver widget in TSX: one module, compiled by Vijver itself (no Node, no build
// step) and run in a sandboxed VM of its own. It draws with Vijver's components
// (`vijver/ui`) and theme tokens (`token("card-text")`), so it follows every theme,
// and keeps its count in NSH's per-widget Storage. `vijver ipc widget counter add 5`
// and `… reset` drive it from a hotkey (`commands` in widget.json).

import { host, openUrl, signal, Storage, Text, token, View } from "nsh";
import { StepButton } from "vijver/ui";

type Settings = { label?: string; step?: number; link?: string };

export default function Counter() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const count = signal(0);
  Storage.getItem("count").then((v) => count.set(Number(v ?? 0) || 0));
  const change = (next: number) => {
    count.set(Math.max(0, next));
    Storage.setItem("count", String(count()));
    host.post("badge", count() ? String(count()) : null);
  };
  const step = () => Number(settings().step ?? 1) || 1;

  // `vijver ipc widget counter <command>`: every card of the widget (one per screen)
  // hears it; `focused` marks the one on the screen you're working on, which acts.
  host.on("command", (c) => {
    const { name, args, focused } = c as { name: string; args: string[]; focused: boolean };
    if (!focused) return;
    if (name === "add") change(count() + (args.length ? Number(args[0]) || 0 : step()));
    if (name === "reset") change(0);
  });

  return (
    <View style={{ flex: 1, paddingTop: 10, paddingHorizontal: 12, paddingBottom: 12, gap: 4 }}>
      <Text
        onPress={() => settings().link && openUrl(settings().link!)}
        style={{ fontSize: 11, lineHeight: 14, color: token("card-text"), opacity: 0.6, fontFamily: token("font") }}
      >
        {settings().label || "Counter"}
      </Text>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
        <Text style={{ flex: 1, fontSize: 32, lineHeight: 38, color: token("card-text"), fontFamily: token("font-clock"), fontVariant: ["tabular-nums"] }}>
          {String(count())}
        </Text>
        <StepButton glyph="↺" onPress={() => change(0)} />
        <StepButton glyph="−" onPress={() => change(count() - step())} />
        <StepButton glyph="+" selected onPress={() => change(count() + step())} />
      </View>
    </View>
  );
}

