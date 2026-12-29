import { InjectionToken } from '@angular/core';

/**
 * Resolves once the features that hook into connecting and leaving (reopening the tabs of last time, saving edited
 * queries) have registered their hooks. The app provides it; without one, nothing is waited for.
 */
export const SESSION_HOOKS_READY = new InjectionToken<() => Promise<void>>('SESSION_HOOKS_READY', {
  providedIn: 'root',
  factory: () => () => Promise.resolve(),
});
