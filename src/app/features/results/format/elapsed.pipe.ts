import { Pipe, PipeTransform } from '@angular/core';
import { formatElapsed } from './format-elapsed';

/** `{{ summary.elapsedMs | elapsed }}`: "84 ms", "1.24 s". */
@Pipe({ name: 'elapsed' })
export class ElapsedPipe implements PipeTransform {
  transform(milliseconds: number): string {
    return formatElapsed(milliseconds);
  }
}
