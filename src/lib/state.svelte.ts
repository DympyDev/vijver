// Frontend half of the service pattern (src-tauri/src/state.rs): a reactive mirror of
// one service's published snapshot.
import { call, on } from "./bridge";

export class ServiceState<T> {
  value = $state.raw<T | undefined>(undefined);

  constructor(readonly name: string) {
    // Subscribe first so nothing published between the two steps is missed.
    // A service that publishes once (e.g. the widget list) could publish while this window
    // is still starting; if the first read finds nothing, look again a little later.
    const read = () =>
      call<T | null>("state_get", { name }).then((v) => {
        if (v !== null && this.value === undefined) this.value = v;
      });
    on<T>(`state://${name}`, (v) => (this.value = v))
      .then(read)
      .then(() => {
        for (const ms of [500, 2000, 5000]) setTimeout(() => this.value === undefined && read(), ms);
      });
  }
}
