<!-- Pond BrightnessFeedback.qml Indicator: a sun and ten dots. -->
<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";
  import sunIcon from "../../assets/pond/brightness.svg";

  let { value }: { value: number } = $props();
  const lit = $derived(Math.round(Math.max(0, Math.min(1, value)) * 10));
</script>

<div class="row" role="progressbar" aria-label="Brightness" aria-valuenow={Math.round(value * 100)}>
  <Icon src={sunIcon} width={16} height={16} />
  <span class="dots">
    {#each Array(10) as _, i (i)}
      <span class="dot" class:on={i < lit}></span>
    {/each}
  </span>
</div>

<style>
  .row {
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    color: var(--text);
  }
  .dots {
    display: flex;
    gap: 5px;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--feedback-dot-off);
  }
  .dot.on {
    background: var(--text);
  }
</style>
