import {
  Component,
  DestroyRef,
  computed,
  inject,
  input,
  output,
  resource,
  signal,
} from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { SqlViewerComponent } from '@editor/sql-viewer/sql-viewer.component';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { SheetComponent } from '@shared/sheet/sheet.component';

/** How long Copy shows "Copied". */
const COPIED_MS = 1500;

const KIND_LABELS = {
  function: 'Function',
  procedure: 'Procedure',
  sequence: 'Sequence',
  enum: 'Type',
  event: 'Event',
  trigger: 'Trigger',
} as const;

/**
 * A dialog with the read-only `CREATE` script of one schema object (sequence, enum type or event; functions,
 * procedures and triggers open in a definition tab instead), in the editor's viewer, with Copy beside Done. A
 * failed load shows inline. Show it with `@if` and remove it on `closed`.
 */
@Component({
  selector: 'app-object-definition-sheet',
  imports: [SheetComponent, ButtonComponent, SqlViewerComponent, ErrorMessageComponent],
  templateUrl: './object-definition-sheet.component.html',
  styleUrl: './object-definition-sheet.component.css',
})
export class ObjectDefinitionSheetComponent {
  private readonly ipc = inject(SchemaObjectsIpcService);

  readonly sessionId = input.required<string>();
  readonly engine = input.required<EngineKind>();
  readonly object = input.required<ObjectSelection>();
  readonly closed = output<void>();

  private readonly heading = computed(
    () => `${KIND_LABELS[this.object().ref.kind]} ${this.object().ref.name}`,
  );

  private readonly definition = resource({
    params: () => ({ sessionId: this.sessionId(), object: this.object() }),
    loader: ({ params }) =>
      this.ipc.loadObjectDefinition(params.sessionId, params.object.schema, params.object.ref),
  });

  private readonly copied = signal(false);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }

  private async copy(): Promise<void> {
    if (!this.definition.hasValue()) {
      return;
    }
    try {
      await navigator.clipboard.writeText(this.definition.value());
    } catch {
      // Clipboard access denied: the script stays selectable in the viewer (⌘A, ⌘C).
      return;
    }
    this.copied.set(true);
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }

  private readonly error = computed(() => {
    const error = this.definition.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });
}
