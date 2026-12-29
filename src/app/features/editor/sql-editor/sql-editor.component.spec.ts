import { Component, signal, viewChild } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { Utf16Span } from '@editor/ipc/utf16-span';
import { SqlIpcService } from '@editor/ipc/sql-ipc.service';
import { EditorErrorMark } from '@editor/models/sql-editor-handle';
import { StatementRequest } from '@editor/models/statement-request';
import { SqlEditorComponent } from './sql-editor.component';

const SCRIPT = 'SELECT 1;\nSELECT 2;';
const SPANS: Utf16Span[] = [
  { start: 0, end: 8 },
  { start: 10, end: 18 },
];

@Component({
  imports: [SqlEditorComponent],
  template: `<ox-sql-editor
    [engine]="engine()"
    [(value)]="value"
    [autofocus]="autofocus()"
    [running]="running()"
    [canStop]="canStop()"
    [errorMark]="errorMark()"
    (runCurrent)="current.push($event)"
    (runAll)="all.push($event)"
    (cancel)="cancels = cancels + 1"
    (error)="errors.push($event)"
    (formatFailed)="formatErrors.push($event)"
    (errorCleared)="errorMark.set(undefined)"
  />`,
})
class Host {
  readonly engine = signal<EngineKind>('postgres');
  readonly value = signal(SCRIPT);
  readonly running = signal(false);
  readonly canStop = signal(false);
  readonly autofocus = signal(false);
  readonly errorMark = signal<EditorErrorMark | undefined>(undefined);
  readonly current: StatementRequest[][] = [];
  readonly all: StatementRequest[][] = [];
  readonly errors: IpcError[] = [];
  readonly formatErrors: string[] = [];
  readonly editor = viewChild.required(SqlEditorComponent);
  cancels = 0;
}

/** jsdom has no layout: CodeMirror measures selections through these Range methods. */
function stubRangeMeasuring(): void {
  const none = {
    length: 0,
    item: () => null,
    [Symbol.iterator]: [][Symbol.iterator],
  } as unknown as DOMRectList;
  Range.prototype.getClientRects ??= () => none;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
}

