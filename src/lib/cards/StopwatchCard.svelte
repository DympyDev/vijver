<!-- Stopwatch / timer ([widgets.stopwatch] mode). Stopwatch: what you're working on,
     the elapsed time, today's total, start/pause and reset; every stretch is logged to
     stopwatch-log.csv (src-tauri/src/services/stopwatch.rs). Timer: a countdown that
     beeps and lights up when it's done; click to dismiss. Collapsed: the time alone,
     click to start or pause. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call } from "$lib/bridge";
  import { stopwatch } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  const opts = $derived(widgetSettings("stopwatch"));
  const timerMode = $derived(opts.mode === "timer");
  const s = $derived(stopwatch.value);
  const running = $derived(!!s?.since);
  const timer = $derived(s?.timer ?? null);

  // Tick while something is moving (every second; the display rounds anyway).
  let now = $state(Date.now());
  $effect(() => {
    if (!running && !(timer && !timer.done)) return void (now = Date.now());
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });

  const elapsed = $derived((s?.bankedMs ?? 0) + (s?.since ? Math.max(0, now - s.since) : 0));
  const midnight = $derived(new Date(now).setHours(0, 0, 0, 0));
  const today = $derived.by(() => {
    let ms = 0;
    for (const [a, b] of s?.recent ?? []) ms += Math.max(0, b - Math.max(a, midnight));
    if (s?.since) ms += Math.max(0, now - Math.max(s.since, midnight));
    return ms;
  });
  const remaining = $derived(timer ? Math.max(0, timer.endsAt - now) : Number(opts.minutes) * 60_000);

  const pad = (n: number) => String(n).padStart(2, "0");
  /** h:mm:ss (or h:mm without seconds). */
  function clock(ms: number, seconds: boolean) {
    const t = Math.floor(ms / 1000);
    const h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), sec = t % 60;
    return seconds ? `${h}:${pad(m)}:${pad(sec)}` : `${h}:${pad(m)}`;
  }
  /** m:ss, or h:mm:ss past an hour (a countdown rounds up so it ends at 0:00). */
  function countdown(ms: number) {
    const t = Math.ceil(ms / 1000);
    const h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), sec = t % 60;
    return h ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
  }
  /** A timer's length: "25 min", or seconds under a minute (timers from IPC can be short). */
  const length = (ms: number) => (ms < 60_000 ? `${Math.round(ms / 1000)} s` : `${Math.round(ms / 60_000)} min`);
  const hoursMinutes = (ms: number) => {
    const m = Math.floor(ms / 60_000);
    return `${Math.floor(m / 60)}:${pad(m % 60)}`;
  };

  const big = $derived(timerMode ? (timer?.done ? "0:00" : countdown(remaining)) : clock(elapsed, opts.seconds === true));
  const small = $derived(timerMode ? (timer?.done ? "Done" : countdown(remaining)) : hoursMinutes(elapsed));
  const done = $derived(timerMode && !!timer?.done);

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const width = $derived(lerp(156, 48, wp));
  const height = $derived(lerp(108, 52, hp));
  const detail = $derived(1 - ramp(progress, 0, 0.3));

  const toggle = () => call("stopwatch_toggle").catch(console.warn);
  const reset = () => call("stopwatch_reset").catch(console.warn);
  const startTimer = () => call("timer_start", { minutes: Number(opts.minutes) }).catch(console.warn);
  const cancelTimer = () => call("timer_cancel").catch(console.warn);
  /** The main action: start/pause, or start/cancel/dismiss the timer. */
  const primary = () => (timerMode ? (timer ? cancelTimer() : startTimer()) : toggle());

  // The label is edited in place.
  let editing = $state(false);
  let draft = $state("");
  function edit() {
    draft = s?.label ?? "";
    editing = true;
  }
  function commit() {
    if (!editing) return;
    editing = false;
    if (draft.trim() !== (s?.label ?? "")) call("stopwatch_label", { label: draft }).catch(console.warn);
  }
  const focus = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  <div class="body" class:done>
    {#if collapsed}
      <button
        class="compact"
        class:active={running || (timerMode && !!timer)}
        title={timerMode ? "Timer" : running ? "Pause" : "Start"}
        onclick={() => (done ? cancelTimer() : primary())}
      >
        <span class="dot"></span>
        <span class="time">{small}</span>
      </button>
    {:else}
      <div class="top" style:opacity={detail}>
        {#if timerMode}
          <span class="label static">Timer · {length(timer && !timer.done ? timer.durationMs : Number(opts.minutes) * 60_000)}</span>
        {:else if editing}
          <input
            class="label input"
            bind:value={draft}
            placeholder="What are you working on?"
            maxlength="60"
            spellcheck="false"
            use:focus
            onblur={commit}
            onkeydown={(e) => {
              if (e.key === "Enter") commit();
              if (e.key === "Escape") editing = false;
            }}
          />
        {:else}
          <button class="label" class:empty={!s?.label} title="What you're timing (written to the log)" onclick={edit}>
            {s?.label || "What are you working on?"}
          </button>
        {/if}
      </div>

      {#if done}
        <button class="big done-text" onclick={cancelTimer} title="Dismiss">Time's up</button>
      {:else}
        <span class="big" class:paused={!timerMode && !running && elapsed > 0}>{big}</span>
      {/if}

      <div class="bottom" style:opacity={detail}>
        {#if timerMode}
          <span class="today"></span>
        {:else if opts.today}
          <button class="today" title="Open the work log" onclick={() => call("stopwatch_open_log").catch(console.warn)}>Today {hoursMinutes(today)}</button>
        {:else}
          <span class="today"></span>
        {/if}
        {#if !timerMode}
          <button class="control" aria-label="Reset" title="Reset" disabled={!running && elapsed === 0} onclick={reset}>
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M3.5 8a4.5 4.5 0 1 0 1.4-3.3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
              <path d="M3 2.5v3h3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        {/if}
        <button
          class="control primary"
          aria-label={timerMode ? (timer ? "Cancel timer" : "Start timer") : running ? "Pause" : "Start"}
          title={timerMode ? (timer ? "Cancel" : "Start") : running ? "Pause" : "Start"}
          onclick={primary}
        >
          {#if (timerMode && timer) || (!timerMode && running)}
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              {#if timerMode}
                <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
              {:else}
                <rect x="4" y="3" width="3" height="10" rx="1" fill="currentColor" />
                <rect x="9" y="3" width="3" height="10" rx="1" fill="currentColor" />
              {/if}
            </svg>
          {:else}
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M5 3.2v9.6a.6.6 0 0 0 .9.5l7.6-4.8a.6.6 0 0 0 0-1L5.9 2.7a.6.6 0 0 0-.9.5z" fill="currentColor" />
            </svg>
          {/if}
        </button>
      </div>
    {/if}
  </div>
</Card>

<style>
  .body {
    position: absolute;
    inset: 0;
    padding: 10px 10px 10px 14px;
    display: flex;
    flex-direction: column;
    color: var(--sidebar-foreground);
    transition: background-color 300ms var(--hover-easing);
  }
  .body.done {
    animation: flash 1.2s ease-in-out infinite;
  }
  @keyframes flash {
    50% {
      background: color-mix(in srgb, var(--accent) 22%, transparent);
    }
  }
  .top {
    height: 20px;
    display: flex;
    align-items: center;
  }
  .label {
    width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    text-align: left;
    color: inherit;
    font-size: 12px;
    opacity: 0.65;
  }
  button.label:hover {
    opacity: 1;
  }
  .label.empty {
    opacity: 0.4;
  }
  .label.input {
    height: 20px;
    padding: 0 4px;
    margin-left: -4px;
    border: none;
    outline: none;
    border-radius: 4px;
    background: var(--sidebar-button-hover);
    font: inherit;
    font-size: 12px;
    opacity: 1;
  }
  .big {
    margin-top: 2px;
    font: 400 32px/38px var(--font-clock-face);
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.5px;
    text-align: left;
    color: inherit;
    white-space: nowrap;
  }
  .big.paused {
    opacity: 0.55;
  }
  .done-text {
    font-size: 28px;
    color: var(--accent);
  }
  .bottom {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .today {
    flex: 1;
    min-width: 0;
    text-align: left;
    color: inherit;
    font-size: 12px;
    opacity: 0.55;
    white-space: nowrap;
  }
  button.today:hover {
    opacity: 0.9;
  }
  .control {
    width: 28px;
    height: 28px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: calc(var(--control-roundness, 1) * 14px);
    color: inherit;
    background: var(--sidebar-button-rest);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .control:hover:not(:disabled) {
    background: var(--sidebar-button-hover);
  }
  .control:disabled {
    opacity: 0.3;
  }
  .control.primary {
    background: var(--sidebar-button-selected);
  }
  .compact {
    position: absolute;
    inset: 4px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    border-radius: 12px;
    color: inherit;
  }
  .compact:hover {
    background: var(--install-hover);
  }
  .compact .time {
    font: 500 11px/1 var(--font-ui);
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.2px;
  }
  .compact .dot {
    width: 6px;
    height: 6px;
    border-radius: calc(var(--control-roundness, 1) * 3px);
    background: var(--sidebar-divider);
  }
  .compact.active .dot {
    background: var(--accent);
  }
</style>
