import { Pipe, PipeTransform } from '@angular/core';
import { SearchMatch } from '@data-search/models/search-findings';

/** How many rows of a table hold the value: `1 row`, `12 rows`, `1,000+ rows` past the count's cap. */
@Pipe({ name: 'matchRows' })
export class MatchRowsPipe implements PipeTransform {
  transform(match: SearchMatch): string {
    const count = match.rows.toLocaleString('en-US');
    if (match.more) {
      return `${count}+ rows`;
    }
    return `${count} ${match.rows === 1 ? 'row' : 'rows'}`;
  }
}
