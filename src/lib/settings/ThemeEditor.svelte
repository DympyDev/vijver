<!-- The theme editor (Settings → Appearance → New theme / Customize / Edit). Every
     change shows live across the whole shell (theme_preview) until you save or leave;
     leaving without saving goes back to the saved theme. Saving writes a user theme
     with only the tokens you changed (docs/themes.md).
     The main sections are the semantic tokens (base, cards, panels, overlay, controls);
     Advanced lists every per-element token, derived from those unless overridden. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { call } from "$lib/bridge";
  import Accordion from "./Accordion.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import TokenRow from "./TokenRow.svelte";
  import type { ThemeSummary } from "./ThemeGrid.svelte";
  import { DERIVED, DERIVED_TOKENS, SEMANTIC, SEMANTIC_TOKENS, deriveTokens, derivedValue, tokenLabel, type TokenMeta } from "$lib/theme/derive";

  type Target = { id: string | null; base: string };
  type Draft = {
    id: string | null;
    label: string;
    description: string;
    style: "glass" | "solid";
    extends: string | null;
    tokens: Record<string, string | number>;
    user: boolean;
  };

  let { target, onclose }: { target: Target; onclose: () => void } = $props();

  let themes = $state<ThemeSummary[]>([]);
  let draft = $state<Draft | null>(null);
  let saved = $state(""); // JSON of the last saved/loaded draft, to spot unsaved edits
  let message = $state("");
  let confirmDelete = $state(false);
  let filter = $state("");
  let open = $state("Base");
  let advanced = $state(false);

  async function load() {
    themes = await call<ThemeSummary[]>("themes_list");
    if (target.id) {
      const file = await call<Draft | null>("theme_file", { id: target.id });
      if (file) {
        draft = { ...file, style: file.style === "solid" ? "solid" : "glass" };
        saved = JSON.stringify(draft);
        return;
      }
    }
    const base = themes.find((t) => t.id === target.base) ?? themes[0];
    draft = {
      id: null,
      label: `My ${base?.label ?? "theme"}`,
      description: "",
      style: base?.translucent === false ? "solid" : "glass",
      extends: base?.id ?? "daylight",
      tokens: {},
      user: false,
    };
    saved = "";
  }
  load().catch((e) => (message = String(e)));

  const baseTokens = $derived(themes.find((t) => t.id === draft?.extends)?.tokens ?? themes.find((t) => t.id === "daylight")?.tokens ?? {});
  /** What the theme sets (semantic tokens plus any overrides), as saved and previewed. */
  const effective = $derived(draft ? { ...baseTokens, ...draft.tokens } : {});
  /** Every token the shell sees, per-element ones derived. */
  const full = $derived(deriveTokens(effective));
  const dirty = $derived(!!draft && JSON.stringify(draft) !== saved);

  // Live preview across the shell, coalesced while dragging a slider.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!draft || !themes.length) return;
    const tokens = effective;
    const translucent = draft.style === "glass";
    clearTimeout(timer);
    timer = setTimeout(() => call("theme_preview", { tokens, translucent }).catch(console.warn), 60);
  });
  onDestroy(() => {
    clearTimeout(timer);
    call("theme_preview", { tokens: null }).catch(console.warn);
  });

  /**
   * What a token would be without this theme setting it: the base theme's value, or for
   * a per-element token the base's override, else derived from this theme's colours.
   */
  function inherited(token: string) {
    if (token in baseTokens) return baseTokens[token];
    if (DERIVED_TOKENS.has(token)) {
      const { [token]: _, ...rest } = effective;
      return derivedValue(rest, token);
    }
    return undefined;
  }
  function set(token: string, value: string | number) {
    if (!draft) return;
    // Setting a token back to the inherited value is the same as not setting it.
    if (String(inherited(token)) === String(value)) reset(token);
    else draft.tokens = { ...draft.tokens, [token]: value };
  }
  function reset(token: string) {
    if (!draft) return;
    const { [token]: _, ...rest } = draft.tokens;
    draft.tokens = rest;
  }

  type Row = Omit<TokenMeta, "kind"> & { kind?: TokenMeta["kind"] };
  type Group = { name: string; note?: string; tokens: Row[] };
  const query = $derived(filter.trim().toLowerCase());
  const matches = (m: Row, group: string) =>
    !query || m.token.includes(query) || m.label.toLowerCase().includes(query) || group.toLowerCase().includes(query);
  const narrow = (groups: Group[]) =>
    groups.map((g) => ({ ...g, tokens: g.tokens.filter((m) => matches(m, g.name)) })).filter((g) => g.tokens.length);

  const semantic = $derived(narrow(SEMANTIC));
  const perElement = $derived.by(() => {
    const groups: Group[] = DERIVED.map((g) => ({
      name: g.name,
      tokens: Object.keys(g.rules).map((token) => ({ token, label: tokenLabel(token, g.name) })),
    }));
    // Tokens from older themes that no rule knows: still editable, and resettable.
    const other = Object.keys(effective).filter((t) => !SEMANTIC_TOKENS.has(t) && !DERIVED_TOKENS.has(t));
    if (other.length) groups.push({ name: "Other", tokens: other.map((token) => ({ token, label: tokenLabel(token, "") })) });
    return narrow(groups);
  });
  const ownCount = (g: Group) => g.tokens.filter((m) => m.token in (draft?.tokens ?? {})).length;
  const overrides = $derived(perElement.reduce((n, g) => n + ownCount(g), 0));

  function flash(text: string) {
    message = text;
    setTimeout(() => message === text && (message = ""), 2500);
  }
  async function save(asNew = false) {
    if (!draft) return;
    try {
      const id = await call<string>("theme_save", { draft: { ...draft, id: asNew ? null : draft.id } });
      draft.id = id;
      draft.user = true;
      saved = JSON.stringify(draft);
      themes = await call<ThemeSummary[]>("themes_list");
      flash(`Saved as ${id}`);
    } catch (e) {
      flash(String(e));
    }
  }
  async function remove() {
    if (!draft?.id) return;
    if (!confirmDelete) {
      confirmDelete = true;
      setTimeout(() => (confirmDelete = false), 3000);
      return;
    }
    try {
      await call("theme_delete", { id: draft.id });
      onclose();
    } catch (e) {
      flash(String(e));
    }
  }
  async function copy() {
    if (!draft) return;
    try {
      await call("theme_copy", { draft });
      flash("Copied as JSON");
    } catch (e) {
      flash(String(e));
    }
  }
  async function paste() {
    try {
      const pasted = await call<Draft>("theme_paste");
      // Pasting into a theme of yours replaces its contents: it keeps its id, so Save
      // overwrites it (Save as new still forks). Anything else becomes a new theme.
      const own = draft?.id && draft.user ? { id: draft.id, user: true } : { id: null, user: false };
      // A theme can't extend itself (e.g. JSON copied from this theme's own child).
      const base = pasted.extends && pasted.extends !== own.id ? pasted.extends : (draft?.extends ?? "daylight");
      draft = { ...pasted, ...own, style: pasted.style === "solid" ? "solid" : "glass", extends: base };
      saved = "";
      flash(own.id ? "Pasted; save to replace this theme" : "Pasted; save to keep it");
    } catch (e) {
      flash(String(e));
    }
  }
