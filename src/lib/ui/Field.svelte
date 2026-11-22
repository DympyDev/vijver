<!-- Pond Field.qml: 276 x 44 rounded field; password text in accent dots with a reveal
     toggle. -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import eyeOpen from "../../assets/pond/eye-open.svg";
  import eyeClosed from "../../assets/pond/eye-closed.svg";

  let {
    value = $bindable(""),
    password = false,
    placeholder = "",
    autofocus = false,
    onenter,
  }: { value?: string; password?: boolean; placeholder?: string; autofocus?: boolean; onenter?: () => void } = $props();

  let revealed = $state(false);
  let input: HTMLInputElement;
  $effect(() => {
    if (autofocus) input?.focus();
  });
</script>

<label class="field" class:dots={password && !revealed && value.length > 0}>
  <input
    bind:this={input}
    bind:value
    type={password && !revealed ? "password" : "text"}
    {placeholder}
    spellcheck="false"
    autocomplete="off"
    onkeydown={(e) => e.key === "Enter" && onenter?.()}
  />
  {#if password}
    <button class="eye" type="button" aria-label={revealed ? "Hide password" : "Show password"} onclick={() => (revealed = !revealed)}>
      <Icon src={revealed ? eyeOpen : eyeClosed} width={16} height={16} />
    </button>
  {/if}
</label>

<style>
  .field {
    position: relative;
    display: block;
    width: 276px;
    height: 44px;
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--drawer-fill);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .field:hover {
    background: var(--drawer-hover);
  }
  .field:focus-within {
    background: var(--field-focus);
  }
  input {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 0 40px 0 14px;
    color: var(--text);
    font: 500 13px var(--font-ui);
    user-select: text;
    cursor: text;
  }
  input::placeholder {
    color: var(--text);
    opacity: 0.4;
  }
  .dots input {
    color: var(--accent);
    font-size: 12px;
    letter-spacing: 2px;
  }
  .eye {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 28px;
    height: 28px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    color: var(--text);
    opacity: 0.6;
  }
  .eye:hover {
    opacity: 1;
  }
</style>
