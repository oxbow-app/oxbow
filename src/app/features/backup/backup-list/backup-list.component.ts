import { Component, input, model } from '@angular/core';
import { BackupChoice } from '@backup/models/backup-choice';

/**
 * The files Restore can run, one radio button each: `<app-backup-list [choices]="choices" [(selected)]="path" />`.
 * Arrow keys move the choice, as in any radio group.
 */
@Component({
  selector: 'app-backup-list',
  templateUrl: './backup-list.component.html',
  styleUrl: './backup-list.component.css',
})
export class BackupListComponent {
  readonly choices = input.required<readonly BackupChoice[]>();
  /** The path of the chosen file. */
  readonly selected = model<string | null>(null);
  readonly disabled = input(false);

  private readonly groupName = `backup-list-${crypto.randomUUID()}`;
}
