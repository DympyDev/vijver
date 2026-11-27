<!-- Port of Pond's notifications/CenterWindow.qml: one notification shows as a single
     card; two or more get a header ("N Notifications", Clear all) and a scrolling list
     (at most 647 px tall). Centred on the sidebar card by popup.rs. Also explains why
     notifications are unavailable when they are. -->
<script lang="ts">
  import NotificationCard from "$lib/notifications/NotificationCard.svelte";
  import { call } from "$lib/bridge";
  import { notifications } from "$lib/services";

  const s = $derived(notifications.value);
  const items = $derived(s?.items ?? []);
  const listMode = $derived(items.length >= 2);

  const activate = (id: number) => call("notifications_activate", { id }).catch(console.warn);
  const dismiss = (id: number) => call("notifications_dismiss", { id }).catch(console.warn);
  const clearAll = () => call("notifications_clear").catch(console.warn);

  // Pond closes the center when the last notification goes.
  let hadItems = false;
  $effect(() => {
    if (items.length > 0) hadItems = true;
    else if (hadItems) call("popup_close").catch(console.warn);
  });
</script>

<div class="center">
  {#if s?.status === "ok" || s?.status === "starting"}
    {#if listMode}
      <header>
        <h2>{items.length} Notifications</h2>
        <button class="clear" onclick={clearAll}>Clear all</button>
      </header>
      <div class="list">
        {#each items as item, i (item.id)}
          <NotificationCard
            {item}
            panelRow
            showDivider={i < items.length - 1}
            radius={0}
            onactivate={() => activate(item.id)}
            ondismiss={() => dismiss(item.id)}
          />
        {/each}
      </div>
    {:else if items.length === 1}
      <NotificationCard item={items[0]} panelRow radius={0} onactivate={() => activate(items[0].id)} ondismiss={() => dismiss(items[0].id)} />
    {:else}
      <p class="note">No notifications</p>
    {/if}
  {:else}
    <div class="note">
      {#if s?.status === "no-identity"}
        <p><strong>Notifications need package identity.</strong></p>
        <p>Windows only lets packaged apps read the notification center. Run <code>pnpm identity</code> in the Vijver folder (Developer Mode must be on), then restart Vijver.</p>
      {:else if s?.status === "denied"}
        <p><strong>Vijver can't read notifications.</strong></p>
        <p>Allow notification access for Vijver in Windows Settings.</p>
        <button class="link" onclick={() => call("open_settings", { page: "privacy-notifications" })}>Open notification access settings</button>
      {:else}
        <p>Notifications are unavailable right now. The log in %LOCALAPPDATA%\dev.vijver.shell\logs has details.</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .center {
    width: 280px;
    color: var(--notification-text);
  }
  header {
    height: 60px;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    border-bottom: 1px solid color-mix(in srgb, var(--panel-text) 10%, transparent);
    margin: 0 16px;
    padding: 16px 0 0;
  }
  h2 {
    margin: 0;
    height: 28px;
    font: 400 20px/28px var(--font-title);
    color: var(--notification-title);
  }
  .clear {
    margin-top: 5px;
    font-weight: 500;
    font-size: 13px;
    color: var(--notification-text);
    opacity: 0.5;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .clear:hover {
    opacity: 1;
  }
  .list {
    max-height: 587px; /* Pond: 647 including the 60 px header */
    overflow-y: auto;
    scrollbar-width: none;
  }
  .note {
    padding: 16px;
    font-size: 13px;
    line-height: 18px;
  }
  .note p {
    margin: 0 0 8px;
  }
  .note p:last-child {
    margin-bottom: 0;
  }
  p.note {
    opacity: 0.6;
    margin: 0;
  }
  code {
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .link {
    color: var(--accent);
    font-weight: 500;
    font-size: 13px;
  }
</style>
