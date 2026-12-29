import { WritableSignal } from '@angular/core';

/** The SQL of each open query tab, as its editor holds it. */
export type QueryScripts = {
  /** The script of the query tab with this id; undefined for any other id. */
  scriptOf(tabId: string): WritableSignal<string> | undefined;
};
