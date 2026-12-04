// {{name}}: a Vijver widget with a backend. Vijver compiles this module itself and
// runs it in a sandbox of its own inside its card; the backend ({{backend}}) is a
// program Vijver keeps running beside it, which can do what the sandbox can't. While
// `vijver widget dev` runs, every save shows in the sidebar at once and restarts the
// backend.
//
// The API: https://vijver-shell.app/build/widget-api/
// Making it look like part of Vijver: https://vijver-shell.app/build/widget-guidelines/

import { host, signal, View } from "nsh";
import { Label, Row } from "vijver/ui";

// The settings in widget.json, as you set them in Settings → Sidebar.
type Settings = { title?: string };
// What the backend sends as its state.
type State = { time?: string };

export default function {{Component}}() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  // The backend's latest state (it sends one every few seconds).
  const state = signal<State>({});
  host.on("backend", (s) => state.set(s as State));

  // A request to the backend, and its reply.
  const reply = signal("");
  const hello = async () => {
    try {
      reply.set(String(await host.call("backend.call", { method: "hello" })));
    } catch (e) {
      reply.set(String(e));
    }
  };

  return (
    <View style={{ flex: 1, padding: 10, gap: 6 }}>
      <Label text={settings().title || "{{name}}"} variant="caption" />
      <Row title="Time" detail={state().time ?? "…"} />
      <Row title={reply() || "Say hello"} onPress={hello} />
    </View>
  );
}
