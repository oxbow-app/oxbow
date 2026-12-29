import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { McpHiddenObjects } from '@mcp/ipc/mcp-status';
import { McpHiddenFormComponent } from './mcp-hidden-form.component';

const NOTHING: McpHiddenObjects = { tables: [], columns: [] };

const TREE = {
  schemas: [
    {
      name: 'public',
      tables: [
        { name: 'people', kind: 'table' },
        { name: 'secrets', kind: 'table' },
      ],
    },
  ],
};

const COLUMNS = [
  { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
  { name: 'ssn', typeName: 'text', nullable: true, isPrimaryKey: false },
];

describe('McpHiddenFormComponent', () => {
  let fixture: ComponentFixture<McpHiddenFormComponent>;
  let calls: { cmd: string; args: unknown }[];

  const el = (): HTMLElement => fixture.nativeElement;
  const button = (label: string): HTMLButtonElement => {
    const found = [...el().querySelectorAll('button')].find(
      (candidate) =>
        candidate.textContent?.trim() === label || candidate.getAttribute('aria-label') === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const checkbox = (name: string): HTMLInputElement => {
    const label = [...el().querySelectorAll('label')].find(
      (candidate) => candidate.querySelector('.name')?.textContent?.trim() === name,
    );
    if (!label) throw new Error(`no checkbox "${name}"`);
    return label.querySelector('input')!;
  };
  const settle = async (): Promise<void> => {
    await fixture.whenStable();
    fixture.detectChanges();
  };

  async function open(current: McpHiddenObjects, mcpUser: string | null = null): Promise<void> {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'open_session') return 's1';
      if (cmd === 'load_schema') return TREE;
      if (cmd === 'load_columns') return COLUMNS;
      return null;
    });
    fixture = TestBed.createComponent(McpHiddenFormComponent);
    fixture.componentRef.setInput('connectionId', 'c1');
    fixture.componentRef.setInput('connectionName', 'Bookshop');
    fixture.componentRef.setInput('current', current);
    fixture.componentRef.setInput('mcpUser', mcpUser);
    await settle();
  }

  afterEach(() => {
    fixture.destroy();
    clearMocks();
  });

  it('hides a table and a column and saves both', async () => {
    await open(NOTHING);
    const saved: McpHiddenObjects[] = [];
    fixture.componentInstance.saved.subscribe((hidden) => saved.push(hidden));

    checkbox('public.secrets').click();
    fixture.detectChanges();
    button('Columns of public.people').click();
    await settle();
    checkbox('ssn').click();
    fixture.detectChanges();
    expect(el().textContent).toContain('Hides 1 table and 1 column from agents.');
    button('Save').click();

    expect(calls).toContainEqual({
      cmd: 'load_columns',
      args: { sessionId: 's1', schema: 'public', table: 'people' },
    });
    expect(saved).toEqual([
      {
        tables: [{ schema: 'public', table: 'secrets' }],
        columns: [{ schema: 'public', table: 'people', column: 'ssn' }],
      },
    ]);
  });

  it('keeps the open columns while picking them, without loading them again', async () => {
    await open(NOTHING);
    button('Columns of public.people').click();
    await settle();

    checkbox('ssn').click();
    await settle();

    expect(calls.filter((call) => call.cmd === 'load_columns')).toHaveLength(1);
    expect(el().textContent).not.toContain('Loading columns…');
    expect(checkbox('ssn').checked).toBe(true);
  });

  it('starts from what is hidden and shows no columns for a table hidden whole', async () => {
    await open({ tables: [{ schema: 'public', table: 'secrets' }], columns: [] });
    expect(checkbox('public.secrets').checked).toBe(true);
    expect(() => button('Columns of public.secrets')).toThrow();
    expect(checkbox('public.people').checked).toBe(false);
  });

  it('says hiding is not a guarantee and offers the separate user', async () => {
    await open(NOTHING);
    let asked = false;
    fixture.componentInstance.useDifferentUser.subscribe(() => (asked = true));
    expect(el().querySelector('.note')?.textContent).toContain('enforces it');
    button('Use a Different User for Agents…').click();
    expect(asked).toBe(true);
  });

  it('names the separate user when there is one', async () => {
    await open(NOTHING, 'reader');
    expect(el().querySelector('.note code')?.textContent).toBe('reader');
    expect(() => button('Use a Different User for Agents…')).toThrow();
  });

  it('closes a session that finishes opening after the form went', async () => {
    let answer: (sessionId: string) => void = () => undefined;
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'open_session') return new Promise<string>((resolve) => (answer = resolve));
      return null;
    });
    fixture = TestBed.createComponent(McpHiddenFormComponent);
    fixture.componentRef.setInput('connectionId', 'c1');
    fixture.componentRef.setInput('connectionName', 'Bookshop');
    fixture.componentRef.setInput('current', NOTHING);
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve));

    fixture.destroy();
    answer('s2');
    await new Promise((resolve) => setTimeout(resolve));

    expect(calls).toContainEqual({ cmd: 'close_session', args: { sessionId: 's2' } });
    expect(calls.map((call) => call.cmd)).not.toContain('load_schema');
  });

  it('keeps the picks when the parent hands back an equal status', async () => {
    await open(NOTHING);
    checkbox('public.secrets').click();
    await settle();

    fixture.componentRef.setInput('current', { tables: [], columns: [] });
    await settle();

    expect(checkbox('public.secrets').checked).toBe(true);
  });

  it('closes its session when it goes', async () => {
    await open(NOTHING);
    fixture.destroy();
    await new Promise((resolve) => setTimeout(resolve));
    expect(calls).toContainEqual({ cmd: 'close_session', args: { sessionId: 's1' } });
  });
});
