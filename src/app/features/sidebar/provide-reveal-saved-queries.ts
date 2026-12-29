import { Provider, inject } from '@angular/core';
import { REVEAL_SAVED_QUERIES } from '@queries/reveal-saved-queries.token';
import { SidebarLayoutService } from '@sidebar/sidebar-layout.service';

/** Reveals the saved queries by expanding the sidebar's Queries section. */
export function provideRevealSavedQueries(): Provider {
  return {
    provide: REVEAL_SAVED_QUERIES,
    useFactory: () => {
      const layout = inject(SidebarLayoutService);
      return () => layout.expand('queries');
    },
  };
}
