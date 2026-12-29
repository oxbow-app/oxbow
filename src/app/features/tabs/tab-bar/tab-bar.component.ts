import { Component, computed, inject, input, output, signal } from '@angular/core';
import { Tab, TabList } from '@angular/aria/tabs';
import { CdkDrag, CdkDropList, CdkDragDrop } from '@angular/cdk/drag-drop';
import {
  LucideActivity,
  LucideBot,
  LucideCog,
  LucideEye,
  LucideFileCode,
  LucideLayers,
  LucidePlus,
  LucideSquareFunction,
  LucideTable2,
  LucideTextSearch,
  LucideUsers,
  LucideWorkflow,
  LucideX,
  LucideZap,
} from '@lucide/angular';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { PLATFORM } from '@shared/platform/platform.token';
import { WindowControlsComponent } from '@shared/window-chrome/window-controls/window-controls.component';
import { InlineNameFieldComponent } from '@shared/inline-name-field/inline-name-field.component';
import { WorkspaceTab } from '@tabs/models/workspace-tab';

/**
 * The workspace tab bar (Angular Aria tabs: arrow keys move between tabs, Enter or Space selects). It must sit
 * inside an `ngTabs` element that also holds one `ngTabPanel` per tab, as the window shell does. Presentational:
 * the parent owns the tabs and handles the outputs. Middle click closes a tab; right-click or ⇧F10 opens its native menu (Rename for query tabs, Close Tab, Close Other Tabs); a double-click on a query tab renames it inline. The empty part of the bar drags
 * the window. On Windows and Linux the bar ends with the window's buttons (minimize, maximize, close).
 */
@Component({
  selector: 'app-tab-bar',
  imports: [
    TabList,
    Tab,
    CdkDropList,
    CdkDrag,
    IconButtonComponent,
    InlineNameFieldComponent,
    WindowControlsComponent,
    LucideActivity,
    LucideBot,
    LucideUsers,
    LucideEye,
    LucideFileCode,
    LucideLayers,
    LucideTable2,
    LucideTextSearch,
    LucideWorkflow,
    LucideX,
    LucidePlus,
    LucideCog,
    LucideSquareFunction,
    LucideZap,
  ],
  templateUrl: './tab-bar.component.html',
  styleUrl: './tab-bar.component.css',
})
export class TabBarComponent {
  /** Outside macOS the window has no title bar, so its buttons close the bar, after the robot and "+". */
  private readonly windowControls = inject(PLATFORM) !== 'macos';

  readonly tabs = input.required<readonly WorkspaceTab[]>();
  readonly activeId = input.required<string | null>();
  /** Tabs tied to a file whose edits are not saved to it yet; they show a dot. */
  readonly editedIds = input<ReadonlySet<string>>(new Set());
  readonly selected = output<string>();
  readonly closed = output<string>();
  /** The "+" button: create a new saved query. */
  readonly created = output<void>();
  /** The robot button: the parent opens the Agent Activity tab. */
  readonly agentRequested = output<void>();
  /** A tab was dragged (or moved with ⌃⇧←/→) to a new index. */
  readonly moved = output<{ id: string; to: number }>();
  /** A query tab was renamed inline: the saved query to rename and its new name. */
  readonly renamed = output<{ queryId: string; name: string }>();

  private readonly menus = inject(NativeMenuIpcService);
  /** The tab whose title is being edited inline. */
  private readonly renamingId = signal<string | null>(null);
  private readonly hasOthers = computed(() => this.tabs().length > 1);

  private select(id: string | undefined): void {
    if (id === undefined || id === this.activeId()) {
      return;
    }
    this.selected.emit(id);
  }

  private closeOnMiddleClick(event: MouseEvent, id: string): void {
    if (event.button !== 1) {
      return;
    }
    event.preventDefault();
    this.closed.emit(id);
  }

  private close(event: Event, id: string): void {
    event.stopPropagation();
    this.closed.emit(id);
  }

  /** Drop of a dragged tab: its new index in the strip. */
  private drop(event: CdkDragDrop<unknown>): void {
    const tab = this.tabs()[event.previousIndex];
    if (tab !== undefined && event.previousIndex !== event.currentIndex) {
      this.moved.emit({ id: tab.id, to: event.currentIndex });
    }
  }

  private onKeydown(event: KeyboardEvent, tab: WorkspaceTab): void {
    if (
      event.ctrlKey &&
      event.shiftKey &&
      (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
    ) {
      event.preventDefault();
      event.stopPropagation();
      const index = this.tabs().findIndex((open) => open.id === tab.id);
      this.moved.emit({ id: tab.id, to: index + (event.key === 'ArrowLeft' ? -1 : 1) });
      return;
    }
    if (isMenuKey(event)) {
      event.preventDefault();
      this.openMenu(tab, menuAnchor(event.currentTarget as HTMLElement));
    }
  }

  /** Right-click on a tab: its native menu at the pointer. */
  private onContextMenu(event: MouseEvent, tab: WorkspaceTab): void {
    event.preventDefault();
    this.openMenu(tab, { x: event.clientX, y: event.clientY });
  }

  /** Shows the tab's menu: Rename (saved query tabs only), Close Tab, Close Other Tabs (enabled with other tabs open). */
  private openMenu(tab: WorkspaceTab, at: { x: number; y: number }): void {
    void this.menus.popup(
      [
        ...(tab.kind === 'query' && tab.queryId !== null
          ? [
              { kind: 'item' as const, text: 'Rename', choose: () => this.startRename(tab) },
              { kind: 'separator' as const },
            ]
          : []),
        { kind: 'item', text: 'Close Tab', choose: () => this.closed.emit(tab.id) },
        {
          kind: 'item',
          text: 'Close Other Tabs',
          enabled: this.hasOthers(),
          choose: () => this.closeOthers(tab),
        },
      ],
      at,
    );
  }

  private closeOthers(tab: WorkspaceTab): void {
    for (const other of this.tabs()) {
      if (other.id !== tab.id) {
        this.closed.emit(other.id);
      }
    }
  }

  /** Only a saved query has a name to change; an agent's unsaved SQL gets one when it is saved. */
  private startRename(tab: WorkspaceTab): void {
    if (tab.kind === 'query' && tab.queryId !== null) {
      this.renamingId.set(tab.id);
    }
  }

  private commitRename(tab: WorkspaceTab, name: string): void {
    this.renamingId.set(null);
    if (tab.kind === 'query' && tab.queryId !== null) {
      this.renamed.emit({ queryId: tab.queryId, name });
    }
  }
}
