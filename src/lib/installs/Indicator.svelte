<!-- Pond installs/Indicator.qml: a progress ring while installing (an empty ring when
     the progress is unknown), a check when done, a red "!" when it failed. -->
<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";
  import check from "../../assets/pond/installs/check.svg";

  let { status, progress }: { status: string; progress: number } = $props();
  const p = $derived(Math.max(0, Math.min(1, progress)));
  const r = 6.75;
  const circumference = 2 * Math.PI * r;
</script>

{#if status === "installing"}
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
    <circle cx="8" cy="8" r={r} fill="none" stroke="color-mix(in srgb, var(--sidebar-foreground) 20%, transparent)" stroke-width="2.5" />
    {#if p > 0}
      <circle
        cx="8"
        cy="8"
        r={r}
        fill="none"
        stroke="var(--sidebar-foreground)"
        stroke-width="2.5"
        stroke-dasharray="{circumference * p} {circumference}"
        transform="rotate(-90 8 8)"
        style:transition="stroke-dasharray 100ms linear"
      />
    {/if}
  </svg>
{:else if status === "installed"}
  <span class="check"><Icon src={check} width={16} height={16} /></span>
{:else}
  <span class="failed">!</span>
{/if}

<style>
  .check {
    color: var(--sidebar-foreground);
  }
  .failed {
    width: 16px;
    text-align: center;
    color: var(--status-danger);
    font-weight: 700;
    font-size: 16px;
    line-height: 16px;
  }
</style>
