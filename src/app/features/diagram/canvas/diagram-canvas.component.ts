import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  input,
  output,
  signal,
} from '@angular/core';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { TablePosition } from '@diagram/ipc/diagram-layout';
import { DiagramSession } from '@diagram/diagram-session';
import { ChangeMark } from '@diagram/models/change-mark';
import { LinkRequest } from '@diagram/models/link-request';
import { TableCardComponent } from '@diagram/table-card/table-card.component';
import { Viewport } from '@diagram/models/viewport';

/** How much one key press or toolbar step zooms. */
const ZOOM_STEP = 1.2;
/** Wheel pixels per doubling of the zoom with ⌘ or a pinch. */
const WHEEL_ZOOM_RATE = 0.01;

type Drag =
  | { kind: 'pan'; pointerX: number; pointerY: number; origin: Viewport }
  | { kind: 'card'; table: string; pointerX: number; pointerY: number; origin: TablePosition }
  /** From a column's handle; `x` and `y` are where it started, in diagram units. */
  | { kind: 'link'; table: string; column: string; x: number; y: number };

/** The line drawn while a foreign key is dragged, in diagram units, and the column under the pointer. */
type LinkDraft = {
  path: string;
  target: { table: string; column: string } | null;
};

/**
 * The diagram itself: cards and foreign key lines on a surface that pans (drag the background, or scroll)
 * and zooms (pinch, ⌘ + scroll, or + and −). Dragging a card's header moves it. Click selects a card,
 * double-click or Enter opens its table, the arrow keys move the selection, 0 fits everything. Dragging from
 * a column's handle to a column of another table asks for a foreign key between them (`linkRequested`).
 */
/** Shared by every card without foreign keys or marks, so their inputs stay the same while another card moves. */
const NO_FOREIGN_COLUMNS: ReadonlySet<string> = new Set();
const NO_COLUMN_MARKS: ReadonlyMap<string, ChangeMark> = new Map();

@Component({
  selector: 'app-diagram-canvas',
  imports: [TableCardComponent],
  templateUrl: './diagram-canvas.component.html',
  styleUrl: './diagram-canvas.component.css',
  host: {
    role: 'region',
    tabindex: '0',
    '[attr.aria-label]': '"Diagram of " + session().schema',
    '(pointerdown)': 'onPointerDown($event)',
    '(pointermove)': 'onPointerMove($event)',
    '(pointerup)': 'onPointerUp($event)',
    '(pointercancel)': 'endDrag()',
    '(wheel)': 'onWheel($event)',
    '(dblclick)': 'onDoubleClick($event)',
    '(contextmenu)': 'onContextMenu($event)',
    '(keydown)': 'onKeydown($event)',
  },
})
export class DiagramCanvasComponent {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly menus = inject(NativeMenuIpcService);

  readonly session = input.required<DiagramSession>();
  /** A table was asked to open, on Data or on Structure. */
  readonly openTable = output<{ table: string; structure: boolean }>();
  /** A foreign key was dragged from one column to a column of another table. */
  readonly linkRequested = output<LinkRequest>();

  private drag: Drag | null = null;
  private readonly link = signal<LinkDraft | null>(null);

  /** Whether the schema can be edited now: tables get handles to drag a foreign key from. */
  private readonly editable = computed(() => this.session().editable());

  private readonly worldTransform = computed(() => {
    const { x, y, zoom } = this.session().viewport();
    return `translate(${x}px, ${y}px) scale(${zoom})`;
  });

  /** Everything a card draws, in the order of the tables. */
  private readonly cards = computed(() => {
    const session = this.session();
    const tables = new Map(session.tables().map((table) => [table.name, table]));
    const columns = session.visibleColumns();
    const foreign = session.foreignColumns();
    const view = session.view();
    return session.boxes().flatMap((box) => {
      const table = tables.get(box.name);
      return table === undefined
        ? []
        : [
            {
              box,
              table,
              columns: columns.get(box.name) ?? [],
              foreign: foreign.get(box.name) ?? NO_FOREIGN_COLUMNS,
              mark: view?.tables.get(box.name) ?? null,
              columnMarks: view?.columns.get(box.name) ?? NO_COLUMN_MARKS,
              linkable:
                table.kind === 'table' &&
                view?.tables.get(box.name) !== 'dropped' &&
                this.editable(),
            },
          ];
    });
  });

  private readonly filtering = computed(() => this.session().filter().trim() !== '');

  constructor() {
    const destroyRef = inject(DestroyRef);
    afterNextRender(() => {
      // Always there in the webview; jsdom (the specs) has none.
      if (typeof ResizeObserver === 'undefined') {
        return;
      }
      const element = this.host.nativeElement;
      const observer = new ResizeObserver(() =>
        this.session().setCanvasSize(element.clientWidth, element.clientHeight),
      );
      observer.observe(element);
      destroyRef.onDestroy(() => observer.disconnect());
    });
  }

  private onPointerDown(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    const session = this.session();
    const target = event.target instanceof Element ? event.target : null;
    const table = this.tableAt(target);
    this.host.nativeElement.focus({ preventScroll: true });
    session.selected.set(table);
    const column = target?.closest('[data-link-handle]')
      ? target.closest<HTMLElement>('[data-column]')?.dataset['column']
      : undefined;
    if (table !== null && column !== undefined) {
      const at = this.toDiagram(event);
      this.drag = { kind: 'link', table, column, ...at };
      this.link.set({ path: `M ${at.x} ${at.y} L ${at.x} ${at.y}`, target: null });
      this.host.nativeElement.setPointerCapture?.(event.pointerId);
      event.preventDefault();
      return;
    }
    if (table !== null && target?.closest('[data-card-header]') === null) {
      return;
    }
    const at = table === null ? undefined : session.positions()[table];
    this.drag =
      table !== null && at !== undefined
        ? { kind: 'card', table, pointerX: event.clientX, pointerY: event.clientY, origin: at }
        : {
            kind: 'pan',
            pointerX: event.clientX,
            pointerY: event.clientY,
            origin: session.viewport(),
          };
    this.host.nativeElement.setPointerCapture?.(event.pointerId);
    event.preventDefault();
  }

