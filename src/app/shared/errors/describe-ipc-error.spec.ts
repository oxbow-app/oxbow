import { UnreachableReason } from '@core/ipc/errors/driver-error';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

describe('describeIpcError', () => {
  it('points connection failures at what to check, with the server text as detail', () => {
    expect(
      describeIpcError({ kind: 'unreachable', message: 'connection refused', reason: 'refused' }),
    ).toEqual({
      title: 'Nothing is listening on this port. Check the port, and that the database is running.',
      detail: 'connection refused',
    });
    expect(describeIpcError({ kind: 'authenticationFailed', message: 'bad password' }).title).toBe(
      'The server rejected the user name or password.',
    );
    expect(describeIpcError({ kind: 'tls', message: 'unknown issuer' }).title).toContain(
      'TLS mode',
    );
    expect(
      describeIpcError({ kind: 'clientCertificate', message: 'the key is encrypted' }),
    ).toEqual({
      title: 'The client certificate couldn’t be used. Check the certificate and key files.',
      detail: 'the key is encrypted',
    });
  });

  it('says what to check for each reason the server could not be reached', () => {
    const titleFor = (reason: UnreachableReason) =>
      describeIpcError({ kind: 'unreachable', message: 'failed', reason }).title;

    expect(titleFor('hostNotFound')).toContain('Check how it’s spelled');
    expect(titleFor('timedOut')).toContain('firewall or VPN');
    expect(titleFor('other')).toContain('Check the host and port');
  });

  it('tells a refused login apart from a wrong password and a missing database', () => {
    expect(describeIpcError({ kind: 'accessDenied', message: 'no pg_hba.conf entry' })).toEqual({
      title: 'The server doesn’t let this user connect from here, or to this database.',
      detail: 'no pg_hba.conf entry',
    });
    expect(
      describeIpcError({ kind: 'unsupportedAuthentication', message: 'auth_gssapi_client' }).title,
    ).toContain('sign-in method');
    expect(
      describeIpcError({ kind: 'databaseNotFound', message: 'Unknown database \'shop\'' }),
    ).toEqual({
      title: 'That database doesn’t exist. Check how it’s spelled.',
      detail: 'Unknown database \'shop\'',
    });
  });

  it('explains the Keychain and saved-connection errors without raw text', () => {
    expect(describeIpcError({ kind: 'unavailable' }).title).toContain('Keychain');
    expect(describeIpcError({ kind: 'corrupt' }).detail).toBeNull();
    expect(describeIpcError({ kind: 'unsupportedVersion', version: 3 }).detail).toBe(
      'File version 3',
    );
  });

  it('numbers grid changes from 1 and keeps the driver detail', () => {
    const error: IpcError = {
      kind: 'changeFailed',
      index: 0,
      error: { kind: 'query', message: 'duplicate key', code: '23505' },
    };

    expect(describeIpcError(error)).toEqual({
      title: 'The server rejected change 1. Nothing was committed.',
      detail: 'duplicate key',
    });
  });

  it('explains a transport error in a plain browser, where there is no backend', () => {
    expect(describeIpcError({ kind: 'transport', message: 'invoke is undefined' }).title).toContain(
      'browser',
    );
  });

  it('shows the message of a connection reset as the headline', () => {
    const description = describeIpcError({
      kind: 'connectionReset',
      statementMayHaveRun: false,
      transactionLost: true,
      reconnected: false,
      message: 'The connection was lost; reconnecting failed.',
    });

    expect(description).toEqual({
      title: 'The connection was lost; reconnecting failed.',
      detail: null,
    });
  });

  it('says how long a timed out statement was allowed to run, apart from a cancel', () => {
    const timedOut = describeIpcError({ kind: 'timedOut', seconds: 30 });

    expect(timedOut.title).toBe('Query timed out after 30 s.');
    expect(timedOut).not.toEqual(describeIpcError({ kind: 'cancelled' }));
  });

  it("names an import's failing row as people count it, with the server text as detail", () => {
    const description = describeIpcError({
      kind: 'importRowFailed',
      row: 1234,
      error: {
        kind: 'query',
        message: 'invalid input syntax for type integer: "abc"',
        code: '22P02',
      },
    });

    expect(description.title).toContain('row 1,234');
    expect(description.detail).toBe('invalid input syntax for type integer: "abc"');
  });

  it('says what is wrong with a new table', () => {
    const description = describeIpcError({
      kind: 'invalidNewTable',
      error: { kind: 'invalidType', column: 'id', reason: 'it ends the statement' },
    });

    expect(description.detail).toBe('The type of column “id” isn’t valid: it ends the statement.');
  });

  it('says that a schema change rolled back left nothing changed', () => {
    const description = describeIpcError({
      kind: 'schemaChangeFailed',
      index: 1,
      last: 1,
      applied: 0,
      error: { kind: 'query', message: 'relation "missing" does not exist', code: '42P01' },
    });

    expect(description.title).toBe('The server rejected change 2. Nothing was changed.');
    expect(description.detail).toBe('relation "missing" does not exist');
  });

  it('says how many schema changes stayed applied when the engine cannot roll back', () => {
    const description = describeIpcError({
      kind: 'schemaChangeFailed',
      index: 3,
      last: 3,
      applied: 3,
      error: { kind: 'query', message: "Duplicate column name 'email'", code: '1060' },
    });

    expect(description.title).toBe(
      'The server rejected change 4. The 3 changes before it were applied; the rest weren’t.',
    );
  });

  it('names every change of a statement that held several', () => {
    const description = describeIpcError({
      kind: 'schemaChangeFailed',
      index: 0,
      last: 2,
      applied: 0,
      error: { kind: 'query', message: "Can't DROP 'missing'", code: '1091' },
    });

    expect(description.title).toBe(
      'The server rejected changes 1–3, sent together. Nothing was changed.',
    );
  });

  it('says what is wrong with an invalid schema change', () => {
    const description = describeIpcError({
      kind: 'invalidSchemaChange',
      index: 0,
      error: { kind: 'emptyName' },
    });

    expect(description.title).toBe('Change 1 can’t be applied. Nothing was changed.');
    expect(description.detail).not.toBeNull();
  });

  it('has copy for every kind', () => {
    const errors: IpcError[] = [
      { kind: 'query', message: 'syntax error', code: '42601' },
      { kind: 'cancelled' },
      { kind: 'timedOut', seconds: 30 },
      { kind: 'connectionLost', message: 'eof' },
      { kind: 'sinkClosed' },
      { kind: 'unsupportedEngine', engine: 'mySql' },
      { kind: 'io' },
      { kind: 'backend', operation: 'read' },
      { kind: 'sessionNotFound', sessionId: 's' },
      { kind: 'connectionNotFound', connectionId: 'c' },
      { kind: 'resultNotFound', resultId: 'r' },
      { kind: 'invalidChange', index: 2, error: { kind: 'missingKey' } },
      { kind: 'rowCountMismatch', index: 0, rowsAffected: 0 },
      { kind: 'transactionFailed', error: { kind: 'connectionLost', message: 'eof' } },
      {
        kind: 'connectionReset',
        statementMayHaveRun: true,
        transactionLost: false,
        reconnected: true,
        message: 'The connection was lost.',
      },
    ];

    for (const error of errors) {
      expect(describeIpcError(error).title.length).toBeGreaterThan(0);
    }
  });
});
