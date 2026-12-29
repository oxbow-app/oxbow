import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  input,
  output,
  resource,
  viewChild,
} from '@angular/core';
import { LucideSquareArrowOutUpRight, LucideTable2 } from '@lucide/angular';
import { KeyRow } from '@core/ipc/common/key-row';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { formatCell } from '@results/cells/format/format-cell';
import { RowsRequest } from '@results/grid/references/models/row-references';
import { PeekField } from '@results/grid/references/reference-peek/models/peek-field';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/**
 * The row a foreign key points at, in a popover hanging from the key's cell (`anchor` is the CSS anchor name the
 * grid gave it): each column of the row with its value, and Open in Tab for the table filtered by the key, as
 * Open Referenced Row does. Clicking outside or `Esc` closes it.
 */
@Component({
  selector: 'app-reference-peek',
  imports: [ErrorMessageComponent, IconButtonComponent, LucideSquareArrowOutUpRight, LucideTable2],
  templateUrl: './reference-peek.component.html',
  styleUrl: './reference-peek.component.css',
})
export class ReferencePeekComponent {
  /** The CSS anchor name set on the key's cell. */
  readonly anchor = input.required<string>();
  readonly request = input.required<RowsRequest>();
  /** Reads the row the request points at. */
  readonly load = input.required<(request: RowsRequest) => Promise<KeyRow>>();

  /** Open in Tab: the owner opens the table filtered by the key. */
  readonly open = output<RowsRequest>();
  readonly closed = output<void>();

  private readonly surface = viewChild.required<ElementRef<HTMLElement>>('surface');

  private readonly row = resource({
    params: () => ({ request: this.request(), load: this.load() }),
    loader: ({ params }) => params.load(params.request),
  });
  private readonly error = computed(() => {
    const error = this.row.error();
    return error === undefined ? null : describeIpcError(toIpcError(error));
  });
  /** The row's columns and values; the key's columns first, as they are what the cell pointed at. */
  private readonly fields = computed<PeekField[]>(() => {
    if (!this.row.hasValue()) {
      return [];
    }
    const { columns, values } = this.row.value();
    if (values === null) {
      return [];
    }
    const key = new Set(this.request().key.map(([column]) => column));
    const fields = columns.map((column, index) => ({
      name: column.name,
      typeName: column.typeName,
      key: key.has(column.name),
      ...formatCell(values[index]),
    }));
    return [...fields.filter((field) => field.key), ...fields.filter((field) => !field.key)];
  });
  private readonly missing = computed(
    () => this.row.hasValue() && this.row.value().values === null,
  );
  private readonly ambiguous = computed(() => this.row.hasValue() && this.row.value().ambiguous);

  constructor() {
    afterNextRender(() => {
      const surface = this.surface().nativeElement;
      surface.showPopover?.();
      surface.querySelector<HTMLElement>('button')?.focus();
    });
  }

  private onToggle(event: Event): void {
    if ((event as ToggleEvent).newState === 'closed') {
      this.closed.emit();
    }
  }

  private openInTab(): void {
    this.surface().nativeElement.hidePopover?.();
    this.open.emit(this.request());
  }
}
