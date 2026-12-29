import { Component, input } from '@angular/core';
import { LucideCircleCheck, LucideCircleSlash, LucideCircleX } from '@lucide/angular';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { ElapsedPipe } from '@results/format/elapsed.pipe';
import { serverMessageLevel } from './server-message-level';
import { RunMessage } from '@query-tabs/models/run-message';

/** The Messages tab: one line per statement of the last run, and the error that stopped it. */
@Component({
  selector: 'app-run-messages',
  imports: [
    ErrorMessageComponent,
    ElapsedPipe,
    LucideCircleCheck,
    LucideCircleSlash,
    LucideCircleX,
  ],
  templateUrl: './run-messages.component.html',
  styleUrl: './run-messages.component.css',
})
export class RunMessagesComponent {
  readonly messages = input.required<readonly RunMessage[]>();
  private readonly level = serverMessageLevel;
}
