import { InjectionToken } from '@angular/core';

/**
 * Brings the saved queries list into view (the sidebar expands its Queries section), so an inline rename can be
 * seen. The sidebar provides it; without one, nothing is revealed.
 */
export const REVEAL_SAVED_QUERIES = new InjectionToken<() => void>('REVEAL_SAVED_QUERIES', {
  providedIn: 'root',
  factory: () => () => undefined,
});
