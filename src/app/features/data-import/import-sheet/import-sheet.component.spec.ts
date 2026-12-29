import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ImportEvent } from '@data-import/ipc/import-event';
import { ImportPreview } from '@data-import/ipc/import-preview';
import { ImportTarget } from '@data-import/ipc/import-target';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { ImportRequest } from '@data-import/models/import-request';
import { ImportSheetComponent } from './import-sheet.component';

const preview: ImportPreview = {
  format: 'csv',
  separator: 'semicolon',
  encoding: 'windows1252',
  sheets: [],
  sheet: null,
  columns: [
    { name: 'ID', kind: 'integer', suggestedType: 'integer' },
    { name: 'Full Name', kind: 'text', suggestedType: 'text' },
    { name: 'notes', kind: 'text', suggestedType: 'text' },
  ],
  typeChoices: ['text', 'varchar(255)', 'integer'],
  rows: [[{ type: 'text', value: '1' }, { type: 'text', value: 'Ada' }, { type: 'null' }]],
  sampledRows: 1,
  moreRows: false,
};

const peopleColumns: ColumnMeta[] = [
  { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
  { name: 'full_name', typeName: 'text', nullable: true, isPrimaryKey: false },
];

const intoPeople: ImportRequest = {
  sessionId: 's1',
  path: '/Users/me/Downloads/People 2026.csv',
  schema: 'public',
  table: 'people',
  tables: ['orders', 'people'],
};

describe('ImportSheetComponent', () => {
  let fixture: ComponentFixture<ImportSheetComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let launcher: {
    chooseFile: ReturnType<typeof vi.fn>;
    imported: ReturnType<typeof vi.fn>;
    close: ReturnType<typeof vi.fn>;
  };
  /** What `import_file` does; resolves by default. */
  let importFile: (args: InvokeArgs | undefined) => unknown;

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const settle = async (): Promise<void> => {
    for (let pass = 0; pass < 4; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
    fixture.detectChanges();
  };
  const segment = (label: string): HTMLInputElement =>
    [...fixture.nativeElement.querySelectorAll('ox-segmented-control label')]
      .find((candidate: HTMLElement) => candidate.textContent?.trim() === label)!
      .querySelector('input');
  const imported = (): ImportTarget | undefined =>
    (calls.find((call) => call.cmd === 'import_file')?.args as { target: ImportTarget } | undefined)
      ?.target;

  async function render(request: ImportRequest, previewResult: unknown = preview): Promise<void> {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'preview_import':
          if (previewResult instanceof Error) throw previewResult;
          if (
            typeof previewResult === 'object' &&
            previewResult !== null &&
            'kind' in previewResult
          ) {
            throw previewResult;
          }
          return previewResult;
        case 'load_columns':
          return peopleColumns;
        case 'import_file':
          return importFile(args);
        default:
          return undefined;
      }
    });
    fixture = TestBed.createComponent(ImportSheetComponent);
    fixture.componentRef.setInput('request', request);
    await settle();
  }

  beforeEach(() => {
    launcher = {
      chooseFile: vi.fn(async () => null),
      imported: vi.fn(),
      close: vi.fn(),
    };
    importFile = () => ({ rowsImported: 1, createdTable: false });
    TestBed.configureTestingModule({
      providers: [{ provide: ImportSheetService, useValue: launcher }],
    });
  });

  afterEach(() => clearMocks());

  it('shows the file, what was found in it, and its first rows, NULL included', async () => {
    await render(intoPeople);

    expect(text()).toContain('People 2026.csv');
    expect(text()).toContain('1 row, 3 columns, read as CSV with semicolons in Windows-1252');
    expect(text()).toContain('Automatic (CSV)');
    expect(text()).toContain('Automatic (Semicolon)');
    expect(text()).toContain('Automatic (Windows-1252)');
    expect(text()).toContain('Ada');
    expect(fixture.nativeElement.querySelector('td.null')?.textContent?.trim()).toBe('NULL');
    expect(fixture.nativeElement.querySelector('td.number')?.textContent?.trim()).toBe('1');
  });

  it('says how many rows go where, and counts them on the Import button', async () => {
    await render(intoPeople);

    expect(text()).toContain('1 row into people. All or nothing.');
    expect(button('Import 1 Row').disabled).toBe(false);
  });

  it('maps file columns to the table by name and imports only the mapped ones', async () => {
    await render(intoPeople);

    expect(text()).toContain('full_name · text');
    expect(fixture.nativeElement.querySelector('th.excluded')?.textContent).toContain('notes');
    button('Import 1 Row').click();
    await settle();

    expect(imported()).toEqual({
      kind: 'existingTable',
      schema: 'public',
      table: 'people',
      columns: [
        { source: 'ID', target: 'id' },
        { source: 'Full Name', target: 'full_name' },
      ],
    });
    expect(launcher.imported).toHaveBeenCalledWith(imported());
    expect(text()).toContain('Imported 1 row into people.');
  });

  it('reads the file again when an option changes', async () => {
    await render(intoPeople);
    const toggle = [...fixture.nativeElement.querySelectorAll('label.check')]
      .find((label: HTMLElement) => label.textContent?.includes('empty values'))!
      .querySelector('input') as HTMLInputElement;

    toggle.click();
    await settle();

    const previews = calls.filter((call) => call.cmd === 'preview_import');
    expect(previews.at(-1)?.args).toMatchObject({ options: { emptyAsNull: false } });
  });

  it('reads the file again in the encoding chosen', async () => {
    await render(intoPeople);
    const encoding = fixture.nativeElement.querySelector('#import-encoding') as HTMLSelectElement;

    encoding.value = 'utf16';
    encoding.dispatchEvent(new Event('change'));
    await settle();

    const previews = calls.filter((call) => call.cmd === 'preview_import');
    expect(previews.at(-1)?.args).toMatchObject({ options: { encoding: 'utf16' } });
  });

  it('builds a new table from the suggested names and types, keyed by id', async () => {
    await render({ ...intoPeople, table: null });

    expect(segment('New Table').checked).toBe(true);
    const names = [
      ...fixture.nativeElement.querySelectorAll('.columns input[aria-label^="Name of"]'),
    ].map((input: HTMLInputElement) => input.value);
    expect(names).toEqual(['id', 'full_name', 'notes']);
    expect(text()).toContain('1 row into a new table, people_2026. All or nothing.');

    button('Import 1 Row').click();
    await settle();

    expect(imported()).toEqual({
      kind: 'newTable',
      schema: 'public',
      table: 'people_2026',
      columns: [
        { source: 'ID', name: 'id', dataType: 'integer' },
        { source: 'Full Name', name: 'full_name', dataType: 'text' },
        { source: 'notes', name: 'notes', dataType: 'text' },
      ],
      primaryKey: ['id'],
    });
  });

  it('leaves out a column that is unchecked', async () => {
    await render({ ...intoPeople, table: null });
    const notes = fixture.nativeElement.querySelector(
      'input[aria-label="Import notes"]',
    ) as HTMLInputElement;

    notes.click();
    await settle();
    button('Import 1 Row').click();
    await settle();

    expect(imported()).toMatchObject({
      columns: [{ source: 'ID' }, { source: 'Full Name' }],
    });
  });

  it('gives a new column a type from the engine’s list', async () => {
    await render({ ...intoPeople, table: null });
    const type = fixture.nativeElement.querySelector(
      'select[aria-label="Type of Full Name"]',
    ) as HTMLSelectElement;

    expect([...type.options].map((option) => option.text)).toEqual([
      'text',
      'varchar(255)',
      'integer',
      'Custom…',
    ]);
    type.value = 'varchar(255)';
    type.dispatchEvent(new Event('change'));
    await settle();
    button('Import 1 Row').click();
    await settle();

    expect(imported()).toMatchObject({
      columns: [
        { source: 'ID', dataType: 'integer' },
        { source: 'Full Name', dataType: 'varchar(255)' },
        { source: 'notes', dataType: 'text' },
      ],
    });
  });

  it('says what is missing instead of importing', async () => {
    await render({ ...intoPeople, table: null });
    const name = fixture.nativeElement.querySelector('#import-new-table') as HTMLInputElement;

    name.value = '';
    name.dispatchEvent(new Event('input'));
    await settle();

    expect(text()).toContain('Give the new table a name.');
    expect(button('Import 1 Row').disabled).toBe(true);
  });

  it('shows the rows inserted so far, and stops the import', async () => {
    let finish: (value: unknown) => void = () => undefined;
    importFile = (args) => {
      (args as { onEvent: Channel<ImportEvent> }).onEvent.onmessage({
        kind: 'progress',
        rowsImported: 1500,
      });
      return new Promise((resolve) => (finish = resolve));
    };
    await render(intoPeople);

    button('Import 1 Row').click();
    await settle();
    expect(text()).toContain('Importing… 1,500 rows');

    button('Stop').click();
    await settle();
    expect(calls.some((call) => call.cmd === 'stop_import')).toBe(true);
    expect(text()).toContain('Stopping…');
    finish({ rowsImported: 0, createdTable: false });
  });

  it('says which row failed, and that nothing was imported', async () => {
    importFile = () => {
      throw {
        kind: 'importRowFailed',
        row: 742,
        error: {
          kind: 'query',
          message: 'invalid input syntax for type integer: "abc"',
          code: '22P02',
        },
      };
    };
    await render(intoPeople);

    button('Import 1 Row').click();
    await settle();

    expect(text()).toContain('The server rejected row 742, so nothing was imported.');
    expect(text()).toContain('invalid input syntax for type integer');
    expect(launcher.imported).not.toHaveBeenCalled();
  });

  it('explains a file it cannot read, and lets the format be chosen', async () => {
    await render({ ...intoPeople, path: '/tmp/people.txt' }, { kind: 'unknownImportFormat' });

    expect(text()).toContain('Oxbow imports CSV, TSV, Excel and JSON files.');
    expect(button('Import').disabled).toBe(true);
  });

  it('closes on Cancel, and Esc does nothing while importing', async () => {
    importFile = () => new Promise(() => undefined);
    await render(intoPeople);

    button('Import 1 Row').click();
    await settle();
    fixture.nativeElement.querySelector('dialog').dispatchEvent(new Event('cancel'));
    expect(launcher.close).not.toHaveBeenCalled();
  });

  it('closes on Cancel', async () => {
    await render(intoPeople);

    button('Cancel').click();

    expect(launcher.close).toHaveBeenCalled();
  });
});
