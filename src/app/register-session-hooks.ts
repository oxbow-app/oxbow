import { Injector } from '@angular/core';

/**
 * Loads the services that hook into connecting and leaving (reopening the tabs of last time, saving edited
 * queries) and creates them, which registers their hooks. Lazy, so they never weigh on the first paint.
 */
export async function registerSessionHooks(injector: Injector): Promise<void> {
  const [{ OpenTabsService }, { QueryAutosaveService }] = await Promise.all([
    import('@open-tabs/open-tabs.service'),
    import('@queries/query-autosave.service'),
  ]);
  injector.get(OpenTabsService);
  injector.get(QueryAutosaveService);
}
