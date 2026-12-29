import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  debounced,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  viewChild,
} from '@angular/core';
import { LucideCheck, LucideCodeXml, LucideCopy, LucideEllipsis, LucideX } from '@lucide/angular';
import { Cell } from '@core/ipc/common/cell';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { GridValue } from '@shared/cells/grid-value';
import { CellEditCommit } from '@row-edits/models/cell-edit-commit';
import { ParsedInput } from '@row-edits/models/parsed-input';
import { SqlPreviewSource } from '@row-edits/models/sql-preview-source';
import { parseCellInput } from '@row-edits/parse/parse-cell-input';
import { previewErrorText } from '@row-edits/preview-error-text';
import { previewText } from '@row-edits/preview-text';
import { SqlPreviewComponent } from '@row-edits/sql-preview/sql-preview.component';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { EditSession } from '@row-edits/models/edit-session';
import { ButtonComponent } from '@shared/button/button.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';
import { ValueViewerComponent } from '@row-edits/value-viewers/value-viewer.component';
import { ValueView } from '@row-edits/value-viewers/models/value-view';
import { valueViewsFor } from '@row-edits/value-viewers/value-views-for';

type BoolChoice = 'true' | 'false' | 'null';

/** How long Copy Value shows its check. */
const COPIED_MS = 1000;
/** How long View SQL waits after the last key before it asks for the SQL again. */
const SQL_PREVIEW_DELAY_MS = 150;
const MAX_ROWS = 12;
const MIN_COLUMNS = 32;
const MAX_COLUMNS = 80;
const NULL_CELL: Cell = { type: 'null' };
/** Types whose values span lines, where `↵` types a newline; elsewhere `↵` is Apply, like `⌘↵`. */
const MULTI_LINE = new Set(['text', 'json', 'other']);
const BOOL_SEGMENTS: readonly Segment<BoolChoice>[] = [
  { value: 'true', label: 'true' },
  { value: 'false', label: 'false' },
];
const BOOL_SEGMENTS_WITH_NULL: readonly Segment<BoolChoice>[] = [
  ...BOOL_SEGMENTS,
  { value: 'null', label: 'NULL' },
];

/**
 * The cell editor: a popover anchored to the cell (`anchor` is the CSS anchor name the grid gave it), with
 * the column and its type, Copy Value, View SQL, a "…" menu (Set to NULL, Set to Default) and Close, a
 * monospace field sized to the value (a true/false/NULL control for booleans) and Apply, enabled once the
 * value changes. A JSON value opens as a tree and bytes as an image or a hex dump, with Text to edit them. `⌘↵` or Apply commits; `Esc`, Close or a click outside cancels. The value is checked before
 * it applies (JSON must parse); a read-only session only copies.
 */
@Component({
  selector: 'app-cell-editor-popover',
  imports: [
    ButtonComponent,
    IconButtonComponent,
    SegmentedControlComponent,
    SqlPreviewComponent,
    ValueViewerComponent,
    LucideCheck,
    LucideCodeXml,
    LucideCopy,
    LucideEllipsis,
    LucideX,
    ShortcutKeysComponent,
  ],
  templateUrl: './cell-editor-popover.component.html',
  styleUrl: './cell-editor-popover.component.css',
  host: {
    '(document:mousedown)': 'onDocumentMouseDown($event)',
  },
})
export class CellEditorPopoverComponent {
  readonly session = input.required<EditSession>();
  /** The CSS anchor name set on the edited cell. */
  readonly anchor = input.required<string>();
  /** Where View SQL gets its SQL; `null` hides View SQL. */
  readonly sqlPreview = input<SqlPreviewSource | null>(null);
  /** The change the row would save with this value (see `EditBuffer.changeWith`). */
  readonly changeFor = input<((value: GridValue) => PendingChange | null) | null>(null);

  readonly committed = output<CellEditCommit>();
  readonly cancelled = output<void>();

  private readonly clipboard = inject(CLIPBOARD);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly surface = viewChild.required<ElementRef<HTMLElement>>('surface');
  private readonly field = viewChild<ElementRef<HTMLTextAreaElement>>('field');
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;
  private finished = false;

