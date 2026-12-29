import { Component, input, output } from '@angular/core';
import {
  LucideAlignLeft,
  LucideListTree,
  LucideListVideo,
  LucidePlay,
  LucideSquare,
} from '@lucide/angular';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { ShortcutPipe } from '@shared/platform/shortcut.pipe';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';

/**
 * The toolbar above the SQL editor: Format, then Run All, Stop, Explain and Run with their shortcuts. Project
 * anything else (breadcrumb) into the left side; it pushes the buttons to the right. Content marked `toolbarTools` is
 * projected before Format (the History button).
 */
@Component({
  selector: 'ox-editor-toolbar',
  imports: [
    ShortcutKeysComponent,
    IconButtonComponent,
    LucideAlignLeft,
    LucideListTree,
    LucidePlay,
    LucideListVideo,
    LucideSquare,
    ShortcutPipe,
  ],
  templateUrl: './editor-toolbar.component.html',
  styleUrl: './editor-toolbar.component.css',
})
export class EditorToolbarComponent {
  /** A run is in flight: Run and Run All are disabled. */
  readonly running = input(false);
  /** Something Stop can stop is in flight: a run, or a fetch past the row cap. */
  readonly canStop = input(false);
  /** The editor has nothing to run (empty script). */
  readonly empty = input(false);
  /** There is no session to run on yet (the connection is opening): Run, Run All and Explain are disabled. */
  readonly offline = input(false);

  readonly format = output<void>();
  readonly run = output<void>();
  readonly runAll = output<void>();
  /** The plan of the statement under the cursor; it runs nothing. */
  readonly explain = output<void>();
  readonly stop = output<void>();
}
