import { NO_COLUMN_LAYOUT } from '@results/grid/columns/models/column-layout';
import { computed, signal } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { EditorErrorMark } from '@editor/models/sql-editor-handle';
import { StatementRequest } from '@editor/models/statement-request';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { EditPreview } from '@row-edits/ipc/edit-preview';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { toTableChanges } from './to-table-changes';
import { firstKeyword } from './first-keyword';
import { MESSAGES_TAB_ID } from './messages-tab-id';
import { PLAN_TAB_ID } from './plan-tab-id';
import { PlanResult } from '@query-plan/models/plan-result';
import { QueryEditorPort } from '@query-tabs/models/query-editor-port';
import { QuerySessionContext } from '@query-tabs/models/query-session-context';
import { RunMessage, RunMessageBody } from '@query-tabs/models/run-message';
import { StatementResult } from '@query-tabs/models/statement-result';
import { StatementRun } from '@query-tabs/models/statement-run';
import { outcomeLabel } from './outcome-label';
import { Cell } from '@core/ipc/common/cell';
import { ParameterEntry } from '@query-parameters/models/parameter-entry';
import { toParameterCells } from '@query-parameters/to-parameter-cells';
import { mayHaveParameters } from '@query-parameters/may-have-parameters';
import { PendingParameters } from '@query-tabs/models/pending-parameters';
import { PendingImplicitCommit } from '@query-tabs/models/pending-implicit-commit';
import { StatementBatch } from '@query-tabs/models/statement-batch';
import { DiscardHold } from '@query-tabs/models/discard-hold';
import { NO_UNSAVED_EDITS } from '@query-tabs/models/no-unsaved-edits';

/**
 * The state of one query tab: its script, the results of the last run (one per statement), the plan asked
 * for last, the Messages log and the error mark. Statements run one after another; the first failure stops the run, marks its span
 * in the editor and keeps the results before it. Lives as long as its tab (`QuerySessions`).
 */
export class QuerySession {
  /** The editor text. */
  readonly script = signal('');
  /** The failed statement's span, until the user edits the script. */
  readonly errorMark = signal<EditorErrorMark | undefined>(undefined);
  /** The visible result tab: a result id, `PLAN_TAB_ID` or `MESSAGES_TAB_ID`. */
  readonly selectedId = signal<string>(MESSAGES_TAB_ID);
  /** The values of query parameters run last in this tab, by name: the Parameters panel starts from them. */
  readonly parameterValues = signal<ReadonlyMap<string, ParameterEntry>>(new Map());

  private readonly resultsState = signal<readonly StatementResult[]>([]);
  private readonly messagesState = signal<readonly RunMessage[]>([]);
  private readonly planState = signal<PlanResult | null>(null);
  private readonly runningState = signal(false);
  private readonly pendingState = signal<PendingParameters | null>(null);
  private readonly implicitCommitState = signal<PendingImplicitCommit | null>(null);
  private readonly discardState = signal<DiscardHold | null>(null);
  private readonly editor = signal<QueryEditorPort | null>(null);
  private current: QueryRun | null = null;
  /** The session a plan is being asked on, for Stop to cancel it there. */
  private planningOn: string | null = null;
  private stopRequested = false;
  private nextId = 1;

