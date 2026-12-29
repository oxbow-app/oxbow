import { Pipe, PipeTransform } from '@angular/core';
import { ReferentialAction } from '@structure/ipc/table-structure';

const SQL: Record<ReferentialAction, string> = {
  noAction: 'NO ACTION',
  restrict: 'RESTRICT',
  cascade: 'CASCADE',
  setNull: 'SET NULL',
  setDefault: 'SET DEFAULT',
};

/** A foreign key action as SQL spells it: `cascade` → `CASCADE`. */
@Pipe({ name: 'referentialAction' })
export class ReferentialActionPipe implements PipeTransform {
  transform(action: ReferentialAction): string {
    return SQL[action];
  }
}
