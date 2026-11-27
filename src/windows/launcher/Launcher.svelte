<!-- Vijver's launcher (Pond ships Vicinae for this): a search field, results in sections,
     a footer with the primary action. Apps come from shell:AppsFolder; ranking is fuzzy
     match + frecency. Built-ins: calculator, system/session commands, themes, web search.
     Keys: ↑/↓ (or Ctrl+P/N, Ctrl+K/J) move, Enter runs, Escape clears then closes. -->
<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";
  import { call } from "$lib/bridge";
  import { appIcon } from "$lib/icons.svelte";
  import { config, launcher, theme } from "$lib/services";
  import { themeTokens, useTheme } from "$lib/theme/apply.svelte";
  import { boost, scoreAll, type Use } from "$lib/launcher/fuzzy";
  import { calculate, formatNumber } from "$lib/launcher/calc";
  import searchIcon from "../../assets/pond/search.svg";
  import lockIcon from "../../assets/pond/lock.svg";
  import sleepIcon from "../../assets/pond/settings/sleep.svg";
  import restartIcon from "../../assets/pond/settings/restart.svg";
  import powerIcon from "../../assets/pond/settings/power.svg";
  import systemIcon from "../../assets/pond/settings/system.svg";
  import appearanceIcon from "../../assets/pond/settings/appearance.svg";
  import settingsIcon from "../../assets/pond/settings.svg";
  import collapseIcon from "../../assets/pond/navigation/collapse.svg";

  useTheme();

  type App = { id: string; name: string; iconKey: string };
  type Item = {
    id: string;
    title: string;
    subtitle?: string;
    kind: "Application" | "Command" | "Calculator" | "Web search";
    iconKey?: string;
    glyph?: string;
    keywords?: string;
    /** Destructive: Enter asks once more. */
    confirm?: string;
    run: () => unknown;
  };
  type Section = { title: string; items: Item[] };

  let apps = $state<App[]>([]);
  let history = $state<Record<string, Use>>({});
  let query = $state("");
  let selected = $state(0);
  let confirming = $state<string | null>(null);
  let input: HTMLInputElement;
  let list: HTMLDivElement;

  const hide = (restoreFocus = true) => call("launcher_hide", { restoreFocus }).catch(console.warn);
  // History keys: apps by parsing name (what launcher_launch records), commands by item id.
  const useOf = (item: Item) => history[item.id.startsWith("app:") ? item.id.slice(4) : item.id];
  const record = (id: string) => call("launcher_record", { id }).catch(() => {});

  // Fresh state each time the launcher opens.
  $effect(() => {
    if (!launcher.value?.open) return;
    void launcher.value.revision;
    query = "";
    selected = 0;
    confirming = null;
    call<App[]>("launcher_apps").then((a) => (apps = a));
    call<Record<string, Use>>("launcher_history").then((h) => (history = h));
    requestAnimationFrame(() => input?.focus());
  });

  const commands = $derived.by((): Item[] => {
    const sys = (id: string, title: string, glyph: string, action: string, confirm?: string, keywords = ""): Item => ({
      id: `cmd:${id}`, title, kind: "Command", glyph, confirm, keywords,
      run: () => call("system_action", { action }),
    });
    const themeItems: Item[] = (theme.value?.available ?? []).map((t) => ({
      id: `theme:${t.id}`, title: `Theme: ${t.label}`, kind: "Command" as const, glyph: appearanceIcon,
      subtitle: t.id === theme.value?.id ? "Current theme" : undefined, keywords: "appearance colours colors",
      run: () => call("theme_set", { id: t.id }),
    }));
    return [
      sys("lock", "Lock screen", lockIcon, "lock", undefined, "lock"),
      sys("sleep", "Sleep", sleepIcon, "sleep", undefined, "suspend"),
      sys("restart", "Restart", restartIcon, "restart", "Press ↵ again to restart", "reboot"),
      sys("shutdown", "Shut down", powerIcon, "shutdown", "Press ↵ again to shut down", "power off"),
      sys("signout", "Sign out", powerIcon, "signout", "Press ↵ again to sign out", "log out logoff"),
      { id: "cmd:sidebar", title: "Toggle sidebar", kind: "Command", glyph: collapseIcon, keywords: "collapse expand", run: () => call("sidebar_toggle") },
      { id: "cmd:config", title: "Open Vijver config", kind: "Command", glyph: settingsIcon, keywords: "settings preferences toml", run: () => call("open_config") },
      { id: "cmd:winsettings", title: "Windows Settings", kind: "Command", glyph: systemIcon, keywords: "control panel", run: () => call("open_settings", { page: "" }) },
      ...themeItems,
    ];
  });

  const appItems = $derived(
    apps.map((a): Item => ({
      id: `app:${a.id}`, title: a.name, kind: "Application", iconKey: a.iconKey,
      run: () => call("launcher_launch", { id: a.id }).then(() => hide(false)),
    })),
  );

  const sections = $derived.by((): Section[] => {
    const q = query.trim();
    const all = [...appItems, ...commands];
    if (!q) {
      const recent = all
        .filter((i) => useOf(i))
        .sort((a, b) => boost(useOf(b)) - boost(useOf(a)))
        .slice(0, 5);
      return [
        { title: "Recent", items: recent },
        { title: "Applications", items: appItems },
        { title: "Commands", items: commands },
      ].filter((s) => s.items.length);
    }
    const out: Section[] = [];
    const value = calculate(q);
    if (value !== null) {
      const text = formatNumber(value);
      out.push({
        title: "Calculator",
        items: [{
          id: "calc", title: text, subtitle: `${q} =`, kind: "Calculator", glyph: undefined,
          run: () => navigator.clipboard.writeText(text).then(() => hide()),
        }],
      });
    }
    const results = all
      .map((item) => {
        const s = scoreAll(q, item.title, item.keywords);
        return { item, s: s < 0 ? -1 : s + boost(useOf(item)) };
      })
      .filter((r) => r.s >= 0)
      .sort((a, b) => b.s - a.s)
      .slice(0, 50)
      .map((r) => r.item);
    if (results.length) out.push({ title: "Results", items: results });
    const url = (config.value?.launcher.search_url ?? "https://www.google.com/search?q={query}").replace("{query}", encodeURIComponent(q));
    out.push({
      title: "Web",
      items: [{
        id: "web", title: `Search the web for “${q}”`, kind: "Web search", glyph: searchIcon,
        run: () => call("open_url", { url }).then(() => hide(false)),
      }],
    });
    return out;
  });

  const flat = $derived(sections.flatMap((s) => s.items));
  const current = $derived(flat[Math.min(selected, flat.length - 1)]);

  $effect(() => {
    void query;
    selected = 0;
    confirming = null;
  });

  async function run(item: Item | undefined) {
    if (!item) return;
    if (item.confirm && confirming !== item.id) {
      confirming = item.id;
      return;
    }
    if (item.kind === "Command") record(item.id);
    try {
      await item.run();
    } finally {
      if (item.kind === "Command") hide(!item.id.startsWith("cmd:lock") && !item.id.startsWith("cmd:sleep"));
    }
  }

  function move(delta: number) {
    if (!flat.length) return;
    selected = (selected + delta + flat.length) % flat.length;
    confirming = null;
    requestAnimationFrame(() => list?.querySelector(".item.on")?.scrollIntoView({ block: "nearest" }));
  }

  function onkeydown(e: KeyboardEvent) {
    const ctrl = e.ctrlKey && !e.altKey;
    if (e.key === "ArrowDown" || (ctrl && (e.key === "n" || e.key === "j"))) move(1);
    else if (e.key === "ArrowUp" || (ctrl && (e.key === "p" || e.key === "k"))) move(-1);
    else if (e.key === "PageDown") move(8);
    else if (e.key === "PageUp") move(-8);
    else if (e.key === "Enter") run(current);
    else if (e.key === "Escape") {
      if (query) query = "";
      else hide();
    } else return;
    e.preventDefault();
  }

  const t = $derived(theme.value);
  const gradient = $derived.by(() => {
    const g = themeTokens.value["panel-gradient"];
    return g && g !== "none" ? String(g) : null;
  });
