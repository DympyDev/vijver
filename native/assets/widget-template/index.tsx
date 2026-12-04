// {{name}}: a Vijver widget. Vijver compiles this module itself and runs it in a
// sandbox of its own inside its card. While `vijver widget dev` runs, every save shows
// in the sidebar at once.
//
// The API: https://vijver-shell.app/build/widget-api/
// Making it look like part of Vijver: https://vijver-shell.app/build/widget-guidelines/

import { host, signal, Storage, View } from "nsh";
import { Label, Row } from "vijver/ui";

// The settings in widget.json, as you set them in Settings → Sidebar.
type Settings = { title?: string };

export default function {{Component}}() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  // Kept between runs, per widget.
  const count = signal(0);
  Storage.getItem("count").then((v) => count.set(Number(v ?? 0) || 0));
  const add = () => {
    count.set(count() + 1);
    Storage.setItem("count", String(count()));
    // Shown on the collapsed card.
    host.post("badge", String(count()));
  };

  return (
    <View style={{ flex: 1, padding: 10, gap: 6 }}>
      <Label text={settings().title || "{{name}}"} variant="caption" />
      <Row title="Clicked" detail={String(count())} onPress={add} />
    </View>
  );
}
