import { Pipe, PipeTransform } from '@angular/core';

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Seconds as the two largest units that matter: `45 s`, `3 min 4 s`, `2 h 5 min`, `3 d 1 h`; empty for null. */
@Pipe({ name: 'elapsed' })
export class ElapsedPipe implements PipeTransform {
  transform(seconds: number | null): string {
    if (seconds === null || seconds < 0) {
      return '';
    }
    if (seconds < MINUTE) {
      return `${seconds} s`;
    }
    if (seconds < HOUR) {
      return `${Math.floor(seconds / MINUTE)} min ${seconds % MINUTE} s`;
    }
    if (seconds < DAY) {
      return `${Math.floor(seconds / HOUR)} h ${Math.floor((seconds % HOUR) / MINUTE)} min`;
    }
    return `${Math.floor(seconds / DAY)} d ${Math.floor((seconds % DAY) / HOUR)} h`;
  }
}
