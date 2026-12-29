import { Pipe, PipeTransform } from '@angular/core';

/** How a parameter is written in the panel: `:name`, or `?1` for the first `?` (names that are numbers). */
@Pipe({ name: 'parameterLabel' })
export class ParameterLabelPipe implements PipeTransform {
  transform(name: string): string {
    return /^\d+$/.test(name) ? `?${name}` : `:${name}`;
  }
}
