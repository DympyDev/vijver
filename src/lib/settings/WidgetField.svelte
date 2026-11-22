<!-- One widget setting (src/lib/cards/widgets.ts): label and note on the left, the control
     on the right: a toggle, a segmented choice, a slider with its value or a text field;
     pinned apps get a list below the label. Sliders save when released and text on
     Enter or leaving the field, not on every change (each save rewrites config.toml). -->
<script lang="ts">
  import Toggle from "$lib/ui/Toggle.svelte";
  import type { WidgetSetting, WidgetValue } from "$lib/cards/widgets";
  import AppListField from "./AppListField.svelte";
  import ClaudeHooksField from "./ClaudeHooksField.svelte";

  let { setting, value, onchange }: { setting: WidgetSetting; value: WidgetValue; onchange: (v: WidgetValue) => void } = $props();

  // The text field is edited freely and saved on Enter or blur.
  let text = $state("");
  let editing = $state(false);
  $effect(() => {
    if (!editing) text = typeof value === "string" ? value : "";
  });
  function commitText() {
    editing = false;
    const v = text.trim();
    if (v !== value) onchange(v);
  }

  // The slider's value while it's being dragged.
  let dragging = $state<number | null>(null);
  const shown = $derived(dragging ?? Number(value));
  const numberLabel = $derived.by(() => {
    if (setting.kind !== "number") return "";
    if (shown === 0 && setting.zero) return setting.zero;
    return setting.unit ? `${shown} ${setting.unit}` : String(shown);
  });
</script>

{#if setting.kind === "custom"}
  {#if setting.component === "claude-hooks"}<ClaudeHooksField />{/if}
{:else}
<div class="field" class:block={setting.kind === "apps"}>
  <div class="text">
    <span class="label">{setting.label}</span>
    {#if setting.note}<span class="note">{setting.note}</span>{/if}
  </div>
  {#if setting.kind === "toggle"}
    <Toggle checked={value === true} label={setting.label} onchange={(v) => onchange(v)} />
  {:else if setting.kind === "choice"}
    <span class="choice" role="radiogroup" aria-label={setting.label}>
      {#each setting.options as o (o.value)}
        <button role="radio" aria-checked={value === o.value} class:on={value === o.value} onclick={() => onchange(o.value)}>{o.label}</button>
      {/each}
    </span>
  {:else if setting.kind === "text"}
    <input
      class="input"
      bind:value={text}
      placeholder={setting.placeholder}
      aria-label={setting.label}
      spellcheck="false"
      onfocus={() => (editing = true)}
      onblur={commitText}
      onkeydown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
    />
  {:else if setting.kind === "apps"}
    <AppListField value={Array.isArray(value) ? value : []} max={setting.max} label={setting.label} onchange={(v) => onchange(v)} />
  {:else}
    <span class="number">
      <input
        type="range"
        min={setting.min}
        max={setting.max}
        step={setting.step}
        value={shown}
        aria-label={setting.label}
        oninput={(e) => (dragging = +(e.currentTarget as HTMLInputElement).value)}
        onchange={(e) => {
          const v = +(e.currentTarget as HTMLInputElement).value;
          dragging = null;
          if (v !== Number(value)) onchange(v);
        }}
      />
      <span class="value">{numberLabel}</span>
    </span>
  {/if}
</div>
{/if}

<style>
  .field {
    min-height: 44px;
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .field.block {
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
    padding-top: 10px;
  }
  .input {
    width: 220px;
    height: 32px;
    padding: 0 10px;
    border: none;
    border-radius: calc(var(--panel-radius, 8px) * 1.125);
    outline: none;
    background: var(--accordion-row);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .input:focus {
    background: var(--field-focus);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    font-size: 14px;
    opacity: 0.85;
  }
  .note {
    font-size: 12px;
    line-height: 16px;
    opacity: 0.5;
  }
  .choice {
    display: flex;
    gap: 3px;
    padding: 3px;
    border-radius: calc(var(--panel-radius, 8px) * 1.25);
    background: var(--accordion-row);
  }
  .choice button {
    height: 26px;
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
  .number {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .number input {
    width: 140px;
    accent-color: var(--accent);
  }
  .value {
    min-width: 52px;
    text-align: right;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    opacity: 0.8;
  }
</style>
