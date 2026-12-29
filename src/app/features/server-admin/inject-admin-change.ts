import { Signal, computed, inject, resource, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ChangeRunner } from '@server-admin/change-runners';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/** The preview and the apply step every administration sheet shares. */
export type AdminChangeState = {
  /** The statements the change will run, while the form is valid. */
  readonly statements: Signal<readonly string[] | undefined>;
  readonly previewLoading: Signal<boolean>;
  readonly previewError: Signal<string | null>;
  readonly busy: Signal<boolean>;
  /** Why applying failed, shown above the buttons. */
  readonly applyError: Signal<string | null>;
  /** Runs the change; resolves true once the server took it. */
  apply(): Promise<boolean>;
};

/**
 * Previews `change` on `sessionId` while it is defined (the form is valid) and applies it on request, through
 * `runner`. Call it in an injection context.
 */
export function injectAdminChange<C>(
  sessionId: Signal<string>,
  change: Signal<C | undefined>,
  runner: ChangeRunner<C>,
): AdminChangeState {
  const ipc = inject(ServerAdminIpcService);
  const preview = resource({
    params: () => {
      const current = change();
      return current === undefined
        ? undefined
        : { sessionId: sessionId(), change: runner.forPreview(current) };
    },
    loader: ({ params }) => runner.preview(ipc, params.sessionId, params.change),
  });
  const busy = signal(false);
  const applyError = signal<string | null>(null);

  return {
    statements: computed(() => (preview.hasValue() ? preview.value() : undefined)),
    previewLoading: preview.isLoading,
    previewError: computed(() => {
      const error = preview.error();
      return error ? describeIpcError(toIpcError(error)).title : null;
    }),
    busy,
    applyError,
    apply: async () => {
      const current = change();
      if (current === undefined) {
        return false;
      }
      busy.set(true);
      applyError.set(null);
      try {
        await runner.apply(ipc, sessionId(), current);
        return true;
      } catch (failure) {
        const { title, detail } = describeIpcError(toIpcError(failure));
        applyError.set(detail ? `${title} ${detail}` : title);
        return false;
      } finally {
        busy.set(false);
      }
    },
  };
}
