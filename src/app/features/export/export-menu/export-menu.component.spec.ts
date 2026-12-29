import { TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ExportEvent } from '@export/ipc/export-event';
import { Row } from '@core/ipc/common/row';
import { ExportMenuComponent } from './export-menu.component';
import { ExportTarget } from '@export/models/export-target';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { finishedRun } from '@results/testing/finished-run';
import { makeColumn } from '@core/ipc/testing/make-column';

const rows: Row[] = [
  [
    { type: 'int', value: 1 },
    { type: 'text', value: 'a' },
  ],
  [{ type: 'int', value: 2 }, { type: 'null' }],
];
const columns = [makeColumn('id', 'int8'), makeColumn('name')];

describe('ExportMenuComponent', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let copied: string[];
  let handler: (cmd: string, args: InvokeArgs | undefined) => unknown;

  beforeEach(() => {
    // The panel's choices are kept in localStorage: each test starts from the defaults.
    localStorage.clear();
    calls = [];
    copied = [];
    handler = () => null;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
    TestBed.configureTestingModule({
      providers: [
        {
          provide: CLIPBOARD,
          useValue: (text: string) => {
            copied.push(text);
            return Promise.resolve();
          },
        },
      ],
    });
  });

  afterEach(() => {
    clearMocks();
    localStorage.clear();
  });

  async function render(target: ExportTarget) {
    const fixture = TestBed.createComponent(ExportMenuComponent);
    fixture.componentRef.setInput('target', target);
    await fixture.whenStable();
    const element: HTMLElement = fixture.nativeElement;
    const button = (label: string) =>
      [...element.querySelectorAll('button')].find((b) => b.textContent?.trim() === label) ?? null;
    const choose = async (label: string, value: string) => {
      const field = element.querySelector<HTMLSelectElement>(`select[id$="-${label}"]`);
      if (field === null) {
        throw new Error(`no ${label} popup`);
      }
      field.value = value;
      field.dispatchEvent(new Event('change'));
      await fixture.whenStable();
    };
    const settle = async () => {
      await new Promise((resolve) => setTimeout(resolve));
      await fixture.whenStable();
    };
    return { fixture, element, button, choose, settle };
  }

  async function editorTarget(sql = 'select * from items'): Promise<ExportTarget> {
    return {
      run: await finishedRun({ columns, rows, resultId: 'result-1' }),
      sessionId: 's1',
      origin: { kind: 'query', sql },
    };
  }

  it('copies the current page as JSON and says so', async () => {
    handler = (cmd) => (cmd === 'export_to_string' ? '[{"id":1}]' : null);
    const view = await render(await editorTarget());

    await view.choose('format', 'json');
    view.button('Copy')?.click();
    await view.settle();

    expect(calls).toContainEqual({
      cmd: 'export_to_string',
      args: {
        source: {
          kind: 'result',
          resultId: 'result-1',
          scope: { kind: 'page', offset: 0, size: 2 },
          columns: null,
        },
        format: 'json',
        options: {
          delimiter: 'comma',
          includeHeader: true,
          nullAsText: false,
          decimalsAsNumbers: false,
          byteOrderMark: false,
          table: { schema: null, table: 'table_name' },
        },
      },
    });
    expect(copied).toEqual(['[{"id":1}]']);
    // The button itself says so, in place, so the panel keeps its size.
    expect(view.element.querySelector('button.copy')?.textContent).toContain('Copied');
    expect(view.element.querySelector('.status')?.textContent ?? '').not.toContain('Copied');
  });

  it('shows the options of the chosen format', async () => {
    const view = await render(await editorTarget());

    expect(view.element.textContent).toContain('Delimiter');
    expect(view.element.textContent).toContain('Byte order mark for Excel');
    await view.choose('format', 'sql');

    expect(view.element.textContent).not.toContain('Delimiter');
    expect(view.element.textContent).not.toContain('Byte order mark for Excel');
    expect(view.element.querySelector<HTMLInputElement>('input[id$="-table"]')?.value).toBe(
      'table_name',
    );
  });

  it('opens with the format and options chosen last time', async () => {
    const first = await render(await editorTarget());
    await first.choose('format', 'tsv');
    const header = () =>
      [...first.element.querySelectorAll<HTMLLabelElement>('label.check')]
        .find((label) => label.textContent?.includes('Header row'))
        ?.querySelector('input') ?? null;
    header()!.checked = false;
    header()!.dispatchEvent(new Event('change'));
    first.fixture.destroy();

    const again = await render(await editorTarget());

    expect(again.element.querySelector<HTMLSelectElement>('select[id$="-format"]')?.value).toBe(
      'tsv',
    );
    const headerAgain = [...again.element.querySelectorAll<HTMLLabelElement>('label.check')]
      .find((label) => label.textContent?.includes('Header row'))
      ?.querySelector('input');
    expect(headerAgain?.checked).toBe(false);
  });

  it('cannot copy Excel', async () => {
    const view = await render(await editorTarget());

    await view.choose('format', 'xlsx');

    expect(view.button('Copy')?.disabled).toBe(true);
    expect(view.element.textContent).toContain('Excel files can be saved but not copied.');
  });

  it('saves to the path from the save panel and reports the rows', async () => {
    handler = (cmd) => {
      if (cmd === 'plugin:dialog|save') {
        return '/Users/me/query.csv';
      }
      return cmd === 'export_to_file' ? { rowsWritten: 2 } : null;
    };
    const view = await render(await editorTarget());

    view.button('Save…')?.click();
    // Waits for the outcome instead of a fixed number of ticks, which a loaded machine can outrun.
    await vi.waitFor(() =>
      expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Saved'),
    );
    await view.fixture.whenStable();

    const dialog = calls.find((call) => call.cmd === 'plugin:dialog|save');
    expect(dialog?.args).toMatchObject({
      options: { defaultPath: expect.stringMatching(/^query-\d{4}-\d{2}-\d{2}\.csv$/) },
    });
    const write = calls.find((call) => call.cmd === 'export_to_file');
    expect(write?.args).toMatchObject({ path: '/Users/me/query.csv', format: 'csv' });
    // The button says Saved in place; the row count goes to its tooltip and the live region.
    expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Saved');
    expect(view.element.querySelector('button.save')?.getAttribute('title')).toBe('Saved 2 rows.');
    expect(view.element.querySelector('[aria-live]:not(.status)')?.textContent).toContain(
      'Saved 2 rows.',
    );
  });

  it('shows a result’s save only on that result, and again when the menu comes back to it', async () => {
    handler = (cmd) => {
      if (cmd === 'plugin:dialog|save') {
        return '/Users/me/query.csv';
      }
      return cmd === 'export_to_file' ? { rowsWritten: 2 } : null;
    };
    const first = await editorTarget();
    const second = await editorTarget('select 2');
    const view = await render(first);
    view.button('Save…')?.click();
    await vi.waitFor(() =>
      expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Saved'),
    );

    view.fixture.componentRef.setInput('target', second);
    await view.fixture.whenStable();
    expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Save…');

    view.fixture.componentRef.setInput('target', first);
    await view.fixture.whenStable();
    expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Saved');
  });

  it('writes nothing when the save panel is closed', async () => {
    handler = () => null;
    const view = await render(await editorTarget());

    view.button('Save…')?.click();
    await view.settle();

    expect(calls.some((call) => call.cmd === 'export_to_file')).toBe(false);
  });

  it('runs the query again into the file, shows progress and cancels on the session', async () => {
    let finish: (value: unknown) => void = () => undefined;
    let channel: Channel<ExportEvent> | undefined;
    handler = (cmd, args) => {
      if (cmd === 'plugin:dialog|save') {
        return '/Users/me/all.csv';
      }
      if (cmd === 'export_to_file') {
        channel = (args as { onEvent: Channel<ExportEvent> }).onEvent;
        return new Promise((resolve) => (finish = resolve));
      }
      return null;
    };
    const view = await render(await editorTarget());

    await view.choose('rows', 'rerun');
    expect(view.button('Copy')?.disabled).toBe(true);
    view.button('Save…')?.click();
    await vi.waitFor(() => expect(channel).toBeDefined());
    channel?.onmessage({ kind: 'progress', rowsWritten: 25000 });
    await view.fixture.whenStable();

    expect(view.element.querySelector('button.save')?.textContent?.trim()).toBe('Saving…');
    expect(view.element.querySelector('button.save')?.getAttribute('title')).toBe(
      'Saving… 25,000 rows',
    );
    view.button('Cancel')?.click();
    await view.settle();
    expect(calls).toContainEqual({ cmd: 'cancel_statement', args: { sessionId: 's1' } });
    expect(calls.find((call) => call.cmd === 'export_to_file')?.args).toMatchObject({
      source: { kind: 'query', sessionId: 's1', sql: 'select * from items' },
    });
    finish({ rowsWritten: 25000 });
  });

  it('does not offer to run a data change again', async () => {
    const view = await render(await editorTarget('delete from items returning *'));

    const rerun = view.element.querySelector<HTMLOptionElement>('option[value="rerun"]');

    expect(rerun?.disabled).toBe(true);
    expect(rerun?.textContent?.trim()).toBe('Run Again to File (SELECT Only)');
  });

  it('exports a table page as the rows it shows and names the file after the table', async () => {
    handler = (cmd) => (cmd === 'export_to_string' ? 'x' : null);
    const target: ExportTarget = {
      run: await finishedRun({ columns, rows, resultId: null }),
      sessionId: 's1',
      origin: {
        kind: 'table',
        table: { schema: 'public', table: 'items' },
        view: { sort: [], filter: null },
      },
    };
    const view = await render(target);

    expect(view.element.querySelector('option[value="all"]')).toBeNull();
    view.button('Copy')?.click();
    await view.settle();

    expect(calls.find((call) => call.cmd === 'export_to_string')?.args).toMatchObject({
      source: { kind: 'rows', sessionId: 's1', rows },
    });
  });

  it('shows why a save failed', async () => {
    handler = (cmd) => {
      if (cmd === 'plugin:dialog|save') {
        return '/Volumes/gone/x.csv';
      }
      if (cmd === 'export_to_file') {
        throw { kind: 'writeFailed', message: 'No such file or directory (os error 2)' };
      }
      return null;
    };
    const view = await render(await editorTarget());

    view.button('Save…')?.click();
    await vi.waitFor(() =>
      expect(view.element.textContent).toContain('The file couldn’t be saved.'),
    );
    expect(view.element.textContent).toContain('No such file or directory');
  });
});
