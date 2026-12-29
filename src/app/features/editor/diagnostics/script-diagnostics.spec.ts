import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ScriptCheck } from '@editor/ipc/script-check';
import { SqlCatalog } from '@editor/ipc/sql-catalog';
import { ScriptDiagnostics } from './script-diagnostics';

const SCHEMA = { defaultSchema: 'public', schemas: { public: ['orders'] } };
const MARK: ScriptCheck['diagnostics'][number] = {
  span: { start: 0, end: 1 },
  problem: { kind: 'unknownQualifier', name: 'x' },
};

function column(name: string): ColumnMeta {
  return { name, typeName: 'int4', nullable: null, isPrimaryKey: false };
}

describe('ScriptDiagnostics', () => {
  it('checks syntax only while the schema is not loaded', async () => {
    const check = vi.fn().mockResolvedValue({ diagnostics: [MARK], columnsNeeded: [] });
    const diagnostics = new ScriptDiagnostics(check);

    const found = await diagnostics.diagnose('x', {
      engine: 'postgres',
      schema: undefined,
      loadColumns: undefined,
    });

    expect(found).toEqual([MARK]);
    expect(check).toHaveBeenCalledWith('postgres', 'x', null);
  });

  it('loads the columns the check asks for and checks again with them', async () => {
    const catalogs: (SqlCatalog | null)[] = [];
    const check = vi.fn(async (_engine, _script, catalog: SqlCatalog | null) => {
      catalogs.push(catalog);
      return catalog?.columns.length
        ? { diagnostics: [MARK], columnsNeeded: [] }
        : { diagnostics: [], columnsNeeded: [{ schema: 'public', table: 'orders' }] };
    });
    const loadColumns = vi.fn().mockResolvedValue([column('id'), column('total')]);
    const diagnostics = new ScriptDiagnostics(check);

    const found = await diagnostics.diagnose('SELECT', {
      engine: 'postgres',
      schema: SCHEMA,
      loadColumns,
    });

    expect(found).toEqual([MARK]);
    expect(loadColumns).toHaveBeenCalledWith('public', 'orders');
    expect(catalogs[1]).toEqual({
      schemas: SCHEMA.schemas,
      columns: [{ schema: 'public', table: 'orders', columns: ['id', 'total'] }],
    });
  });

  it('leaves out columns that could not be loaded, and keeps the first check’s marks', async () => {
    const check = vi.fn().mockResolvedValue({
      diagnostics: [MARK],
      columnsNeeded: [{ schema: 'public', table: 'orders' }],
    });
    const loadColumns = vi.fn().mockRejectedValue(new Error('gone'));
    const diagnostics = new ScriptDiagnostics(check);

    const found = await diagnostics.diagnose('SELECT', {
      engine: 'postgres',
      schema: SCHEMA,
      loadColumns,
    });

    expect(found).toEqual([MARK]);
    expect(check.mock.calls[1][2]).toEqual({ schemas: SCHEMA.schemas, columns: [] });
  });

  it('forgets loaded columns when the schema changes', async () => {
    const check = vi
      .fn()
      .mockResolvedValueOnce({
        diagnostics: [],
        columnsNeeded: [{ schema: 'public', table: 'orders' }],
      })
      .mockResolvedValue({ diagnostics: [], columnsNeeded: [] });
    const diagnostics = new ScriptDiagnostics(check);
    const context = {
      engine: 'postgres' as const,
      schema: SCHEMA,
      loadColumns: vi.fn().mockResolvedValue([column('id')]),
    };
    await diagnostics.diagnose('SELECT', context);

    diagnostics.forget();
    await diagnostics.diagnose('SELECT', context);

    expect(check.mock.calls[2][2]).toEqual({ schemas: SCHEMA.schemas, columns: [] });
  });
});