  readonly results = this.resultsState.asReadonly();
  /** The Plan tab: the plan asked for last, until it is closed or another one replaces it. */
  readonly plan = this.planState.asReadonly();
  readonly messages = this.messagesState.asReadonly();
  readonly running = this.runningState.asReadonly();
  /** A run waiting for the values of its query parameters: the Parameters panel shows while it is set. */
  readonly pendingParameters = this.pendingState.asReadonly();
  /**
   * A schema change the server would commit the open transaction for, and the statements after it: the tab asks
   * before running them.
   */
  readonly pendingImplicitCommit = this.implicitCommitState.asReadonly();
  /** Running again or closing results that hold unsaved grid edits: the tab asks before it goes on. */
  readonly pendingDiscard = this.discardState.asReadonly();
  /** Results whose grid holds edits not saved to the database. */
  readonly unsavedResults = computed(() =>
    this.resultsState().filter((result) => result.unsavedEdits()()),
  );
  readonly empty = computed(() => !/\S/.test(this.script()));
  readonly canRun = computed(
    () =>
      this.editor() !== null &&
      !this.empty() &&
      !this.running() &&
      this.pendingState() === null &&
      this.implicitCommitState() === null,
  );
  /** A result reading past the row cap (Fetch More or Fetch All). */
  private readonly fetching = computed(() =>
    this.resultsState().some((result) => result.run.fetchingMore()),
  );
  /** Stop, ⌘. and the menu stop a run, and a fetch past the row cap too: it is what the status bar says is running. */
  readonly canStop = computed(() => this.running() || this.fetching());
  /** Nothing has run yet in this tab, and no plan was asked for. */
  readonly pristine = computed(
    () =>
      this.resultsState().length === 0 &&
      this.messagesState().length === 0 &&
      this.planState() === null,
  );
  readonly selectedResult = computed(
    () => this.resultsState().find((result) => result.id === this.selectedId()) ?? null,
  );

  constructor(private readonly context: QuerySessionContext) {}

  /** Connects the tab's editor, so the toolbar and the menu can run what is under its cursor. */
  attachEditor(editor: QueryEditorPort | null): void {
    this.editor.set(editor);
  }

  /** Runs the statement under the editor's cursor (toolbar Run, menu ⌘↵). */
  runCurrent(): void {
    void this.editor()?.runCurrentStatement();
  }

  /** Runs every statement of the script (toolbar Run All, menu ⇧⌘↵). */
  runAll(): void {
    void this.editor()?.runAllStatements();
  }

  /** Shows the plan of the statement under the editor's cursor (toolbar Explain, menu ⌘E). */
  explainCurrent(): void {
    void this.editor()?.explainCurrentStatement();
  }

  /** Formats the selection, or the whole script when nothing is selected (toolbar Format). */
  format(): void {
    void this.editor()?.formatScript();
  }

  /** Puts `sql` at the editor's cursor (history click). */
  insertText(sql: string): void {
    this.editor()?.insertAtCursor(sql);
  }

  /** Puts `sql` at the editor's cursor and runs it (history double-click). */
  insertAndRun(sql: string): void {
    void this.editor()?.insertAndRun(sql);
  }

  /**
   * Runs `requests` in order, each into its own result tab. Ignored while a run is in flight, so a shortcut
   * that reaches both the editor and the menu runs once. A result tab starts transposed, and with the same
   * hidden and pinned columns, as the one at its position in the previous run.
   *
   * When the statements use query parameters, nothing runs yet: `pendingParameters` asks for their values,
   * and `runWithParameters` runs them once given. When results hold grid edits not saved yet, `pendingDiscard`
   * asks first, since the new run replaces them.
   */
  async execute(requests: readonly StatementRequest[]): Promise<void> {
    if (!this.canStartRun() || requests.length === 0) {
      return;
    }
    // A new run replaces every result, and with them any edits not saved yet.
    if (this.holdForUnsaved(this.unsavedResults(), () => void this.executeNow(requests))) {
      return;
    }
    await this.executeNow(requests);
  }

  private async executeNow(requests: readonly StatementRequest[]): Promise<void> {
    if (!requests.some((request) => mayHaveParameters(request.sql))) {
      await this.run(requests, null);
      return;
    }
    const names = await this.parametersOf(requests);
    if (names === null) {
      return;
    }
    if (names.length > 0) {
      this.pendingState.set({ requests, names });
      return;
    }
    await this.run(requests, null);
  }

