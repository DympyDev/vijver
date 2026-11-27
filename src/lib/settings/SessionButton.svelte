<!-- Pond settings/SessionButton.qml: 127 px square; hover floods it with the action's
     colour and, a beat later, shows the serif label to its right. -->
<script lang="ts">
  let {
    name,
    icon,
    hover,
    control,
    dot = false,
    revealed,
    onclick,
  }: { name: string; icon: string; hover: string; control: string; dot?: boolean; revealed: boolean; onclick: () => void } = $props();

  import Icon from "$lib/ui/Icon.svelte";

  let hovered = $state(false);
  let labelShown = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    clearTimeout(timer);
    if (hovered && revealed) timer = setTimeout(() => (labelShown = true), 60);
    else labelShown = false;
  });
</script>

<div class="wrap" class:revealed>
  <button
    class="session"
    aria-label={name}
    style:background={hovered ? hover : undefined}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    {onclick}
  >
    <span class="control" style:background={hovered ? control : undefined} style:color={hovered ? "var(--session-glyph)" : undefined}>
      <Icon src={icon} width={32} height={32} />
    </span>
    {#if dot}<span class="dot"></span>{/if}
  </button>
  <span class="label" style:color={hover} style:opacity={labelShown ? 0.7 : 0}>{name}</span>
</div>

<style>
  .wrap {
    position: absolute;
    width: 127px;
    height: 127px;
    opacity: 0;
    scale: 0.86;
    pointer-events: none;
    transition:
      opacity 180ms cubic-bezier(0.33, 1, 0.68, 1),
      scale 180ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .wrap.revealed {
    opacity: 1;
    scale: 1;
    pointer-events: auto;
    transition-duration: 32ms;
  }
  .session {
    position: absolute;
    inset: 0;
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--menu-card);
    box-shadow: inset 0 0 0 1px var(--menu-card-border);
    display: grid;
    place-items: center;
    transition: background-color 100ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .control {
    width: 80px;
    height: 80px;
    border-radius: calc(var(--control-roundness, 1) * 40px);
    display: grid;
    place-items: center;
    background: var(--session-control);
    color: var(--panel-text);
    transition: background-color 100ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .dot {
    position: absolute;
    left: 110px;
    top: 11px;
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--session-power);
  }
  .label {
    position: absolute;
    left: 143px;
    top: 45px;
    white-space: nowrap;
    font: 400 32px/36px var(--font-title);
    letter-spacing: -0.64px;
    pointer-events: none;
    transition: opacity 100ms cubic-bezier(0.33, 1, 0.68, 1);
  }
</style>
