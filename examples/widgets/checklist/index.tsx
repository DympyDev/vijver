// A Vijver widget made of vijver/ui's components (Label, Row, Toggle), following the
// widget guidelines: theme tokens only, the sidebar's spacing (10 px padding, 28 px
// rows, 8 px gaps), a badge for the collapsed card, and a card that grows and shrinks
// with its list through host.post("height", …).

import { effect, host, Scroll, signal, Storage, token, View } from "nsh";
import { Input } from "nsh/base";
import { Label, Row, Toggle } from "vijver/ui";

type Settings = { title?: string; rows?: number };
type Item = { id: number; text: string; done: boolean };

const PAD = 10;
const ROW = 28;
const GAP = 2;
const HEADER = 24;

export default function Checklist() {
  const settings = signal<Settings>((host.params.settings as Settings) ?? {});
  host.on("settings", (s) => settings.set(s as Settings));

  const items = signal<Item[]>([]);
  const showDone = signal(true);
  const draft = signal("");
  Storage.getItem("items").then((v) => items.set(v ? (JSON.parse(v) as Item[]) : []));
  Storage.getItem("showDone").then((v) => showDone.set(v !== "false"));

  const shown = () => items().filter((i) => showDone() || !i.done);
  const open = () => items().filter((i) => !i.done).length;

  const save = (next: Item[]) => {
    items.set(next);
    Storage.setItem("items", JSON.stringify(next));
  };
  // The badge and the card's height follow the list (and the Rows setting).
  effect(() => {
    host.post("badge", open() ? String(open()) : null);
    const rows = Math.min(shown().length, Number(settings().rows ?? 6) || 6);
    // The card: its 1 px outline on either side, then padding, the header, the rows
    // with the gaps between them, the field, and a 6 px gap on either side of the list.
    host.post("height", 2 + PAD + HEADER + 6 + rows * ROW + Math.max(rows - 1, 0) * GAP + 6 + ROW + PAD);
  });

  const add = () => {
    const text = draft().trim();
    if (!text) return;
    save([...items(), { id: Date.now(), text, done: false }]);
    draft.set("");
  };
  const flip = (id: number) => save(items().map((i) => (i.id === id ? { ...i, done: !i.done } : i)));
  const setShowDone = (on: boolean) => {
    showDone.set(on);
    Storage.setItem("showDone", String(on));
  };

  return (
    <View style={{ flex: 1, padding: PAD, gap: 6 }}>
      <View style={{ height: HEADER, flexDirection: "row", alignItems: "center", gap: 6 }}>
        <View style={{ flex: 1 }}>
          <Label text={settings().title || "Today"} variant="caption" />
        </View>
        <Label text="Done" variant="caption" />
        <Toggle value={showDone()} onChange={({ value }) => setShowDone(value)} />
      </View>
      <Scroll style={{ flex: 1 }}>
        <View style={{ gap: GAP }}>
          <Each of={shown()} key={(i) => i.id}>
            {(item) => (
              <Row
                title={item().text}
                status={item().done ? "good" : ""}
                detail={item().done ? "done" : ""}
                onPress={() => flip(item().id)}
              />
            )}
          </Each>
        </View>
      </Scroll>
      <Input
        value={draft()}
        placeholder="Add an item"
        onChange={({ value }) => draft.set(value)}
        onSubmit={add}
        style={{ height: ROW, paddingHorizontal: 8, fontSize: 12, borderRadius: 6, color: token("card-text"), backgroundColor: token("card-control-hover") }}
      />
    </View>
  );
}
