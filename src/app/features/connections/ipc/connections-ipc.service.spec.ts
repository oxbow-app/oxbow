import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionsIpcService } from './connections-ipc.service';
import { ConnectionConfig } from './connection-config';

const config: ConnectionConfig = {
  id: 'c1',
  name: 'Local',
  engine: 'postgres',
  host: 'localhost',
  port: 54329,
  user: 'oxbow',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

describe('ConnectionsIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: ConnectionsIpcService;

  beforeEach(() => {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'list_connections' ? [config] : null;
    });
    ipc = TestBed.inject(ConnectionsIpcService);
  });

  afterEach(() => clearMocks());

  it('lists the saved connections', async () => {
    await expect(ipc.list()).resolves.toEqual([config]);
    expect(calls[0].cmd).toBe('list_connections');
  });

  it('saves a connection with its password', async () => {
    await ipc.save(config, 'hunter2');

    expect(calls).toEqual([
      { cmd: 'save_connection', args: { config, password: 'hunter2', sshSecret: null } },
    ]);
  });

  it('saves a connection without a password as null', async () => {
    await ipc.save(config);

    expect(calls[0].args).toEqual({ config, password: null, sshSecret: null });
  });

  it('saves and tests with the SSH secret', async () => {
    await ipc.save(config, undefined, 'tunnel-pass');
    await ipc.test(config, 'hunter2', 'tunnel-pass');

    expect(calls.map((call) => call.args)).toEqual([
      { config, password: null, sshSecret: 'tunnel-pass' },
      { config, password: 'hunter2', sshSecret: 'tunnel-pass' },
    ]);
  });

  it('reads the saved SSH secret and trusts a host key', async () => {
    await ipc.sshSecret('c1');
    await ipc.trustHostKey('bastion', 22, 'ssh-ed25519 AAAA');

    expect(calls).toEqual([
      { cmd: 'connection_ssh_secret', args: { id: 'c1' } },
      {
        cmd: 'trust_ssh_host_key',
        args: { host: 'bastion', port: 22, publicKey: 'ssh-ed25519 AAAA' },
      },
    ]);
  });

  it('duplicates a connection under the given id and name', async () => {
    await ipc.duplicate('c1', 'c2', 'Local copy');

    expect(calls).toEqual([
      { cmd: 'duplicate_connection', args: { id: 'c1', copyId: 'c2', name: 'Local copy' } },
    ]);
  });

  it('deletes a connection by id', async () => {
    await ipc.delete('c1');

    expect(calls).toEqual([{ cmd: 'delete_connection', args: { id: 'c1' } }]);
  });

  it('tests a connection', async () => {
    await ipc.test(config);

    expect(calls).toEqual([
      { cmd: 'test_connection', args: { config, password: null, sshSecret: null } },
    ]);
  });

  it('rejects with the typed error the backend sent', async () => {
    mockIPC(() => Promise.reject({ kind: 'authenticationFailed', message: 'password rejected' }));

    await expect(ipc.test(config, 'wrong')).rejects.toEqual({
      kind: 'authenticationFailed',
      message: 'password rejected',
    });
  });
});
