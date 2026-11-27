<!-- Pond Toggle.qml: a ball that rolls across the track. Off it's coral with a flat dash
     (−); rolling to the right turns the dash upright and the ball green (|). -->
<script lang="ts">
  let {
    checked,
    disabled = false,
    busy = false,
    trackAlpha = 0.06,
    label = "",
    onchange,
  }: { checked: boolean; disabled?: boolean; busy?: boolean; trackAlpha?: number; label?: string; onchange?: (v: boolean) => void } = $props();
</script>

<button
  class="toggle"
  class:on={checked}
  class:busy
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  style:--alpha={trackAlpha}
  onclick={() => onchange?.(!checked)}
>
  <span class="mark h"></span>
  <span class="mark v"></span>
  <span class="ball"><span class="dash"></span></span>
</button>

<style>
  .toggle {
    position: relative;
    width: 54px;
    height: 28px;
    border-radius: calc(var(--control-roundness, 1) * 14px);
    background: color-mix(in srgb, var(--panel-text) calc(var(--alpha) * 100%), transparent);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .toggle:hover:not(:disabled) {
    background: color-mix(in srgb, var(--panel-text) calc((var(--alpha) + 0.06) * 100%), transparent);
  }
  .toggle:disabled {
    opacity: 0.5;
  }
  .mark {
    position: absolute;
    top: 50%;
    border: 1px solid color-mix(in srgb, var(--panel-text) 30%, transparent);
    border-radius: 3px;
    translate: 0 -50%;
  }
  .mark.h {
    left: 7.5px;
    width: 13px;
    height: 5px;
  }
  .mark.v {
    right: 11.5px;
    width: 5px;
    height: 13px;
  }
  .ball {
    position: absolute;
    left: 2px;
    top: 2px;
    width: 24px;
    height: 24px;
    border-radius: calc(var(--control-roundness, 1) * 12px);
    display: grid;
    place-items: center;
    background: var(--toggle-off);
    transition:
      translate 200ms cubic-bezier(0.77, 0, 0.175, 1),
      rotate 200ms cubic-bezier(0.77, 0, 0.175, 1),
      background-color 200ms cubic-bezier(0.77, 0, 0.175, 1);
  }
  .dash {
    width: 12px;
    height: 4px;
    border-radius: 2px;
    background: var(--toggle-off-glyph);
    transition: background-color 200ms cubic-bezier(0.77, 0, 0.175, 1);
  }
  .on .ball {
    translate: 26px 0;
    rotate: 90deg;
    background: var(--toggle-on);
  }
  .on .dash {
    background: var(--toggle-on-glyph);
  }
  .busy .ball {
    animation: pulse 900ms ease-in-out infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.55;
    }
  }
</style>
