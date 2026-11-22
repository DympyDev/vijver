<!-- Pond KeyboardFeedback.qml card content: every layout, the active one marked. -->
<script lang="ts">
  let { layouts, index }: { layouts: string[]; index: number } = $props();
</script>

<div class="list">
  {#each layouts as name, i (i)}
    <div class="row" aria-label={name + (i === index ? ", active" : "")}>
      <span class="label">{name}</span>
      <span class="radio">{#if i === index}<span class="dot"></span>{/if}</span>
    </div>
  {/each}
</div>

<style>
  .list {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .row {
    height: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--sidebar-foreground);
    opacity: 0.6;
    font-weight: 500;
    font-size: 13px;
  }
  .radio {
    width: 16px;
    height: 16px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: var(--sidebar-inner-outline);
  }
  .dot {
    width: 12px;
    height: 12px;
    border-radius: 6px;
    background: var(--text);
  }
</style>
