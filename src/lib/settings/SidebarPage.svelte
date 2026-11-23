<!-- Settings → Appearance → Sidebar: every widget with a show/hide toggle, its place in
     the top stack, and its own settings (declared in src/lib/cards/widgets.ts, saved
     under [widgets.<name>] in config.toml). Shown widgets come first in sidebar order. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { config } from "$lib/services";
  import { allWidgets, setWidgetSetting, widgetInfo, widgetSettings, type WidgetInfo, type WidgetValue } from "$lib/cards/widgets";
  import { plugins } from "$lib/services";
  import Icon from "$lib/ui/Icon.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import WidgetField from "./WidgetField.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";

  const cards = $derived(config.value?.sidebar.cards ?? []);
  const rows = $derived([
    ...cards.filter((c) => widgetInfo(c)).map((c) => ({ info: widgetInfo(c)!, on: true })),
    ...allWidgets()
      .filter((w) => !cards.includes(w.name))
      .map((info) => ({ info, on: false })),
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

  const broken = $derived((plugins.value?.widgets ?? []).filter((w) => w.error));
  /** Has something under its arrow: settings, or permissions to review. */
  const expandable = (info: WidgetInfo) => info.settings.length > 0 || (!!info.plugin && info.plugin.consent !== "none");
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
          disabled={!expandable(info)}
          aria-expanded={expandable(info) ? expanded : undefined}
          onclick={() => (open = expanded ? "" : info.name)}
        >
          {info.title}
          {#if info.plugin}<span class="tag" title="From the widgets folder ({info.plugin.folder})">Third-party</span>{/if}
          {#if info.plugin?.consent === "pending"}<span class="tag pending">Needs permission</span>{/if}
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
        {#if expandable(info)}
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
      {#if expandable(info)}
        <div class="content" class:open={expanded}>
          <div class="inner">
            <div class="pad">
              <p class="description">
                {info.description}
                {#if info.plugin}
                  <span class="by">{[info.plugin.author && `by ${info.plugin.author}`, info.plugin.version && `version ${info.plugin.version}`].filter(Boolean).join(", ")}</span>
                {/if}
              </p>
              {#if info.plugin && info.plugin.consent !== "none"}
                {@const p = info.plugin}
                <div class="consent" class:granted={p.consent === "granted"}>
                  <div class="text">
                    <span class="label">{p.consent === "granted" ? "Allowed" : "This widget asks to"}</span>
                    {#if p.permissions.fetch.length}<span class="note">connect to {p.permissions.fetch.join(", ")}</span>{/if}
                    {#if p.permissions.exec.length}<span class="note">run {p.permissions.exec.join(", ")}, with any arguments, as you</span>{/if}
                    {#if p.permissions.backend}<span class="note">keep running <code>{[p.permissions.backend.program, ...p.permissions.backend.args].join(" ")}</code> in the background while it's shown, as you</span>{/if}
                  </div>
                  {#if p.consent === "granted"}
                    <button class="small" onclick={() => call("plugin_consent", { id: p.id, allow: false }).catch(console.warn)}>Withdraw</button>
                  {:else}
                    <button class="small primary" onclick={() => call("plugin_consent", { id: p.id, allow: true }).catch(console.warn)}>Allow</button>
                  {/if}
                </div>
              {/if}
              {#each info.settings as s (s.key)}
                <WidgetField setting={s} value={values[s.key]} onchange={(v) => set(info.name, s.key, v)} />
              {/each}
            </div>
          </div>
        </div>
      {/if}
    </div>
  {/each}

  <div class="third-party">
    <p class="hint">
      Third-party widgets are folders with a widget.json in the widgets folder. They run sandboxed and can only use what
      Vijver offers them.
    </p>
    {#each broken as w (w.folder)}
      <p class="broken"><strong>{w.folder}</strong>: {w.error}</p>
    {/each}
    <button class="folder" onclick={() => call("plugins_open_folder").catch(console.warn)}>Widgets folder</button>
  </div>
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
  .tag {
    margin-left: 8px;
    padding: 1px 6px;
    border-radius: 6px;
    background: var(--select-fill);
    font-size: 11px;
    opacity: 0.8;
  }
  .tag.pending {
    background: #ffdc67;
    color: #2b2410;
    opacity: 1;
  }
  .consent {
    margin: 4px 0 8px;
    padding: 10px 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: color-mix(in srgb, #ffdc67 14%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, #ffdc67 40%, transparent);
  }
  .consent.granted {
    background: var(--accordion-row);
    box-shadow: none;
  }
  .consent .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .consent .label {
    font-size: 13px;
    font-weight: 500;
  }
  .consent code {
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .consent .note {
    font-size: 12px;
    line-height: 16px;
    opacity: 0.7;
    overflow-wrap: anywhere;
  }
  .small {
    height: 28px;
    padding: 0 12px;
    flex: none;
    border-radius: var(--panel-radius, 8px);
    background: var(--accordion-row);
    color: var(--text);
    font-size: 12px;
  }
  .small.primary {
    background: var(--accent);
    color: var(--on-accent, #1a1a1a);
    font-weight: 600;
  }
  .by {
    display: block;
    margin-top: 2px;
  }
  .third-party {
    margin-top: 6px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .third-party .hint {
    margin: 0 4px;
  }
  .broken {
    margin: 0 4px;
    font-size: 12px;
    line-height: 17px;
    color: #fd8a80;
  }
  .folder {
    height: 32px;
    margin: 2px 0 4px;
    padding: 0 14px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: var(--accordion-row);
    color: var(--text);
    font-size: 13px;
  }
  .folder:hover {
    background: var(--control-hover);
  }
  .description {
    margin: 0 0 6px;
    font-size: 12px;
    line-height: 17px;
    opacity: 0.55;
  }
</style>
