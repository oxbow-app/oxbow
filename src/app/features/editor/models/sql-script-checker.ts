import { EngineKind } from '@core/ipc/common/engine-kind';
import { ScriptCheck } from '@editor/ipc/script-check';
import { SqlCatalog } from '@editor/ipc/sql-catalog';

/** Finds the errors of a script before it runs; without a catalog, only syntax errors. */
export type SqlScriptChecker = (
  engine: EngineKind,
  script: string,
  catalog: SqlCatalog | null,
) => Promise<ScriptCheck>;
