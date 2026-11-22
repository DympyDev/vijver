<!-- A widget's pinned apps (kind "apps" in src/lib/cards/widgets.ts): the list in order,
     each with up/down and remove, and a search over the Start-menu apps (the launcher's
     index) to add more, up to `max`. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { appIcon } from "$lib/icons.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";

  type App = { id: string; name: string; iconKey: string };
  let { value, max, label, onchange }: { value: string[]; max: number; label: string; onchange: (v: string[]) => void } = $props();

  let apps = $state<App[]>([]);
  call<App[]>("launcher_apps").then((a) => (apps = a)).catch(console.warn);
  const byId = $derived(new Map(apps.map((a) => [a.id, a])));

  let query = $state("");
  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    return apps.filter((a) => !value.includes(a.id) && a.name.toLowerCase().includes(q)).slice(0, 6);
  });
  const full = $derived(value.length >= max);

  function add(id: string) {
    if (full) return;
    onchange([...value, id]);
    query = "";
  }
  function move(i: number, by: number) {
    const next = [...value];
    const j = i + by;
    if (j < 0 || j >= next.length) return;
    [next[i], next[j]] = [next[j], next[i]];
    onchange(next);
  }
</script>

<div class="list" aria-label={label}>
  {#each value as id, i (id)}
    {@const app = byId.get(id)}
    {@const icon = appIcon(app?.iconKey)}
    <div class="item" class:missing={apps.length > 0 && !app}>
      {#if icon}<img src={icon.url} alt="" />{:else}<span class="blank"></span>{/if}
      <span class="name" title={app ? app.name : `Not installed: ${id}`}>{app?.name ?? (apps.length ? "Not installed" : "…")}</span>
      <button class="icon" aria-label="Move up" disabled={i === 0} onclick={() => move(i, -1)}>
        <Icon src={chevron} width={14} height={14} rotate={180} />
      </button>
      <button class="icon" aria-label="Move down" disabled={i === value.length - 1} onclick={() => move(i, 1)}>
        <Icon src={chevron} width={14} height={14} />
      </button>
      <button class="icon remove" aria-label="Remove {app?.name ?? id}" onclick={() => onchange(value.filter((x) => x !== id))}>×</button>
    </div>
  {/each}
  <input
    class="search"
    bind:value={query}
    disabled={full}
    placeholder={full ? `Up to ${max} apps` : value.length ? "Add an app…" : "Search for an app to pin…"}
    spellcheck="false"
    onkeydown={(e) => e.key === "Enter" && results[0] && add(results[0].id)}
  />
  {#each results as a (a.id)}
    {@const icon = appIcon(a.iconKey)}
    <button class="result" onclick={() => add(a.id)}>
      {#if icon}<img src={icon.url} alt="" />{:else}<span class="blank"></span>{/if}
      <span class="name">{a.name}</span>
    </button>
  {/each}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 0 8px;
  }
  .item,
  .result {
    height: 34px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px 0 8px;
    border-radius: var(--panel-radius, 8px);
    font-size: 13px;
    color: var(--text);
    text-align: left;
  }
  .result:hover {
    background: var(--control-hover);
  }
  .missing .name {
    opacity: 0.45;
  }
  img,
  .blank {
    width: 18px;
    height: 18px;
    flex: none;
  }
  .blank {
    border-radius: calc(var(--control-roundness, 1) * 50%);
    background: var(--select-fill);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .icon {
    width: 24px;
    height: 24px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: calc(var(--panel-radius, 8px) * 0.75);
    color: var(--text);
    opacity: 0.6;
    font-size: 16px;
    line-height: 1;
  }
  .icon:hover:not(:disabled) {
    background: var(--control-hover);
    opacity: 1;
  }
  .icon:disabled {
    opacity: 0.15;
  }
  .search {
    height: 34px;
    margin-top: 4px;
    padding: 0 10px;
    border: none;
    border-radius: calc(var(--panel-radius, 8px) * 1.125);
    outline: none;
    background: var(--accordion-row);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .search:focus {
    background: var(--field-focus);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
</style>
