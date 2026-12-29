import { Pipe, PipeTransform } from '@angular/core';
import { GrantScope } from '@server-admin/ipc/grant-scope';
import { scopeLabel } from '@server-admin/users/scope-label';

/** Where a grant applies, as the Users tab lists it: `Database shop`, `Table sales.orders`. */
@Pipe({ name: 'scopeLabel' })
export class ScopeLabelPipe implements PipeTransform {
  transform(scope: GrantScope): string {
    return scopeLabel(scope);
  }
}
