import { Component, ElementRef, computed, inject, input, output, viewChild } from '@angular/core';
import { LucideEllipsis } from '@lucide/angular';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQueryAction } from '@queries/saved-query-menu/saved-query-action';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/**
 * The "…" button of a saved query row and its menu, a native one (Rename, Duplicate, Copy SQL, Move to Folder ▸,
 * Remove from Folder when it is in one, Move Up, Move Down, Delete…), as the design asks of context menus. The button opens it under itself; `open()` lets the row open it at the
 * pointer on a right-click, or under the button from the keyboard.
 */
@Component({
  selector: 'app-saved-query-menu',
  imports: [IconButtonComponent, LucideEllipsis],
  templateUrl: './saved-query-menu.component.html',
  styleUrl: './saved-query-menu.component.css',
  host: {
    '(click)': '$event.stopPropagation()',
    '(dblclick)': '$event.stopPropagation()',
    '(keydown)': '$event.stopPropagation()',
  },
})
export class SavedQueryMenuComponent {
  private readonly menus = inject(NativeMenuIpcService);

  readonly queryId = input.required<string>();
  /** The query's name, for the button's label. */
  readonly name = input.required<string>();
  /** The connection's folders, by name, for Move to Folder ▸. */
  readonly folders = input<readonly QueryFolder[]>([]);
  /** The folder the query is in, or null when it is loose. */
  readonly folderId = input<string | null>(null);
  /** Where it can go one place in the user's own order; null while the section is sorted or filtered. */
  readonly steps = input<{ up: boolean; down: boolean } | null>(null);
  readonly chosen = output<SavedQueryAction>();
  /** Move to Folder ▸ a folder (its id) or Remove from Folder (null). */
  readonly moved = output<string | null>();

  private readonly button = viewChild.required('button', { read: ElementRef<HTMLElement> });

  private readonly label = computed(() => `More actions for ${this.name()}`);

  /** Shows the menu at `at` (a right-click's window coordinates), or under the "…" button. */
  open(at?: { x: number; y: number }): void {
    const box = this.button().nativeElement.getBoundingClientRect();
    const choose = (action: SavedQueryAction) => () => this.chosen.emit(action);
    void this.menus.popup(
      [
        { kind: 'item', text: 'Rename', choose: choose('rename') },
        { kind: 'item', text: 'Duplicate', choose: choose('duplicate') },
        { kind: 'item', text: 'Copy SQL', choose: choose('copy-sql') },
        { kind: 'separator' },
        ...this.folderItems(choose('move-to-new-folder')),
        ...this.stepItems(choose('move-up'), choose('move-down')),
        { kind: 'separator' },
        { kind: 'item', text: 'Delete…', choose: choose('delete') },
      ],
      at ?? { x: box.left, y: box.bottom },
    );
  }

  /** Move Up and Move Down, off at either end. */
  private stepItems(moveUp: () => void, moveDown: () => void): NativeMenuItem[] {
    const steps = this.steps();
    if (steps === null) {
      return [];
    }
    return [
      { kind: 'separator' },
      { kind: 'item', text: 'Move Up', enabled: steps.up, choose: moveUp },
      { kind: 'item', text: 'Move Down', enabled: steps.down, choose: moveDown },
    ];
  }

  /** Move to Folder ▸ (each folder, the current one disabled, then New Folder…), and Remove from Folder. */
  private folderItems(moveToNewFolder: () => void): NativeMenuItem[] {
    const current = this.folderId();
    const folders: NativeMenuItem[] = this.folders().map((folder) => ({
      kind: 'item',
      text: folder.name,
      enabled: folder.id !== current,
      choose: () => this.moved.emit(folder.id),
    }));
    const moveTo: NativeMenuItem = {
      kind: 'submenu',
      text: 'Move to Folder',
      items: [
        ...folders,
        ...(folders.length > 0 ? [{ kind: 'separator' } as const] : []),
        { kind: 'item', text: 'New Folder…', choose: moveToNewFolder },
      ],
    };
    if (current === null) {
      return [moveTo];
    }
    return [
      moveTo,
      { kind: 'item', text: 'Remove from Folder', choose: () => this.moved.emit(null) },
    ];
  }
}
