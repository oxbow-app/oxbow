import { Pipe, PipeTransform } from '@angular/core';
import { TriggerTiming } from '@structure/ipc/table-structure';

const SQL: Record<TriggerTiming, string> = {
  before: 'BEFORE',
  after: 'AFTER',
  insteadOf: 'INSTEAD OF',
};

/** A trigger's timing as SQL spells it: `insteadOf` → `INSTEAD OF`. */
@Pipe({ name: 'triggerTiming' })
export class TriggerTimingPipe implements PipeTransform {
  transform(timing: TriggerTiming): string {
    return SQL[timing];
  }
}
