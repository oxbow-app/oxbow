import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { DdlStatement } from './ddl-statement';
import { DiagramLayout } from './diagram-layout';
import { SchemaChange } from './schema-change';
import { SchemaDiagram } from './schema-diagram';

/** The diagram of a schema, where its tables were left, and changes to the schema made from it. Every promise rejects with an `IpcError`. */
@Service()
export class DiagramIpcService {
  /**
   * Every table and view of a schema with columns, keys and indexes, and the foreign keys between them, for
   * the diagram. A schema that does not exist is an empty diagram.
   */
  loadSchemaDiagram(sessionId: string, schema: string): Promise<SchemaDiagram> {
    return invokeCommand('load_schema_diagram', { sessionId, schema });
  }

  /**
   * The DDL `applySchemaChanges` would run for `changes` to tables of `schema`, in order, without touching the
   * database. An invalid change rejects with `invalidSchemaChange`.
   */
  previewSchemaChanges(
    sessionId: string,
    schema: string,
    changes: readonly SchemaChange[],
  ): Promise<DdlStatement[]> {
    return invokeCommand('preview_schema_changes', { sessionId, schema, changes });
  }

  /**
   * Applies `changes` to tables of `schema`: all or nothing on PostgreSQL; statement by statement on MySQL,
   * which commits each one (a table's consecutive changes share one `ALTER TABLE` where they can). A rejected
   * statement rejects with `schemaChangeFailed`, whose `applied` says how many changes stayed applied.
   */
  applySchemaChanges(
    sessionId: string,
    schema: string,
    changes: readonly SchemaChange[],
  ): Promise<void> {
    return invokeCommand('apply_schema_changes', { sessionId, schema, changes });
  }

  /** Where the tables of `schema`'s diagram were left on the connection; no positions the first time. */
  loadDiagramLayout(connectionId: string, schema: string): Promise<DiagramLayout> {
    return invokeCommand('load_diagram_layout', { connectionId, schema });
  }

  /** Remembers where the tables of `schema`'s diagram are; an empty layout forgets them. */
  saveDiagramLayout(connectionId: string, schema: string, layout: DiagramLayout): Promise<void> {
    return invokeCommand('save_diagram_layout', { connectionId, schema, layout });
  }
}
