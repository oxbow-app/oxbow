import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';

const connection: ConnectionConfig = {
  id: 'a',
  name: 'a',
  engine: 'postgres',
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

describe('ConnectionsStoreService secrets', () => {
  let reads: number;
  let failRead: boolean;
  let store: ConnectionsStoreService;

  beforeEach(() => {
    reads = 0;
    failRead = false;
    mockIPC((cmd) => {
      if (cmd === 'connection_password') {
        reads++;
        if (failRead) {
          throw new Error('locked');
        }
        return 'secret';
      }
      if (cmd === 'list_connections') {
        return [connection];
      }
      return null;
    });
    store = TestBed.inject(ConnectionsStoreService);
  });

  afterEach(() => clearMocks());

  it('reads a password once, for everyone who asks', async () => {
    const [first, second] = await Promise.all([store.password('a'), store.password('a')]);
    expect(await store.password('a')).toBe('secret');
    expect([first, second]).toEqual(['secret', 'secret']);
    expect(reads).toBe(1);
  });

  it('reads it again after the connection is saved', async () => {
    await store.password('a');
    await store.save(connection, 'new');
    await store.password('a');
    expect(reads).toBe(2);
  });

  it('does not keep a failed read', async () => {
    failRead = true;
    await expect(store.password('a')).rejects.toBeDefined();
    failRead = false;
    expect(await store.password('a')).toBe('secret');
    expect(reads).toBe(2);
  });
});