  /** Runs the statements waiting in `pendingParameters` with these values, and remembers them for the tab. */
  async runWithParameters(entries: readonly ParameterEntry[]): Promise<void> {
    const pending = this.pendingState();
    if (pending === null) {
      return;
    }
    this.pendingState.set(null);
    this.parameterValues.update(
      (values) => new Map([...values, ...entries.map((entry) => [entry.name, entry] as const)]),
    );
    await this.run(pending.requests, toParameterCells(entries));
  }

  /** The Parameters panel was cancelled: nothing runs. */
  cancelParameters(): void {
    this.pendingState.set(null);
  }

  /**
   * The user accepted that the server commits the open transaction before the schema change waiting in
   * `pendingImplicitCommit`: runs it and the statements after it, keeping the results before it.
   */
  async runWithImplicitCommit(): Promise<void> {
    const pending = this.implicitCommitState();
    const sessionId = this.context.sessionId();
    if (pending === null || sessionId === null || this.runningState()) {
      return;
    }
    this.implicitCommitState.set(null);
    await this.runFrom(sessionId, pending, true);
  }

  /** The schema change was not run: the statements before it keep their results, the rest does not run. */
  cancelImplicitCommit(): void {
    const pending = this.implicitCommitState();
    this.implicitCommitState.set(null);
    if (pending !== null) {
      this.addMessage({ kind: 'cancelled', label: pending.label });
    }
  }

  /** The user chose to discard the unsaved edits: what was waiting goes on. */
  confirmDiscard(): void {
    const hold = this.discardState();
    this.discardState.set(null);
    hold?.proceed();
  }

  /** The user kept the edits: nothing runs and nothing closes. */
  cancelDiscard(): void {
    this.discardState.set(null);
  }

  /**
   * Holds `proceed` in `pendingDiscard` while any of `results` has unsaved edits, so the tab asks first. False
   * when nothing would be lost and the caller can go on at once.
   */
  private holdForUnsaved(results: readonly StatementResult[], proceed: () => void): boolean {
    const unsaved = results.filter((result) => result.unsavedEdits()());
    if (unsaved.length === 0) {
      return false;
    }
    this.discardState.set({ count: unsaved.length, proceed });
    return true;
  }

  private canStartRun(): boolean {
    return (
      !this.runningState() &&
      this.pendingState() === null &&
      this.implicitCommitState() === null &&
      this.discardState() === null
    );
  }

  /**
   * The parameter names the statements use. Null when they could not be worked out, which the Messages tab
   * then says. Callers skip it for statements without a `:` or `?`, which run at once.
   */
  private async parametersOf(requests: readonly StatementRequest[]): Promise<string[] | null> {
    try {
      return await this.context.parameterNames(requests.map((request) => request.sql));
    } catch (failure) {
      this.reportEditorError(toIpcError(failure));
      return null;
    }
  }

  private async run(
    requests: readonly StatementRequest[],
    parameters: Readonly<Record<string, Cell>> | null,
  ): Promise<void> {
    const sessionId = this.context.sessionId();
    if (this.runningState() || sessionId === null) {
      return;
    }
    const previous = new Map(this.resultsState().map((result) => [result.index, result]));
    const layouts = new Map(
      [...previous].map(([index, result]) => [
        index,
        { transposed: result.transposed(), columnLayout: result.columnLayout() },
      ]),
    );
    this.clear();
    await this.runFrom(sessionId, { requests, parameters, from: 0, layouts }, false);
  }

  /**
   * Runs `run.requests` from index `run.from` on, stopping at the first failure. With `allowFirst`, the first
   * one may make the server commit the open transaction (the user accepted it).
   */
  private async runFrom(
    sessionId: string,
    run: StatementBatch,
    allowFirst: boolean,
  ): Promise<void> {
    this.runningState.set(true);
    this.stopRequested = false;
    try {
      for (const [index, request] of run.requests.entries()) {
        if (index < run.from) {
          continue;
        }
        const before = run.layouts.get(index);
        const statement = {
          index,
          request,
          parameters: run.parameters,
          transposed: before?.transposed ?? false,
          columnLayout: before?.columnLayout ?? NO_COLUMN_LAYOUT,
          allowImplicitCommit: allowFirst && index === run.from,
        };
        if (this.stopRequested || !(await this.runStatement(sessionId, statement, run))) {
          return;
        }
      }
    } finally {
      this.current = null;
      this.runningState.set(false);
    }
  }