</script>

{#if draft}
  <div class="editor">
    <aside>
      <ThemePreview tokens={effective} translucent={draft.style === "glass"} zoom={1.62} />
      <label class="field">
        <span>Name</span>
        <input bind:value={draft.label} spellcheck="false" />
      </label>
      <label class="field">
        <span>Description</span>
        <input bind:value={draft.description} placeholder="One line for the picker" />
      </label>
      <label class="field">
        <span>Based on</span>
        <select bind:value={draft.extends}>
          {#each themes.filter((t) => t.id !== draft?.id) as t (t.id)}
            <option value={t.id}>{t.label}</option>
          {/each}
        </select>
      </label>
      <div class="field">
        <span>Style</span>
        <div class="segmented">
          <button class:on={draft.style === "glass"} onclick={() => draft && (draft.style = "glass")}>Glass</button>
          <button class:on={draft.style === "solid"} onclick={() => draft && (draft.style = "solid")}>Solid</button>
        </div>
      </div>
      <p class="hint">
        {Object.keys(draft.tokens).length === 1 ? "1 token" : `${Object.keys(draft.tokens).length} tokens`} set by this theme; the rest come from
        {themes.find((t) => t.id === draft?.extends)?.label ?? "Daylight"}. Changes show everywhere right away; leave without
        saving to undo them.
      </p>

      <div class="actions">
        <button class="primary" disabled={!dirty && !!draft.id} onclick={() => save()}>{draft.id ? "Save" : "Save theme"}</button>
        {#if draft.id}<button onclick={() => save(true)}>Save as new</button>{/if}
        <button onclick={copy}>Copy JSON</button>
        <button onclick={paste}>Paste JSON</button>
        <button onclick={() => call("themes_open_folder").catch(console.warn)}>Themes folder</button>
        {#if draft.id && draft.user}
          <button class="danger" onclick={remove}>{confirmDelete ? "Click again to delete" : "Delete"}</button>
        {/if}
      </div>
      <p class="status" class:show={!!message || dirty}>{message || "Unsaved changes"}</p>
    </aside>

    <section>
      <input class="search" bind:value={filter} placeholder="Find a token" spellcheck="false" />
      {#snippet rows(g: Group)}
        <div class="rows">
          {#each g.tokens as m (m.token)}
            <TokenRow
              token={m.token}
              label={m.label}
              meta={m}
              value={full[m.token]}
              inherited={inherited(m.token)}
              overridden={m.token in (draft?.tokens ?? {})}
              onchange={(v) => set(m.token, v)}
              onreset={() => reset(m.token)}
            />
          {/each}
        </div>
      {/snippet}

      {#each semantic as g (g.name)}
        {@const own = ownCount(g)}
        <Accordion
          title={g.name}
          summary={own ? `${own} set` : `${g.tokens.length}`}
          expanded={!!query || open === g.name}
          ontoggle={() => (open = open === g.name ? "" : g.name)}
        >
          {#if g.note}<p class="note">{g.note}</p>{/if}
          {@render rows(g)}
        </Accordion>
      {/each}

      {#if perElement.length}
        <Accordion
          title="Advanced"
          summary={overrides ? `${overrides} overridden` : "Per element"}
          expanded={!!query || advanced}
          ontoggle={() => (advanced = !advanced)}
        >
          <p class="note">
            Every element's own colours. They follow the sections above unless you set one here; reset goes back to
            following them.
          </p>
          {#each perElement as g (g.name)}
            {@const own = ownCount(g)}
            <h4>{g.name}{#if own}<span>{own} set</span>{/if}</h4>
            {@render rows(g)}
          {/each}
        </Accordion>
      {/if}
    </section>
  </div>
{:else}
  <p class="loading">{message || "Loading…"}</p>
{/if}

<style>
  .editor {
    display: grid;
    grid-template-columns: 270px 1fr;
    gap: 24px;
    padding: 0 30px;
    align-items: start;
  }
  aside {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  aside :global(.preview) {
    width: 166px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }
  .field > span {
    opacity: 0.6;
  }
  .field input,
  .field select,
  .search {
    height: 34px;
    padding: 0 10px;
    border: none;
    border-radius: 9px;
    outline: none;
    background: var(--accordion-row);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }
  .field input:focus,
  .search:focus {
    background: var(--field-focus);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .field select option {
    background: var(--surface);
  }
  .segmented {
    display: flex;
    padding: 3px;
    gap: 3px;
    border-radius: 10px;
    background: var(--accordion-row);
  }
  .segmented button {
    display: grid;
    place-items: center;
    flex: 1;
    height: 28px;
    border-radius: 7px;
    color: var(--text);
    font-size: 13px;
    opacity: 0.7;
  }
  .segmented button.on {
    background: var(--select-fill);
    opacity: 1;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 17px;
    opacity: 0.55;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .actions button {
    height: 30px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--accordion-row);
    color: var(--text);
    font-size: 13px;
  }
  .actions button:hover:not(:disabled) {
    background: var(--control-hover);
  }
  .actions button:disabled {
    opacity: 0.4;
  }
  .actions .primary {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .actions .primary:hover:not(:disabled) {
    background: var(--accent);
    filter: brightness(1.08);
  }
  .actions .danger {
    color: var(--status-danger);
  }
  .status {
    margin: 0;
    min-height: 17px;
    font-size: 12px;
    opacity: 0;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .status.show {
    opacity: 0.7;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .search {
    margin-bottom: 4px;
  }
  .rows {
    display: flex;
    flex-direction: column;
  }
  .note {
    margin: 0 0 6px;
    font-size: 12px;
    line-height: 17px;
    opacity: 0.55;
  }
  h4 {
    display: flex;
    justify-content: space-between;
    margin: 14px 0 2px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--outline, rgb(255 255 255 / 0.1));
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: uppercase;
    opacity: 0.6;
  }
  h4 span {
    font-weight: 400;
    text-transform: none;
  }
  .loading {
    padding: 0 30px;
    opacity: 0.6;
  }
</style>
