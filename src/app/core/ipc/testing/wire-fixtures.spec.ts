/**
 * Checks the TypeScript wire types against the JSON the Rust side really produces
 * (`src-tauri/src/commands/fixtures.rs` writes `./fixtures/*.json`).
 *
 * Each expected value is written as a typed literal, so the compiler checks it against the TypeScript
 * type, and `toEqual` checks it against the Rust output: a drift on either side fails here.
 */
import { QueryDraft } from '@mcp/ipc/query-draft';
import { isQueryDraft } from '@mcp/ipc/is-query-draft';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { TransportError } from '@core/ipc/errors/transport-error';
import { ApplyEditsResult } from '@row-edits/ipc/apply-edits-result';
import { BrowseResult } from '@core/ipc/sessions/browse/browse-result';
import { FetchedPage } from '@core/ipc/sessions/browse/fetched-page';
import { RunResult } from '@core/ipc/sessions/run/run-result';
import { FetchMoreResult } from '@core/ipc/sessions/run/fetch-more-result';
import fetchMoreResultFixture from './fixtures/fetch-more-result.json';
import keyRowFixture from './fixtures/key-row.json';
import { KeyRow } from '@core/ipc/common/key-row';
import { TableRowCount } from '@table-tabs/ipc/table-row-count';
import tableRowCountFixture from './fixtures/table-row-count.json';
import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ConnectionConfig, TlsMode } from '@connections/ipc/connection-config';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { HistoryEntry } from '@history/ipc/history-entry';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpConnectionAccess, McpStatus } from '@mcp/ipc/mcp-status';
import { OpenTabs } from '@open-tabs/ipc/open-tabs';
import { SavedQuery } from '@queries/ipc/saved-query';
import { QueryFolder } from '@queries/ipc/query-folder';
import { ExportEvent } from '@export/ipc/export-event';
import { ExportFileResult } from '@export/ipc/export-file-result';
import { ExportFormat } from '@core/ipc/common/export-format';
import { ExportOptions } from '@export/ipc/export-options';
import { ExportSource } from '@export/ipc/export-source';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { QueryEvent } from '@core/ipc/sessions/run/query-run-start';
import { QuerySummary } from '@core/ipc/sessions/run/query-summary';
import { SchemaObjects } from '@schema/ipc/schema-objects';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { TableRef } from '@core/ipc/common/table-ref';
import { StructureColumn, TableStructure } from '@structure/ipc/table-structure';
import { DiagramLayout } from '@diagram/ipc/diagram-layout';
import { DiagramTable, SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { ColumnDef, SchemaChange } from '@diagram/ipc/schema-change';
import { DdlStatement } from '@diagram/ipc/ddl-statement';
import { Utf16Span } from '@editor/ipc/utf16-span';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { AvailableUpdate } from '@updates/ipc/available-update';
import { ImportEvent } from '@data-import/ipc/import-event';
import { ImportOptions } from '@data-import/ipc/import-options';
import { ImportPreview } from '@data-import/ipc/import-preview';
import { ImportSummary } from '@data-import/ipc/import-summary';
import { ImportTarget } from '@data-import/ipc/import-target';
import importEventFixture from './fixtures/import-event.json';
import importOptionsFixture from './fixtures/import-options.json';
import importPreviewFixture from './fixtures/import-preview.json';
import importSummaryFixture from './fixtures/import-summary.json';
import importTargetFixture from './fixtures/import-target.json';
import connectionImportScanFixture from './fixtures/connection-import-scan.json';
import importOutcomeFixture from './fixtures/import-outcome.json';
import { ScanReport } from '@connections/import/ipc/scan-report';
import { ImportOutcome } from '@connections/import/ipc/import-outcome';
import { DownloadProgress } from '@updates/ipc/download-progress';
import { UpdatePreferences } from '@updates/ipc/update-preferences';
import availableUpdateFixture from './fixtures/available-update.json';
import downloadProgressFixture from './fixtures/download-progress.json';
import updatePreferencesFixture from './fixtures/update-preferences.json';
import applyEditsResultFixture from './fixtures/apply-edits-result.json';
import browseResultFixture from './fixtures/browse-result.json';
import fetchedPageFixture from './fixtures/fetched-page.json';
import runResultFixture from './fixtures/run-result.json';
import cellFixture from './fixtures/cell.json';
import columnMetaFixture from './fixtures/column-meta.json';
import commandErrorFixture from './fixtures/command-error.json';
import connectionConfigFixture from './fixtures/connection-config.json';
import engineKindFixture from './fixtures/engine-kind.json';
import historyEntryFixture from './fixtures/history-entry.json';
import mcpActivityEntryFixture from './fixtures/mcp-activity-entry.json';
import mcpChangeProposalFixture from './fixtures/mcp-change-proposal.json';
import mcpConnectionAccessFixture from './fixtures/mcp-connection-access.json';
import mcpQueryDraftFixture from './fixtures/mcp-query-draft.json';
import mcpStatusFixture from './fixtures/mcp-status.json';
import openTabsFixture from './fixtures/open-tabs.json';
import savedQueryFixture from './fixtures/saved-query.json';
import queryFolderFixture from './fixtures/query-folder.json';
import exportEventFixture from './fixtures/export-event.json';
import exportFileResultFixture from './fixtures/export-file-result.json';
import exportFormatFixture from './fixtures/export-format.json';
import diagramLayoutFixture from './fixtures/diagram-layout.json';
import exportOptionsFixture from './fixtures/export-options.json';
import exportSourceFixture from './fixtures/export-source.json';
import pendingChangeFixture from './fixtures/pending-change.json';
import queryEventFixture from './fixtures/query-event.json';
import querySummaryFixture from './fixtures/query-summary.json';
import schemaObjectsFixture from './fixtures/schema-objects.json';
import schemaTreeFixture from './fixtures/schema-tree.json';
import tableRefFixture from './fixtures/table-ref.json';
import schemaDiagramFixture from './fixtures/schema-diagram.json';
import schemaChangeFixture from './fixtures/schema-change.json';
import ddlStatementFixture from './fixtures/ddl-statement.json';
import tableStructureFixture from './fixtures/table-structure.json';
import tlsModeFixture from './fixtures/tls-mode.json';
import utf16SpanFixture from './fixtures/utf16-span.json';
import { ScriptCheck, SqlProblem } from '@editor/ipc/script-check';
import { SqlCatalog } from '@editor/ipc/sql-catalog';
import scriptCheckFixture from './fixtures/script-check.json';
import sqlCatalogFixture from './fixtures/sql-catalog.json';

describe('wire types match the Rust fixtures', () => {
  it('Cell', () => {
    const expected: Cell[] = [
      { type: 'null' },
      { type: 'bool', value: true },
      { type: 'int', value: 42 },
      { type: 'int', value: -9007199254740991 },
      { type: 'int', value: '9007199254740992' },
      { type: 'int', value: '-9223372036854775808' },
      { type: 'float', value: 1.5 },
      { type: 'float', value: -0 },
      { type: 'float', value: 'NaN' },
      { type: 'float', value: 'Infinity' },
      { type: 'float', value: '-Infinity' },
      { type: 'decimal', value: '12345678901234567890.0001' },
      { type: 'text', value: 'ñandú 🦀' },
      { type: 'bytes', value: '00abff' },
      { type: 'json', value: '{"b":1,"a":12345678901234567890123}' },
      { type: 'uuid', value: '6f1c1a4e-5b8e-4f0a-9c3d-2a1b0c9d8e7f' },
      { type: 'date', value: '2026-10-21' },
      { type: 'time', value: '23:59:59.999999+05:30' },
      { type: 'timestamp', value: '2026-10-21T01:56:09.123456' },
      { type: 'timestampTz', value: '2026-10-21T01:56:09-03:00' },
      {
        type: 'array',
        value: [{ type: 'int', value: 1 }, { type: 'null' }, { type: 'array', value: [] }],
      },
      { type: 'other', value: { typeName: 'tsvector', text: "'a':1" } },
    ];

    expect(cellFixture).toEqual(expected);
  });

  it('EngineKind', () => {
    const expected: EngineKind[] = ['postgres', 'mySql', 'mariaDb'];

    expect(engineKindFixture).toEqual(expected);
  });

  it('TlsMode', () => {
    const expected: TlsMode[] = ['disable', 'prefer', 'require', 'verifyCa', 'verifyFull'];

    expect(tlsModeFixture).toEqual(expected);
  });

  it('ConnectionConfig', () => {
    const expected: ConnectionConfig[] = [
      {
        id: 'c1',
        name: 'Local Postgres',
        engine: 'postgres',
        host: 'localhost',
        port: 54329,
        user: 'oxbow',
        database: 'oxbow',
        tls: 'verifyFull',
        caFile: '/Users/me/ca.crt',
        clientCertificate: { certFile: '/Users/me/client.crt', keyFile: '/Users/me/client.key' },
        secretRef: 'connection:c1',
        ssh: null,
        queryTimeoutSeconds: 30,
        readOnly: false,
      },
      {
        id: 'c2',
        name: 'Local MySQL',
        engine: 'mySql',
        host: '127.0.0.1',
        port: 33069,
        user: 'root',
        database: null,
        tls: 'disable',
        caFile: null,
        clientCertificate: null,
        secretRef: null,
        ssh: null,
        queryTimeoutSeconds: null,
        readOnly: true,
      },
      {
        id: 'c3',
        name: 'Production through the bastion',
        engine: 'postgres',
        host: 'db.internal',
        port: 5432,
        user: 'app',
        database: 'app',
        tls: 'verifyFull',
        caFile: null,
        clientCertificate: null,
        secretRef: 'connection:c3',
        ssh: {
          host: 'bastion.example.com',
          port: 22,
          user: 'deploy',
          auth: { method: 'password' },
          secretRef: 'ssh-tunnel:c3',
        },
        queryTimeoutSeconds: null,
        readOnly: false,
      },
      {
        id: 'c4',
        name: 'Staging with a key',
        engine: 'mySql',
        host: 'localhost',
        port: 3306,
        user: 'app',
        database: null,
        tls: 'prefer',
        caFile: null,
        clientCertificate: null,
        secretRef: null,
        ssh: {
          host: '10.0.0.5',
          port: 2222,
          user: 'deploy',
          auth: { method: 'privateKey', keyFile: '/Users/me/.ssh/id_ed25519' },
          secretRef: null,
        },
        queryTimeoutSeconds: null,
        readOnly: false,
      },
      {
        id: 'c5',
        name: 'Through ssh-agent',
        engine: 'postgres',
        host: 'localhost',
        port: 5432,
        user: 'app',
        database: null,
        tls: 'disable',
        caFile: null,
        clientCertificate: null,
        secretRef: null,
        ssh: {
          host: 'bastion',
          port: 22,
          user: 'deploy',
          auth: { method: 'agent' },
          secretRef: null,
        },
        queryTimeoutSeconds: null,
        readOnly: false,
      },
    ];

    expect(connectionConfigFixture).toEqual(expected);
  });

  it('ColumnMeta', () => {
    const expected: ColumnMeta[] = [
      { name: 'id', typeName: 'int8', nullable: false, isPrimaryKey: true },
      { name: 'name', typeName: 'text', nullable: true, isPrimaryKey: false },
      { name: 'total', typeName: 'numeric', nullable: null, isPrimaryKey: false },
    ];

    expect(columnMetaFixture).toEqual(expected);
  });

  it('QuerySummary', () => {
    const expected: QuerySummary[] = [
      {
        rowsReturned: 500,
        rowsAffected: null,
        elapsedMs: 12,
        timeZone: 'America/Argentina/Buenos_Aires',
        stoppedEarly: false,
        messages: [
          { severity: 'NOTICE', message: 'hi 1', detail: null, hint: null, code: '00000' },
          {
            severity: 'WARNING',
            message: 'careful',
            detail: 'some detail',
            hint: 'some hint',
            code: '01000',
          },
        ],
      },
      {
        rowsReturned: 0,
        rowsAffected: 3,
        elapsedMs: 1,
        timeZone: null,
        stoppedEarly: true,
        messages: [],
      },
    ];

    expect(querySummaryFixture).toEqual(expected);
  });

  it('QueryEvent', () => {
    const expected: QueryEvent[] = [
      {
        kind: 'columns',
        columns: [
          { name: 'id', typeName: 'int8', nullable: null, isPrimaryKey: false },
          { name: 'name', typeName: 'text', nullable: null, isPrimaryKey: false },
        ],
      },
      {
        kind: 'rows',
        rows: [
          [
            { type: 'int', value: 1 },
            { type: 'text', value: 'first' },
          ],
          [{ type: 'int', value: 2 }, { type: 'null' }],
        ],
      },
      { kind: 'progress', bufferedRows: 1500 },
    ];

    expect(queryEventFixture).toEqual(expected);
  });

  it('RunResult', () => {
    const base = { rowsAffected: null, elapsedMs: 7, timeZone: null } as const;
    const expected: RunResult[] = [
      {
        ...base,
        rowsReturned: 3,
        stoppedEarly: false,
        messages: [],
        resultId: 'result-1',
        changesSchema: false,
        rowsBuffered: 3,
        truncated: false,
        canFetchMore: false,
        atMemoryLimit: false,
        pageSize: 100,
        editTarget: {
          schema: 'public',
          table: 'people',
          columns: ['id', 'name'],
          keyColumns: ['id'],
        },
        columnSources: [{ schema: 'public', table: 'people', column: 'id' }, null],
      },
      {
        ...base,
        rowsReturned: 10000,
        stoppedEarly: true,
        messages: [],
        resultId: 'result-2',
        changesSchema: true,
        rowsBuffered: 10000,
        truncated: true,
        canFetchMore: true,
        atMemoryLimit: true,
        pageSize: 250,
        editTarget: null,
        columnSources: [],
      },
    ];

    expect(runResultFixture).toEqual(expected);
  });

  it('KeyRow', () => {
    const expected: KeyRow[] = [
      {
        columns: [
          { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
          { name: 'name', typeName: 'text', nullable: true, isPrimaryKey: false },
        ],
        values: [
          { type: 'int', value: 7 },
          { type: 'text', value: 'Ada' },
        ],
        ambiguous: false,
      },
      {
        columns: [{ name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true }],
        values: null,
        ambiguous: false,
      },
    ];

    expect(keyRowFixture).toEqual(expected);
  });

  it('FetchMoreResult', () => {
    const expected: FetchMoreResult[] = [
      { rowsBuffered: 20000, truncated: true, canFetchMore: true, atMemoryLimit: true },
      { rowsBuffered: 23456, truncated: false, canFetchMore: false, atMemoryLimit: false },
    ];

    expect(fetchMoreResultFixture).toEqual(expected);
  });

  it('FetchedPage', () => {
    const expected: FetchedPage[] = [
      {
        rows: [
          [
            { type: 'int', value: 1 },
            { type: 'text', value: 'first' },
          ],
        ],
        offset: 0,
        pageSize: 100,
        hasMore: true,
      },
      { rows: [], offset: 5000, pageSize: 25, hasMore: false },
    ];

    expect(fetchedPageFixture).toEqual(expected);
  });

  it('BrowseResult', () => {
    const base = { rowsAffected: null, elapsedMs: 7, timeZone: null } as const;
    const expected: BrowseResult[] = [
      {
        ...base,
        rowsReturned: 100,
        stoppedEarly: true,
        messages: [],
        hasMore: true,
        offset: 200,
        pageSize: 100,
        stableOrder: true,
        keyColumns: ['id'],
        editable: true,
        firstKey: [{ type: 'int', value: 201 }],
        lastKey: [{ type: 'int', value: 300 }],
      },
      {
        ...base,
        rowsReturned: 12,
        stoppedEarly: false,
        messages: [],
        hasMore: false,
        offset: 0,
        pageSize: 50,
        stableOrder: false,
        keyColumns: [],
        editable: false,
        firstKey: null,
        lastKey: null,
      },
    ];

    expect(browseResultFixture).toEqual(expected);
  });

  it('TableRowCount', () => {
    const expected: TableRowCount[] = [{ rows: 12345 }];

    expect(tableRowCountFixture).toEqual(expected);
  });

  it('SchemaTree', () => {
    const expected: SchemaTree[] = [
      {
        schemas: [
          {
            name: 'public',
            tables: [
              { name: 'items', kind: 'table' },
              { name: 'item_names', kind: 'view' },
              { name: 'item_totals', kind: 'materializedView' },
            ],
          },
          { name: 'empty', tables: [] },
        ],
      },
    ];

    expect(schemaTreeFixture).toEqual(expected);
  });

  it('SchemaObjects', () => {
    const expected: SchemaObjects[] = [
      {
        routines: [
          {
            name: 'add',
            kind: 'function',
            arguments: 'a integer, b integer DEFAULT 1',
            signature: 'integer, integer',
            returnType: 'integer',
            language: 'sql',
          },
          {
            name: 'purge',
            kind: 'procedure',
            arguments: '',
            signature: '',
            returnType: null,
            language: 'plpgsql',
          },
        ],
        sequences: [
          {
            name: 'orders_id_seq',
            dataType: 'bigint',
            increment: '1',
            lastValue: '42',
            ownedBy: 'orders.id',
          },
          {
            name: 'spare_seq',
            dataType: 'integer',
            increment: '5',
            lastValue: null,
            ownedBy: null,
          },
        ],
        enums: [{ name: 'mood', labels: ['sad', 'ok', 'happy'] }],
        events: [{ name: 'nightly_cleanup', schedule: 'EVERY 1 DAY', enabled: true }],
      },
      { routines: [], sequences: [], enums: [], events: [] },
    ];

    expect(schemaObjectsFixture).toEqual(expected);
  });

  it('TableStructure', () => {
    const column = (name: string, dataType: string, nullable: boolean): StructureColumn => ({
      name,
      dataType,
      nullable,
      default: null,
      comment: null,
      identity: null,
      generated: null,
      onUpdate: null,
      collation: null,
      isPrimaryKey: false,
    });
    const orders: TableStructure = {
      schema: 'public',
      name: 'orders',
      kind: 'table',
      comment: 'Customer orders',
      columns: [
        { ...column('tenant_id', 'integer', false), isPrimaryKey: true },
        { ...column('id', 'bigint', false), identity: 'byDefault', isPrimaryKey: true },
        {
          ...column('code', 'character varying(40)', false),
          default: "'new'::character varying",
          collation: 'C',
        },
        { ...column('price', 'numeric(10,2)', false), comment: 'Unit price' },
        {
          ...column('total', 'numeric(12,2)', true),
          generated: { expression: 'price * 2::numeric', stored: true },
        },
        {
          ...column('updated_at', 'timestamp(3)', true),
          default: 'CURRENT_TIMESTAMP(3)',
          onUpdate: 'CURRENT_TIMESTAMP(3)',
        },
      ],
      primaryKey: { name: 'orders_pkey', columns: ['tenant_id', 'id'] },
      indexes: [
        {
          name: 'orders_code_key',
          columns: ['tenant_id', 'code'],
          unique: true,
          primary: false,
          method: 'btree',
          predicate: null,
        },
        {
          name: 'orders_open_idx',
          columns: ['created_at DESC'],
          unique: false,
          primary: false,
          method: 'btree',
          predicate: "status = 'open'::text",
        },
        {
          name: 'orders_pkey',
          columns: ['tenant_id', 'id'],
          unique: true,
          primary: true,
          method: 'btree',
          predicate: null,
        },
      ],
      foreignKeys: [
        {
          name: 'orders_tenant_id_fkey',
          schema: 'public',
          table: 'orders',
          columns: ['tenant_id'],
          referencedSchema: 'public',
          referencedTable: 'tenants',
          referencedColumns: ['id'],
          onUpdate: 'cascade',
          onDelete: 'restrict',
        },
      ],
      referencedBy: [
        {
          name: 'order_lines_order_fkey',
          schema: 'public',
          table: 'order_lines',
          columns: ['tenant_id', 'order_id'],
          referencedSchema: 'public',
          referencedTable: 'orders',
          referencedColumns: ['tenant_id', 'id'],
          onUpdate: 'noAction',
          onDelete: 'setNull',
        },
      ],
      checks: [{ name: 'orders_price_check', expression: 'price > 0::numeric' }],
      uniques: [{ name: 'orders_code_key', columns: ['tenant_id', 'code'] }],
      triggers: [
        {
          name: 'orders_touch',
          timing: 'before',
          events: ['insert', 'update'],
          forEachRow: true,
          definition:
            'CREATE TRIGGER orders_touch BEFORE INSERT OR UPDATE ON public.orders FOR EACH ROW EXECUTE FUNCTION public.touch()',
        },
      ],
      viewDefinition: null,
      ddl: 'CREATE TABLE public.orders (\n    tenant_id integer NOT NULL\n);',
    };
    const mysql: TableStructure = {
      ...orders,
      columns: orders.columns.map((each, index) => {
        if (index === 1) {
          return { ...each, identity: 'autoIncrement' };
        }
        if (index === 4) {
          return { ...each, generated: { expression: '(`price` * 2)', stored: false } };
        }
        return each;
      }),
      foreignKeys: [{ ...orders.foreignKeys[0], onDelete: 'setDefault' }],
      triggers: [
        { ...orders.triggers[0], timing: 'after', events: ['delete'] },
        {
          name: 'orders_audit',
          timing: 'after',
          events: ['truncate'],
          forEachRow: false,
          definition:
            'CREATE TRIGGER orders_audit AFTER TRUNCATE ON public.orders FOR EACH STATEMENT EXECUTE FUNCTION public.audit()',
        },
      ],
    };
    const view: TableStructure = {
      schema: 'public',
      name: 'open_orders',
      kind: 'view',
      comment: null,
      columns: [column('id', 'bigint', true)],
      primaryKey: null,
      indexes: [],
      foreignKeys: [],
      referencedBy: [],
      checks: [],
      uniques: [],
      triggers: [
        {
          name: 'open_orders_insert',
          timing: 'insteadOf',
          events: ['insert'],
          forEachRow: true,
          definition:
            'CREATE TRIGGER open_orders_insert INSTEAD OF INSERT ON public.open_orders FOR EACH ROW EXECUTE FUNCTION public.insert_order()',
        },
      ],
      viewDefinition: " SELECT id\n   FROM orders\n  WHERE status = 'open'::text;",
      ddl: "CREATE VIEW public.open_orders AS\nSELECT id\n   FROM orders\n  WHERE status = 'open'::text;",
    };
    const expected: TableStructure[] = [orders, mysql, view, { ...view, kind: 'materializedView' }];

    expect(tableStructureFixture).toEqual(expected);

    // The diagram is made of the same parts: its tables are the structures without the per-table extras.
    const asTable = ({
      name,
      kind,
      comment,
      columns,
      primaryKey,
      indexes,
    }: TableStructure): DiagramTable => ({
      name,
      kind,
      comment,
      columns,
      primaryKey,
      indexes,
    });
    const diagrams: SchemaDiagram[] = [
      {
        schema: 'public',
        tables: [asTable(view), asTable(orders)],
        foreignKeys: orders.foreignKeys,
      },
      { schema: 'empty', tables: [], foreignKeys: [] },
    ];
    expect(schemaDiagramFixture).toEqual(diagrams);
  });

  it('TableRef', () => {
    const expected: TableRef[] = [
      { schema: 'public', table: 'items' },
      { schema: null, table: 'items' },
    ];

    expect(tableRefFixture).toEqual(expected);
  });

  it('HistoryEntry', () => {
    const expected: HistoryEntry[] = [
      {
        sql: 'select * from orders',
        connectionId: 'c1',
        executedAtMs: 1792000000000,
        durationMs: 12,
        rows: 42,
        error: null,
      },
      {
        sql: 'select * from missing',
        connectionId: 'c1',
        executedAtMs: 1792000001000,
        durationMs: 3,
        rows: null,
        error: 'relation "missing" does not exist',
      },
    ];

    expect(historyEntryFixture).toEqual(expected);
  });

  it('SchemaChange', () => {
    const column = (name: string, dataType: string, nullable: boolean): ColumnDef => ({
      name,
      dataType,
      nullable,
      default: null,
      autoIncrement: false,
      onUpdate: null,
      collation: null,
      comment: null,
    });
    const email: ColumnDef = { ...column('email', 'varchar(120)', true), collation: 'C' };
    const expected: SchemaChange[] = [
      {
        kind: 'createTable',
        table: 'people',
        columns: [
          { ...column('id', 'bigint', false), autoIncrement: true, comment: 'the key' },
          {
            ...column('updated_at', 'timestamp', false),
            default: 'now()',
            onUpdate: 'CURRENT_TIMESTAMP',
          },
        ],
        primaryKey: ['id'],
      },
      { kind: 'renameTable', table: 'people', newName: 'persons' },
      { kind: 'dropTable', table: 'old' },
      { kind: 'setTableComment', table: 'people', comment: 'Everyone we know' },
      { kind: 'addColumn', table: 'people', column: email },
      { kind: 'renameColumn', table: 'people', column: 'email', newName: 'mail' },
      { kind: 'dropColumn', table: 'people', column: 'mail' },
      { kind: 'alterColumn', table: 'people', before: email, after: { ...email, nullable: false } },
      {
        kind: 'addForeignKey',
        table: 'orders',
        name: null,
        columns: ['person_id'],
        referencedTable: 'people',
        referencedColumns: ['id'],
        onUpdate: 'noAction',
        onDelete: 'cascade',
      },
      { kind: 'dropForeignKey', table: 'orders', name: 'orders_person_id_fkey' },
      {
        kind: 'createIndex',
        table: 'people',
        name: 'people_email_key',
        columns: ['email'],
        unique: true,
      },
      { kind: 'dropIndex', table: 'people', name: 'people_email_key' },
    ];
    expect(schemaChangeFixture).toEqual(expected);
  });

  it('DdlStatement', () => {
    const expected: DdlStatement[] = [
      {
        change: 1,
        lastChange: 1,
        sql: 'ALTER TABLE "public"."people" ADD COLUMN "email" varchar(120)',
      },
    ];
    expect(ddlStatementFixture).toEqual(expected);
  });

  it('PendingChange', () => {
    const expected: PendingChange[] = [
      {
        kind: 'update',
        key: [['id', { type: 'int', value: 1 }]],
        set: [
          ['name', { type: 'text', value: 'renamed' }],
          ['deleted_at', { type: 'null' }],
        ],
        defaults: ['updated_at'],
      },
      { kind: 'insert', values: [['name', { type: 'text', value: 'new' }]] },
      {
        kind: 'delete',
        key: [
          ['tenant', { type: 'int', value: 7 }],
          ['id', { type: 'int', value: '9007199254740993' }],
        ],
      },
    ];

    expect(pendingChangeFixture).toEqual(expected);
  });

  it('ApplyEditsResult', () => {
    const expected: ApplyEditsResult[] = [{ rowsAffected: 3 }];

    expect(applyEditsResultFixture).toEqual(expected);
  });

  it('Utf16Span', () => {
    const expected: Utf16Span[] = [{ start: 0, end: 8 }];

    expect(utf16SpanFixture).toEqual(expected);
  });

  it('SqlCatalog', () => {
    const expected: SqlCatalog[] = [
      {
        schemas: { public: ['orders'] },
        columns: [{ schema: 'public', table: 'orders', columns: ['id', 'total'] }],
      },
    ];

    expect(sqlCatalogFixture).toEqual(expected);
  });

  it('ScriptCheck', () => {
    const span = { start: 7, end: 12 };
    const problems: SqlProblem[] = [
      { kind: 'unterminatedString' },
      { kind: 'unterminatedQuotedName' },
      { kind: 'unterminatedComment' },
      { kind: 'unclosedParenthesis' },
      { kind: 'unopenedParenthesis' },
      { kind: 'unknownStatement', word: 'SELEC' },
      { kind: 'unknownSchema', schema: 'sale' },
      { kind: 'unknownTable', schema: 'sales', table: 'invoice' },
      { kind: 'unknownTable', schema: null, table: 'ordrs' },
      { kind: 'unknownColumn', column: 'totl', tables: ['o', 'c'] },
      { kind: 'unknownQualifier', name: 'x' },
    ];
    const expected: ScriptCheck[] = [
      {
        diagnostics: problems.map((problem) => ({ span, problem })),
        columnsNeeded: [{ schema: 'public', table: 'customers' }],
      },
    ];

    expect(scriptCheckFixture).toEqual(expected);
  });

  it('CommandError', () => {
    const query = {
      kind: 'query',
      message: 'relation "nope" does not exist',
      code: '42P01',
    } as const;
    const lost = { kind: 'connectionLost', message: 'server closed the connection' } as const;
    const expected: Exclude<IpcError, TransportError>[] = [
      { kind: 'unsupportedEngine', engine: 'mySql' },
      { kind: 'unreachable', message: 'connection refused', reason: 'refused' },
      { kind: 'authenticationFailed', message: 'password authentication failed' },
      { kind: 'accessDenied', message: 'no pg_hba.conf entry for host' },
      { kind: 'unsupportedAuthentication', message: 'unknown authentication plugin' },
      { kind: 'databaseNotFound', message: 'database "shop" does not exist' },
      { kind: 'tls', message: 'certificate is not trusted' },
      { kind: 'clientCertificate', message: 'the server rejected the client certificate' },
      query,
      { kind: 'query', message: 'syntax error', code: null },
      { kind: 'cancelled' },
      { kind: 'timedOut', seconds: 30 },
      lost,
      { kind: 'sinkClosed' },
      { kind: 'corrupt' },
      { kind: 'unsupportedVersion', version: 2 },
      { kind: 'io' },
      { kind: 'unavailable' },
      { kind: 'backend', operation: 'read' },
      { kind: 'historyIo' },
      { kind: 'sessionNotFound', sessionId: 'session-1' },
      { kind: 'resultNotFound', resultId: 'result-1' },
      { kind: 'connectionNotFound', connectionId: 'c1' },
      { kind: 'invalidChange', index: 0, error: { kind: 'missingKey' } },
      { kind: 'invalidChange', index: 1, error: { kind: 'nullKey', column: 'id' } },
      { kind: 'invalidChange', index: 2, error: { kind: 'emptySet' } },
      { kind: 'changeFailed', index: 4, error: query },
      { kind: 'rowCountMismatch', index: 5, rowsAffected: 0 },
      { kind: 'rowCountMismatch', index: 6, rowsAffected: null },
      { kind: 'transactionFailed', error: lost },
      {
        kind: 'connectionReset',
        statementMayHaveRun: true,
        transactionLost: true,
        reconnected: true,
        message: 'The connection was lost while the statement ran.',
      },
      { kind: 'mcpSettings', message: 'could not read or write the MCP settings file: denied' },
      {
        kind: 'claudeCodeNotFound',
        command: 'claude mcp add --scope user oxbow -- /x/oxbow-mcp --socket /y/mcp.sock',
      },
      { kind: 'claudeCodeFailed', message: 'MCP server oxbow already exists' },
      { kind: 'defaultAccountFolder', client: 'codex' },
      { kind: 'mcpAppFailed', app: 'codex', message: 'config.toml is not valid TOML' },
      { kind: 'writeFailed', message: 'No space left on device (os error 28)' },
      { kind: 'tooManyRows', format: 'xlsx', limit: 1048576 },
      { kind: 'notText', format: 'xlsx' },
      { kind: 'needsLoadedRows' },
      { kind: 'rowOutOfRange', index: 10000 },
      { kind: 'columnOutOfRange', index: 12 },
      { kind: 'emptyTableName' },
      { kind: 'savedQueriesCorrupt' },
      { kind: 'savedQueriesUnsupportedVersion', version: 2 },
      { kind: 'savedQueriesIo' },
      { kind: 'savedQueryNotFound', id: 'q1' },
      { kind: 'emptyQueryName' },
      { kind: 'queryFolderNotFound', id: 'f1' },
      { kind: 'emptyFolderName' },
      { kind: 'sqlFileMissing' },
      { kind: 'sqlFileNotText' },
      { kind: 'sqlFileChanged' },
      { kind: 'sqlFileIo' },
      { kind: 'sshUnreachable', message: 'Connection refused (os error 61)' },
      { kind: 'sshAuthFailed', message: 'the password for deploy was not accepted' },
      {
        kind: 'sshKey',
        message: '/Users/me/.ssh/id_ed25519: the key is protected by a passphrase; enter it',
      },
      { kind: 'sshAgent', message: 'no ssh-agent is running (SSH_AUTH_SOCK is not set)' },
      {
        kind: 'sshUnknownHostKey',
        host: 'bastion.example.com',
        port: 22,
        algorithm: 'ssh-ed25519',
        fingerprint: 'SHA256:2q5jjpxcRQyMmqfR6Pbd7Cl5ZrWyX4Xb1yLy8YyZq0E',
        publicKey:
          'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ',
      },
      {
        kind: 'sshHostKeyMismatch',
        host: 'bastion.example.com',
        port: 22,
        algorithm: 'ssh-ed25519',
        fingerprint: 'SHA256:2q5jjpxcRQyMmqfR6Pbd7Cl5ZrWyX4Xb1yLy8YyZq0E',
      },
      {
        kind: 'sshForwardRefused',
        host: 'db.internal',
        port: 5432,
        message: 'port forwarding is disabled on the SSH server (AllowTcpForwarding)',
      },
      { kind: 'sshKnownHosts', message: 'Permission denied (os error 13)' },
      { kind: 'updateCheckFailed' },
      { kind: 'updateDownloadFailed' },
      { kind: 'updateNotSigned' },
      { kind: 'updateInstallFailed' },
      { kind: 'noUpdatePending' },
      { kind: 'updatePreferencesIo' },
      { kind: 'fileUnreadable', message: 'No such file or directory (os error 2)' },
      { kind: 'unknownImportFormat' },
      { kind: 'notUtf8', row: 12 },
      {
        kind: 'malformedRow',
        row: 3,
        message: 'CSV parse error: record 3 (line: 4, byte: 52): found unclosed quote',
      },
      { kind: 'wrongValueCount', row: 7, expected: 4, found: 3 },
      { kind: 'spreadsheetUnreadable', message: 'Xlsx error: Workbook is password protected' },
      { kind: 'sheetNotFound', sheet: 'People' },
      { kind: 'cellError', row: 4, column: 'total', error: '#DIV/0!' },
      { kind: 'invalidJson', message: 'EOF while parsing a list at line 1 column 10' },
      { kind: 'notAnObject', row: 2 },
      { kind: 'noFileColumns' },
      { kind: 'unknownSourceColumn', name: 'email' },
      { kind: 'unknownTargetColumn', name: 'e_mail' },
      { kind: 'nothingToImport' },
      {
        kind: 'invalidNewTable',
        error: { kind: 'invalidType', column: 'id', reason: 'it ends the statement' },
      },
      {
        kind: 'createTableFailed',
        error: { kind: 'query', message: 'relation "people" already exists', code: '42P07' },
      },
      {
        kind: 'importRowFailed',
        row: 1234,
        error: {
          kind: 'query',
          message: 'invalid input syntax for type integer: "abc"',
          code: '22P02',
        },
      },
      { kind: 'importStopped' },
      { kind: 'explainRefused', reason: 'notOneStatement' },
      { kind: 'explainRefused', reason: 'alreadyExplained' },
      { kind: 'explainRefused', reason: 'analyzeNeedsRead' },
      { kind: 'explainRefused', reason: 'analyzeUnsupported' },
      { kind: 'invalidSchemaChange', index: 2, error: { kind: 'renameInAlter', column: 'email' } },
      {
        kind: 'schemaChangeFailed',
        index: 3,
        last: 4,
        applied: 3,
        error: { kind: 'query', message: "Duplicate column name 'email'", code: '1060' },
      },
      { kind: 'readOnlyConnection', reason: 'turnsOffReadOnly' },
      { kind: 'missingParameter', name: 'customer_id' },
      { kind: 'readOnlyConnection', reason: 'changesServer' },
      { kind: 'adminRefused', reason: 'currentDatabase' },
      { kind: 'transactionRefused', reason: 'implicitCommit' },
      { kind: 'transactionRefused', reason: 'transactionOpen' },
      { kind: 'transactionRefused', reason: 'transactionFailed' },
      { kind: 'definitionRefused', reason: 'otherObject' },
      {
        kind: 'definitionFailed',
        line: 4,
        outcome: 'restored',
        error: { kind: 'query', message: 'relation "nope" does not exist', code: '42P01' },
      },
    ];

    expect(commandErrorFixture).toEqual(expected);
  });

  it('ImportOptions', () => {
    const defaults: ImportOptions = {
      format: null,
      separator: null,
      encoding: null,
      headerRow: true,
      sheet: null,
      emptyAsNull: true,
    };
    const expected: ImportOptions[] = [
      defaults,
      {
        format: 'excel',
        separator: 'semicolon',
        encoding: 'windows1252',
        headerRow: false,
        sheet: 'People',
        emptyAsNull: false,
      },
      { ...defaults, format: 'tsv', separator: 'tab', encoding: 'utf16' },
      { ...defaults, format: 'json', separator: 'pipe' },
      { ...defaults, format: 'csv', separator: 'comma', encoding: 'utf8' },
    ];

    expect(importOptionsFixture).toEqual(expected);
  });

  it('ImportTarget', () => {
    const expected: ImportTarget[] = [
      {
        kind: 'existingTable',
        schema: 'public',
        table: 'people',
        columns: [{ source: 'Name', target: 'name' }],
      },
      {
        kind: 'newTable',
        schema: 'app',
        table: 'people',
        columns: [{ source: 'id', name: 'id', dataType: 'bigint' }],
        primaryKey: ['id'],
      },
    ];

    expect(importTargetFixture).toEqual(expected);
  });

  it('ImportPreview', () => {
    const expected: ImportPreview[] = [
      {
        format: 'csv',
        separator: 'comma',
        encoding: 'utf8',
        sheets: [],
        sheet: null,
        columns: [
          { name: 'id', kind: 'integer', suggestedType: 'integer' },
          { name: 'big', kind: 'bigInteger', suggestedType: 'bigint' },
          { name: 'price', kind: 'decimal', suggestedType: 'numeric' },
          { name: 'ratio', kind: 'float', suggestedType: 'double precision' },
          { name: 'active', kind: 'boolean', suggestedType: 'boolean' },
          { name: 'born', kind: 'date', suggestedType: 'date' },
          { name: 'opens', kind: 'time', suggestedType: 'time' },
          { name: 'seen', kind: 'timestamp', suggestedType: 'timestamp' },
          { name: 'paid', kind: 'timestampTz', suggestedType: 'timestamptz' },
          { name: 'meta', kind: 'json', suggestedType: 'jsonb' },
          { name: 'name', kind: 'text', suggestedType: 'text' },
        ],
        typeChoices: ['text', 'integer'],
        rows: [
          [
            { type: 'text', value: '1' },
            { type: 'text', value: '3000000000' },
            { type: 'text', value: '19.99' },
            { type: 'text', value: '1e-3' },
            { type: 'text', value: 'true' },
            { type: 'text', value: '2026-10-21' },
            { type: 'text', value: '09:30' },
            { type: 'text', value: '2026-10-21 10:00:00' },
            { type: 'text', value: '2026-10-21T10:00:00Z' },
            { type: 'null' },
            { type: 'text', value: 'Ada' },
          ],
        ],
        sampledRows: 1,
        moreRows: false,
      },
      {
        format: 'excel',
        separator: null,
        encoding: null,
        sheets: ['People', 'Orders'],
        sheet: 'People',
        columns: [{ name: 'id', kind: 'integer', suggestedType: 'int' }],
        typeChoices: ['int', 'text'],
        rows: [[{ type: 'int', value: 1 }]],
        sampledRows: 1000,
        moreRows: true,
      },
    ];

    expect(importPreviewFixture).toEqual(expected);
  });

  it('ImportSummary', () => {
    const expected: ImportSummary[] = [
      { rowsImported: 1200, createdTable: false },
      { rowsImported: 3, createdTable: true },
    ];

    expect(importSummaryFixture).toEqual(expected);
  });

  it('ImportEvent', () => {
    const expected: ImportEvent[] = [{ kind: 'progress', rowsImported: 500 }];

    expect(importEventFixture).toEqual(expected);
  });

  it('ScanReport', () => {
    const config = (name: string, host: string, user: string, readOnly: boolean) => ({
      id: '',
      name,
      engine: 'postgres' as const,
      host,
      port: 5432,
      user,
      database: null,
      tls: 'prefer' as const,
      caFile: null,
      clientCertificate: null,
      secretRef: null,
      ssh: null,
      queryTimeoutSeconds: null,
      readOnly,
    });
    const expected: ScanReport[] = [
      {
        connections: [
          {
            key: 'dbeaver:General:postgres-jdbc-1',
            source: 'dbeaver',
            config: config('Production', 'db.example.com', 'app', true),
            password: 'unreadable',
            duplicateOf: 'Prod',
          },
          {
            key: 'pgpass:0',
            source: 'pgpass',
            config: config('shop on db', '', '', false),
            password: 'included',
            duplicateOf: null,
          },
        ],
        sources: [
          {
            source: 'tablePlus',
            present: true,
            notes: [{ kind: 'unreadable', file: 'Connections.plist' }],
          },
          {
            source: 'dbeaver',
            present: true,
            notes: [{ kind: 'passwordsUnreadable' }, { kind: 'unsupportedEngines', count: 2 }],
          },
          { source: 'dataGrip', present: false, notes: [] },
          { source: 'pgpass', present: true, notes: [] },
          { source: 'myCnf', present: false, notes: [] },
        ],
      },
    ];

    expect(connectionImportScanFixture).toEqual(expected);
  });

  it('ImportOutcome', () => {
    const expected: ImportOutcome[] = [{ imported: 4, withoutPassword: 1 }];

    expect(importOutcomeFixture).toEqual(expected);
  });

  it('AvailableUpdate', () => {
    const expected: AvailableUpdate[] = [
      {
        version: '0.2.0',
        currentVersion: '0.1.1',
        notes: 'Updates now install from inside Oxbow.',
      },
      { version: '0.2.1', currentVersion: '0.2.0', notes: null },
    ];

    expect(availableUpdateFixture).toEqual(expected);
  });

  it('DownloadProgress', () => {
    const expected: DownloadProgress[] = [
      { downloaded: 524288, total: 9603483 },
      { downloaded: 1024, total: null },
    ];

    expect(downloadProgressFixture).toEqual(expected);
  });

  it('UpdatePreferences', () => {
    const expected: UpdatePreferences[] = [
      { checkAutomatically: true },
      { checkAutomatically: false },
    ];

    expect(updatePreferencesFixture).toEqual(expected);
  });

  it('ExportFormat', () => {
    const expected: ExportFormat[] = [
      'csv',
      'tsv',
      'json',
      'jsonLines',
      'sql',
      'markdown',
      'html',
      'xml',
      'xlsx',
    ];

    expect(exportFormatFixture).toEqual(expected);
  });

  it('DiagramLayout', () => {
    const expected: DiagramLayout[] = [
      {
        positions: {
          orders: { x: 40, y: -12.5 },
          users: { x: 360, y: 0 },
        },
      },
      { positions: {} },
    ];

    expect(diagramLayoutFixture).toEqual(expected);
  });

  it('ExportOptions', () => {
    const expected: ExportOptions[] = [
      {
        delimiter: 'comma',
        includeHeader: true,
        nullAsText: false,
        decimalsAsNumbers: false,
        byteOrderMark: false,
        table: { schema: null, table: 'table_name' },
      },
      {
        delimiter: 'semicolon',
        includeHeader: false,
        nullAsText: true,
        decimalsAsNumbers: true,
        byteOrderMark: true,
        table: { schema: 'public', table: 'items' },
      },
    ];

    expect(exportOptionsFixture).toEqual(expected);
  });

  it('ExportSource', () => {
    const expected: ExportSource[] = [
      {
        kind: 'result',
        resultId: 'result-1',
        scope: { kind: 'page', offset: 100, size: 100 },
        columns: null,
      },
      { kind: 'result', resultId: 'result-1', scope: { kind: 'all' }, columns: null },
      {
        kind: 'result',
        resultId: 'result-1',
        scope: { kind: 'rows', indices: [4, 2] },
        columns: [0, 3],
      },
      {
        kind: 'rows',
        sessionId: 'session-1',
        columns: [{ name: 'id', typeName: 'int8', nullable: false, isPrimaryKey: true }],
        rows: [[{ type: 'int', value: 1 }], [{ type: 'null' }]],
      },
      { kind: 'query', sessionId: 'session-1', sql: 'select * from items' },
      {
        kind: 'table',
        sessionId: 'session-1',
        schema: 'public',
        table: 'items',
        view: { sort: [], filter: null },
      },
      {
        kind: 'table',
        sessionId: 'session-1',
        schema: 'public',
        table: 'items',
        view: {
          sort: [
            { column: 'total', direction: 'desc' },
            { column: 'name', direction: 'asc' },
          ],
          filter: 'total > 20',
        },
      },
    ];

    expect(exportSourceFixture).toEqual(expected);
  });

  it('ExportEvent', () => {
    const expected: ExportEvent[] = [{ kind: 'progress', rowsWritten: 25000 }];

    expect(exportEventFixture).toEqual(expected);
  });

  it('ExportFileResult', () => {
    const expected: ExportFileResult[] = [{ rowsWritten: 1234567 }];

    expect(exportFileResultFixture).toEqual(expected);
  });

  it('SavedQuery', () => {
    const expected: SavedQuery[] = [
      {
        id: 'q18f2a',
        connectionId: 'c1',
        name: 'Late shipments',
        sql: 'select * from shipments where late',
        updatedAtMs: 1761120000000,
        folderId: 'f18f2b',
      },
    ];

    expect(savedQueryFixture).toEqual(expected);
  });

  it('QueryFolder', () => {
    const expected: QueryFolder[] = [{ id: 'f18f2b', name: 'Reports', collapsed: true }];

    expect(queryFolderFixture).toEqual(expected);
  });

  it('OpenTabs', () => {
    const expected: OpenTabs[] = [
      {
        tabs: [
          { kind: 'query', queryId: 'q18f2a' },
          { kind: 'table', schema: 'public', table: 'orders', tableKind: 'table' },
          { kind: 'table', schema: null, table: 'users', tableKind: 'materializedView' },
          { kind: 'diagram', schema: 'public' },
          { kind: 'file', path: 'reports/monthly.sql' },
        ],
        active: 1,
      },
      { tabs: [], active: null },
    ];

    expect(openTabsFixture).toEqual(expected);
  });

  it('recognizes every error kind Rust sends', () => {
    const kinds = commandErrorFixture.map((error) => toIpcError(error).kind);

    expect(kinds).not.toContain('transport');
  });

  it('McpStatus', () => {
    const expected: McpStatus[] = [
      {
        enabled: true,
        clients: ['claude-code'],
        connections: [
          {
            id: 'c1',
            name: 'Bookshop',
            engine: 'postgres',
            local: true,
            access: { schema: true, queries: 'readOnly', changes: 'off', editor: false },
            mcpUser: null,
            hidden: { tables: [], columns: [] },
            protected: false,
          },
          {
            id: 'c2',
            name: 'Production',
            engine: 'mySql',
            local: false,
            access: { schema: false, queries: 'off', changes: 'off', editor: false },
            mcpUser: 'oxbow_reader',
            hidden: {
              tables: [{ schema: 'shop', table: 'payments' }],
              columns: [{ schema: 'shop', table: 'customers', column: 'email' }],
            },
            protected: true,
          },
        ],
        bridgeFound: false,
        claudeCodeCommand: 'claude mcp add --scope user oxbow -- /x/oxbow-mcp --socket /y/mcp.sock',
        claudeCode: 'registered',
        accountFolders: [
          {
            client: 'claudeCode',
            folder: '/home/me/.claude-work',
            command:
              'CLAUDE_CONFIG_DIR=/home/me/.claude-work command claude mcp add --scope user oxbow -- /x/oxbow-mcp --socket /y/mcp.sock',
            registration: 'notRegistered',
          },
          {
            client: 'codex',
            folder: '/home/me/.codex-work',
            command: null,
            registration: 'registered',
          },
        ],
        apps: [
          { app: 'claudeDesktop', registration: 'outOfDate' },
          { app: 'codex', registration: 'notRegistered' },
        ],
      },
    ];

    expect(mcpStatusFixture).toEqual(expected);
  });

  it('McpConnectionAccess', () => {
    const expected: McpConnectionAccess[] = [
      { schema: false, queries: 'off', changes: 'off', editor: false },
      { schema: true, queries: 'readOnly', changes: 'off', editor: false },
      { schema: true, queries: 'readWrite', changes: 'off', editor: false },
      { schema: true, queries: 'readOnly', changes: 'reviewInOxbow', editor: false },
      { schema: true, queries: 'off', changes: 'off', editor: true },
    ];

    expect(mcpConnectionAccessFixture).toEqual(expected);
  });

  it('McpActivityEntry', () => {
    const base = {
      at: '2026-10-23T18:00:00Z',
      client: 'claude-code',
      tool: 'run_query',
      connectionId: 'c1',
      connectionName: 'Bookshop',
      sql: 'SELECT 1',
      millis: 4,
    };
    const expected: McpActivityEntry[] = [
      { ...base, result: 'done', rows: 1, message: null },
      { ...base, result: 'blocked', rows: null, message: 'Blocked: send exactly one statement.' },
      { ...base, result: 'error', rows: null, message: 'relation "x" does not exist' },
      {
        ...base,
        result: 'review',
        rows: 3,
        message: 'Sent for review: 2 updates, 1 delete on public.books',
      },
    ];

    expect(mcpActivityEntryFixture).toEqual(expected);
  });

  it('ChangeProposal', () => {
    const expected: ChangeProposal[] = [
      {
        id: '1729700000000-1',
        client: 'claude-code',
        connectionId: 'c1',
        connectionName: 'Bookshop',
        database: 'shop',
        table: { schema: 'public', table: 'books' },
        changes: [
          {
            kind: 'update',
            key: [['id', { type: 'int', value: 1 }]],
            set: [['title', { type: 'text', value: 'Dune' }]],
            defaults: [],
          },
          { kind: 'insert', values: [['title', { type: 'text', value: 'Emma' }]] },
          { kind: 'delete', key: [['id', { type: 'int', value: 7 }]] },
        ],
        filter: '"id" IN (1, 7)',
      },
    ];

    expect(mcpChangeProposalFixture).toEqual(expected);
  });

  it('QueryDraft', () => {
    const expected: QueryDraft[] = [
      {
        id: '1729700000000-2',
        client: 'claude-code',
        connectionId: 'c1',
        connectionName: 'Bookshop',
        database: 'shop',
        title: 'Add books.isbn',
        sql: 'ALTER TABLE books ADD isbn text;\nSELECT count(*) FROM books;',
        summary: { reads: 1, writes: 0, schemaChanges: 1, other: 0 },
      },
    ];

    expect(mcpQueryDraftFixture).toEqual(expected);
    expect(mcpQueryDraftFixture.every(isQueryDraft)).toBe(true);
  });
});
