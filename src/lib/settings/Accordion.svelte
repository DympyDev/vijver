<!-- Pond settings/appearance/Accordion.qml: a 50 px row (title left, summary right,
     chevron). It expands in place, navigates (chevron points right), or carries a
     control on the right instead (a toggle row, Vijver's addition). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";

  let {
    title,
    summary = "",
    navigation = false,
    expanded = false,
    disabled = false,
    ontoggle,
    control,
    children,
  }: {
    title: string;
    summary?: string;
    navigation?: boolean;
    expanded?: boolean;
    disabled?: boolean;
    ontoggle?: () => void;
    control?: Snippet;
    children?: Snippet;
  } = $props();
</script>

<div class="row" class:expanded class:disabled>
  {#if control}
    <div class="header static">
      <span class="title">{title}</span>
      {#if summary}<span class="summary">{summary}</span>{/if}
      <span class="control">{@render control()}</span>
    </div>
  {:else}
    <button class="header" {disabled} aria-expanded={navigation ? undefined : expanded} onclick={() => ontoggle?.()}>
      <span class="title">{title}</span>
      <span class="summary">{summary}</span>
      {#if !disabled}
        <span class="chevron" style:rotate={navigation ? "-90deg" : expanded ? "180deg" : "0deg"}>
          <Icon src={chevron} width={16} height={16} />
        </span>
      {/if}
    </button>
  {/if}
  {#if children}
    <div class="content" class:open={expanded}>
      <div class="inner"><div class="pad">{@render children()}</div></div>
    </div>
  {/if}
</div>

<style>
  .row {
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--accordion-row);
    transition:
      border-radius 240ms cubic-bezier(0.65, 0, 0.35, 1),
      background-color 160ms cubic-bezier(0.33, 1, 0.68, 1);
    overflow: hidden;
  }
  .row.expanded {
    border-radius: calc(var(--panel-radius, 8px) * 2);
  }
  .row:has(> .header:not(.static):hover) {
    background: var(--control-hover);
  }
  .header {
    width: 100%;
    height: 50px;
    padding: 0 20px;
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
    font-size: 15px;
    color: var(--text);
  }
  .header:not(.static) {
    cursor: pointer;
  }
  .disabled .header {
    cursor: default;
  }
  .title {
    flex: 1;
    opacity: 0.7;
  }
  .summary {
    max-width: 52%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    opacity: 0.7;
  }
  .chevron {
    display: grid;
    transition: rotate 220ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .control {
    display: flex;
    align-items: center;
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
    padding: 0 20px 20px;
  }
</style>
