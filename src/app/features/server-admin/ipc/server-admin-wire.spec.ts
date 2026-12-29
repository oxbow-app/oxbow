/**
 * Checks the server administration wire types against the JSON the Rust side produces
 * (`src-tauri/src/commands/fixtures.rs`). Each expected value is a typed literal, so the compiler checks it
 * against the TypeScript type and `toEqual` against the Rust output.
 */
import adminOptionsFixture from '@core/ipc/testing/fixtures/admin-options.json';
import databaseChangeFixture from '@core/ipc/testing/fixtures/database-change.json';
import processListFixture from '@core/ipc/testing/fixtures/process-list.json';
import serverUserFixture from '@core/ipc/testing/fixtures/server-user.json';
import userChangeFixture from '@core/ipc/testing/fixtures/user-change.json';
import userGrantFixture from '@core/ipc/testing/fixtures/user-grant.json';
import { DatabaseChange, UserChange } from './admin-changes';
import { AdminOptions } from './admin-options';
import { GrantScope, ScopeKind, UserGrant } from './grant-scope';
import { ProcessList } from './process-list';
import { ServerUser } from './server-user';

describe('server administration wire types match the Rust fixtures', () => {
  it('ProcessList', () => {
    const expected: ProcessList[] = [
      {
        processes: [
          {
            id: 4182,
            user: 'app',
            database: 'shop',
            client: '10.0.0.4:51234',
            application: 'psql',
            state: 'active',
            seconds: 12,
            query: 'SELECT pg_sleep(30)',
          },
          {
            id: 9,
            user: null,
            database: null,
            client: null,
            application: null,
            state: null,
            seconds: null,
            query: null,
          },
        ],
        seesAll: false,
      },
    ];

    expect(processListFixture).toEqual(expected);
  });

  it('ServerUser', () => {
    const expected: ServerUser[] = [
      {
        name: 'app',
        host: null,
        canLogin: true,
        attributes: ['Create Databases'],
        memberOf: ['readers'],
      },
      { name: 'report', host: '%', canLogin: null, attributes: [], memberOf: [] },
    ];

    expect(serverUserFixture).toEqual(expected);
  });

  it('UserGrant', () => {
    const scopes: GrantScope[] = [
      { kind: 'global' },
      { kind: 'database', database: 'shop' },
      { kind: 'schema', schema: 'sales' },
      { kind: 'table', schema: 'sales', table: 'orders' },
      { kind: 'allTables', schema: 'sales' },
      { kind: 'defaultTables', schema: null, owner: 'app' },
    ];
    const expected: UserGrant[] = scopes.map((scope) => ({
      scope,
      privileges: ['SELECT', 'CREATE VIEW'],
    }));

    expect(userGrantFixture).toEqual(expected);
  });

  it('AdminOptions', () => {
    const kinds: ScopeKind[] = [
      'global',
      'database',
      'schema',
      'table',
      'allTables',
      'defaultTables',
    ];
    const expected: AdminOptions[] = [
      {
        encodings: ['UTF8', 'LATIN1'],
        databaseOwner: true,
        userHosts: false,
        scopes: kinds.map((scope) => ({ scope, privileges: ['SELECT'] })),
      },
    ];

    expect(adminOptionsFixture).toEqual(expected);
  });

  it('DatabaseChange', () => {
    const expected: DatabaseChange[] = [
      { kind: 'create', name: 'shop', owner: 'app', encoding: 'UTF8' },
      { kind: 'create', name: 'plain', owner: null, encoding: null },
      { kind: 'drop', name: 'old' },
    ];

    expect(databaseChangeFixture).toEqual(expected);
  });

  it('UserChange', () => {
    const user = { name: 'report', host: '%' };
    const expected: UserChange[] = [
      { kind: 'create', user, password: 's3cret', readOnly: true },
      { kind: 'setPassword', user: { name: 'app', host: null }, password: 'n3w' },
      {
        kind: 'grant',
        user,
        scope: { kind: 'database', database: 'shop' },
        privileges: ['SELECT'],
      },
      { kind: 'revoke', user, scope: { kind: 'global' }, privileges: ['PROCESS'] },
    ];

    expect(userChangeFixture).toEqual(expected);
  });
});
