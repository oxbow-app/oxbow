import { EngineKind } from '@core/ipc/common/engine-kind';

/**
 * The SQL that pending changes would run, for Preview SQL in the pending changes bar: the engine whose
 * highlighting shows it, and how to get the statements as one script (empty when there is nothing to run). The
 * owner gives a new one whenever the changes change, so an open preview loads again.
 */
export type PendingSql = {
  engine: EngineKind;
  load(): Promise<string>;
};
