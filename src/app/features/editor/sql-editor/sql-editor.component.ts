import {
  afterNextRender,
  Component,
  DestroyRef,
  effect,
  ElementRef,
  inject,
  input,
  model,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { loadSqlEditor } from '@editor/codemirror/load-sql-editor';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { Utf16Span } from '@editor/ipc/utf16-span';
import { SqlIpcService } from '@editor/ipc/sql-ipc.service';
import { planFormat } from '@editor/format/plan-format';
import { EditorErrorMark, SqlEditorHandle } from '@editor/models/sql-editor-handle';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { StatementRequest } from '@editor/models/statement-request';
import { selectionRequests } from '@editor/run/selection-requests';
import { TableLinkClick } from '@editor/models/table-link';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * The SQL editor: a wrapper around CodeMirror 6, loaded on demand. Statement boundaries come from Rust
 * (`SqlIpcService`), so what the editor runs is what the backend would split.
 */
@Component({
  selector: 'ox-sql-editor',
  templateUrl: './sql-editor.component.html',
  styleUrl: './sql-editor.component.css',
  host: { '[attr.data-running]': 'running() || null' },
})
export class SqlEditorComponent {
  private readonly sqlIpc = inject(SqlIpcService);
  private readonly platform = inject(PLATFORM);
  private readonly mountPoint = viewChild.required<ElementRef<HTMLElement>>('mountPoint');
  private readonly handle = signal<SqlEditorHandle | undefined>(undefined);
  private destroyed = false;

  /** Picks the SQL dialect: PostgreSQL or MySQL. */
  readonly engine = input.required<EngineKind>();
  /** The script. Two-way: `[(value)]`. */
  readonly value = model('');
  /** Names offered by the autocomplete next to the SQL keywords. */
  readonly schema = input<SqlSchemaNames | undefined>(undefined);
  /** Loads a table's columns for the autocomplete (`alias.` and `table.`); without it only names complete. */
  readonly loadColumns = input<SqlColumnLoader | undefined>(undefined);
  /** Focus the editor as soon as it is ready (a tab that just opened). */
  readonly autofocus = input(false);
  /** A run is in flight: running again is ignored. */
  readonly running = input(false);
  /** Something ⌘. can stop is in flight: a run, or a fetch past the row cap. */
  readonly canStop = input(false);
  /** The range or line of a failed statement. Cleared on edit (see `errorCleared`). */
  readonly errorMark = input<EditorErrorMark | undefined>(undefined);

  /** ⌘↵: the statement under the cursor, or the selected statement, as a one-item list. */
  readonly runCurrent = output<StatementRequest[]>();
  /** ⇧⌘↵: every statement of the script, in order. Also ⌘↵ on a selection of several statements. */
  readonly runAll = output<StatementRequest[]>();
  /** ⌘E: the statement to show the plan of. */
  readonly explain = output<StatementRequest>();
  /** ⌘. while a run is in flight. */
  readonly cancel = output<void>();
  /** The statements could not be resolved (backend call failed); nothing was run. */
  readonly error = output<IpcError>();
  /** The formatter could not read the text; it carries the formatter's own message. Nothing changed. */
  readonly formatFailed = output<string>();
  /** An edit removed the error mark; the parent should drop its `errorMark`. */
  readonly errorCleared = output<void>();
  /** ⌘-click on a table name of the catalog (`schema`): open the table, or with ⌥ its structure. */
  readonly openTable = output<TableLinkClick>();

  constructor() {
    afterNextRender(() => void this.mount());
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      this.handle()?.destroy();
    });

    effect(() => this.handle()?.setText(this.value()));
    effect(() =>
      this.handle()?.configureLanguage(this.engine(), this.schema(), this.loadColumns()),
    );
    effect(() => this.handle()?.setErrorMark(this.errorMark()));
  }

  /**
   * Runs the selected text when something is selected, else the statement under the cursor. A selection with
   * several statements runs them one after another, like Run All. Also bound to ⌘↵ and to the toolbar's Run.
   */
  async runCurrentStatement(): Promise<void> {
    const handle = this.handle();
    if (!handle || this.running()) {
      return;
    }
    const { anchor, head } = handle.selection();
    if (
      anchor !== head &&
      (await this.runSelection(handle, Math.min(anchor, head), Math.max(anchor, head)))
    ) {
      return;
    }
    const text = handle.text();
    let span: Utf16Span | null;
    try {
      span = await this.sqlIpc.statementAt(this.engine(), text, handle.cursor());
    } catch (failure) {
      this.error.emit(toIpcError(failure));
      return;
    }
    if (!span) {
      return;
    }
    handle.flash(span);
    this.runCurrent.emit([toRequest(text, span)]);
  }

  /**
   * Asks for the plan of the statement under the cursor, or of the selected text when it is one statement; a
   * plan is of one statement, so a selection of several falls back to the one under the cursor. Nothing
   * runs here. Also bound to ⌘E and to the toolbar's Explain.
   */
  async explainCurrentStatement(): Promise<void> {
    const handle = this.handle();
    if (!handle || this.running()) {
      return;
    }
    const text = handle.text();
    const { anchor, head } = handle.selection();
    const from = Math.min(anchor, head);
    try {
      const selected =
        anchor === head
          ? []
          : await this.sqlIpc.splitStatements(
              this.engine(),
              text.slice(from, Math.max(anchor, head)),
            );
      const [request] =
        selected.length === 1
          ? selectionRequests(text, from, selected)
          : await this.requestAtCursor(handle, text);
      if (request === undefined) {
        return;
      }
      handle.flash(request.span);
      this.explain.emit(request);
    } catch (failure) {
      this.error.emit(toIpcError(failure));
    }
  }

  /** Runs every statement of the script. Also bound to ⇧⌘↵ and to the toolbar's Run All. */
  async runAllStatements(): Promise<void> {
    const handle = this.handle();
    if (!handle || this.running()) {
      return;
    }
    const text = handle.text();
    let spans: Utf16Span[];
    try {
      spans = await this.sqlIpc.splitStatements(this.engine(), text);
    } catch (failure) {
      this.error.emit(toIpcError(failure));
      return;
    }
    if (spans.length === 0) {
      return;
    }
    this.runAll.emit(spans.map((span) => toRequest(text, span)));
  }

  /** Formats the selection, or the whole script when nothing is selected. Also bound to ⇧⌥F and the toolbar. */
  async formatScript(): Promise<void> {
    const handle = this.handle();
    if (!handle) {
      return;
    }
    const text = handle.text();
    try {
      const plan = await planFormat(this.engine(), text, handle.selection());
      // The text changed while the formatter loaded: its plan no longer fits.
      if (plan && handle.text() === text) {
        handle.applyFormat(plan);
      }
    } catch (failure) {
      this.formatFailed.emit(failure instanceof Error ? failure.message : String(failure));
    }
  }

  /** Puts `sql` at the cursor (replacing the selection) and moves the cursor after it. */
  insertAtCursor(sql: string): void {
    this.handle()?.insertAtCursor(sql);
    this.focus();
  }

  /** Puts `sql` at the cursor, selects it and runs it. */
  async insertAndRun(sql: string): Promise<void> {
    const handle = this.handle();
    if (!handle) {
      return;
    }
    const span = handle.insertAtCursor(sql);
    this.focus();
    if (this.running()) {
      return;
    }
    handle.select(span);
    await this.runCurrentStatement();
  }

  /** Asks to cancel the run in flight. Also bound to ⌘. and to the toolbar's Stop. */
  cancelRun(): void {
    if (this.canStop()) {
      this.cancel.emit();
    }
  }

  focus(): void {
    this.handle()?.focus();
  }

  /**
   * Runs the text between `from` and `to`. False when it holds no statement (only blanks and comments), so the
   * caller falls back to the statement under the cursor.
   */
  private async runSelection(handle: SqlEditorHandle, from: number, to: number): Promise<boolean> {
    const text = handle.text();
    let spans: Utf16Span[];
    try {
      spans = await this.sqlIpc.splitStatements(this.engine(), text.slice(from, to));
    } catch (failure) {
      this.error.emit(toIpcError(failure));
      return true;
    }
    if (spans.length === 0) {
      return false;
    }
    handle.flash({ start: from, end: to });
    const requests = selectionRequests(text, from, spans);
    if (requests.length === 1) {
      this.runCurrent.emit(requests);
    } else {
      this.runAll.emit(requests);
    }
    return true;
  }

  /** The statement under the cursor as a one-item list, empty when the script has none. */
  private async requestAtCursor(
    handle: SqlEditorHandle,
    text: string,
  ): Promise<StatementRequest[]> {
    const span = await this.sqlIpc.statementAt(this.engine(), text, handle.cursor());
    return span === null ? [] : [toRequest(text, span)];
  }

  private async mount(): Promise<void> {
    const handle = await loadSqlEditor({
      parent: this.mountPoint().nativeElement,
      text: this.value(),
      engine: this.engine(),
      schema: this.schema(),
      loadColumns: this.loadColumns(),
      checkScript: (engine, script, catalog) => this.sqlIpc.checkScript(engine, script, catalog),
      commands: {
        runCurrent: () => void this.runCurrentStatement(),
        runAll: () => void this.runAllStatements(),
        cancel: () => this.cancelRun(),
        explain: () => void this.explainCurrentStatement(),
        format: () => void this.formatScript(),
      },
      onTextChange: (text) => this.value.set(text),
      onErrorCleared: () => this.errorCleared.emit(),
      isCommandKey: (event) => isPrimaryModifier(event, this.platform),
      onOpenTable: (click) => this.openTable.emit(click),
    });
    if (this.destroyed) {
      handle.destroy();
      return;
    }
    this.handle.set(handle);
    if (this.autofocus()) {
      handle.focus();
    }
  }
}

function toRequest(text: string, span: Utf16Span): StatementRequest {
  return { sql: text.slice(span.start, span.end), span };
}