  /**
   * Asks for the plan of `request` and shows it in the Plan tab, replacing the plan before it; the results
   * of the last run stay. Without `analyze` nothing runs. With it (Explain Analyze) the statement runs to
   * measure it, which the backend refuses for anything but a read. Ignored while something runs here.
   */
  async explain(request: StatementRequest, analyze = false): Promise<void> {
    const sessionId = this.context.sessionId();
    if (this.runningState() || sessionId === null) {
      return;
    }
    if (mayHaveParameters(request.sql)) {
      const names = await this.parametersOf([request]);
      if (names === null || this.runningState()) {
        return;
      }
      if (names.length > 0) {
        this.reportExplainParameters();
        return;
      }
    }
    this.runningState.set(true);
    this.planningOn = sessionId;
    const asked = { request, analyze, plan: null, error: null };
    this.planState.set({ ...asked, status: 'running' });
    this.selectedId.set(PLAN_TAB_ID);
    try {
      const plan = await this.context.plans.explain(
        sessionId,
        request.sql,
        analyze,
        this.context.defaultSchema(),
      );
      this.planState.set({ ...asked, status: 'succeeded', plan });
    } catch (failure) {
      const error = toIpcError(failure);
      this.planState.set(
        error.kind === 'cancelled'
          ? { ...asked, status: 'cancelled' }
          : { ...asked, status: 'failed', error: describeIpcError(error) },
      );
    } finally {
      this.planningOn = null;
      this.runningState.set(false);
    }
  }

  /** Explain Analyze on the statement the Plan tab shows. */
  analyzePlan(): void {
    const plan = this.planState();
    if (plan !== null) {
      void this.explain(plan.request, true);
    }
  }

  /** Closes the Plan tab, unless its plan is still being read; Messages takes over when it was selected. */
  closePlan(): void {
    if (this.planState()?.status === 'running') {
      return;
    }
    this.planState.set(null);
    if (this.selectedId() === PLAN_TAB_ID) {
      this.selectedId.set(this.resultsState().at(-1)?.id ?? MESSAGES_TAB_ID);
    }
  }

  /**
   * Stops the run: cancels the statement on the server and skips the ones after it. A plan being read is
   * cancelled the same way. With no run, stops a fetch past the row cap and keeps what it read.
   */
  stop(): void {
    if (!this.runningState()) {
      this.stopFetching();
      return;
    }
    if (this.planningOn !== null) {
      void this.context.ipc.cancel(this.planningOn).catch(() => undefined);
      return;
    }
    this.stopRequested = true;
    void this.current?.cancel();
  }

  private stopFetching(): void {
    for (const result of this.resultsState()) {
      if (result.run.fetchingMore()) {
        void result.run.cancel();
      }
    }
  }

  /** The editor could not work out the statements (the splitter call failed); nothing ran. */
  reportEditorError(error: IpcError): void {
    this.addMessage({ kind: 'failed', label: 'Statements', error: describeIpcError(error) });
    this.selectedId.set(MESSAGES_TAB_ID);
  }

  /** A plan cannot take parameter values: the server would have to plan the statement without them. */
  private reportExplainParameters(): void {
    this.addMessage({
      kind: 'failed',
      label: 'Explain',
      error: {
        title: 'Explain can’t fill in query parameters. Put values in their place to see the plan.',
        detail: null,
      },
    });
    this.selectedId.set(MESSAGES_TAB_ID);
  }

  /** The formatter could not read the script; `detail` is its own message. */
  reportFormatError(detail: string): void {
    this.addMessage({
      kind: 'failed',
      label: 'Format',
      error: { title: 'Couldn’t format the SQL. Check it for syntax errors.', detail },
    });
    this.selectedId.set(MESSAGES_TAB_ID);
  }

