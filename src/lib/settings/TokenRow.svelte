<!-- One token in the theme editor. Colours: a swatch (the system colour picker), an
     opacity slider and the CSS value; numbers: a slider within the token's range;
     fonts: a sample and the family, with installed fonts suggested; gradients: the CSS
     value. A dot marks values this theme sets itself; reset goes
     back to the inherited value. -->
<script lang="ts">
  import { fontFamilies, formatColor, kindOf, parseColor, toHex, type TokenMeta } from "$lib/theme/derive";
  import { fontList } from "$lib/theme/fontlist.svelte";

  let {
    label,
    token,
    value,
    inherited,
    overridden,
    meta,
    onchange,
    onreset,
  }: {
    label: string;
    token: string;
    value: string | number;
    inherited: string | number | undefined;
    overridden: boolean;
    meta?: Partial<TokenMeta>;
    onchange: (v: string | number) => void;
    onreset: () => void;
  } = $props();

  const kind = $derived(meta?.kind ?? kindOf(inherited ?? value));
  const color = $derived(kind === "color" ? parseColor(String(value)) : null);
  const min = $derived(meta?.min ?? 0);
  const max = $derived(meta?.max ?? 1);
  const step = $derived(meta?.step ?? 0.01);
  $effect(() => {
    if (kind === "font") fontList.use();
  });
  const unit = $derived(token.endsWith("-radius") || token.endsWith("-blur") ? "px" : "");

  // The text field is edited freely and applied on Enter/blur when it parses.
  let draft = $state("");
  let editing = $state(false);
  $effect(() => {
    if (!editing) draft = String(value);
  });
  function commit() {
    editing = false;
    const v = draft.trim();
    if (!v || v === String(value)) return;
    if (kind === "number") {
      const n = parseFloat(v);
      if (Number.isNaN(n)) draft = String(value);
      else onchange(Math.max(min, Math.min(meta?.max ?? Infinity, n)));
    } else if (kind === "color" && !parseColor(v)) {
      draft = String(value); // not a colour: keep the old value
    } else {
      onchange(v);
    }
  }
</script>

<div class="row" title={token}>
  <span class="label">
    {#if overridden}<span class="mark" title="Set by this theme"></span>{/if}
    {label}
  </span>
  {#if kind === "color" && color}
    <label class="swatch" style:--swatch={String(value)} style:--solid={toHex(color)}>
      <input
        type="color"
        value={toHex(color)}
        aria-label="{label} colour"
        oninput={(e) => {
          const c = parseColor((e.currentTarget as HTMLInputElement).value)!;
          onchange(formatColor({ ...c, a: color.a }));
        }}
      />
    </label>
    <input
      class="alpha"
      type="range"
      min="0"
      max="100"
      value={Math.round(color.a * 100)}
      aria-label="{label} opacity"
      title="Opacity {Math.round(color.a * 100)}%"
      oninput={(e) => onchange(formatColor({ ...color, a: +(e.currentTarget as HTMLInputElement).value / 100 }))}
    />
  {:else if kind === "choice"}
    <span class="choice">
      {#each meta?.options ?? [] as o (o.value)}
        <button class:on={String(value) === o.value} onclick={() => onchange(o.value)}>{o.label}</button>
      {/each}
    </span>
  {:else if kind === "font"}
    <span class="sample" style:font-family="{fontFamilies(String(value))}, sans-serif" title="{String(value)} sample">Aa 12:00</span>
  {:else if kind === "number"}
    <input
      class="alpha wide"
      type="range"
      {min}
      {max}
      {step}
      value={Number(value)}
      aria-label={label}
      oninput={(e) => onchange(+(e.currentTarget as HTMLInputElement).value)}
    />
  {/if}
  {#if kind !== "choice"}<span class="value" class:long={kind === "gradient"} class:font={kind === "font"} class:unit={!!unit} data-unit={unit}>
    <input
      class="text"
      spellcheck="false"
      list={kind === "font" ? `fonts-${token}` : undefined}
      bind:value={draft}
      onfocus={() => (editing = true)}
      onblur={commit}
      onkeydown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
    />
  </span>{/if}
  {#if kind === "font"}
    <datalist id="fonts-{token}">
      {#each fontList.value as f (f)}<option value={f}></option>{/each}
    </datalist>
  {/if}
  <button class="reset" title="Use the inherited value" aria-label="Reset {label}" disabled={!overridden} onclick={onreset}>↺</button>
</div>

<style>
  .row {
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    opacity: 0.85;
  }
  .mark {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 3px;
    background: var(--accent);
  }
  /* Left half: the colour itself; right half: the colour at its opacity over a
     checkerboard, so faint tints still read. */
  .swatch {
    position: relative;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: calc(var(--control-roundness, 1) * 7px);
    overflow: hidden;
    cursor: pointer;
    background:
      linear-gradient(90deg, var(--solid) 50%, transparent 50%),
      linear-gradient(var(--swatch), var(--swatch)),
      repeating-conic-gradient(#888 0 25%, #555 0 50%) 0 0 / 10px 10px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.25);
  }
  .swatch input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .alpha {
    width: 70px;
    flex: none;
    accent-color: var(--accent);
  }
  .alpha.wide {
    width: 104px;
  }
  .choice {
    display: flex;
    gap: 3px;
    padding: 3px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: var(--accordion-row);
  }
  .choice button {
    height: 24px;
    padding: 0 12px;
    border-radius: calc(var(--panel-radius, 8px) * 0.875);
    color: var(--text);
    font-size: 12px;
    opacity: 0.7;
  }
  .choice button.on {
    background: var(--select-fill);
    opacity: 1;
  }
  .value {
    position: relative;
    flex: none;
    display: flex;
  }
  .value.unit::after {
    content: attr(data-unit);
    position: absolute;
    right: 8px;
    top: 50%;
    translate: 0 -50%;
    font: 12px/1 var(--font-mono);
    opacity: 0.45;
    pointer-events: none;
  }
  .text {
    width: 170px;
    height: 28px;
    padding: 0 8px;
    border-radius: calc(var(--panel-radius, 8px) * 0.875);
    border: none;
    outline: none;
    background: var(--accordion-row);
    color: var(--text);
    font: 12px/1 var(--font-mono);
  }
  .long .text {
    width: 276px;
  }
  .font .text {
    width: 200px;
  }
  .sample {
    width: 76px;
    flex: none;
    overflow: hidden;
    white-space: nowrap;
    font-size: 17px;
    line-height: 1;
    opacity: 0.9;
  }
  .text:focus {
    background: var(--field-focus);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .reset {
    width: 24px;
    height: 24px;
    flex: none;
    border-radius: 6px;
    color: var(--text);
    opacity: 0.7;
  }
  .reset:hover:not(:disabled) {
    background: var(--control-hover);
    opacity: 1;
  }
  .reset:disabled {
    opacity: 0.15;
  }
</style>
