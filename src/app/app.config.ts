import {
  ApplicationConfig,
  Injector,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from '@angular/core';
import { provideRouter } from '@angular/router';
import { provideLucideConfig } from '@lucide/angular';
import { AppearanceService } from '@shared/appearance/appearance.service';
import { CodeFontService } from '@shared/display/code-font.service';
import { ZoomService } from '@shared/display/zoom.service';
import { PAGE_ZOOM } from '@core/ipc/app/page-zoom.token';
import { ContextMenusService } from '@shared/context-menu/context-menus.service';
import { isSettingsWindow } from '@shared/runtime/is-settings-window';
import { SESSION_HOOKS_READY } from '@session/session-hooks-ready.token';
import { registerSessionHooks } from './register-session-hooks';
import { routes } from './app.routes';
import { provideFeatureLinks } from './provide-feature-links';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes),
    provideFeatureLinks(),
    // Native menus open where the zoomed page asked, in the window's pixels.
    {
      provide: PAGE_ZOOM,
      useFactory: () => {
        const zoom = inject(ZoomService);
        return () => zoom.zoom();
      },
    },
    // Reopening the last connection at startup waits for the hooks that reopen its tabs.
    {
      provide: SESSION_HOOKS_READY,
      useFactory: () => {
        const injector = inject(Injector);
        return () => registerSessionHooks(injector);
      },
    },
    // Mirrors --size-icon (16px) and the design skill's 1.75 stroke; CSS still sizes dense 14px icons.
    provideLucideConfig({ size: 16, strokeWidth: 1.75 }),
    // Native menu items (New Tab, Run…) reach the workspace as events. Loaded lazily with the workspace code,
    // so listening never blocks or weighs on the first paint.
    provideAppInitializer(() => {
      const injector = inject(Injector);
      // Light, dark or as macOS, in every window (Settings > General).
      injector.get(AppearanceService).start();
      // The zoom, and the code font and sizes of the editor and the grid (Settings > General), in every window.
      injector.get(ZoomService).start();
      injector.get(CodeFontService);
      // The Settings window shows panes only: the workspace's menu actions, tabs and autosave stay in the main one.
      if (isSettingsWindow()) {
        return;
      }
      // Our native context menus in place of the webview's (text fields get a short edit menu).
      injector.get(ContextMenusService).listen();
      void import('@app-menu/menu-actions.service').then(({ MenuActionsService }) =>
        injector.get(MenuActionsService).listen(),
      );
      // Reopening the tabs of last time and saving edited queries hook into connect and disconnect, so they
      // start with the app, not with the first query tab.
      void registerSessionHooks(injector);
      // Looking for a new version waits for the window, and only happens in the main one.
      void import('@updates/updates.service').then(({ UpdatesService }) =>
        injector.get(UpdatesService).start(),
      );
    }),
  ],
};
