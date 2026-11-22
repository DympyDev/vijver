<!-- The toast window (src-tauri/src/shell/toast.rs): the newest notification beside
     the collapsed sidebar. Reports its height so the window hugs the card. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { notifications, type NotificationItem } from "$lib/services";
  import { useTheme } from "$lib/theme/apply.svelte";
  import NotificationCard from "$lib/notifications/NotificationCard.svelte";

  useTheme();

  const s = $derived(notifications.value);
  const current = $derived(s && s.transient !== null ? (s.items.find((i) => i.id === s.transient) ?? null) : null);
  // Keep the last card while the window hides.
  let shown = $state<NotificationItem | null>(null);
  $effect(() => {
    if (current) shown = current;
  });

  let height = $state(0);
  $effect(() => {
    if (height) call("toast_resize", { height }).catch(console.warn);
  });
</script>

{#if shown}
  {@const id = shown.id}
  <div class="toast" bind:clientHeight={height}>
    <NotificationCard
      item={shown}
      radius="var(--panel-window-radius, 8px)"
      onactivate={() => call("notifications_activate", { id }).catch(console.warn)}
      ondismiss={() => call("notifications_dismiss", { id }).catch(console.warn)}
    />
  </div>
{/if}

<style>
  .toast {
    position: absolute;
    left: 0;
    top: 0;
    width: 280px;
  }
</style>
