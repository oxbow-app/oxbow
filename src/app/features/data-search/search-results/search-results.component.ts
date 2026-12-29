import { Component, input, output } from '@angular/core';
import { LucideTable2 } from '@lucide/angular';
import { SearchMatch, SearchSkip } from '@data-search/models/search-findings';
import { MatchRowsPipe } from './match-rows.pipe';
import { SkipReasonPipe } from './skip-reason.pipe';

/**
 * What a search found, one row per table with how many rows hold the value; choosing one opens the table
 * filtered to them. The tables left out (too slow, or unreadable) follow, each with its reason.
 */
@Component({
  selector: 'app-search-results',
  imports: [LucideTable2, MatchRowsPipe, SkipReasonPipe],
  templateUrl: './search-results.component.html',
  styleUrl: './search-results.component.css',
})
export class SearchResultsComponent {
  readonly matches = input.required<readonly SearchMatch[]>();
  readonly skips = input.required<readonly SearchSkip[]>();
  /** Whether names carry their schema: the connection has more than one. */
  readonly showSchema = input(false);
  readonly opened = output<SearchMatch>();
}
