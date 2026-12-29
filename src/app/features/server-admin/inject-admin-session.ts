import { DestroyRef, ResourceRef, inject, resource } from '@angular/core';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';
import { SessionStateService } from '@session/session-state.service';

/**
 * A session of the window's connection and database for a server administration tab, opened beside the
 * window's own so a long statement in the editor never holds the tab up. A new one opens when the window's
 * session changes, and the previous one, like the last one when the tab closes, is closed. Call it in an
 * injection context.
 */
export function injectAdminSession(): ResourceRef<string | undefined> {
  const sessionState = inject(SessionStateService);
  const admin = inject(ServerAdminIpcService);
  const sessions = inject(SessionsIpcService);
  let open: string | null = null;
  let destroyed = false;

  const close = (sessionId: string | null): void => {
    if (sessionId !== null) {
      // Closing only frees the connection; a failure leaves it to the window's next reload.
      sessions.close(sessionId).catch(() => undefined);
    }
  };

  inject(DestroyRef).onDestroy(() => {
    destroyed = true;
    close(open);
    open = null;
  });

  return resource({
    params: () => sessionState.sessionId() ?? undefined,
    loader: async ({ params: sessionId }) => {
      const opened = await admin.openSession(sessionId);
      if (destroyed) {
        close(opened);
        return opened;
      }
      close(open);
      open = opened;
      return opened;
    },
  });
}
