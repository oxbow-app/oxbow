import { Pipe, PipeTransform } from '@angular/core';
import { StructureColumn } from '@structure/ipc/table-structure';

/**
 * How a column gets its value when it is not a plain default: `IDENTITY ALWAYS`, `AUTO_INCREMENT`,
 * `GENERATED (price * quantity) STORED`, and `ON UPDATE CURRENT_TIMESTAMP` after any of them. Empty for an
 * ordinary column.
 */
@Pipe({ name: 'columnExtra' })
export class ColumnExtraPipe implements PipeTransform {
  transform(column: StructureColumn): string {
    const onUpdate = column.onUpdate === null ? '' : `ON UPDATE ${column.onUpdate}`;
    return [this.source(column), onUpdate].filter((part) => part !== '').join(' ');
  }

  private source(column: StructureColumn): string {
    if (column.generated !== null) {
      const { expression, stored } = column.generated;
      const wrapped = expression.startsWith('(') ? expression : `(${expression})`;
      return `GENERATED ${wrapped} ${stored ? 'STORED' : 'VIRTUAL'}`;
    }
    switch (column.identity) {
      case 'always':
        return 'IDENTITY ALWAYS';
      case 'byDefault':
        return 'IDENTITY BY DEFAULT';
      case 'autoIncrement':
        return 'AUTO_INCREMENT';
      case null:
        return '';
    }
  }
}
