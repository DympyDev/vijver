<!-- Port of Pond's calendar/Card.qml: a 6-week month grid starting Monday, today and the
     current week highlighted. PageUp/PageDown change month, Home returns to today.
     Month and weekday names follow the system language (Pond: English only). -->
<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";
  import upIcon from "../../assets/pond/navigation/chevron-up.svg";
  import downIcon from "../../assets/pond/navigation/chevron-down.svg";
  import returnIcon from "../../assets/pond/navigation/return.svg";

  // Pond calendar/Dates.js (local calendar arithmetic stays correct across DST).
  const monthStart = (d: Date) => new Date(d.getFullYear(), d.getMonth(), 1, 12);
  const sameMonth = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth();
  const sameDay = (a: Date, b: Date) => sameMonth(a, b) && a.getDate() === b.getDate();
  const shiftMonth = (d: Date, delta: number) => new Date(d.getFullYear(), d.getMonth() + delta, 1, 12);
  function monthDays(month: Date) {
    const offset = (new Date(month.getFullYear(), month.getMonth(), 1, 12).getDay() + 6) % 7;
    return Array.from({ length: 42 }, (_, i) => new Date(month.getFullYear(), month.getMonth(), i - offset + 1, 12));
  }

  const WIDTH = 264;
  const cellWidth = (WIDTH - 20 - 12) / 7;
  const ROW_PITCH = 38;

  let today = $state(new Date());
  $effect(() => {
    const timer = setInterval(() => (today = new Date()), 30_000);
    return () => clearInterval(timer);
  });

  let followToday = $state(true);
  let browsed = $state(monthStart(new Date()));
  const displayed = $derived(followToday ? monthStart(today) : browsed);
  const isCurrentMonth = $derived(sameMonth(displayed, today));
  const days = $derived(monthDays(displayed));
  const weekRow = $derived(isCurrentMonth ? Math.floor(days.findIndex((d) => sameDay(d, today)) / 7) : -1);

  const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const title = $derived(`${cap(displayed.toLocaleDateString(undefined, { month: "long" }))}, ${displayed.getFullYear()}`);
  // 1 Jan 2024 was a Monday.
  const weekdays = Array.from({ length: 7 }, (_, i) =>
    cap(new Date(2024, 0, 1 + i).toLocaleDateString(undefined, { weekday: "short" }).replace(/\.$/, "").slice(0, 2)),
  );

  function show(month: Date) {
    browsed = monthStart(month);
    followToday = sameMonth(month, today);
  }
  const move = (delta: number) => show(shiftMonth(displayed, delta));
  const goToday = () => (followToday = true);

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "PageUp") move(-1);
    else if (e.key === "PageDown") move(1);
    else if (e.key === "Home") goToday();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<div class="calendar" role="grid" aria-label="{title} calendar" style:width="{WIDTH}px" style:height="{76 + 6 * ROW_PITCH - 2 + 10}px">
  <span class="title">{title}</span>
  {#if !isCurrentMonth}
    <button class="nav" style:left="{WIDTH - 84}px" aria-label="Return to today" onclick={goToday}>
      <Icon src={returnIcon} width={14} height={14} />
    </button>
  {/if}
  <button class="nav" style:left="{WIDTH - 60}px" aria-label="Previous month" onclick={() => move(-1)}>
    <Icon src={upIcon} width={24} height={24} />
  </button>
  <button class="nav" style:left="{WIDTH - 36}px" aria-label="Next month" onclick={() => move(1)}>
    <Icon src={downIcon} width={24} height={24} />
  </button>

  {#each weekdays as wd, i}
    <span class="weekday" style:left="{10 + i * (cellWidth + 2)}px" style:width="{cellWidth}px">{wd}</span>
  {/each}

  {#if weekRow >= 0}
    <span class="week" style:top="{76 + weekRow * ROW_PITCH}px"></span>
  {/if}

  {#each days as day, i (day.getTime())}
    {@const isToday = isCurrentMonth && sameDay(day, today)}
    <span
      class="cell"
      class:today={isToday}
      role="gridcell"
      aria-label={day.toLocaleDateString(undefined, { dateStyle: "full" }) + (isToday ? ", today" : "")}
      style:left="{10 + (i % 7) * (cellWidth + 2)}px"
      style:top="{76 + Math.floor(i / 7) * ROW_PITCH}px"
      style:width="{cellWidth}px"
    >
      <span class="num" style:opacity={sameMonth(day, displayed) ? 1 : 0.3}>{day.getDate()}</span>
    </span>
  {/each}
</div>

<style>
  .calendar {
    position: relative;
    color: var(--text);
    font: 400 13px/1 var(--font-ui);
  }
  .title {
    position: absolute;
    left: 18px;
    top: 18px;
    font-weight: 500;
  }
  .nav {
    position: absolute;
    top: 13px;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 4px;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .nav:hover,
  .nav:focus-visible {
    background: color-mix(in srgb, var(--panel-text) 15%, transparent);
  }
  .weekday {
    position: absolute;
    top: 53px;
    text-align: center;
    opacity: 0.5;
  }
  .week {
    position: absolute;
    left: 10px;
    width: 244px;
    height: 36px;
    border-radius: 8px;
    background: var(--week-fill);
  }
  .cell {
    position: absolute;
    height: 36px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    /* Pond animates only the hover exit (150 ms). */
    transition: background-color 150ms var(--hover-easing);
  }
  .cell:hover {
    background: color-mix(in srgb, var(--panel-text) 15%, transparent);
    transition: none;
  }
  .cell.today {
    background: var(--today-fill);
  }
  .cell.today .num {
    color: var(--on-accent);
  }
</style>