  private readonly isBool = computed(() => this.session().type === 'bool');
  private readonly readOnly = computed(() => this.session().readOnly);
  private readonly offersNull = computed(() => this.session().nullable !== false);
  private readonly boolSegments = computed(() =>
    this.offersNull() ? BOOL_SEGMENTS_WITH_NULL : BOOL_SEGMENTS,
  );
  private readonly initialText = computed(() => this.session().text);
  /** What the field holds; `null` while it still shows NULL or the default (nothing typed). */
  private readonly draft = linkedSignal<string | null>(() => this.initialText());
  private readonly boolDraft = linkedSignal<BoolChoice>(() =>
    this.boolChoiceOf(this.initialText()),
  );
  /** The views the value offers besides the text field; empty when the field is all there is. */
  private readonly views = computed(() => valueViewsFor(this.session()));
  /** What shows: the first view, or the text field when the user started typing into the cell. */
  private readonly view = linkedSignal<ValueView>(() => {
    const [first] = this.views();
    return first === undefined || this.session().typed ? 'text' : first.value;
  });
  /** The value for the read-only views: the JSON text, or the bytes as hex (the last valid ones). */
  private readonly viewerText = computed(() => {
    const value = this.session().value;
    if (value?.type !== 'bytes') {
      return this.draft() ?? '';
    }
    const parsed = this.parsed();
    return parsed.ok && parsed.cell.type === 'bytes' ? parsed.cell.value : value.value;
  });
  private readonly placeholder = computed(() =>
    this.session().value === undefined ? 'DEFAULT' : 'NULL',
  );
  private readonly rows = computed(() => {
    const lines = (this.draft() ?? '').split('\n').length;
    return Math.min(MAX_ROWS, Math.max(MULTI_LINE.has(this.session().type) ? 2 : 1, lines));
  });
  private readonly columns = computed(() => {
    const longest = Math.max(0, ...(this.draft() ?? '').split('\n').map((line) => line.length));
    return Math.min(MAX_COLUMNS, Math.max(MIN_COLUMNS, longest + 2));
  });

  /** Nothing to apply. A value typed into the cell replaces the old one, so it always counts as a change. */
  private readonly unchanged = computed(() => {
    if (this.session().typed) {
      return false;
    }
    return this.isBool()
      ? this.boolDraft() === this.boolChoiceOf(this.initialText())
      : this.draft() === this.initialText();
  });
  private readonly parsed = computed<ParsedInput>(() => {
    if (this.isBool()) {
      const choice = this.boolDraft();
      return choice === 'null'
        ? { ok: true, cell: NULL_CELL }
        : { ok: true, cell: { type: 'bool', value: choice === 'true' } };
    }
    const session = this.session();
    return parseCellInput(session.type, this.draft(), session.typeName);
  });
  /** Apply was pressed with a value that does not parse: its message shows until the value changes. */
  private readonly attempted = linkedSignal({
    source: () => ({ draft: this.draft(), bool: this.boolDraft() }),
    computation: () => false,
  });
  private readonly error = computed(() => {
    const parsed = this.parsed();
    return this.attempted() && !parsed.ok ? parsed.message : null;
  });

  private readonly copied = signal(false);
  private readonly menuOpen = signal(false);
  private readonly sqlOpen = signal(false);
  private readonly canViewSql = computed(
    () => this.sqlPreview() !== null && this.changeFor() !== null && !this.readOnly(),
  );
  private readonly engine = computed(() => this.sqlPreview()?.engine ?? 'postgres');

