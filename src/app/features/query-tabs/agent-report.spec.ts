import { agentReport } from './agent-report';

describe('agentReport', () => {
  const base = {
    connectionName: 'Bookshop',
    engine: 'postgres' as const,
    database: 'shop',
    sql: '  SELECT * FROM bookz;\n',
  };

  it('says where the SQL runs and gives the SQL', () => {
    expect(agentReport({ ...base, messages: [] })).toBe(
      'Oxbow connection Bookshop (PostgreSQL, database shop).\n\nSQL:\n```sql\nSELECT * FROM bookz;\n```',
    );
  });

  it('adds the first error of the last run, with the server’s own text', () => {
    const report = agentReport({
      ...base,
      database: null,
      messages: [
        {
          id: 1,
          kind: 'succeeded',
          label: 'Statement 1',
          text: '1 row',
          elapsedMs: 3,
          serverMessages: [],
        },
        {
          id: 2,
          kind: 'failed',
          label: 'Statement 2',
          error: { title: 'The table doesn’t exist.', detail: 'relation "bookz" does not exist' },
        },
      ],
    });

    expect(report).toContain('Oxbow connection Bookshop (PostgreSQL).');
    expect(
      report.endsWith(
        'Error in Statement 2:\nThe table doesn’t exist.\nrelation "bookz" does not exist',
      ),
    ).toBe(true);
    expect(report).not.toContain('1 row');
  });
});
