import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlDiagnostic } from '@editor/ipc/script-check';
import { SqlCatalog } from '@editor/ipc/sql-catalog';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { SqlScriptChecker } from '@editor/models/sql-script-checker';

/** What a script is checked against: the engine, and the schema when it is loaded. */
export type CheckContext = {
  engine: EngineKind;
  schema: SqlSchemaNames | undefined;
  loadColumns: SqlColumnLoader | undefined;
};

/**
 * Checks scripts for one editor. Column names are loaded only for the tables a script uses, the first time
 * the check asks for them, and kept until `forget` (the schema changed). A table whose columns could not be
 * loaded is left out, so its columns are never judged and the next check tries again.
 */
export class ScriptDiagnostics {
  private columns = new Map<string, { schema: string; table: string; columns: string[] }>();

  constructor(private readonly check: SqlScriptChecker) {}

  /** Drops the loaded columns, for a new schema. */
  forget(): void {
    this.columns = new Map();
  }

  /** The errors of `script`: one check, then one more with the columns it asked for, if any. */
  async diagnose(script: string, context: CheckContext): Promise<SqlDiagnostic[]> {
    const first = await this.check(context.engine, script, this.catalog(context.schema));
    const loadColumns = context.loadColumns;
    if (first.columnsNeeded.length === 0 || loadColumns === undefined) {
      return first.diagnostics;
    }
    const loads = first.columnsNeeded.map(async ({ schema, table }) => {
      const loaded = await loadColumns(schema, table);
      const columns = loaded.map((column) => column.name);
      this.columns = new Map(this.columns).set(key(schema, table), { schema, table, columns });
    });
    await Promise.allSettled(loads);
    const second = await this.check(context.engine, script, this.catalog(context.schema));
    return second.diagnostics;
  }

  private catalog(schema: SqlSchemaNames | undefined): SqlCatalog | null {
    if (schema === undefined) {
      return null;
    }
    return { schemas: schema.schemas, columns: [...this.columns.values()] };
  }
}

function key(schema: string, table: string): string {
  return `${schema}\u0000${table}`;
}
