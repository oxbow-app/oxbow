import { DestroyRef, assertInInjectionContext, inject } from '@angular/core';

/** What a backend event subscription resolves with: the function that stops it (async at runtime in Tauri). */
type Unlisten = () => void | Promise<void>;

/**
 * Stops a backend event subscription (`listen` from Tauri, through an IPC service's `onX`) when the service or
 * component that made it is destroyed, also when it is destroyed before the subscription resolved. A
 * subscription that fails (no backend: tests, a plain browser) or a stop that fails (the window is closing) is
 * fine. Outside an injection context, pass the owner's `DestroyRef`.
 */
export function unlistenOnDestroy(listening: Promise<Unlisten>, destroyRef?: DestroyRef): void {
  if (destroyRef === undefined) {
    assertInInjectionContext(unlistenOnDestroy);
  }
  const owner = destroyRef ?? inject(DestroyRef);
  let unlisten: Unlisten | undefined;
  let destroyed = false;
  const stop = (off: Unlisten): void => void Promise.resolve(off()).catch(() => undefined);
  owner.onDestroy(() => {
    destroyed = true;
    if (unlisten !== undefined) {
      stop(unlisten);
    }
  });
  listening
    .then((off) => {
      if (destroyed) {
        stop(off);
        return;
      }
      unlisten = off;
    })
    .catch(() => undefined);
}
