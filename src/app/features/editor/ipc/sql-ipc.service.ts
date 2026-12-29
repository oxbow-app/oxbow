import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { ScriptCheck } from './script-check';
import { SqlCatalog } from './sql-catalog';
import { Utf16Span } from './utf16-span';

/**
 * Statement splitting, query parameters and the errors found before running, done in Rust so the editor and
 * the backend agree on where statements end, what a parameter is and what is a string or a name. All offsets are UTF-16 code units (string indices), in and out.
 */
@Service()
export class SqlIpcService {
  /** Every statement of `script`, in order, without its terminating delimiter. */
  splitStatements(engine: EngineKind, script: string): Promise<Utf16Span[]> {
    return invokeCommand('split_statements', { engine, script });
  }

  /**
   * The query parameters of `statements` (`:name`, and `?` where the engine uses it, named by position), each
   * once, in the order they first appear. Strings, comments, casts (`::int`) and assignments (`:=`) are not
   * parameters.
   */
  statementParameters(engine: EngineKind, statements: readonly string[]): Promise<string[]> {
    return invokeCommand('statement_parameters', { engine, statements });
  }

  /** The statement under `cursor` (a string index), or `null` when the script has no statements. */
  statementAt(engine: EngineKind, script: string, cursor: number): Promise<Utf16Span | null> {
    return invokeCommand('statement_at', { engine, script, cursor });
  }

  /**
   * The errors `script` holds before it runs: certain syntax errors always, and names `catalog` does not
   * have when it is given. Never reports what might be valid.
   */
  checkScript(
    engine: EngineKind,
    script: string,
    catalog: SqlCatalog | null,
  ): Promise<ScriptCheck> {
    return invokeCommand('check_sql', { engine, script, catalog });
  }
}
