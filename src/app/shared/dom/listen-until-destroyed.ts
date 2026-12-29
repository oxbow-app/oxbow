import { DestroyRef, assertInInjectionContext, inject } from '@angular/core';

/** How to listen: in the capture phase, and which `DestroyRef` ends it when not the current one. */
export type ListenOptions = {
  capture?: boolean;
  destroyRef?: DestroyRef;
};

/**
 * Adds `handler` for `type` on `target` and removes it when the service or component that listens is destroyed, so
 * a listener on the document or the window never outlives its owner (each test's injector, for instance). Outside
 * an injection context, pass the owner's `DestroyRef` in `options`. A missing target (`defaultView` without a
 * window) adds nothing.
 */
export function listenUntilDestroyed<K extends keyof WindowEventMap>(
  target: Window | null,
  type: K,
  handler: (event: WindowEventMap[K]) => void,
  options?: ListenOptions,
): void;
export function listenUntilDestroyed<K extends keyof DocumentEventMap>(
  target: Document,
  type: K,
  handler: (event: DocumentEventMap[K]) => void,
  options?: ListenOptions,
): void;
export function listenUntilDestroyed<K extends keyof HTMLElementEventMap>(
  target: HTMLElement,
  type: K,
  handler: (event: HTMLElementEventMap[K]) => void,
  options?: ListenOptions,
): void;
export function listenUntilDestroyed(
  target: EventTarget | null,
  type: string,
  handler: (event: Event) => void,
  options: ListenOptions = {},
): void {
  if (options.destroyRef === undefined) {
    assertInInjectionContext(listenUntilDestroyed);
  }
  const destroyRef = options.destroyRef ?? inject(DestroyRef);
  if (target === null) {
    return;
  }
  const controller = new AbortController();
  target.addEventListener(type, handler, { capture: options.capture, signal: controller.signal });
  destroyRef.onDestroy(() => controller.abort());
}
