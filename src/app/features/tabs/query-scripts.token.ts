import { InjectionToken } from '@angular/core';
import { QueryScripts } from '@tabs/models/query-scripts';

/**
 * The scripts of the open query tabs, for what saves and restores them (saved queries, `.sql` files) without
 * depending on the query tabs themselves. The query tabs provide it.
 */
export const QUERY_SCRIPTS = new InjectionToken<QueryScripts>('QUERY_SCRIPTS');
