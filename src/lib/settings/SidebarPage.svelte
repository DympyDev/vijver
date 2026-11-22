<!-- Settings → Appearance → Sidebar: every widget with a show/hide toggle, its place in
     the top stack, and its own settings (declared in src/lib/cards/widgets.ts, saved
     under [widgets.<name>] in config.toml). Shown widgets come first in sidebar order. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { config } from "$lib/services";
  import { WIDGETS, setWidgetSetting, widgetInfo, widgetSettings, type WidgetValue } from "$lib/cards/widgets";
  import Icon from "$lib/ui/Icon.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import WidgetField from "./WidgetField.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";

  const cards = $derived(config.value?.sidebar.cards ?? []);
  const rows = $derived([
    ...cards.filter((c) => widgetInfo(c)).map((c) => ({ info: widgetInfo(c)!, on: true })),
    ...WIDGETS.filter((w) => !cards.includes(w.name)).map((info) => ({ info, on: false })),
  ]);
  const shownCount = $derived(rows.filter((r) => r.on).length);

  function setCards(next: string[]) {
    // Keep names this version doesn't know (a newer widget, say) where they were.
    const unknown = cards.filter((c) => !widgetInfo(c));
    call("config_set", { key: "sidebar.cards", value: [...next, ...unknown] }).catch(console.warn);
  }
  const visible = () => rows.filter((r) => r.on).map((r) => r.info.name);
  function show(name: string, on: boolean) {
    const v = visible();
    setCards(on ? [...v, name] : v.filter((c) => c !== name));
  }
  function move(name: string, by: number) {
    const v = visible();
    const i = v.indexOf(name);
    const j = i + by;
    if (i < 0 || j < 0 || j >= v.length) return;
    [v[i], v[j]] = [v[j], v[i]];
    setCards(v);
  }

  let open = $state("");
  const set = (name: string, key: string, value: WidgetValue) =>
    setWidgetSetting(name, key, value).catch(console.warn);
</script>

<div class="page">
  <div class="row static">
    <div class="head">
      <span class="title">Expanded when Vijver starts</span>
      <Toggle
        checked={config.value?.sidebar.expanded ?? true}
        label="Expanded when Vijver starts"
        onchange={(v) => call("config_set", { key: "sidebar.expanded", value: v }).catch(console.warn)}
      />
    </div>
  </div>

  <p class="hint">Widgets in the top of the sidebar, in order. Each one's settings are under its arrow.</p>

  {#each rows as { info, on }, i (info.name)}
    {@const expanded = open === info.name}
    {@const values = widgetSettings(info.name)}
    <div class="row" class:off={!on} class:expanded>
      <div class="head">
        <button
          class="title expand"
          disabled={!info.settings.length}
          aria-expanded={info.settings.length ? expanded : undefined}
          onclick={() => (open = expanded ? "" : info.name)}
        >
          {info.title}
        </button>
        {#if on}
          <button class="icon" aria-label="Move {info.title} up" disabled={i === 0} onclick={() => move(info.name, -1)}>
            <Icon src={chevron} width={16} height={16} rotate={180} />
          </button>
          <button class="icon" aria-label="Move {info.title} down" disabled={i === shownCount - 1} onclick={() => move(info.name, 1)}>
            <Icon src={chevron} width={16} height={16} />
          </button>
        {/if}
        <Toggle checked={on} label="Show {info.title}" onchange={(v) => show(info.name, v)} />
        {#if info.settings.length}
          <button
            class="icon chevron"
            aria-label="{info.title} settings"
            aria-expanded={expanded}
            style:rotate={expanded ? "180deg" : "0deg"}
            onclick={() => (open = expanded ? "" : info.name)}
          >
            <Icon src={chevron} width={16} height={16} />
          </button>
        {/if}
      </div>
      {#if info.settings.length}
        <div class="content" class:open={expanded}>
          <div class="inner">
            <div class="pad">
              <p class="description">{info.description}</p>
              {#each info.settings as s (s.key)}
                <WidgetField setting={s} value={values[s.key]} onchange={(v) => set(info.name, s.key, v)} />
              {/each}
            </div>
          </div>
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .page {
    padding: 0 30px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .hint {
    margin: 10px 4px 2px;
    font-size: 12px;
    line-height: 17px;
    opacity: 0.55;
  }
  .row {
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--accordion-row);
    overflow: hidden;
    transition: border-radius 240ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .row.expanded {
    border-radius: calc(var(--panel-radius, 8px) * 2);
  }
  .head {
    height: 50px;
    padding: 0 12px 0 20px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .static .head {
    padding-right: 20px;
  }
  .title {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    text-align: left;
    font-size: 15px;
    color: var(--text);
    opacity: 0.85;
  }
  .expand:not(:disabled) {
    cursor: pointer;
  }
  .off .title {
    opacity: 0.45;
  }
  .icon {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: calc(var(--panel-radius, 8px));
    display: grid;
    place-items: center;
    color: var(--text);
    opacity: 0.7;
  }
  .icon:hover:not(:disabled) {
    background: var(--control-hover);
    opacity: 1;
  }
  .icon:disabled {
    opacity: 0.2;
  }
  .chevron {
    margin-left: 4px;
    transition: rotate 220ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .content {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 240ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .content.open {
    grid-template-rows: 1fr;
  }
  .inner {
    min-height: 0;
    overflow: hidden;
  }
  .pad {
    padding: 0 20px 14px;
    display: flex;
    flex-direction: column;
  }
  .description {
    margin: 0 0 6px;
    font-size: 12px;
    line-height: 17px;
    opacity: 0.55;
  }
</style>
