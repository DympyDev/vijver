// Transport between windows and the Rust core. Outside Tauri (plain `pnpm dev` in a
// browser) everything is served by the in-memory mock, so UI work doesn't need the shell.
import type { UnlistenFn } from "@tauri-apps/api/event";
import { mock } from "./mock";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri) return mock.call<T>(cmd, args);
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauri) return mock.on(event, handler);
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => handler(e.payload));
}
