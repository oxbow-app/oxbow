import { Pipe, PipeTransform } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';

/** `{{ connection.engine | engineLabel }}` → "PostgreSQL". */
@Pipe({ name: 'engineLabel' })
export class EngineLabelPipe implements PipeTransform {
  transform(engine: EngineKind): string {
    return ENGINE_LABELS[engine];
  }
}
