<!-- Port of Pond's installs/SidebarCard.qml: one 40 px row per install (winget
     upgrades started from Settings, or anything fed through `vijver ipc installs
     update`). Hidden while there are none. Finished rows can be dismissed; an
     installed app opens from its name. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import Indicator from "$lib/installs/Indicator.svelte";
  import { call } from "$lib/bridge";
  import { installs } from "$lib/services";
  import { appIcon } from "$lib/icons.svelte";
  import { cardWidth, collapseWidth, lerp, ramp } from "$lib/motion";
  import cross from "../../assets/pond/installs/cross.svg";

  let { progress }: { progress: number } = $props();

  const jobs = $derived(installs.value?.jobs ?? []);
  const width = $derived(cardWidth(progress));
  const wp = $derived(collapseWidth(progress));
  let hovered = $state<string | null>(null);

  const summary = (j: (typeof jobs)[number]) =>
    j.status === "installed" ? "Installed" : j.status === "failed" ? "Failed" : j.progress < 0 ? "Installing" : `Installing ${Math.round(j.progress * 100)}%`;
</script>

{#if jobs.length}
  <Card {width} height={8 + jobs.length * 40} radius={lerp(12, 16, wp)}>
    {#each jobs as j, i (j.id)}
      {@const canLaunch = j.status === "installed" && !!j.iconKey?.startsWith("aumid:")}
      {@const icon = appIcon(j.iconKey ?? undefined)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="row"
        style:top="{4 + i * 40}px"
        style:width="{width}px"
        title="{j.name}: {summary(j)}{j.message ? ` (${j.message})` : ''}"
        onpointerenter={() => (hovered = j.id)}
        onpointerleave={() => hovered === j.id && (hovered = null)}
      >
        <button
          class="name"
          class:launch={canLaunch}
          style:opacity={1 - ramp(progress, 0, 0.3)}
          style:width="{Math.max(0, width - 48)}px"
          disabled={!canLaunch}
          onclick={() => call("installs_launch", { id: j.id }).catch(console.warn)}
        >
          {#if icon}<img src={icon.url} alt="" />{/if}
          <span>{j.name}</span>
        </button>
        <span class="end" style:left="{width - 44}px">
          {#if j.status !== "installing" && hovered === j.id}
            <button class="dismiss" aria-label="Dismiss" onclick={() => call("installs_dismiss", { id: j.id }).catch(console.warn)}>
              <Icon src={cross} width={16} height={16} />
            </button>
          {:else}
            <Indicator status={j.status} progress={j.progress} />
          {/if}
        </span>
      </div>
    {/each}
  </Card>
{/if}

<style>
  .row {
    position: absolute;
    left: 0;
    height: 40px;
  }
  .name {
    position: absolute;
    left: 4px;
    top: 0;
    height: 40px;
    padding: 0 12px;
    border-radius: 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-weight: 500;
    font-size: 13px;
    text-align: left;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .name img {
    width: 16px;
    height: 16px;
    flex: none;
  }
  .name span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name.launch {
    cursor: pointer;
  }
  .name.launch:hover {
    background: var(--install-hover);
  }
  .end {
    position: absolute;
    top: 0;
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
  }
  .dismiss {
    width: 40px;
    height: 40px;
    border-radius: 12px;
    display: grid;
    place-items: center;
    color: var(--text);
  }
  .dismiss:hover {
    background: var(--install-hover);
  }
</style>
