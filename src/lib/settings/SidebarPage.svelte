<!-- Settings → Appearance → Sidebar: every widget with a show/hide toggle, its place
     (top or bottom stack, and the order), whether it stays while collapsed, and its own
     settings (declared in src/lib/cards/widgets.ts, saved under [widgets.<name>] in
     config.toml). Shown widgets come first in sidebar order: top, then bottom. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { config } from "$lib/services";
  import { allWidgets, setWidgetSetting, widgetInfo, widgetSettings, type WidgetSetting, type WidgetValue } from "$lib/cards/widgets";
  import { pluginUpdates, plugins, widgetOffer, type Inspection, type WidgetOffer } from "$lib/services";
  import { tick, untrack } from "svelte";
  import { picking } from "./picking";
  import Icon from "$lib/ui/Icon.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import WidgetField from "./WidgetField.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";

  type Place = "top" | "bottom" | null;
  const cards = $derived(config.value?.sidebar.cards ?? []);
  const bottomCards = $derived(config.value?.sidebar.bottom ?? []);
  const hideCollapsed = $derived(config.value?.sidebar.hide_collapsed ?? []);
  // Known widgets in each stack; a name in both shows in the top one (as the sidebar does).
  const top = $derived(cards.filter((c, i) => widgetInfo(c) && cards.indexOf(c) === i));
  const bottom = $derived(bottomCards.filter((c, i) => widgetInfo(c) && !top.includes(c) && bottomCards.indexOf(c) === i));
  const rows = $derived([
    ...top.map((c) => ({ info: widgetInfo(c)!, place: "top" as Place })),
    ...bottom.map((c) => ({ info: widgetInfo(c)!, place: "bottom" as Place })),
    ...allWidgets()
      .filter((w) => !top.includes(w.name) && !bottom.includes(w.name))
      .map((info) => ({ info, place: null as Place })),
  ]);
  const shownCount = $derived(top.length + bottom.length);
  const GROUP = { top: "Top of the sidebar", bottom: "Bottom of the sidebar, above the controls", off: "Not shown" };

  // Writes only the lists that changed, keeping names this version doesn't know (a newer
  // widget, say) where they were.
  function setStacks(nextTop: string[], nextBottom: string[]) {
    const save = (key: string, current: string[], known: string[], next: string[]) => {
      const value = [...next, ...current.filter((c) => !widgetInfo(c))];
      if (JSON.stringify(known) !== JSON.stringify(next)) call("config_set", { key, value }).catch(console.warn);
    };
    save("sidebar.cards", cards, top, nextTop);
    save("sidebar.bottom", bottomCards, bottom, nextBottom);
  }
  function show(name: string, on: boolean) {
    if (on) setStacks([...top, name], bottom);
    else setStacks(top.filter((c) => c !== name), bottom.filter((c) => c !== name));
  }
  // Up and down run through both stacks: down from the last top widget moves it to the
  // start of the bottom stack, and up from the first bottom one back.
  const DIVIDER = "";
  function move(name: string, by: number) {
    const all = [...top, DIVIDER, ...bottom];
    const i = all.indexOf(name);
    const j = i + by;
    if (i < 0 || j < 0 || j >= all.length) return;
    [all[i], all[j]] = [all[j], all[i]];
    const d = all.indexOf(DIVIDER);
    setStacks(all.slice(0, d), all.slice(d + 1));
  }
  function setPlace(name: string, place: string) {
    const t = top.filter((c) => c !== name);
    const b = bottom.filter((c) => c !== name);
    if (place === "bottom") setStacks(t, [...b, name]);
    else setStacks([...t, name], b);
  }
  function setFold(name: string, hide: boolean) {
    const others = hideCollapsed.filter((c) => c !== name);
    call("config_set", { key: "sidebar.hide_collapsed", value: hide ? [...others, name] : others }).catch(console.warn);
  }
  const PLACE: WidgetSetting = {
    key: "place",
    label: "Place",
    kind: "choice",
    default: "top",
    options: [
      { value: "top", label: "Top" },
      { value: "bottom", label: "Bottom" },
    ],
  };
  const COLLAPSED: WidgetSetting = {
    key: "collapsed",
    label: "When collapsed",
    note: "Hide folds it away while the sidebar is collapsed.",
    kind: "choice",
    default: "show",
    options: [
      { value: "show", label: "Show" },
      { value: "hide", label: "Hide" },
    ],
  };

  const broken = $derived((plugins.value?.widgets ?? []).filter((w) => w.error));

  // ---- installing from a .zip (src-tauri/src/services/plugin_install.rs) ----
  let inspection = $state<Inspection | null>(null);
  let panel = $state<HTMLElement>();
  /** Show a widget to install (replacing one shown before) and bring it into view. */
  function offer(next: Inspection | null, message = "") {
    if (inspection && inspection.token !== next?.token) call("plugin_zip_cancel", { token: inspection.token }).catch(() => {});
    inspection = next;
    installMessage = message;
    tick().then(() => (panel ?? messageEl)?.scrollIntoView({ behavior: "smooth", block: "nearest" }));
  }
  let messageEl = $state<HTMLElement>();

  // A .zip dropped on a sidebar or on Settings: taken once, here.
  let seenOffer = -1;
  $effect(() => {
    const o = widgetOffer.value;
    if (!o || o.revision === seenOffer) return;
    seenOffer = o.revision;
    if (!o.inspection && !o.error) return;
    untrack(() =>
      call<WidgetOffer | null>("plugin_offer_take")
        .then((taken) => taken && offer(taken.inspection, taken.error ?? ""))
        .catch(console.warn),
    );
  });

  // ---- updates (src-tauri/src/services/plugin_updates.rs) ----
  const updates = $derived(pluginUpdates.value);
  const updatable = $derived((plugins.value?.widgets ?? []).some((w) => w.updates && !w.error));
  let downloading = $state("");
  async function getUpdate(id: string) {
    downloading = id;
    try {
      offer(await call<Inspection>("plugin_update_download", { id }));
    } catch (e) {
      offer(null, String(e));
    } finally {
      downloading = "";
    }
  }
  const checkedAgo = $derived.by(() => {
    const t = updates?.checked;
    if (!t) return "not checked yet";
    const min = Math.round((Date.now() / 1000 - t) / 60);
    return min < 1 ? "checked just now" : min < 60 ? `checked ${min} min ago` : min < 60 * 24 ? `checked ${Math.round(min / 60)} h ago` : "checked over a day ago";
  });
  let installMessage = $state("");
  let installing = $state(false);
  async function pickZip() {
    installMessage = "";
    picking.active = true;
    try {
      const path = await call<string | null>("plugin_pick_zip");
      if (!path) return;
      offer(await call<Inspection>("plugin_zip_inspect", { path }));
    } catch (e) {
      installMessage = `Can't install this: ${String(e)}`;
    } finally {
      picking.active = false;
    }
  }
  async function install() {
    if (!inspection) return;
    installing = true;
    try {
      await call("plugin_zip_install", { token: inspection.token });
      installMessage = inspection.replaces
        ? `Updated ${inspection.name}.`
        : `Installed ${inspection.name}. Turn it on in the list above.`;
      inspection = null;
    } catch (e) {
      installMessage = String(e);
    } finally {
      installing = false;
    }
  }
  function cancelInstall() {
    if (inspection) call("plugin_zip_cancel", { token: inspection.token }).catch(() => {});
    inspection = null;
  }
  const size = (b: number) => (b > 1024 * 1024 ? `${(b / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`);

  // ---- removing (to the Recycle Bin), after a second click ----
  let confirmRemove = $state("");
  async function remove(id: string) {
    if (confirmRemove !== id) {
      confirmRemove = id;
      setTimeout(() => confirmRemove === id && (confirmRemove = ""), 3000);
      return;
    }
    confirmRemove = "";
    try {
      await call("plugin_remove", { id });
    } catch (e) {
      installMessage = String(e);
    }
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

  <div class="row static">
    <div class="head">
      <span class="title">Show on</span>
      <span class="choice" role="radiogroup" aria-label="Screens with a sidebar">
        {#each [{ value: "all", label: "All screens" }, { value: "primary", label: "Main screen only" }] as o (o.value)}
          {@const on = (config.value?.sidebar.screens ?? "all") === o.value}
          <button role="radio" aria-checked={on} class:on onclick={() => call("config_set", { key: "sidebar.screens", value: o.value }).catch(console.warn)}>
            {o.label}
          </button>
        {/each}
      </span>
    </div>
  </div>

  <p class="hint">Widgets in the sidebar, in order. Where each one goes and its settings are under its arrow.</p>

  {#each rows as { info, place }, i (info.name)}
    {@const expanded = open === info.name}
    {@const values = widgetSettings(info.name)}
    {@const on = place !== null}
    {#if i === 0 || rows[i - 1].place !== place}
      <p class="group">{GROUP[place ?? "off"]}</p>
    {/if}
    <div class="row" class:off={!on} class:expanded>
      <div class="head">
        <button class="title expand" aria-expanded={expanded} onclick={() => (open = expanded ? "" : info.name)}>
          {info.title}
          {#if info.plugin}<span class="tag" title="From the widgets folder ({info.plugin.folder})">Third-party</span>{/if}
          {#if info.plugin?.consent === "pending"}<span class="tag pending">Needs permission</span>{/if}
          {#if info.plugin && updates?.available[info.name]}<span class="tag update">Update {updates.available[info.name].version}</span>{/if}
        </button>
        {#if on}
          <button class="icon" aria-label="Move {info.title} up" disabled={i === 0} onclick={() => move(info.name, -1)}>
            <Icon src={chevron} width={16} height={16} rotate={180} />
          </button>
          <!-- The last top widget can still go down, into the bottom stack. -->
          <button
            class="icon"
            aria-label="Move {info.title} down"
            disabled={i === shownCount - 1 && place === "bottom"}
            onclick={() => move(info.name, 1)}
          >
            <Icon src={chevron} width={16} height={16} />
          </button>
        {/if}
        <Toggle checked={on} label="Show {info.title}" onchange={(v) => show(info.name, v)} />
        <button
          class="icon chevron"
          aria-label="{info.title} settings"
          aria-expanded={expanded}
          style:rotate={expanded ? "180deg" : "0deg"}
          onclick={() => (open = expanded ? "" : info.name)}
        >
          <Icon src={chevron} width={16} height={16} />
        </button>
      </div>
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
            {#if on}
              <WidgetField setting={PLACE} value={place ?? "top"} onchange={(v) => setPlace(info.name, String(v))} />
            {/if}
            <WidgetField
              setting={COLLAPSED}
              value={hideCollapsed.includes(info.name) ? "hide" : "show"}
              onchange={(v) => setFold(info.name, v === "hide")}
            />
            {#each info.settings as s (s.key)}
              <WidgetField setting={s} value={values[s.key]} onchange={(v) => set(info.name, s.key, v)} />
            {/each}
            {#if info.plugin && updates?.available[info.name]}
              {@const u = updates.available[info.name]}
              <div class="consent update">
                <div class="text">
                  <span class="label">Version {u.version} is available{info.plugin.version ? ` (you have ${info.plugin.version})` : ""}</span>
                  {#if u.notes}<span class="note">{u.notes}</span>{/if}
                </div>
                <button class="small primary" disabled={downloading === info.name} onclick={() => getUpdate(info.name)}>
                  {downloading === info.name ? "Downloading…" : "Update"}
                </button>
              </div>
            {:else if info.plugin && updates?.errors[info.name]}
              <p class="note update-error">Couldn't check for updates: {updates.errors[info.name]}</p>
            {/if}
            {#if info.plugin}
              <div class="remove-row">
                <button class="small danger" onclick={() => remove(info.name)}>
                  {confirmRemove === info.name ? "Click again to remove" : "Remove widget"}
                </button>
                <span class="note">Moves its folder to the Recycle Bin; its settings and data stay.</span>
              </div>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {/each}

  <div class="third-party">
    <p class="hint">
      Third-party widgets are folders with a widget.json in the widgets folder. They run sandboxed and can only use what
      Vijver offers them. To install one, pick its .zip below or drop it on the sidebar or here.
    </p>
    {#each broken as w (w.folder)}
      <p class="broken">
        <strong>{w.folder}</strong>: {w.error}
        <button class="link" onclick={() => remove(w.id)}>{confirmRemove === w.id ? "click again to remove" : "remove"}</button>
      </p>
    {/each}

    {#if inspection}
      {@const p = inspection.permissions}
      <div class="inspection" bind:this={panel}>
        <div class="what">
          <strong>{inspection.name}</strong>
          <span class="note">
            {[inspection.version && `version ${inspection.version}`, inspection.author && `by ${inspection.author}`].filter(Boolean).join(", ")}
            · {inspection.files} files, {size(inspection.bytes)}
          </span>
          {#if inspection.description}<span class="note">{inspection.description}</span>{/if}
          <span class="note strong">
            {inspection.replaces ? `Replaces the installed ${inspection.replaces}; its settings and data stay.` : "New widget."}
          </span>
          {#if p.fetch.length || p.exec.length || p.backend || p.open}
            <span class="note">It will ask to:</span>
            {#if p.fetch.length}<span class="note">· connect to {p.fetch.join(", ")}</span>{/if}
            {#if p.exec.length}<span class="note">· run {p.exec.join(", ")}, with any arguments</span>{/if}
            {#if p.backend}<span class="note">· keep running <code>{[p.backend.program, ...p.backend.args].join(" ")}</code> in the background</span>{/if}
            {#if p.open}<span class="note">· open links in your browser</span>{/if}
            {#if p.fetch.length || p.exec.length || p.backend}
              <span class="note">{inspection.permissionsChanged ? "These changed since the installed version, so it waits for your OK again." : "You'll be asked to allow these before it can use them."}</span>
            {/if}
          {:else}
            <span class="note">It doesn't ask for any permissions.</span>
          {/if}
        </div>
        <div class="buttons">
          <button class="small primary" disabled={installing} onclick={install}>{inspection.replaces ? "Update" : "Install"}</button>
          <button class="small" onclick={cancelInstall}>Cancel</button>
        </div>
      </div>
    {/if}
    {#if installMessage}<p class="install-message" bind:this={messageEl}>{installMessage}</p>{/if}

    <div class="footer-buttons">
      <button class="folder" onclick={pickZip}>Install from .zip…</button>
      <button class="folder" onclick={() => call("plugins_open_folder").catch(console.warn)}>Widgets folder</button>
      {#if updatable}
        <button class="folder" disabled={updates?.checking} onclick={() => call("plugin_updates_check").catch(console.warn)}>
          {updates?.checking ? "Checking…" : "Check for updates"}
        </button>
        <span class="checked">{checkedAgo}</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .page {
    padding: 0 30px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .group {
    margin: 8px 4px 0;
    font-size: 12px;
    font-weight: 600;
    opacity: 0.7;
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
  .tag.update {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    opacity: 1;
  }
  .consent.update {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .update-error {
    margin: 0 0 8px;
    font-size: 12px;
    opacity: 0.7;
  }
  .checked {
    white-space: nowrap;
    align-self: center;
    font-size: 12px;
    opacity: 0.55;
  }
  .tag.pending {
    background: var(--status-warning);
    color: var(--on-status);
    opacity: 1;
  }
  .consent {
    margin: 4px 0 8px;
    padding: 10px 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: color-mix(in srgb, var(--status-warning) 14%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--status-warning) 40%, transparent);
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
    color: var(--status-danger);
  }
  .choice {
    display: flex;
    gap: 3px;
    padding: 3px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: var(--accordion-row);
  }
  .choice button {
    height: 28px;
    padding: 0 12px;
    border-radius: calc(var(--panel-radius, 8px) * 0.875);
    color: var(--text);
    font-size: 13px;
    opacity: 0.7;
  }
  .choice button.on {
    background: var(--select-fill);
    opacity: 1;
  }
  .footer-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
  }
  .remove-row {
    margin-top: 8px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .remove-row .note,
  .inspection .note {
    font-size: 12px;
    line-height: 16px;
    opacity: 0.6;
  }
  .small.danger {
    color: var(--status-danger);
  }
  .link {
    margin-left: 6px;
    color: inherit;
    text-decoration: underline;
    font-size: 12px;
    opacity: 0.85;
  }
  .inspection {
    align-self: stretch;
    padding: 12px 14px;
    display: flex;
    gap: 12px;
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--accordion-row);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .inspection .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 14px;
  }
  .inspection .note.strong {
    opacity: 0.85;
  }
  .inspection code {
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .inspection .buttons {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .install-message {
    margin: 0 4px;
    font-size: 12px;
    opacity: 0.8;
  }
  .folder {
    white-space: nowrap;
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
