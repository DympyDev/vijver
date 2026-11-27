<!-- Port of Pond's notifications/SidebarCard.qml: a 48 px summary row (bell, count,
     the latest senders' icons) that opens the notification center, and, while the
     sidebar is expanded, an inline preview of a newly arrived notification. Collapsed,
     new arrivals show as a toast beside the sidebar instead (windows/toast). -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import NotificationCard from "$lib/notifications/NotificationCard.svelte";
  import { iconFor, recentApps } from "$lib/notifications/format.svelte";
  import { call } from "$lib/bridge";
  import { notifications, popup, theme } from "$lib/services";
  import { useSidebar } from "$lib/sidebar/context.svelte";
  import { MOTION, cardWidth, collapseHeight, collapseWidth, lerp } from "$lib/motion";
  import { Tween } from "svelte/motion";
  import bellIcon from "../../assets/pond/bell.svg";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();
  const ctx = useSidebar();

  const s = $derived(notifications.value);
  const items = $derived(s?.items ?? []);
  const count = $derived(items.length);
  const empty = $derived(count === 0);
  const unavailable = $derived(!!s && s.status !== "ok" && s.status !== "starting");
  const translucent = $derived(theme.value?.translucent ?? true);
  const centerOpen = $derived(popup.value?.name === "notifications");

  const transientItem = $derived(
    s && s.transient !== null && s.transientMonitor === ctx.label && !centerOpen
      ? (items.find((i) => i.id === s.transient) ?? null)
      : null,
  );
  // Keep showing the last preview while it animates out.
  let shown = $state<typeof transientItem>(null);
  $effect(() => {
    if (transientItem) shown = transientItem;
  });

  const transient = new Tween(0, { duration: MOTION.duration, easing: MOTION.easing });
  $effect(() => {
    transient.target = transientItem ? 1 : 0;
  });
  const inlineAmount = $derived(transient.current * (1 - collapseHeight(progress)));
  const previewOpacity = $derived(inlineAmount >= 0.54 ? 1 : 0);

  let previewHeight = $state(76);
  const height = $derived(48 + (47 + previewHeight - 48) * inlineAmount);
  const width = $derived(cardWidth(progress));
  const wp = $derived(collapseWidth(progress));

  const apps = $derived(widgetSettings("notifications").app_icons ? recentApps(items) : []);
  const caption = $derived(empty ? "Notifications" : String(count));
  const primaryWidth = $derived(14 + (empty ? 0 : 2 + Math.max(14, caption.length * 8)));
  const primaryX = $derived(Math.round(lerp(16, (width - primaryWidth) / 2, wp)));

  let el: HTMLDivElement;
  function open() {
    if (empty && !unavailable) return; // Pond: nothing to open
    const r = el.getBoundingClientRect();
    call("popup_toggle", { name: "notifications", anchor: r.top + 24 }).catch(console.warn);
  }
  const activate = (id: number) => call("notifications_activate", { id }).catch(console.warn);
  const dismiss = (id: number) => call("notifications_dismiss", { id }).catch(console.warn);

  const hint = $derived(
    s?.status === "no-identity"
      ? "Notifications need Vijver's package identity: run `pnpm identity`, then restart Vijver"
      : s?.status === "denied"
        ? "Vijver isn't allowed to read notifications (Windows Settings > Privacy & security > Notifications)"
        : s?.status === "error"
          ? "Notifications are unavailable (see the log)"
          : undefined,
  );
</script>

<div class="wrap" bind:this={el}>
  <Card {width} {height} radius={empty ? 12 : 16}>
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="summary"
      class:clickable={!empty || unavailable}
      role="button"
      tabindex="-1"
      title={hint}
      onclick={open}
    >
      <div class="primary" style:left="{primaryX}px" style:opacity={previewOpacity && count === 1 ? 0.5 : 1}>
        <span class="bell" style:opacity={empty && !translucent ? 0.88 : 1}>
          <Icon src={bellIcon} width={14} height={14} />
        </span>
        {#if !empty || progress < 0.31}
          <span class="caption" class:empty style:opacity={empty && !translucent ? 0.6 : unavailable ? 0.4 : 1}>{caption}</span>
        {/if}
      </div>
      {#if !empty && progress < 0.31}
        <div class="apps" style:left="{primaryX + primaryWidth + 8}px">
          <span class="divider"></span>
          {#each apps as a, i (a.key)}
            {@const src = iconFor(s, a.aumid)}
            {#if src}
              <img src={src} alt={a.name} title={a.name} style:opacity={i === 0 ? 1 : 0.4} />
            {:else}
              <span class="dot" title={a.name} style:opacity={i === 0 ? 1 : 0.4}></span>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
    {#if shown}
      <div
        class="preview"
        style:top="{47 + (1 - previewOpacity) * 4}px"
        style:opacity={previewOpacity}
        style:pointer-events={transientItem && inlineAmount > 0.5 ? "auto" : "none"}
        bind:clientHeight={previewHeight}
      >
        <NotificationCard
          item={shown}
          inline
          onactivate={() => activate(shown!.id)}
          ondismiss={() => dismiss(shown!.id)}
        />
      </div>
    {/if}
  </Card>
</div>

<style>
  .wrap {
    flex: none;
  }
  .summary {
    position: absolute;
    left: 0;
    top: 0;
    width: 100%;
    height: 48px;
  }
  .clickable {
    cursor: pointer;
  }
  .primary {
    position: absolute;
    top: 17px;
    height: 14px;
    display: flex;
    align-items: center;
    gap: 2px;
    white-space: nowrap;
  }
  .bell {
    color: color-mix(in srgb, var(--sidebar-foreground) 72%, transparent);
  }
  .caption {
    min-width: 14px;
    text-align: center;
    font-weight: 500;
    font-size: 13px;
    color: color-mix(in srgb, var(--sidebar-foreground) 72%, transparent);
  }
  .caption.empty {
    margin-left: 6px;
    text-align: left;
    color: var(--notification-text);
  }
  .apps {
    position: absolute;
    top: 17px;
    height: 14px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .divider {
    width: 1px;
    height: 14px;
    background: color-mix(in srgb, var(--sidebar-foreground) 10%, transparent);
  }
  .apps img,
  .dot {
    width: 14px;
    height: 14px;
    object-fit: contain;
  }
  .dot {
    border-radius: 4px;
    background: var(--workspace-placeholder-color);
  }
  .preview {
    position: absolute;
    left: 0;
    width: 156px;
    padding: 0;
    transition:
      opacity var(--hover-duration) var(--hover-easing),
      top var(--hover-duration) var(--hover-easing);
  }
</style>
