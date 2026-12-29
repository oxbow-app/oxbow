import { Component, input } from '@angular/core';
import {
  LucideCircleCheck,
  LucideCircleSlash,
  LucideCircleX,
  LucideLoaderCircle,
} from '@lucide/angular';
import { QueryRun } from '@core/ipc/sessions/run/query-run';

/** How a statement's run ended, or that it is still running: on its result tab and in the list of results. */
@Component({
  selector: 'app-result-status-icon',
  imports: [LucideCircleCheck, LucideCircleSlash, LucideCircleX, LucideLoaderCircle],
  templateUrl: './result-status-icon.component.html',
  styleUrl: './result-status-icon.component.css',
})
export class ResultStatusIconComponent {
  readonly status = input.required<ReturnType<QueryRun['status']>>();
}
