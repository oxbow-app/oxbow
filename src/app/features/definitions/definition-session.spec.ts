import { DefinitionSession } from '@definitions/definition-session';
import { DefinitionSessionContext } from '@definitions/models/definition-session-context';
import { ObjectSelection } from '@core/ipc/common/object-selection';

const FUNCTION: ObjectSelection = {
  schema: 'public',
  ref: { kind: 'function', name: 'add_one', signature: 'integer' },
};
const SCRIPT =
  'CREATE OR REPLACE FUNCTION public.add_one(n integer) RETURNS integer AS $$ select n + 1 $$;';

function setup(overrides: Partial<DefinitionSessionContext> = {}) {
  const calls = { schemaChanged: 0, applied: [] as string[], loads: 0 };
  let current = SCRIPT;
  const context: DefinitionSessionContext = {
    loadDefinition: async () => {
      calls.loads++;
      return current;
    },
    previewDefinition: async () => ['BEGIN', SCRIPT, 'COMMIT'],
    applyDefinition: async (_sessionId, _object, script) => {
      calls.applied.push(script);
      current = script;
    },
    schemaChanged: () => calls.schemaChanged++,
    sessionId: () => 's1',
    ...overrides,
  };
  return { session: new DefinitionSession(FUNCTION, context), calls };
}

describe('DefinitionSession', () => {
  it('loads the script once and starts without edits', async () => {
    const { session, calls } = setup();

    session.open();
    session.open();
    await session.load();

    expect(calls.loads).toBe(2);
    expect(session.draft()).toBe(SCRIPT);
    expect(session.edited()).toBe(false);
    expect(session.status()).toEqual({ kind: 'loaded' });
  });

  it('counts an edit, and Discard puts the script back', async () => {
    const { session } = setup();
    await session.load();

    session.draft.set(`${SCRIPT}\n-- note`);
    expect(session.edited()).toBe(true);

    session.discard();
    expect(session.edited()).toBe(false);
  });

  it('applies the draft, tells the schema changed and loads it again', async () => {
    const { session, calls } = setup();
    await session.load();
    const edited = SCRIPT.replace('n + 1', 'n + 2');
    session.draft.set(edited);

    await session.apply();

    expect(calls.applied).toEqual([edited]);
    expect(calls.schemaChanged).toBe(1);
    expect(session.edited()).toBe(false);
    expect(session.applying()).toEqual({ kind: 'idle' });
  });

  it('marks the line the server rejected and keeps the draft', async () => {
    const { session, calls } = setup({
      applyDefinition: () =>
        Promise.reject({
          kind: 'definitionFailed',
          line: 3,
          outcome: 'unchanged',
          error: { kind: 'query', message: 'syntax error', code: '42601' },
        }),
    });
    await session.load();
    session.draft.set('CREATE OR REPLACE FUNCTION public.add_one() broken');

    await session.apply();

    expect(session.errorMark()).toEqual({ line: 3 });
    expect(session.applying().kind).toBe('failed');
    expect(session.edited()).toBe(true);
    expect(calls.schemaChanged).toBe(0);
  });

  it('tells the schema changed when a failed apply on MySQL left the object changed', async () => {
    const { session, calls } = setup({
      applyDefinition: () =>
        Promise.reject({
          kind: 'definitionFailed',
          line: null,
          outcome: 'dropped',
          error: { kind: 'query', message: 'denied', code: '1227' },
        }),
    });
    await session.load();
    session.draft.set('changed');

    await session.apply();

    expect(session.errorMark()).toBeUndefined();
    expect(calls.schemaChanged).toBe(1);
  });

  it('joins the statements of Preview SQL into one script', async () => {
    const { session } = setup();
    await session.load();

    expect(await session.preview()).toBe(`BEGIN;\n\n${SCRIPT};\n\nCOMMIT;`);
  });
});
