import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { SchemaObjectRef } from '@core/ipc/common/schema-object-ref';
import { SchemaObjects } from './schema-objects';

/** The objects of a schema and their definitions. Every promise rejects with an `IpcError`. */
@Service()
export class SchemaObjectsIpcService {
  /** The routines, sequences, enum types and events of a schema; a list the engine lacks comes back empty. */
  loadSchemaObjects(sessionId: string, schema: string): Promise<SchemaObjects> {
    return invokeCommand('load_schema_objects', { sessionId, schema });
  }

  /** The `CREATE` script of one object listed by `loadSchemaObjects`. */
  loadObjectDefinition(
    sessionId: string,
    schema: string,
    object: SchemaObjectRef,
  ): Promise<string> {
    return invokeCommand('load_object_definition', { sessionId, schema, object });
  }
}
