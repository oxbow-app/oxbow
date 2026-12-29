import { planFormat } from './plan-format';

describe('planFormat', () => {
  it('formats the whole document when nothing is selected', async () => {
    const doc = 'select a,b from t';

    const plan = await planFormat('postgres', doc, { anchor: 7, head: 7 });

    expect(plan).toMatchObject({ from: 0, to: doc.length, insert: 'select\n  a,\n  b\nfrom\n  t' });
  });

  it('puts the cursor next to the same token', async () => {
    const doc = 'select a,b from t';
    const at = doc.indexOf('b');

    const plan = await planFormat('postgres', doc, { anchor: at, head: at });

    expect(plan!.insert.slice(plan!.head)).toMatch(/^b\n/);
    expect(plan!.anchor).toBe(plan!.head);
  });

  it('formats only the selection and selects the result', async () => {
    const doc = 'select 1;\nselect a,b from t;\nselect 3;';

    const plan = await planFormat('postgres', doc, { anchor: 10, head: 28 });

    expect(plan).toEqual({
      from: 10,
      to: 28,
      insert: 'select\n  a,\n  b\nfrom\n  t;',
      anchor: 10,
      head: 10 + 'select\n  a,\n  b\nfrom\n  t;'.length,
    });
  });

  it('treats a backwards selection like a forwards one', async () => {
    const doc = 'select 1;\nselect a,b from t;';

    const plan = await planFormat('postgres', doc, { anchor: 28, head: 10 });

    expect(plan).toMatchObject({ from: 10, to: 28 });
  });

  it('plans nothing when the text is already formatted', async () => {
    expect(await planFormat('postgres', 'select\n  1', { anchor: 0, head: 0 })).toBeUndefined();
  });

  it('plans nothing for an empty document', async () => {
    expect(await planFormat('postgres', '', { anchor: 0, head: 0 })).toBeUndefined();
  });
});
