import {
  Component,
  ElementRef,
  effect,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { LucideClock } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { HistoryIpcService } from '@history/ipc/history-ipc.service';
import { HistoryPanelComponent } from '@history/history-panel/history-panel.component';
import { HistoryPopoverStateService } from '@history/history-popover-state.service';
import { historyShortcut } from '@history/history-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

let nextId = 0;

/**
 * The History button of the query toolbar and the popover it opens (⌘Y, or Ctrl+H on Windows and Linux, toggles
 * it too). The popover is the
 * browser's own (`popover="auto"`) hung from the button by the shared `ox-anchored` rule: top layer, Esc and a click outside close it. Choosing a statement closes
 * it and reports `insert` or `run`; Clear… asks for confirmation first.
 */
@Component({
  selector: 'app-history-popover',
  imports: [ConfirmSheetComponent, HistoryPanelComponent, IconButtonComponent, LucideClock],
  templateUrl: './history-popover.component.html',
  styleUrl: './history-popover.component.css',
})
export class HistoryPopoverComponent {
  private readonly ipc = inject(HistoryIpcService);
  private readonly state = inject(HistoryPopoverStateService);
  private readonly shortcut = historyShortcut(inject(PLATFORM));
  private readonly surface = viewChild.required<ElementRef<HTMLElement>>('surface');
  private readonly anchor = `--history-popover-${nextId++}`;
  private readonly panel = viewChild(HistoryPanelComponent);

  /** The connection whose statements are listed first. */
  readonly connectionId = input<string | null>(null);

  readonly insert = output<string>();
  readonly run = output<string>();

  /** Whether the browser's popover is showing, as far as this component has asked for or heard of. */
  private shown = false;

  private readonly asking = signal(false);
  private readonly clearError = signal<string | null>(null);

  constructor() {
    // The state is the source of truth (⌘Y, the button); the browser's popover follows it.
    effect(() => {
      const open = this.state.isOpen();
      const surface = this.surface().nativeElement;
      if (open === this.shown) {
        return;
      }
      this.shown = open;
      if (open) {
        surface.showPopover();
      } else {
        surface.hidePopover();
      }
    });
  }

  private onToggle(event: ToggleEvent): void {
    const open = event.newState === 'open';
    this.shown = open;
    this.state.set(open);
    if (open) {
      this.panel()?.focusSearch();
    }
  }

  private choose(sql: string, action: 'insert' | 'run'): void {
    this.state.close();
    // Let the browser put the focus back first; the editor takes it from there.
    queueMicrotask(() => (action === 'insert' ? this.insert.emit(sql) : this.run.emit(sql)));
  }

  private askToClear(): void {
    this.state.close();
    this.clearError.set(null);
    this.asking.set(true);
  }

  private async clear(): Promise<void> {
    try {
      await this.ipc.clear();
      this.asking.set(false);
    } catch (failure) {
      this.clearError.set(describeIpcError(toIpcError(failure)).title);
    }
  }
}
