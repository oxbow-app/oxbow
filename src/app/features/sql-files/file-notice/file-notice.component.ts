import { Component, input, output } from '@angular/core';
import { LucideFileWarning } from '@lucide/angular';
import { ButtonComponent } from '@shared/button/button.component';
import { FileState } from '@sql-files/models/file-state';

/**
 * The line above a file tab's editor when its file needs a decision: another program changed it (Reload or
 * Overwrite) or removed it (Save it again), or the last read or save failed.
 */
@Component({
  selector: 'app-file-notice',
  imports: [ButtonComponent, LucideFileWarning],
  templateUrl: './file-notice.component.html',
  styleUrl: './file-notice.component.css',
})
export class FileNoticeComponent {
  readonly state = input.required<FileState>();
  /** Reload: drop the tab's text and read the file again. */
  readonly reload = output<void>();
  /** Overwrite (or Save, for a removed file): write the tab's text to the file. */
  readonly overwrite = output<void>();
}