</script>

<svelte:window onblur={() => hide()} {onkeydown} />

<div class="launcher" class:translucent={t?.translucent} style:background={gradient ?? "var(--panel-surface)"}>
  <header>
    <span class="search-glyph"><Icon src={searchIcon} width={18} height={18} /></span>
    <input
      bind:this={input}
      bind:value={query}
      placeholder="Search for apps and commands…"
      spellcheck="false"
      autocomplete="off"
    />
  </header>

  <div class="list" bind:this={list}>
    {#each sections as section (section.title)}
      <div class="section">{section.title}</div>
      {#each section.items as item (section.title + item.id)}
        {@const index = flat.indexOf(item)}
        {@const icon = item.iconKey ? appIcon(item.iconKey) : null}
        <button
          class="item"
          class:on={index === selected}
          onpointermove={(e) => {
            // Only real mouse movement selects (not the window appearing under a still cursor).
            if ((e.movementX || e.movementY) && index !== selected) {
              selected = index;
              confirming = null;
            }
          }}
          onclick={() => run(item)}
        >
          <span class="icon">
            {#if icon}
              <img src={icon.url} alt="" draggable="false" />
            {:else if item.glyph}
              <Icon src={item.glyph} width={16} height={16} />
            {:else if item.kind === "Calculator"}
              <span class="eq">=</span>
            {:else}
              <span class="letter">{item.title[0]?.toUpperCase()}</span>
            {/if}
          </span>
          <span class="title">{item.title}</span>
          {#if item.subtitle}<span class="subtitle">{item.subtitle}</span>{/if}
          <span class="kind">{item.kind}</span>
        </button>
      {/each}
    {:else}
      <p class="empty">No results</p>
    {/each}
  </div>

  <footer>
    <span class="brand">Vijver</span>
    {#if current}
      <span class="action" class:warn={confirming === current.id}>
        {#if confirming === current.id}
          {current.confirm}
        {:else}
          {current.kind === "Application" ? "Open" : current.kind === "Calculator" ? "Copy result" : current.kind === "Web search" ? "Search" : "Run"}
        {/if}
        <kbd>↵</kbd>
      </span>
    {/if}
  </footer>
</div>

<style>
  .launcher {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--panel-border);
    color: var(--text);
    overflow: hidden;
  }
  .launcher:not(.translucent) {
    background-color: var(--panel-surface);
  }
  header {
    position: relative;
    flex: none;
    height: 56px;
    border-bottom: 1px solid var(--outline);
  }
  .search-glyph {
    position: absolute;
    left: 20px;
    top: 19px;
    opacity: 0.5;
  }
  input {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 0 20px 0 50px;
    font: 400 17px var(--font-ui);
    color: var(--text);
    caret-color: var(--accent);
    user-select: text;
  }
  input::placeholder {
    color: var(--text);
    opacity: 0.4;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 6px 8px 8px;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--panel-text) 15%, transparent) transparent;
  }
  .section {
    padding: 10px 12px 6px;
    font: 500 12px/1 var(--font-ui);
    opacity: 0.45;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 44px;
    padding: 0 12px;
    border-radius: 10px;
  }
  .item.on {
    background: var(--select-fill);
  }
  .icon {
    flex: none;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 6px;
  }
  .icon img {
    width: 24px;
    height: 24px;
  }
  .eq,
  .letter {
    font: 600 14px/1 var(--font-ui);
    opacity: 0.7;
  }
  .title {
    font: 500 14px/1 var(--font-ui);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .subtitle {
    font: 400 13px/1 var(--font-ui);
    opacity: 0.5;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .kind {
    margin-left: auto;
    flex: none;
    font: 400 12px/1 var(--font-ui);
    opacity: 0.4;
  }
  .empty {
    margin: 24px;
    text-align: center;
    opacity: 0.5;
  }
  footer {
    flex: none;
    height: 40px;
    display: flex;
    align-items: center;
    padding: 0 16px;
    border-top: 1px solid var(--outline);
    font: 500 12px/1 var(--font-ui);
  }
  .brand {
    font: 400 15px/1 var(--font-title);
    opacity: 0.6;
  }
  .action {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    opacity: 0.8;
  }
  .action.warn {
    color: var(--accent);
    opacity: 1;
  }
  kbd {
    min-width: 22px;
    height: 20px;
    padding: 0 5px;
    border-radius: 5px;
    display: grid;
    place-items: center;
    background: var(--drawer-fill);
    font: 500 12px/1 var(--font-ui);
  }
</style>
