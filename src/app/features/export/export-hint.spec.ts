import { exportHint } from '@export/export-hint';
import { FORMAT_SPECS } from '@export/format-specs';
import { ExportTarget } from '@export/models/export-target';
import { finishedRun } from '@results/testing/finished-run';
import { makeColumn } from '@core/ipc/testing/make-column';

const csv = FORMAT_SPECS.find((spec) => spec.format === 'csv')!;

async function editorResult(options: {
  truncated: boolean;
  atMemoryLimit: boolean;
}): Promise<ExportTarget> {
  return {
    run: await finishedRun({
      columns: [makeColumn('id', 'int8')],
      rows: [[{ type: 'int', value: 1 }]],
      resultId: 'result-1',
      ...options,
    }),
    sessionId: 'session-1',
    origin: { kind: 'query', sql: 'select 1' },
  };
}

describe('exportHint', () => {
  it('says nothing for every row of a result that was read to its end', async () => {
    const target = await editorResult({ truncated: false, atMemoryLimit: false });

    expect(exportHint(target, 'all', csv)).toBeNull();
  });

  it('points to Run Again to File when the result stopped at the row limit', async () => {
    const target = await editorResult({ truncated: true, atMemoryLimit: false });

    expect(exportHint(target, 'all', csv)).toBe(
      'The result stopped at the row limit. Choose Run Again to File to export every row.',
    );
  });

  it('names the memory limit when the result stopped there', async () => {
    const target = await editorResult({ truncated: true, atMemoryLimit: true });

    expect(exportHint(target, 'all', csv)).toBe(
      'The result stopped at the memory limit (1 GB of rows across open results). Choose Run Again to File to export every row.',
    );
  });

  it('says nothing about limits for the current page', async () => {
    const target = await editorResult({ truncated: true, atMemoryLimit: true });

    expect(exportHint(target, 'page', csv)).toBeNull();
  });
});