  select(id: string): void {
    this.selectedId.set(id);
  }

  /**
   * Closes a finished result tab and frees its buffer; a running statement stays, Stop is how to end it. When
   * the tab was selected, the one after it takes over, or the one before it, or Messages.
   */
  closeResult(id: string): void {
    const result = this.resultsState().find((other) => other.id === id);
    if (result !== undefined && this.holdForUnsaved([result], () => this.dropResult(id))) {
      return;
    }
    this.dropResult(id);
  }

  private dropResult(id: string): void {
    const results = this.resultsState();
    const position = results.findIndex((result) => result.id === id);
    const result = results[position];
    if (result === undefined || result.run.status() === 'running') {
      return;
    }
    void result.run.dispose();
    this.resultsState.set(results.filter((other) => other !== result));
    if (this.selectedId() === id) {
      const neighbor = results[position + 1] ?? results[position - 1];
      const fallback = this.messagesState().length > 0 || this.planState() === null;
      this.selectedId.set(neighbor?.id ?? (fallback ? MESSAGES_TAB_ID : PLAN_TAB_ID));
    }
  }

  /**
   * Closes Messages, dropping its entries; the tab comes back with the next run's. With no result or plan left,
   * the results area shows its hint again, as before the first run. Not while a statement runs: its messages
   * are still arriving.
   */
  closeMessages(): void {
    if (this.runningState()) {
      return;
    }
    this.messagesState.set([]);
    if (this.selectedId() === MESSAGES_TAB_ID) {
      const plan = this.planState() === null ? MESSAGES_TAB_ID : PLAN_TAB_ID;
      this.selectedId.set(this.resultsState().at(-1)?.id ?? plan);
    }
  }

  /** Closes every finished result but `id`, which ends up selected; asks once if any has unsaved edits. */
  closeOtherResults(id: string): void {
    const others = this.resultsState().filter((result) => result.id !== id);
    const close = (): void => {
      this.select(id);
      others.forEach((result) => this.dropResult(result.id));
    };
    if (!this.holdForUnsaved(others, close)) {
      close();
    }
  }

  /** Closes every finished result; one still running stays. Asks once if any has unsaved edits. */
  closeAllResults(): void {
    const results = this.resultsState();
    const close = (): void => results.forEach((result) => this.dropResult(result.id));
    if (!this.holdForUnsaved(results, close)) {
      close();
    }
  }

  /** The statements saving `changes` to an editable result would run, for View SQL and Preview SQL. */
  previewEdits(result: StatementResult, changes: PendingChange[]): Promise<EditPreview[]> {
    const sessionId = this.context.sessionId();
    const target = result.run.editTarget();
    if (sessionId === null || target === null) {
      return Promise.resolve([]);
    }
    const table = { schema: target.schema, table: target.table };
    const tableChanges = toTableChanges(changes, result.run.columns(), target);
    return this.context.edits.previewEdits(sessionId, table, tableChanges);
  }

  /**
   * Saves the grid's edits to an editable result in one transaction, in its table, then runs the statement
   * again in place, on the same page, so the result shows what the table now holds. On failure the error
   * is kept on the result and the grid keeps its edits. Resolves whether they were saved.
   */
  async saveEdits(result: StatementResult, changes: PendingChange[]): Promise<boolean> {
    const sessionId = this.context.sessionId();
    const target = result.run.editTarget();
    if (sessionId === null || target === null || result.saving() || changes.length === 0) {
      return false;
    }
    const table = { schema: target.schema, table: target.table };
    result.saving.set(true);
    result.saveError.set(null);
    try {
      const tableChanges = toTableChanges(changes, result.run.columns(), target);
      await this.context.edits.applyEdits(sessionId, table, tableChanges);
    } catch (failure) {
      result.saveError.set(describeIpcError(toIpcError(failure)));
      result.saving.set(false);
      return false;
    }
    await this.runAgain(result, sessionId);
    result.saving.set(false);
    return true;
  }

