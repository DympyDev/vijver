<!-- The theme picker: a grid of tiles, each a live preview drawn with that theme's own
     tokens. Click a tile to use the theme. Hover shows "Edit" (your themes) or
     "Customize" (bundled ones, saved as a new theme of yours); the last tile starts a
     new theme from the current one. -->
<script lang="ts" module>
  export type ThemeSummary = {
    id: string;
    label: string;
    description: string;
    translucent: boolean;
    user: boolean;
    tokens: Record<string, string | number>;
  };
</script>

<script lang="ts">
  import { call } from "$lib/bridge";
  import { theme } from "$lib/services";
  import ThemePreview from "./ThemePreview.svelte";

  let { onedit }: { onedit: (target: { id: string | null; base: string }) => void } = $props();

  let themes = $state<ThemeSummary[]>([]);
  // Reload when the set of themes changes (one saved, deleted or dropped in the folder).
  const ids = $derived((theme.value?.available ?? []).map((a) => `${a.id}:${a.label}`).join(","));
  $effect(() => {
    void ids;
    void theme.value?.tokens;
    call<ThemeSummary[]>("themes_list").then((t) => (themes = t)).catch(console.warn);
  });

  const current = $derived(theme.value?.id ?? "");
  const choose = (id: string) => call("theme_set", { id }).catch(console.warn);
</script>

<div class="grid">
  {#each themes as t (t.id)}
    <div class="tile" class:selected={t.id === current}>
      <button class="pick" title={t.description || t.label} aria-pressed={t.id === current} onclick={() => choose(t.id)}>
        <ThemePreview tokens={t.tokens} translucent={t.translucent} selected={t.id === current} />
        <span class="name">
          {t.label}
          {#if t.user}<span class="tag">Yours</span>{/if}
        </span>
      </button>
      <button
        class="edit"
        title={t.user ? "Edit this theme" : "Make your own theme based on this one"}
        onclick={() => onedit(t.user ? { id: t.id, base: t.id } : { id: null, base: t.id })}
      >
        {t.user ? "Edit" : "Customize"}
      </button>
    </div>
  {/each}
  <div class="tile">
    <button class="pick" title="Start a new theme from the current one" onclick={() => onedit({ id: null, base: current || "daylight" })}>
      <span class="empty"><span class="plus">+</span></span>
      <span class="name">New theme</span>
    </button>
  </div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
  }
  .tile {
    position: relative;
    border-radius: 16px;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .tile:hover {
    background: var(--control-hover);
  }
  .pick {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 6px 8px;
    text-align: left;
    color: var(--text);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px;
    font-size: 14px;
    opacity: 0.85;
  }
  .tile.selected .name {
    opacity: 1;
    font-weight: 500;
  }
  .tag {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--accordion-row);
    opacity: 0.8;
  }
  .edit {
    position: absolute;
    right: 12px;
    top: 12px;
    height: 24px;
    padding: 0 10px;
    border-radius: 12px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text);
    background: rgb(0 0 0 / 0.55);
    backdrop-filter: blur(6px);
    opacity: 0;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .tile:hover .edit,
  .edit:focus-visible {
    opacity: 1;
  }
  .edit:hover {
    background: rgb(0 0 0 / 0.75);
  }
  .empty {
    height: 96px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    border: 1px dashed var(--outline);
  }
  .plus {
    font-size: 26px;
    font-weight: 300;
    opacity: 0.5;
  }
  .pick:hover .plus {
    opacity: 0.9;
  }
</style>
