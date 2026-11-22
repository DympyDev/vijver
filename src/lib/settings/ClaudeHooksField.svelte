<!-- Claude Code widget: exact states through Claude Code hooks. Shows whether Vijver's
     hooks are in Claude Code's user settings and installs or removes them
     (claude_hooks_install / claude_hooks_uninstall in src-tauri/src/services/claude.rs). -->
<script lang="ts">
  import { call } from "$lib/bridge";

  type Status = { installed: boolean; current: boolean; settingsPath: string; command: string };
  let status = $state<Status | null>(null);
  let busy = $state(false);
  let message = $state("");

  const refresh = () =>
    call<Status>("claude_hooks_status")
      .then((s) => (status = s))
      .catch((e) => (message = String(e)));
  refresh();

  async function run(cmd: "claude_hooks_install" | "claude_hooks_uninstall") {
    busy = true;
    message = "";
    try {
      await call(cmd);
      message = cmd === "claude_hooks_install" ? "Installed. New Claude Code sessions report their state exactly." : "Removed.";
    } catch (e) {
      message = String(e);
    } finally {
      busy = false;
      refresh();
    }
  }
</script>

<div class="field">
  <div class="text">
    <span class="label">Exact states</span>
    <span class="note">
      {#if !status}Checking…
      {:else if status.installed && status.current}Claude Code hooks report each session's state (including permission prompts) to Vijver.
      {:else if status.installed}Hooks point at another copy of Vijver; reinstall to use this one.
      {:else}Without hooks the state is inferred from the session files. Installing adds Vijver's hooks to {status.settingsPath} (a backup is kept).{/if}
    </span>
    {#if message}<span class="message">{message}</span>{/if}
  </div>
  {#if status}
    {#if status.installed}
      {#if !status.current}
        <button class="button primary" disabled={busy} onclick={() => run("claude_hooks_install")}>Reinstall</button>
      {/if}
      <button class="button" disabled={busy} onclick={() => run("claude_hooks_uninstall")}>Remove</button>
    {:else}
      <button class="button primary" disabled={busy} onclick={() => run("claude_hooks_install")}>Install hooks</button>
    {/if}
  {/if}
</div>

<style>
  .field {
    min-height: 44px;
    padding: 6px 0;
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    font-size: 14px;
    opacity: 0.85;
  }
  .note,
  .message {
    font-size: 12px;
    line-height: 16px;
    opacity: 0.5;
    overflow-wrap: anywhere;
  }
  .message {
    opacity: 0.8;
  }
  .button {
    height: 30px;
    padding: 0 12px;
    flex: none;
    border-radius: calc(var(--panel-radius, 8px) * 1);
    background: var(--accordion-row);
    color: var(--text);
    font-size: 13px;
    white-space: nowrap;
  }
  .button:hover:not(:disabled) {
    background: var(--control-hover);
  }
  .button.primary {
    background: var(--accent);
    color: var(--on-accent, #1a1a1a);
    font-weight: 600;
  }
  .button:disabled {
    opacity: 0.5;
  }
</style>