  private onPointerMove(event: PointerEvent): void {
    const drag = this.drag;
    if (drag === null) {
      return;
    }
    if (drag.kind === 'link') {
      this.moveLink(drag, event);
      return;
    }
    const dx = event.clientX - drag.pointerX;
    const dy = event.clientY - drag.pointerY;
    const session = this.session();
    if (drag.kind === 'pan') {
      session.setViewport({ ...drag.origin, x: drag.origin.x + dx, y: drag.origin.y + dy });
      return;
    }
    const zoom = session.viewport().zoom;
    session.move(drag.table, { x: drag.origin.x + dx / zoom, y: drag.origin.y + dy / zoom });
  }

  private onPointerUp(event: PointerEvent): void {
    const drag = this.drag;
    const target = drag?.kind === 'link' ? this.columnAt(event) : null;
    this.endDrag();
    if (drag?.kind !== 'link' || target === null || target.table === drag.table) {
      return;
    }
    this.linkRequested.emit({
      table: drag.table,
      column: drag.column,
      referencedTable: target.table,
      referencedColumn: target.column,
    });
  }

  private endDrag(): void {
    this.drag = null;
    this.link.set(null);
  }

  /** Draws the line from where the drag started to the pointer, and notes the column under it. */
  private moveLink(drag: { table: string; x: number; y: number }, event: PointerEvent): void {
    const at = this.toDiagram(event);
    const target = this.columnAt(event);
    this.link.set({
      path: `M ${drag.x} ${drag.y} L ${at.x} ${at.y}`,
      target: target !== null && target.table !== drag.table ? target : null,
    });
  }

  /** The column row under the pointer, whatever the pointer capture says the target is. */
  private columnAt(event: PointerEvent): { table: string; column: string } | null {
    const under = document.elementFromPoint?.(event.clientX, event.clientY) ?? null;
    const row = under?.closest<HTMLElement>('[data-column]');
    const table = this.tableAt(row ?? null);
    const column = row?.dataset['column'];
    return table === null || column === undefined ? null : { table, column };
  }

  /** A pointer position in diagram units. */
  private toDiagram(event: PointerEvent): { x: number; y: number } {
    const bounds = this.host.nativeElement.getBoundingClientRect();
    const { x, y, zoom } = this.session().viewport();
    return {
      x: Math.round((event.clientX - bounds.left - x) / zoom),
      y: Math.round((event.clientY - bounds.top - y) / zoom),
    };
  }

  /** Scrolling pans; a pinch (the webview reports it with `ctrlKey`) or ⌘ + scroll zooms at the pointer. */
  private onWheel(event: WheelEvent): void {
    event.preventDefault();
    const session = this.session();
    if (event.ctrlKey || event.metaKey) {
      const bounds = this.host.nativeElement.getBoundingClientRect();
      session.zoomBy(
        Math.exp(-event.deltaY * WHEEL_ZOOM_RATE),
        event.clientX - bounds.left,
        event.clientY - bounds.top,
      );
      return;
    }
    const viewport = session.viewport();
    session.setViewport({
      ...viewport,
      x: viewport.x - event.deltaX,
      y: viewport.y - event.deltaY,
    });
  }

  private onDoubleClick(event: MouseEvent): void {
    const table = this.tableAt(event.target instanceof Element ? event.target : null);
    if (table !== null) {
      this.openTable.emit({ table, structure: false });
    }
  }

  private onContextMenu(event: MouseEvent): void {
    event.preventDefault();
    const table = this.tableAt(event.target instanceof Element ? event.target : null);
    if (table === null) {
      return;
    }
    this.session().selected.set(table);
    void this.menus.popup(
      [
        {
          kind: 'item',
          text: 'Open',
          choose: () => this.openTable.emit({ table, structure: false }),
        },
        {
          kind: 'item',
          text: 'Open Structure',
          choose: () => this.openTable.emit({ table, structure: true }),
        },
      ],
      { x: event.clientX, y: event.clientY },
    );
  }

  private onKeydown(event: KeyboardEvent): void {
    const session = this.session();
    const selected = session.selected();
    switch (event.key) {
      case 'Enter':
        if (selected !== null) {
          this.openTable.emit({ table: selected, structure: false });
        }
        break;
      case 'Escape':
        session.selected.set(null);
        break;
      case 'ArrowRight':
      case 'ArrowDown':
        this.selectNext(1);
        break;
      case 'ArrowLeft':
      case 'ArrowUp':
        this.selectNext(-1);
        break;
      case '+':
      case '=':
        session.zoomBy(ZOOM_STEP);
        break;
      case '-':
        session.zoomBy(1 / ZOOM_STEP);
        break;
      case '0':
        session.fit();
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  /** Moves the selection to the next (or previous) table by name, wrapping around. */
  private selectNext(step: 1 | -1): void {
    const session = this.session();
    const names = session.tables().map((table) => table.name);
    if (names.length === 0) {
      return;
    }
    const current = names.indexOf(session.selected() ?? '');
    const next = current === -1 ? (step === 1 ? 0 : names.length - 1) : current + step;
    session.selected.set(names[(next + names.length) % names.length]);
  }

  private tableAt(target: Element | null): string | null {
    return target?.closest<HTMLElement>('app-table-card')?.dataset['table'] ?? null;
  }
}
