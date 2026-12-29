import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ObjectSelection } from '@core/ipc/common/object-selection';

/** Preview SQL and Apply of a definition tab. Every promise rejects with an `IpcError`. */
@Service()
export class DefinitionsIpcService {
  /** Every statement Apply would run for `script`, `BEGIN` and `COMMIT` included; nothing is sent. */
  previewDefinition(sessionId: string, object: ObjectSelection, script: string): Promise<string[]> {
    return invokeCommand('preview_object_definition', {
      sessionId,
      schema: object.schema,
      object: object.ref,
      script,
    });
  }

  /** Replaces the function, procedure or trigger with the one `script` creates. */
  applyDefinition(sessionId: string, object: ObjectSelection, script: string): Promise<void> {
    return invokeCommand('apply_object_definition', {
      sessionId,
      schema: object.schema,
      object: object.ref,
      script,
    });
  }
}
