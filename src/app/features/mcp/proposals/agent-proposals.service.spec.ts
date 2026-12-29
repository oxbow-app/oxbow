import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { TabsService } from '@tabs/tabs.service';
import { tableTabId } from '@tabs/table-tab-id';
import { SessionStateService } from '@session/session-state.service';
import { AgentProposalsService } from './agent-proposals.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

const PROPOSAL: ChangeProposal = {
  id: 'p1',
  client: 'claude-code',
  connectionId: 'c1',
  connectionName: 'Bookshop',
  database: 'shop',
  table: { schema: 'public', table: 'books' },
  changes: [{ kind: 'delete', key: [['id', { type: 'int', value: 7 }]] }],
  filter: '"id" IN (7)',
};

const connection = (id: string): ConnectionConfig => ({
  id,
  name: id,
  engine: 'postgres',
  host: 'localhost',
  port: 54329,
  user: 'oxbow',
  database: 'shop',
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
});

describe('AgentProposalsService', () => {
  let database: string;
  let proposals: AgentProposalsService;
  let sessionState: SessionStateService;
  let tabs: TabsService;
  let tables: TableSessionsService;

  beforeEach(() => {
    database = 'shop';
    mockIPC(
      (cmd) => {
        switch (cmd) {
          case 'open_session':
            return 'session-1';
          case 'list_databases':
            return [{ name: database, isSystem: false, isCurrent: true }];
          default:
            return null;
        }
      },
      { shouldMockEvents: true },
    );
    proposals = TestBed.inject(AgentProposalsService);
    sessionState = TestBed.inject(SessionStateService);
    tabs = TestBed.inject(TabsService);
    tables = TestBed.inject(TableSessionsService);
  });

  afterEach(() => clearMocks());

  const tableSession = () => tables.get(tableTabId(PROPOSAL.table));

  it('opens the table tab and starts the review when the window is on that connection', async () => {
    await sessionState.connect(connection('c1'));

    await proposals.receive(PROPOSAL);

    expect(tabs.active()?.id).toBe(tableTabId(PROPOSAL.table));
    expect(tableSession()?.review()?.proposal).toEqual(PROPOSAL);
    expect(proposals.waiting()).toEqual([]);
  });

  it('hears the backend event', async () => {
    await sessionState.connect(connection('c1'));

    await emit('mcp-change-proposal', PROPOSAL);
    await new Promise((resolve) => setTimeout(resolve));

    expect(tableSession()?.review()?.proposal.id).toBe(PROPOSAL.id);
  });

  it('queues the proposal on a tab whose grid has the user’s own edits', async () => {
    await sessionState.connect(connection('c1'));
    const tab = tabs.openTable(PROPOSAL.table);
    tables.get(tab.id)!.bindLocked(signal(true));

    await proposals.receive(PROPOSAL);

    expect(tableSession()?.review()).toBeNull();
    expect(tableSession()?.queuedProposals()).toEqual([PROPOSAL]);
  });

  it('keeps a proposal for another connection waiting until the window connects to it', async () => {
    await sessionState.connect(connection('c2'));

    await proposals.receive(PROPOSAL);
    expect(proposals.waiting()).toEqual([PROPOSAL]);
    expect(tabs.tabs()).toEqual([]);

    await sessionState.connect(connection('c1'));
    await new Promise((resolve) => setTimeout(resolve));

    expect(proposals.waiting()).toEqual([]);
    expect(tableSession()?.review()?.proposal.id).toBe(PROPOSAL.id);
  });

  it('checks the database again when the window moves while it is listed', async () => {
    await sessionState.connect(connection('c1'));
    let answer: (databases: unknown) => void = () => undefined;
    let listed = 0;
    mockIPC(
      (cmd) => {
        switch (cmd) {
          case 'open_session':
            return 'session-2';
          case 'list_databases':
            listed++;
            return listed === 1
              ? new Promise((resolve) => (answer = resolve))
              : [{ name: 'other', isSystem: false, isCurrent: true }];
          default:
            return null;
        }
      },
      { shouldMockEvents: true },
    );

    const received = proposals.receive(PROPOSAL);
    await sessionState.connect(connection('c1'));
    answer([{ name: 'shop', isSystem: false, isCurrent: true }]);
    await received;

    expect(listed).toBe(2);
    expect(proposals.waiting()).toEqual([PROPOSAL]);
    expect(tabs.tabs()).toEqual([]);
  });

  it('keeps a proposal for another database waiting', async () => {
    database = 'other';
    await sessionState.connect(connection('c1'));

    await proposals.receive(PROPOSAL);

    expect(proposals.waiting()).toEqual([PROPOSAL]);
    proposals.dismiss(PROPOSAL.id);
    expect(proposals.waiting()).toEqual([]);
  });
});