describe('SqlEditorComponent', () => {
  beforeAll(stubRangeMeasuring);

  let fixture: ComponentFixture<Host>;
  let host: Host;
  let sqlIpc: {
    statementAt: ReturnType<typeof vi.fn>;
    splitStatements: ReturnType<typeof vi.fn>;
    checkScript: ReturnType<typeof vi.fn>;
  };

  /** CodeMirror loads through a dynamic import, so wait until the view is in the DOM. */
  async function mounted(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector('.cm-content')).not.toBeNull();
    });
    return fixture.nativeElement.querySelector('.cm-content');
  }

  /** Dispatches the key the way the browser would; CodeMirror's keymap reads it from the content element. */
  function press(content: HTMLElement, init: KeyboardEventInit): void {
    content.dispatchEvent(
      new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }),
    );
  }

  /** "Mod" is ⌘ on macOS and Ctrl elsewhere; jsdom is not macOS. */
  const mod = { ctrlKey: true };

  beforeEach(() => {
    sqlIpc = {
      statementAt: vi.fn().mockResolvedValue(SPANS[0]),
      splitStatements: vi.fn().mockResolvedValue(SPANS),
      checkScript: vi.fn().mockResolvedValue({ diagnostics: [], columnsNeeded: [] }),
    };
    TestBed.configureTestingModule({ providers: [{ provide: SqlIpcService, useValue: sqlIpc }] });
    fixture = TestBed.createComponent(Host);
    host = fixture.componentInstance;
  });

  it('shows the value in the editor', async () => {
    const content = await mounted();

    expect(content.textContent).toContain('SELECT 1;');
    expect(content.textContent).toContain('SELECT 2;');
  });

  it('follows the value when the parent changes it', async () => {
    const content = await mounted();

    host.value.set('SELECT 42');
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(content.textContent).toBe('SELECT 42');
    });
  });

  it('writes edits back to the two-way value', async () => {
    const content = await mounted();
    const view = (await import('@codemirror/view')).EditorView.findFromDOM(fixture.nativeElement)!;

    view.dispatch({ changes: { from: view.state.doc.length, insert: '\nSELECT 3;' } });
    fixture.detectChanges();

    expect(host.value()).toBe(`${SCRIPT}\nSELECT 3;`);
    expect(content.textContent).toContain('SELECT 3;');
  });

  it('underlines the errors the backend finds, with the message on hover', async () => {
    sqlIpc.checkScript.mockResolvedValue({
      diagnostics: [
        { span: { start: 7, end: 8 }, problem: { kind: 'unknownTable', schema: null, table: '1' } },
      ],
      columnsNeeded: [],
    });
    await mounted();

    await vi.waitFor(
      () =>
        expect(fixture.nativeElement.querySelector('.cm-lintRange-error')?.textContent).toBe('1'),
      { timeout: 3000 },
    );
    expect(sqlIpc.checkScript).toHaveBeenCalledWith('postgres', SCRIPT, null);
  });

  it('runs the statement under the cursor on mod-enter, resolved by the backend', async () => {
    const content = await mounted();
    const { EditorView } = await import('@codemirror/view');
    EditorView.findFromDOM(fixture.nativeElement)!.dispatch({ selection: { anchor: 3 } });

    press(content, { key: 'Enter', ...mod });

    await vi.waitFor(() => expect(host.current).toHaveLength(1));
    expect(sqlIpc.statementAt).toHaveBeenCalledWith('postgres', SCRIPT, 3);
    expect(host.current[0]).toEqual([{ sql: 'SELECT 1', span: SPANS[0] }]);
    expect(host.all).toHaveLength(0);
  });

  it('runs every statement on shift-mod-enter', async () => {
    const content = await mounted();

    press(content, { key: 'Enter', shiftKey: true, ...mod });

    await vi.waitFor(() => expect(host.all).toHaveLength(1));
    expect(sqlIpc.splitStatements).toHaveBeenCalledWith('postgres', SCRIPT);
    expect(host.all[0]).toEqual([
      { sql: 'SELECT 1', span: SPANS[0] },
      { sql: 'SELECT 2', span: SPANS[1] },
    ]);
  });

  it('passes the engine to the backend', async () => {
    host.engine.set('mySql');
    const content = await mounted();

    press(content, { key: 'Enter', ...mod });

    await vi.waitFor(() => expect(sqlIpc.statementAt).toHaveBeenCalledWith('mySql', SCRIPT, 0));
  });

  it('runs nothing while a run is in flight, and cancels on mod-period', async () => {
    host.running.set(true);
    host.canStop.set(true);
    const content = await mounted();

    press(content, { key: 'Enter', ...mod });
    press(content, { key: 'Enter', shiftKey: true, ...mod });
    press(content, { key: '.', ...mod });
    await Promise.resolve();

    expect(sqlIpc.statementAt).not.toHaveBeenCalled();
    expect(sqlIpc.splitStatements).not.toHaveBeenCalled();
    expect(host.cancels).toBe(1);
  });

  it('does not emit cancel when nothing is running', async () => {
    const content = await mounted();

    press(content, { key: '.', ...mod });

    expect(host.cancels).toBe(0);
  });

  it('emits an error and runs nothing when the backend call fails', async () => {
    sqlIpc.statementAt.mockRejectedValue({ kind: 'unavailable' });
    sqlIpc.splitStatements.mockRejectedValue('boom');
    const content = await mounted();

    press(content, { key: 'Enter', ...mod });
    press(content, { key: 'Enter', shiftKey: true, ...mod });

    await vi.waitFor(() => expect(host.errors).toHaveLength(2));
    expect(host.errors[0].kind).toBe('unavailable');
    expect(host.errors[1]).toEqual({ kind: 'transport', message: 'boom' });
    expect(host.current).toHaveLength(0);
    expect(host.all).toHaveLength(0);
  });

  it('runs nothing when the script has no statement under the cursor', async () => {
    sqlIpc.statementAt.mockResolvedValue(null);
    const content = await mounted();

    press(content, { key: 'Enter', ...mod });

    await vi.waitFor(() => expect(sqlIpc.statementAt).toHaveBeenCalled());
    expect(host.current).toHaveLength(0);
  });

  it('highlights the statement it runs', async () => {
    const content = await mounted();

    press(content, { key: 'Enter', ...mod });

    await vi.waitFor(() =>
      expect(content.querySelector('.cm-flash')?.textContent).toBe('SELECT 1'),
    );
  });

  it('marks an error range and clears it on edit', async () => {
    await mounted();
    const { EditorView } = await import('@codemirror/view');
    const view = EditorView.findFromDOM(fixture.nativeElement)!;

    host.errorMark.set({ span: { start: 10, end: 16 } });
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector('.cm-error-range')?.textContent).toBe('SELECT');
    });

    view.dispatch({ changes: { from: 0, insert: ' ' } });
    fixture.detectChanges();

    expect(fixture.nativeElement.querySelector('.cm-error-range')).toBeNull();
    expect(host.errorMark()).toBeUndefined();
  });

  it('marks a whole line', async () => {
    await mounted();

    host.errorMark.set({ line: 2 });
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector('.cm-error-line')?.textContent).toBe('SELECT 2;');
    });
  });

  describe('with a selection', () => {
    /** Splits on `;` like the backend would, trimmed, with offsets inside the given script. */
    function splitOnSemicolons(_engine: EngineKind, script: string): Promise<Utf16Span[]> {
      const spans: Utf16Span[] = [];
      let start = 0;
      for (const part of script.split(';')) {
        const lead = part.length - part.trimStart().length;
        if (part.trim() !== '') {
          spans.push({ start: start + lead, end: start + part.trimEnd().length });
        }
        start += part.length + 1;
      }
      return Promise.resolve(spans);
    }

    async function select(anchor: number, head: number): Promise<void> {
      const { EditorView } = await import('@codemirror/view');
      EditorView.findFromDOM(fixture.nativeElement)!.dispatch({ selection: { anchor, head } });
    }

    beforeEach(() => {
      sqlIpc.splitStatements.mockImplementation(splitOnSemicolons);
    });

    it('runs exactly the selected text, not the statement under the cursor', async () => {
      host.value.set('SELECT id, name FROM customers WHERE id = 1;\nSELECT 2;');
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('customers'));
      await select(7, 15);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.current).toHaveLength(1));
      expect(sqlIpc.statementAt).not.toHaveBeenCalled();
      expect(sqlIpc.splitStatements).toHaveBeenCalledWith('postgres', 'id, name');
      expect(host.current[0]).toEqual([{ sql: 'id, name', span: { start: 7, end: 15 } }]);
    });

    it('maps the spans of several selected statements back to editor offsets', async () => {
      host.value.set('SELECT 0;\n  SELECT 1;  \nSELECT 2;\nSELECT 3;');
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('SELECT 3'));
      // From the start of "  SELECT 1" to the end of "SELECT 2;".
      await select(10, 33);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.all).toHaveLength(1));
      expect(host.current).toHaveLength(0);
      expect(host.all[0]).toEqual([
        { sql: 'SELECT 1', span: { start: 12, end: 20 } },
        { sql: 'SELECT 2', span: { start: 24, end: 32 } },
      ]);
      const text = host.value();
      for (const request of host.all[0]) {
        expect(text.slice(request.span.start, request.span.end)).toBe(request.sql);
      }
    });

    it('maps the spans of a backwards selection too', async () => {
      host.value.set('SELECT 0; SELECT 1');
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('SELECT 1'));
      await select(18, 10);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.current).toHaveLength(1));
      expect(host.current[0]).toEqual([{ sql: 'SELECT 1', span: { start: 10, end: 18 } }]);
    });

    it('maps a selection whose statements contain multi-byte characters', async () => {
      host.value.set("SELECT '🦀';SELECT '🦀'");
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('🦀'));
      await select(12, 23);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.current).toHaveLength(1));
      expect(host.current[0]).toEqual([{ sql: "SELECT '🦀'", span: { start: 12, end: 23 } }]);
    });

    it('falls back to the statement under the cursor when the selection holds no statement', async () => {
      const content = await mounted();
      await select(9, 10);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.current).toHaveLength(1));
      expect(sqlIpc.statementAt).toHaveBeenCalled();
    });

    it('reports a failing split instead of running', async () => {
      sqlIpc.splitStatements.mockRejectedValue({ kind: 'unavailable' });
      const content = await mounted();
      await select(0, 8);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() => expect(host.errors).toHaveLength(1));
      expect(host.current).toHaveLength(0);
      expect(sqlIpc.statementAt).not.toHaveBeenCalled();
    });

    it('highlights the whole selection it runs', async () => {
      const content = await mounted();
      await select(0, 8);

      press(content, { key: 'Enter', ...mod });

      await vi.waitFor(() =>
        expect(content.querySelector('.cm-flash')?.textContent).toBe('SELECT 1'),
      );
    });
  });

  describe('formatting', () => {
    beforeEach(() => host.value.set('select a,b from t where a=1 and b=2'));

    it('formats the whole script on shift-alt-F when nothing is selected', async () => {
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('select a,b'));

      press(content, { key: 'ƒ', code: 'KeyF', keyCode: 70, shiftKey: true, altKey: true });

      await vi.waitFor(() => expect(host.value()).toContain('\n'));
      expect(host.value()).toBe('select\n  a,\n  b\nfrom\n  t\nwhere\n  a = 1\n  and b = 2');
    });

    it('formats only the selection', async () => {
      host.value.set('select 1;\nselect a,b from t;');
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('select a,b'));
      const { EditorView } = await import('@codemirror/view');
      const view = EditorView.findFromDOM(fixture.nativeElement)!;
      view.dispatch({ selection: { anchor: 10, head: 27 } });

      await host.editor().formatScript();

      expect(host.value()).toBe('select 1;\nselect\n  a,\n  b\nfrom\n  t;');
      const { from, to } = view.state.selection.main;
      expect(view.state.sliceDoc(from, to)).toBe('select\n  a,\n  b\nfrom\n  t');
    });

    it('keeps the cursor next to the token it was on', async () => {
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('select a,b'));
      const { EditorView } = await import('@codemirror/view');
      const view = EditorView.findFromDOM(fixture.nativeElement)!;
      const at = host.value().indexOf('where') + 'where a='.length;
      view.dispatch({ selection: { anchor: at } });

      await host.editor().formatScript();

      const head = view.state.selection.main.head;
      // It was right before the `1` of `a=1`, so it stays before the `1` of `a = 1`.
      expect(view.state.sliceDoc(head - 4, head + 1)).toBe('a = 1');
    });

    it('formats in the engine dialect', async () => {
      host.value.set('select `a`,b from t limit 1,2');
      host.engine.set('mySql');
      await mounted();

      await host.editor().formatScript();

      expect(host.value()).toContain('`a`');
      expect(host.value()).toContain('limit');
    });

    it('reports text the formatter cannot read and leaves it alone', async () => {
      host.value.set("select 'unterminated");
      await mounted();

      await host.editor().formatScript();

      expect(host.formatErrors).toHaveLength(1);
      expect(host.value()).toBe("select 'unterminated");
    });

    it('is one undo step', async () => {
      const content = await mounted();
      await vi.waitFor(() => expect(content.textContent).toContain('select a,b'));
      const { EditorView } = await import('@codemirror/view');
      const { undo } = await import('@codemirror/commands');
      const view = EditorView.findFromDOM(fixture.nativeElement)!;

      await host.editor().formatScript();
      undo(view);

      expect(host.value()).toBe('select a,b from t where a=1 and b=2');
    });
  });

  describe('inserting statements', () => {
    it('inserts at the cursor on a line of its own when code shares the line', async () => {
      host.value.set('SELECT 1;');
      await mounted();
      const { EditorView } = await import('@codemirror/view');
      const view = EditorView.findFromDOM(fixture.nativeElement)!;
      await vi.waitFor(() => expect(view.state.doc.length).toBe(9));
      view.dispatch({ selection: { anchor: 3 } });

      host.editor().insertAtCursor('SELECT 2');

      expect(host.value()).toBe('SEL\nSELECT 2\nECT 1;');
    });

    it('inserts as is at the start of an empty line', async () => {
      host.value.set('');
      await mounted();

      host.editor().insertAtCursor('SELECT 2');

      expect(host.value()).toBe('SELECT 2');
    });

    it('runs what it inserted as a selection', async () => {
      host.value.set('SELECT 1;\n');
      sqlIpc.splitStatements.mockImplementation((_engine, script: string) =>
        Promise.resolve([{ start: 0, end: script.length }]),
      );
      await mounted();
      const { EditorView } = await import('@codemirror/view');
      const view = EditorView.findFromDOM(fixture.nativeElement)!;
      await vi.waitFor(() => expect(view.state.doc.length).toBe(10));
      view.dispatch({ selection: { anchor: 10 } });

      await host.editor().insertAndRun('SELECT 2');

      expect(host.value()).toBe('SELECT 1;\nSELECT 2');
      expect(host.current[0]).toEqual([{ sql: 'SELECT 2', span: { start: 10, end: 18 } }]);
    });
  });

  it('focuses the editor once it is ready when autofocus is on', async () => {
    host.autofocus.set(true);
    const content = await mounted();

    await vi.waitFor(() => expect(document.activeElement).toBe(content));
  });

  it('does not take the focus without autofocus', async () => {
    const content = await mounted();

    expect(document.activeElement).not.toBe(content);
  });
});
