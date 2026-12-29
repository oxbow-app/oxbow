import { Provider } from '@angular/core';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';

/** Lets saved queries and `.sql` files read and set the scripts of the open query tabs. */
export function provideQueryScripts(): Provider {
  return { provide: QUERY_SCRIPTS, useExisting: QuerySessionsService };
}
