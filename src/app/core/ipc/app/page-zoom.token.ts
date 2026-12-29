import { InjectionToken } from '@angular/core';

/**
 * The page's zoom factor, to turn page pixels into the window's when the backend places a menu. The app provides
 * the zoom the user chose; without it the page is taken as unzoomed.
 */
export const PAGE_ZOOM = new InjectionToken<() => number>('PAGE_ZOOM', {
  providedIn: 'root',
  factory: () => () => 1,
});
