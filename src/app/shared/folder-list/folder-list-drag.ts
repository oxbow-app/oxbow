import { CdkDrag, CdkDragMove, CdkDropList } from '@angular/cdk/drag-drop';
import { computed, signal } from '@angular/core';
import { dropPreview } from '@shared/folder-list/drop-preview';
import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { DropPreview, RowShifts } from '@shared/folder-list/models/drop-preview';
import { DragRow, DropRow, DropTarget } from '@shared/folder-list/models/drop-target';
import { ListMove } from '@shared/folder-list/models/list-move';
import { resolveDrop } from '@shared/folder-list/resolve-drop';
import { sortedDrop } from '@shared/folder-list/sorted-drop';

/** The rows as laid out, their spacing and where the dragged row would land, from the last pointer move. */
type DragState = { rows: DropRow[]; gap: number; target: DropTarget | null };

/**
 * Dragging rows in a list with folders one level deep (connections, saved queries). CDK drag-and-drop runs the
 * gesture (threshold, floating preview, auto-scroll, the drop animation), with its own sorting off: it sorts one
 * flat list by swapping neighbours, which cannot tell "into this folder" from "next to it" and would slide a
 * folder's header without its items. Instead the target comes from the pointer over the rows (`resolveDrop`) and
 * the list draws the result (`dropPreview`): the other rows slide apart to open a gap where the row will land,
 * indented to its level, and the placeholder slides into it, so a drop animates the row into the gap. Dropping on
 * a folder's header puts the item into it and lights the header up. The styles are in `folder-list-drag.css`.
 */
export class FolderListDrag {
  /** The row being dragged; null when none is. */
  private readonly dragged = signal<DragEntry | null>(null);
  private readonly state = signal<DragState | null>(null);

  private readonly preview = computed<DropPreview | null>(() => {
    const state = this.state();
    const dragged = this.dragged();
    if (state === null || dragged === null) {
      return null;
    }
    return dropPreview(state.rows, dragged, state.target, state.gap);
  });

  /** The folder being dragged, whose items fold away while it moves. */
  readonly draggedGroupId = computed(() => {
    const dragged = this.dragged();
    return dragged?.kind === 'group' ? dragged.id : null;
  });
  /** The folder whose header lights up because the dragged item would go into it. */
  readonly dropIntoGroupId = computed(() => {
    const target = this.state()?.target;
    return target?.kind === 'into' ? target.groupId : null;
  });
  /** Whether the dragged item would leave its folder in a list that sorts itself: the whole list lights up. */
  readonly droppingOut = computed(() => this.state()?.target?.kind === 'out');
  /** How far each row slides to open the gap. */
  readonly rowShifts = computed<RowShifts>(
    () => this.preview()?.shifts ?? { items: {}, groups: {} },
  );
  /** Where the placeholder slides to become the gap, and at what level. */
  readonly gap = computed(() => this.preview()?.gap ?? null);

  /**
   * `host` is the positioned element the rows are measured against. While `sorted`, the list sorts itself: a drag
   * only changes the folder an item is in.
   */
  constructor(
    private readonly host: HTMLElement,
    private readonly sorted: () => boolean = () => false,
  ) {}

  start(row: DragRow): void {
    this.dragged.set({ kind: row.isGroup ? 'group' : 'item', id: row.id });
  }

  /**
   * Follows the pointer while a row is dragged: reads where the rows of `list` are laid out (the dragged one by
   * its placeholder; a dragged folder's folded items are not laid out) and works out where it would land. Off the
   * list's sides it lands nowhere.
   */
  follow(event: CdkDragMove<DragRow>, list: CdkDropList): void {
    const dragged = this.dragged();
    if (dragged === null) {
      return;
    }
    const origin = this.host.getBoundingClientRect();
    const { x, y } = event.pointerPosition;
    const rows = this.rowsOf(list, event.source);
    const gap = parseFloat(getComputedStyle(list.element.nativeElement).rowGap) || 0;
    const outside = x < origin.left || x > origin.right;
    const target = outside ? null : resolveDrop(rows, dragged, y - origin.top, gap);
    this.state.set({
      rows,
      gap,
      target: this.sorted() ? sortedDrop(target, event.source.data.groupId) : target,
    });
  }

  /** The drag ended: the move the last pointer position asks for, if any. */
  end(): ListMove | null {
    const target = this.state()?.target ?? null;
    this.state.set(null);
    this.dragged.set(null);
    return target?.move ?? null;
  }

  private rowsOf(list: CdkDropList, source: CdkDrag<DragRow>): DropRow[] {
    return list
      .getSortedItems()
      .map((drag: CdkDrag<DragRow>) => ({
        data: drag.data,
        element: drag === source ? drag.getPlaceholderElement() : drag.element.nativeElement,
      }))
      .filter(({ element }) => element.offsetParent !== null)
      .map(({ data, element }): DropRow => {
        const top = this.offsetTop(element);
        return { ...data, top, bottom: top + element.offsetHeight };
      })
      .sort((a, b) => a.top - b.top);
  }

  /**
   * How far below the top of the host the element is laid out. Offsets ignore transforms, so the rows the preview
   * slides are read where they really are.
   */
  private offsetTop(element: HTMLElement): number {
    let top = 0;
    let current: Element | null = element;
    while (current instanceof HTMLElement && current !== this.host) {
      top += current.offsetTop;
      current = current.offsetParent;
    }
    return top;
  }
}
