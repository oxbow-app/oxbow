import { Pipe, PipeTransform } from '@angular/core';
import { TriggerEvent } from '@structure/ipc/table-structure';

/** A trigger's events as its `CREATE TRIGGER` lists them: `INSERT OR UPDATE`. */
@Pipe({ name: 'triggerEvents' })
export class TriggerEventsPipe implements PipeTransform {
  transform(events: readonly TriggerEvent[]): string {
    return events.map((event) => event.toUpperCase()).join(' OR ');
  }
}
