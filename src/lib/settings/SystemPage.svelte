<!-- Pond's System page sets idle, lock, mouse, keyboard and timezone itself. On Windows
     those belong to Windows Settings (the rows link there); this page holds Vijver's
     own behaviour: start with Windows, launcher shortcut and web search, notification
     toasts and access, the feedback indicators, and the config file. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { config, notifications } from "$lib/services";
  import Toggle from "$lib/ui/Toggle.svelte";
  import Field from "$lib/ui/Field.svelte";
  import Accordion from "./Accordion.svelte";

  let { onnavigate }: { onnavigate: (uri: string) => void } = $props();

  const c = $derived(config.value);
  const set = (key: string, value: unknown) => call("config_set", { key, value }).catch(console.warn);

  let expanded = $state("");
  const toggle = (name: string) => (expanded = expanded === name ? "" : name);

  let hotkey = $state("");
  let searchUrl = $state("");
  $effect(() => {
    hotkey = c?.launcher.hotkey ?? "";
    searchUrl = c?.launcher.search_url ?? "";
  });
  const searchHost = $derived.by(() => {
    try {
      return new URL((c?.launcher.search_url ?? "").replace("{query}", "x")).hostname.replace(/^www\./, "");
    } catch {
      return "Custom";
    }
  });

  const access = $derived(
    ({ ok: "Allowed", starting: "…", "no-identity": "Needs identity", denied: "Not allowed", error: "Unavailable" } as const)[
      notifications.value?.status ?? "starting"
    ],
  );
</script>

<div class="fields">
  <Accordion title="Start with Windows">
    {#snippet control()}
      <Toggle checked={c?.startup.autostart ?? false} label="Start with Windows" onchange={(v) => set("startup.autostart", v)} />
    {/snippet}
  </Accordion>

  <Accordion title="Launcher shortcut" summary={c?.launcher.hotkey ?? ""} expanded={expanded === "hotkey"} ontoggle={() => toggle("hotkey")}>
    <div class="edit">
      <Field bind:value={hotkey} placeholder="Alt+Space" onenter={() => hotkey.trim() && set("launcher.hotkey", hotkey.trim())} />
      <p>Like <code>Alt+Space</code> or <code>Ctrl+Alt+K</code>. Press Enter to apply.</p>
    </div>
  </Accordion>

  <Accordion title="Web search" summary={searchHost} expanded={expanded === "search"} ontoggle={() => toggle("search")}>
    <div class="edit">
      <Field bind:value={searchUrl} placeholder={"https://www.google.com/search?q={query}"} onenter={() => searchUrl.includes("{query}") && set("launcher.search_url", searchUrl.trim())} />
      <p><code>{"{query}"}</code> is replaced with what you type in the launcher. Press Enter to apply.</p>
    </div>
  </Accordion>

  <Accordion title="Notification toasts">
    {#snippet control()}
      <Toggle checked={c?.notifications.toasts ?? true} label="Notification toasts" onchange={(v) => set("notifications.toasts", v)} />
    {/snippet}
  </Accordion>
  <Accordion title="Notification access" summary={access} navigation ontoggle={() => onnavigate("ms-settings:privacy-notifications")} />

  <Accordion title="Volume and brightness indicators">
    {#snippet control()}
      <Toggle checked={c?.feedback.enabled ?? true} label="Volume and brightness indicators" onchange={(v) => set("feedback.enabled", v)} />
    {/snippet}
  </Accordion>

  <h2>Windows</h2>
  <Accordion title="Mouse" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:mousetouchpad")} />
  <Accordion title="Keyboard language" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:regionlanguage")} />
  <Accordion title="Lock screen" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:lockscreen")} />
  <Accordion title="Power and sleep" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:powersleep")} />
  <Accordion title="Date and time" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:dateandtime")} />

  <h2>Vijver</h2>
  <Accordion title="Open config.toml" summary="Everything above, and more" navigation ontoggle={() => onnavigate("vijver:config")} />
</div>

<style>
  .fields {
    padding: 0 30px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h2 {
    margin: 14px 0 2px 20px;
    font-size: 13px;
    font-weight: 500;
    opacity: 0.5;
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .edit p {
    margin: 0;
    font-size: 13px;
    opacity: 0.6;
  }
  code {
    font-family: var(--font-mono);
    font-size: 12px;
  }
</style>