  /** Stops what runs and frees every buffered result. Called when the tab closes. */
  dispose(): void {
    this.stop();
    this.attachEditor(null);
    this.resultsState().forEach((result) => void result.run.dispose());
    this.resultsState.set([]);
  }

  /** Runs one statement to its end; true when the run may go on with the next one. */
  private async runStatement(
    sessionId: string,
    statement: StatementRun,
    batch: StatementBatch,
  ): Promise<boolean> {
    const { index, request, parameters, transposed, columnLayout } = statement;
    const label = `${index + 1}. ${firstKeyword(request.sql)}`;
    const run = this.context.ipc.runStatement(
      sessionId,
      request.sql,
      [],
      this.context.pageSize(),
      parameters ?? undefined,
      statement.allowImplicitCommit,
    );
    this.current = run;
    const result: StatementResult = {
      id: `result:${this.nextId++}`,
      index,
      label,
      request,
      parameters,
      run,
      transposed: signal(transposed),
      columnLayout: signal(columnLayout),
      unsavedEdits: signal(NO_UNSAVED_EDITS),
      saving: signal(false),
      saveError: signal(null),
    };
    this.resultsState.update((results) => [...results, result]);
    // Only the first opens: the later ones appear as tabs, and a tab the user picks meanwhile stays open.
    if (index === batch.from) {
      this.selectedId.set(result.id);
    }

    await run.finished;
    const summary = run.summary();
    if (run.status() === 'succeeded' && summary !== undefined) {
      this.context.updateTimeZone(summary.timeZone);
      if (run.changedSchema()) {
        this.context.schemaChanged();
      }
      this.addMessage({
        kind: 'succeeded',
        label,
        text: outcomeLabel(run.columns(), summary),
        elapsedMs: summary.elapsedMs,
        serverMessages: summary.messages,
      });
      return true;
    }
    const error = run.error();
    if (run.status() === 'cancelled' || error === undefined) {
      this.addMessage({ kind: 'cancelled', label });
      return false;
    }
    if (error.kind === 'transactionRefused' && error.reason === 'implicitCommit') {
      // Nothing ran: the tab asks, and the statement gets its result tab when it does run.
      void run.dispose();
      this.resultsState.update((results) => results.filter((other) => other !== result));
      this.implicitCommitState.set({ ...batch, from: index, label });
      return false;
    }
    this.errorMark.set({ span: request.span });
    this.addMessage({ kind: 'failed', label, error: describeIpcError(error) });
    this.selectedId.set(MESSAGES_TAB_ID);
    return false;
  }

  /**
   * Runs the statement of `result` again in its place, with the same parameter values, back on the page and
   * in the sort it showed, once its rows were edited.
   */
  private async runAgain(result: StatementResult, sessionId: string): Promise<void> {
    const page = result.run.pageIndex();
    const sort = result.run.sort();
    const run = this.context.ipc.runStatement(
      sessionId,
      result.request.sql,
      [],
      result.run.pageSize(),
      result.parameters ?? undefined,
    );
    void result.run.dispose();
    this.resultsState.update((results) =>
      results.map((other) => (other.id === result.id ? { ...other, run } : other)),
    );
    await run.finished;
    if (sort.length > 0) {
      await run.sortBy([...sort]);
    }
    if (page > 0) {
      await run.goToPage(page);
    }
  }

  /** Drops the previous run's results (freeing their buffers), messages and error mark. */
  private clear(): void {
    this.resultsState().forEach((result) => void result.run.dispose());
    this.resultsState.set([]);
    this.messagesState.set([]);
    this.errorMark.set(undefined);
    this.selectedId.set(MESSAGES_TAB_ID);
  }

  private addMessage(message: RunMessageBody): void {
    const entry: RunMessage = { ...message, id: this.nextId++ };
    this.messagesState.update((messages) => [...messages, entry]);
  }
}
