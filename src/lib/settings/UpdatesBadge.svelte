<!-- Pond updates/Badge.qml, at the bottom of the settings overlay: "Update available"
     (winget app upgrades; click to install them all), "Updating", "Update complete",
     or "Restart recommended" (Windows Update; click to restart). -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { installs } from "$lib/services";
  import complete from "../../assets/pond/updates/complete.svg";
  import restart from "../../assets/pond/updates/restart.svg";
  import available from "../../assets/pond/updates/available.svg";
  import Icon from "$lib/ui/Icon.svelte";

  const u = $derived(installs.value?.updates);
  const status = $derived(u?.status ?? "");
  let hovered = $state(false);
  const restartHovered = $derived(status === "restart" && hovered);
  const accent = $derived(status === "complete" ? "var(--update-complete)" : "var(--update-available)");
  const label = $derived(
    ({
      available: u && u.packages.length > 1 ? `${u.packages.length} updates available` : "Update available",
      updating: "Updating",
      complete: "Update complete",
      restart: "Restart recommended",
    } as Record<string, string>)[status] ?? "",
  );
  const tooltip = $derived(status === "available" ? u?.packages.map((p) => `${p.name} ${p.version} → ${p.available}`).join("\n") : undefined);

  // Pond: the dots light up in turn while updating.
  let frame = $state(0);
  $effect(() => {
    if (status !== "updating") return;
    const t = setInterval(() => (frame = (frame + 1) % 5), 500);
    return () => clearInterval(t);
  });
  const dots = [
    [6, 0, "var(--accent)"],
    [12, 6, "var(--status-caution)"],
    [6, 12, "var(--status-special)"],
    [0, 6, "var(--status-warning)"],
    [6, 6, "var(--status-good)"],
  ] as const;

  function activate() {
    if (status === "available") call("updates_start").then(() => call("settings_close")).catch(console.warn);
    else if (status === "complete") call("updates_acknowledge").catch(console.warn);
    else if (status === "restart") call("settings_session", { action: "restart" }).catch(console.warn);
  }
</script>

{#if status}
  <button
    class="badge"
    class:busy={status === "updating"}
    title={tooltip}
    style:background={restartHovered ? accent : `color-mix(in srgb, ${accent} 10%, transparent)`}
    style:color={restartHovered ? "var(--on-accent)" : accent}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    onclick={activate}
  >
    {#if status === "complete"}<Icon src={complete} width={16} height={16} />{/if}
    {#if status === "restart"}<Icon src={restart} width={16} height={16} />{/if}
    {#if status === "updating"}
      <span class="dots">
        {#each dots as d, i (i)}
          <span style:left="{d[0]}px" style:top="{d[1]}px" style:background={i === frame ? d[2] : "color-mix(in srgb, var(--panel-text) 20%, transparent)"}></span>
        {/each}
      </span>
    {/if}
    <span>{label}</span>
    {#if status === "available"}<Icon src={available} width={16} height={16} />{/if}
    {#if restartHovered}<span class="hint">Click to restart</span>{/if}
  </button>
{/if}

<style>
  .badge {
    position: relative;
    height: 40px;
    padding: 0 12px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
    font-size: 13px;
    transition:
      background-color var(--hover-duration) var(--hover-easing),
      color var(--hover-duration) var(--hover-easing);
  }
  .badge.busy {
    cursor: default;
  }
  .dots {
    position: relative;
    width: 16px;
    height: 16px;
  }
  .dots span {
    position: absolute;
    width: 4px;
    height: 4px;
    border-radius: 2px;
  }
  .hint {
    position: absolute;
    left: 50%;
    bottom: 54px;
    translate: -50% 0;
    white-space: nowrap;
    color: var(--update-available);
  }
</style>
