import { Provider } from '@angular/core';
import { provideQueryScripts } from '@query-tabs/provide-query-scripts';
import { provideConnectionOpener } from '@session/provide-connection-opener';
import { provideRevealSavedQueries } from '@sidebar/provide-reveal-saved-queries';

/**
 * Wires the ports some features declare to the features that fill them, so neither imports the other: the
 * connection list opens connections through the session, saved queries and `.sql` files read the query tabs'
 * scripts, and a rename reveals the sidebar's saved queries. The app and the tests both use it.
 */
export function provideFeatureLinks(): Provider[] {
  return [provideConnectionOpener(), provideQueryScripts(), provideRevealSavedQueries()];
}
