import { Pipe, PipeTransform } from '@angular/core';

/** Key columns as one line: `tenant_id, id`. */
@Pipe({ name: 'columnList' })
export class ColumnListPipe implements PipeTransform {
  transform(columns: readonly string[]): string {
    return columns.join(', ');
  }
}
