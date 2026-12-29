import { Pipe, PipeTransform } from '@angular/core';
import { SkipReason } from '@data-search/ipc/search-event';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/** Why a table was left out, in one short sentence. */
@Pipe({ name: 'skipReason' })
export class SkipReasonPipe implements PipeTransform {
  transform(reason: SkipReason): string {
    if (reason.kind === 'timedOut') {
      return `Took longer than ${reason.seconds} seconds.`;
    }
    return describeIpcError(reason.error).title;
  }
}