  /** The change View SQL shows: the row's change with the value as it stands in the field. */
  private readonly sqlChange = computed<PendingChange | null | string>(() => {
    const changeFor = this.changeFor();
    if (!this.sqlOpen() || changeFor === null) {
      return null;
    }
    if (this.unchanged()) {
      return changeFor(this.session().value);
    }
    const parsed = this.parsed();
    return parsed.ok ? changeFor(parsed.cell) : parsed.message;
  });
  /**
   * The change to preview once typing pauses, so View SQL asks the backend once per pause instead of once per
   * key. Opening View SQL, and a value that does not parse, apply at once.
   */
  private readonly previewedChange = debounced(
    () => {
      const change = this.sqlChange();
      return change === null || typeof change === 'string' ? undefined : change;
    },
    (change, last) =>
      change === undefined || (last.status === 'resolved' && last.value === undefined)
        ? undefined
        : new Promise<void>((done) => setTimeout(done, SQL_PREVIEW_DELAY_MS)),
  );
  private readonly sqlResource = resource({
    params: () => this.previewedChange.value(),
    loader: ({ params }) => this.sqlPreview()!.preview([params]),
  });
  /**
   * While the SQL for a new keystroke loads, the last one stays: dropping it would unmount the viewer and
   * show "Loading…", resizing the popover on every key.
   */
  private readonly sqlText = linkedSignal<string | null | undefined, string | null>({
    source: () => {
      const change = this.sqlChange();
      if (change === null || typeof change === 'string' || this.sqlResource.status() === 'error') {
        return null;
      }
      return this.sqlResource.hasValue() ? previewText(this.sqlResource.value()) : undefined;
    },
    computation: (text, previous) => (text === undefined ? (previous?.value ?? null) : text),
  });
  private readonly sqlMessage = computed(() => {
    const change = this.sqlChange();
    if (typeof change === 'string') {
      return change;
    }
    if (change === null) {
      return 'No change to run.';
    }
    if (this.sqlResource.status() === 'error') {
      return previewErrorText(this.sqlResource.error());
    }
    return 'Loading…';
  });
  private readonly sqlFailed = computed(
    () => typeof this.sqlChange() === 'string' || this.sqlResource.status() === 'error',
  );

  constructor() {
    afterNextRender(() => this.open());
    inject(DestroyRef).onDestroy(() => clearTimeout(this.copiedTimer));
  }

  private onInput(event: Event): void {
    this.draft.set((event.target as HTMLTextAreaElement).value);
  }

  private onKeydown(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      if (this.menuOpen()) {
        this.closeMenu();
        return;
      }
      this.cancel();
      return;
    }
    if (event.key !== 'Enter') {
      return;
    }
    const commandEnter = event.metaKey || event.ctrlKey;
    const plainEnter = !event.shiftKey && !event.altKey && !MULTI_LINE.has(this.session().type);
    if (commandEnter || (plainEnter && event.target === this.field()?.nativeElement)) {
      event.preventDefault();
      this.commit();
    }
  }

  private onDocumentMouseDown(event: MouseEvent): void {
    if (event.target instanceof Node && this.host.nativeElement.contains(event.target)) {
      return;
    }
    this.cancel();
  }

  private commit(): void {
    if (this.finished || this.readOnly()) {
      return;
    }
    if (this.unchanged()) {
      this.cancel();
      return;
    }
    const parsed = this.parsed();
    if (!parsed.ok) {
      this.attempted.set(true);
      this.field()?.nativeElement.focus();
      return;
    }
    this.finish();
    this.committed.emit({ kind: 'value', cell: parsed.cell });
  }

  private setToNull(): void {
    if (this.finished) {
      return;
    }
    this.finish();
    this.committed.emit({ kind: 'value', cell: NULL_CELL });
  }

  private setToDefault(): void {
    if (this.finished) {
      return;
    }
    this.finish();
    this.committed.emit({ kind: 'default' });
  }

  private toggleMenu(): void {
    this.menuOpen.update((open) => !open);
  }

  private toggleSql(): void {
    this.sqlOpen.update((open) => !open);
  }

  private async copyValue(): Promise<void> {
    try {
      await this.clipboard(this.session().copyText);
    } catch {
      // Clipboard access denied: the value stays selectable in the field.
      return;
    }
    clearTimeout(this.copiedTimer);
    this.copied.set(true);
    this.copiedTimer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }

  private closeMenu(): void {
    this.menuOpen.set(false);
    this.field()?.nativeElement.focus();
  }

  private cancel(): void {
    if (this.finished) {
      return;
    }
    this.finish();
    this.cancelled.emit();
  }

  private finish(): void {
    this.finished = true;
    this.surface().nativeElement.hidePopover?.();
  }

  private open(): void {
    const surface = this.surface().nativeElement;
    surface.showPopover?.();
    const field = this.field()?.nativeElement;
    if (field === undefined) {
      surface.querySelector<HTMLElement>('input, button')?.focus();
      return;
    }
    field.focus();
    if (this.session().typed) {
      field.setSelectionRange(field.value.length, field.value.length);
      return;
    }
    field.select();
  }

  private boolChoiceOf(text: string | null): BoolChoice {
    return text === 'true' || text === 'false' ? text : 'null';
  }
}
