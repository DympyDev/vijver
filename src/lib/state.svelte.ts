// Frontend half of the service pattern (src-tauri/src/state.rs): a reactive mirror of
// one service's published snapshot.
import { call, on } from "./bridge";

export class ServiceState<T> {
  value = $state.raw<T | undefined>(undefined);

  constructor(readonly name: string) {
    // Subscribe first so nothing published between the two steps is missed.
    on<T>(`state://${name}`, (v) => (this.value = v)).then(() =>
      call<T | null>("state_get", { name }).then((v) => {
        if (v !== null && this.value === undefined) this.value = v;
      }),
    );
  }
}
