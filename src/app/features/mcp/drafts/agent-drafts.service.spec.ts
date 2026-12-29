import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { QueryDraft } from '@mcp/ipc/query-draft';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { SessionStateService } from '@session/session-state.service';
import { TabsService } from '@tabs/tabs.service';
import { AgentDraftsService } from './agent-drafts.service';

const DRAFT: QueryDraft = {
  id: 'd1',
  client: 'claude-code',
  connectionId: 'c1',
  connectionName: 'Bookshop',
  database: 'shop',
  title: 'Add books.isbn',
  sql: 'ALTER TABLE books ADD isbn text;',
  summary: { reads: 0, writes: 0, schemaChanges: 1, other: 0 },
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

describe('AgentDraftsService', () => {
  let drafts: AgentDraftsService;
  let sessionState: SessionStateService;
  let tabs: TabsService;
  let sessions: QuerySessionsService;

  beforeEach(() => {
    mockIPC(
      (cmd) => {
        switch (cmd) {
          case 'open_session':
            return 'session-1';
          case 'list_databases':
            return [{ name: 'shop', isSystem: false, isCurrent: true }];
          default:
            return null;
        }
      },
      { shouldMockEvents: true },
    );
    drafts = TestBed.inject(AgentDraftsService);
    sessionState = TestBed.inject(SessionStateService);
    tabs = TestBed.inject(TabsService);
    sessions = TestBed.inject(QuerySessionsService);
  });

  afterEach(() => clearMocks());

  const draftTab = () => tabs.tabs().find((tab) => tab.kind === 'query' && tab.fromAgent);

  it('opens the SQL in a new unsaved tab behind the one the user is on', async () => {
    await sessionState.connect(connection('c1'));
    const own = tabs.openQuery({ id: 'q1', name: 'Mine' });

    await drafts.receive(DRAFT);

    const tab = draftTab();
    expect(tab).toMatchObject({ title: 'Add books.isbn', queryId: null });
    expect(tabs.activeId()).toBe(own.id);
    expect(tabs.tabs().map((open) => open.id)).toEqual([own.id, tab!.id]);
    expect(sessions.get(tab!.id)?.script()).toBe(DRAFT.sql);
    expect(drafts.waiting()).toEqual([]);
  });

  it('selects the tab when no other is open, and names it after the agent without a title', async () => {
    await sessionState.connect(connection('c1'));

    await drafts.receive({ ...DRAFT, title: null });

    expect(tabs.active()?.title).toBe('From Claude Code');
  });

  it('hears the backend event', async () => {
    await sessionState.connect(connection('c1'));

    await emit('mcp-query-draft', DRAFT);
    await new Promise((resolve) => setTimeout(resolve));

    expect(draftTab()).toBeDefined();
  });

  it('keeps SQL for another connection waiting until the window connects to it', async () => {
    await sessionState.connect(connection('c2'));

    await drafts.receive(DRAFT);
    expect(drafts.waiting()).toEqual([DRAFT]);
    expect(draftTab()).toBeUndefined();

    await sessionState.connect(connection('c1'));
    await new Promise((resolve) => setTimeout(resolve));

    expect(drafts.waiting()).toEqual([]);
    expect(draftTab()).toBeDefined();
  });

  it('forgets waiting SQL the user dismisses', async () => {
    await sessionState.connect(connection('c2'));
    await drafts.receive(DRAFT);

    drafts.dismiss(DRAFT.id);

    expect(drafts.waiting()).toEqual([]);
  });
});
