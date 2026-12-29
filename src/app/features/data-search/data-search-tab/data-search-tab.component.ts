import { Component, computed, inject, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { DataSearchRunnerService } from '@data-search/data-search-runner.service';
import { FoundRowsService } from '@data-search/found-rows.service';
import { MatchMode } from '@data-search/ipc/search-request';
import { SearchDraft } from '@data-search/models/search-draft';
import { scopeTables } from '@data-search/scope-tables';
import { searchSchema } from '@data-search/search-schema';
import { SearchResultsComponent } from '@data-search/search-results/search-results.component';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { SessionStateService } from '@session/session-state.service';
import { ButtonComponent } from '@shared/button/button.component';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { ProgressBarComponent } from '@shared/progress-bar/progress-bar.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

const MATCH_MODES: readonly Segment<MatchMode>[] = [
  { value: 'contains', label: 'Contains' },
  { value: 'exact', label: 'Exact' },
];

/** The time limits one table may take, in seconds. */
const TABLE_TIMEOUTS = ['5', '10', '30', '60'] as const;

/**
 * The Search Data tab: looks for a value in the text columns (and, when asked, number and UUID columns) of
 * every table in a scope, one table after another, on a connection of its own so the window's session stays
 * free. It shows the table being searched, Stop, and each table with matching rows as soon as it is found;
 * choosing one opens the table filtered to them. A table slower than the time limit is skipped and listed.
 */
@Component({
  selector: 'app-data-search-tab',
  imports: [
    ButtonComponent,
    ErrorMessageComponent,
    FieldErrorComponent,
    FormField,
    PopupButtonComponent,
    ProgressBarComponent,
    SearchResultsComponent,
    SegmentedControlComponent,
    SwitchComponent,
    TextFieldComponent,
  ],
  providers: [DataSearchRunnerService],
  templateUrl: './data-search-tab.component.html',
  styleUrl: './data-search-tab.component.css',
})
export class DataSearchTabComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly catalog = inject(SchemaCatalogService);
  private readonly runner = inject(DataSearchRunnerService);
  private readonly foundRows = inject(FoundRowsService);

  private readonly matchModes = MATCH_MODES;
  private readonly tableTimeouts = TABLE_TIMEOUTS;

  /** Whether the engine has a UUID type of its own; elsewhere UUIDs sit in text columns, always searched. */
  private readonly uuidType = computed(() => {
    const connection = this.sessionState.connection();
    return connection !== null && ENGINE_TRAITS[connection.engine].uuidType;
  });
  private readonly schemas = computed(() =>
    (this.catalog.schemaTree()?.schemas ?? []).map((schema) => schema.name),
  );

  private readonly draft = signal<SearchDraft>({
    value: '',
    mode: 'contains',
    schema: '',
    tables: '',
    numbers: false,
    uuids: true,
    tableTimeout: '10',
  });
  private readonly scope = computed(() => {
    const tree = this.catalog.schemaTree();
    const { schema, tables } = this.draft();
    return tree === undefined ? [] : scopeTables(tree, schema, tables);
  });
  private readonly scopeText = computed(() => {
    if (this.catalog.schemaTree() === undefined) {
      return 'Reading the tables…';
    }
    const count = this.scope().length;
    return `${count.toLocaleString('en-US')} ${count === 1 ? 'table' : 'tables'}`;
  });
  private readonly form = form(this.draft, searchSchema(computed(() => this.scope().length)));

  private readonly running = this.runner.running;
  private readonly matches = this.runner.matches;
  private readonly skips = this.runner.skips;
  private readonly stopping = computed(() => {
    const run = this.runner.run();
    return run.kind === 'running' && run.stopping;
  });
  /** How far, from 0 to 1, by tables started; null while unknown. */
  private readonly progressValue = computed(() => {
    const run = this.runner.run();
    if (run.kind !== 'running' || run.progress === null || run.progress.total === 0) {
      return null;
    }
    return run.progress.index / run.progress.total;
  });
  private readonly statusText = computed(() => {
    const run = this.runner.run();
    switch (run.kind) {
      case 'idle':
      case 'failed':
        return '';
      case 'running': {
        if (run.stopping) {
          return 'Stopping…';
        }
        if (run.progress === null) {
          return 'Connecting…';
        }
        const { table, index, total } = run.progress;
        return `Searching ${table.table} (${index + 1} of ${total})…`;
      }
      case 'done': {
        const { searched, matched, stopped } = run.summary;
        const tables = `${searched.toLocaleString('en-US')} ${searched === 1 ? 'table' : 'tables'}`;
        const found =
          matched === 0
            ? 'No rows found'
            : `Found in ${matched.toLocaleString('en-US')} ${matched === 1 ? 'table' : 'tables'}`;
        return stopped ? `${found}. Stopped after ${tables}.` : `${found}, searched ${tables}.`;
      }
    }
  });
  private readonly runError = computed(() => {
    const run = this.runner.run();
    return run.kind === 'failed' ? describeIpcError(run.error) : null;
  });

  private async search(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const sessionId = this.sessionState.sessionId();
      if (sessionId === null) {
        return undefined;
      }
      const { value, mode, numbers, uuids, tableTimeout } = this.draft();
      void this.runner.start(sessionId, {
        value,
        mode,
        numbers,
        uuids: uuids && this.uuidType(),
        tables: this.scope(),
        tableTimeoutSeconds: Number(tableTimeout),
      });
      return undefined;
    });
  }

  private stop(): void {
    this.runner.stop();
  }
}
