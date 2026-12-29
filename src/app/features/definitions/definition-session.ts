import { computed, linkedSignal, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { EditorErrorMark } from '@editor/models/sql-editor-handle';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { DefinitionSessionContext } from '@definitions/models/definition-session-context';
import { DefinitionApplyState, DefinitionLoadState } from '@definitions/models/definition-states';

/**
 * The state of one definition tab: the object's script as the database has it, the draft being edited, and
 * Apply. Nothing loads until `open()`. The draft follows each load, so Revert and a successful Apply leave
 * the tab without edits.
 */
export class DefinitionSession {
  private readonly savedState = signal<string | null>(null);
  private readonly loadState = signal<DefinitionLoadState>({ kind: 'loading' });
  private readonly applyState = signal<DefinitionApplyState>({ kind: 'idle' });
  private opened = false;
  /** Bumped per load, so an answer to a superseded load is dropped. */
  private loads = 0;

  /** The script in the editor; reset to the database's whenever that loads. */
  readonly draft = linkedSignal(() => this.savedState() ?? '');
  readonly status = this.loadState.asReadonly();
  /** Whether a script has loaded once; a later load (after Apply, or Revert) keeps the editor in place. */
  readonly ready = computed(() => this.savedState() !== null);
  readonly applying = this.applyState.asReadonly();
  /** Whether the draft differs from the database's script. */
  readonly edited = computed(() => {
    const saved = this.savedState();
    return saved !== null && this.draft() !== saved;
  });
  /** The line the server rejected on the last Apply, until the text is edited. */
  readonly errorMark = signal<EditorErrorMark | undefined>(undefined);

  constructor(
    readonly object: ObjectSelection,
    private readonly context: DefinitionSessionContext,
  ) {}

  /** Loads the script the first time the tab shows. */
  open(): void {
    if (this.opened) {
      return;
    }
    this.opened = true;
    void this.load();
  }

  /** Reads the script from the database again, dropping the edits. */
  async load(): Promise<void> {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return;
    }
    const load = ++this.loads;
    this.loadState.set({ kind: 'loading' });
    try {
      const script = await this.context.loadDefinition(sessionId, this.object);
      if (load !== this.loads) {
        return;
      }
      this.savedState.set(script);
      this.draft.set(script);
      this.loadState.set({ kind: 'loaded' });
    } catch (error) {
      if (load === this.loads) {
        this.loadState.set({ kind: 'failed', error: toIpcError(error) });
      }
    }
  }

  /** Puts the draft back to the database's script. */
  discard(): void {
    this.draft.set(this.savedState() ?? '');
    this.applyState.set({ kind: 'idle' });
    this.errorMark.set(undefined);
  }

  /** The statements Apply would run, as one script for Preview SQL. */
  async preview(): Promise<string> {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return '';
    }
    const statements = await this.context.previewDefinition(sessionId, this.object, this.draft());
    return statements.map((statement) => `${statement};`).join('\n\n');
  }

  /** Replaces the object with the draft. A rejected line is marked in the editor. */
  async apply(): Promise<void> {
    const sessionId = this.context.sessionId();
    if (sessionId === null || this.applyState().kind === 'applying') {
      return;
    }
    const script = this.draft();
    this.applyState.set({ kind: 'applying' });
    this.errorMark.set(undefined);
    try {
      await this.context.applyDefinition(sessionId, this.object, script);
    } catch (failure) {
      const error = toIpcError(failure);
      this.applyState.set({ kind: 'failed', error });
      if (error.kind === 'definitionFailed' && error.line !== null) {
        this.errorMark.set({ line: error.line });
      }
      if (error.kind === 'definitionFailed' && error.outcome !== 'unchanged') {
        this.context.schemaChanged();
      }
      return;
    }
    this.applyState.set({ kind: 'idle' });
    this.context.schemaChanged();
    await this.load();
  }
}
