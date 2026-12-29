import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionFormComponent } from '@connections/connection-form/connection-form.component';
import { ConnectionDraftsService } from '@connections/draft/connection-drafts.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { PLATFORM } from '@shared/platform/platform.token';

const saved: ConnectionConfig = {
  id: 'c1',
  name: 'Shop',
  engine: 'postgres',
  host: 'db.internal',
  port: 5432,
  user: 'shop',
  database: 'shop',
  tls: 'verifyFull',
  caFile: '/etc/ca.pem',
  clientCertificate: null,
  secretRef: 'oxbow:c1',
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

describe('ConnectionFormComponent', () => {
  let fixture: ComponentFixture<ConnectionFormComponent>;
  let host: HTMLElement;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let reply: (cmd: string) => unknown;
  let savedConfigs: ConnectionConfig[];
  let connectRequests: ConnectionConfig[];

  async function render(connection: ConnectionConfig | null = null): Promise<void> {
    fixture = TestBed.createComponent(ConnectionFormComponent);
    fixture.componentRef.setInput('connection', connection);
    savedConfigs = [];
    connectRequests = [];
    fixture.componentInstance.saved.subscribe((config) => savedConfigs.push(config));
    fixture.componentInstance.connectRequested.subscribe((config) => connectRequests.push(config));
    await fixture.whenStable();
    host = fixture.nativeElement;
  }

  beforeEach(() => {
    calls = [];
    reply = (cmd) => (cmd === 'list_connections' ? [] : null);
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return reply(cmd);
    });
  });

  afterEach(() => clearMocks());

  const field = (selector: string) => host.querySelector<HTMLInputElement>(selector)!;
  const type = (selector: string, value: string) => {
    const input = field(selector);
    input.value = value;
    input.dispatchEvent(new Event('input'));
  };
  const button = (label: string) =>
    Array.from(host.querySelectorAll<HTMLButtonElement>('button')).find(
      (b) => b.textContent?.trim() === label,
    )!;
  const settle = async () => {
    await fixture.whenStable();
    await new Promise((resolve) => setTimeout(resolve));
    await fixture.whenStable();
  };
  const commands = () => calls.map((call) => call.cmd).filter((cmd) => cmd !== 'list_connections');
  const isOpen = (label: string) => button(label).getAttribute('aria-expanded') === 'true';
  /** Unfolds the part named `label`, unless it is open already. */
  const unfold = async (label: string) => {
    if (!isOpen(label)) {
      button(label).click();
      await settle();
    }
  };
  /** Folds the part named `label`, unless it is folded already. */
  const fold = async (label: string) => {
    if (isOpen(label)) {
      button(label).click();
      await settle();
    }
  };
  const fillNew = () => {
    type('#connection-name', 'Local');
    type('#connection-user', 'oxbow');
    type('#connection-password', 'secret');
  };

  it('opens titled New Connection, with PostgreSQL on its default port', async () => {
    await render();

    expect(host.querySelector('h2')?.textContent).toBe('New Connection');
    expect(host.querySelector<HTMLInputElement>('input[type="radio"]:checked')?.value).toBe(
      'postgres',
    );
    expect(field('input[aria-label="Port"]').value).toBe('5432');
    expect(field('#connection-host').value).toBe('localhost');
  });

  it('fills the CA file from the open panel and keeps the field typeable', async () => {
    reply = (cmd) => (cmd === 'plugin:dialog|open' ? '/Users/me/certs/ca.pem' : null);
    await render(saved);
    await unfold('TLS');

    button('Choose…').click();
    await vi.waitFor(() =>
      expect(field('#connection-ca-file').value).toBe('/Users/me/certs/ca.pem'),
    );
    expect(calls.find((call) => call.cmd === 'plugin:dialog|open')?.args).toMatchObject({
      options: { multiple: false, directory: false },
    });
    type('#connection-ca-file', '/pasted/ca.crt');
    expect(field('#connection-ca-file').value).toBe('/pasted/ca.crt');
  });

  it('keeps the CA file when the open panel is closed', async () => {
    reply = () => null;
    await render(saved);
    await unfold('TLS');

    button('Choose…').click();
    await settle();

    expect(field('#connection-ca-file').value).toBe('/etc/ca.pem');
  });

  it('shows and hides the password, and never offers to autofill it', async () => {
    await render();
    type('#connection-password', 'secret');
    const reveal = host.querySelector<HTMLButtonElement>('button.reveal')!;

    expect(field('#connection-password').type).toBe('password');
    expect(field('#connection-password').autocomplete).toBe('off');
    expect(reveal.getAttribute('aria-label')).toBe('Show Password');

    reveal.click();
    await settle();
    expect(field('#connection-password').type).toBe('text');
    expect(field('#connection-password').value).toBe('secret');
    expect(reveal.getAttribute('aria-label')).toBe('Hide Password');

    reveal.click();
    await settle();
    expect(field('#connection-password').type).toBe('password');
  });

  it('offers the five TLS modes with short labels', async () => {
    await render();
    await unfold('TLS');

    const labels = Array.from(host.querySelectorAll('#connection-tls option')).map(
      (option) => option.textContent,
    );
    expect(labels).toEqual([
      'Off',
      'When Available',
      'Required',
      'Verify Certificate',
      'Verify Certificate and Host',
    ]);
  });

  it('switches to the MySQL port when the engine changes, unless the port was edited', async () => {
    await render();

    host
      .querySelector<HTMLInputElement>('input[value="mySql"]')!
      .dispatchEvent(new Event('change'));
    await settle();
    expect(field('input[aria-label="Port"]').value).toBe('3306');

    type('input[aria-label="Port"]', '33069');
    host
      .querySelector<HTMLInputElement>('input[value="postgres"]')!
      .dispatchEvent(new Event('change'));
    await settle();
    expect(field('input[aria-label="Port"]').value).toBe('33069');
  });

  it('asks a file-based engine for its file and saves no server fields', async () => {
    await render();
    host
      .querySelector<HTMLInputElement>('input[value="sqlite"]')!
      .dispatchEvent(new Event('change'));
    await settle();
    type('#connection-name', 'Local');

    expect(host.querySelector('#connection-host')).toBeNull();
    expect(host.querySelector('#connection-password')).toBeNull();
    expect(host.querySelector('#connection-ssh')).toBeNull();

    button('Save').click();
    await settle();
    expect(commands()).not.toContain('save_connection');

    type('#connection-file', '/data/shop.sqlite');
    button('Save').click();
    await settle();

    const saved = calls.find((call) => call.cmd === 'save_connection')!.args as {
      config: { engine: string; host: string; user: string; database: string; ssh: unknown };
    };
    expect(saved.config).toMatchObject({
      engine: 'sqlite',
      host: '',
      user: '',
      database: '/data/shop.sqlite',
      ssh: null,
    });
  });

  it('shows the CA file only for the verify modes and requires it for Verify Certificate', async () => {
    await render();
    fillNew();
    await unfold('TLS');
    expect(host.querySelector('#connection-ca-file')).toBeNull();

    const tls = host.querySelector<HTMLSelectElement>('#connection-tls')!;
    tls.value = 'verifyCa';
    tls.dispatchEvent(new Event('input'));
    tls.dispatchEvent(new Event('change'));
    await settle();
    expect(host.querySelector('#connection-ca-file')).not.toBeNull();

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter the path of the CA file');
    expect(commands()).toEqual([]);
  });

  it('folds TLS, the SSH tunnel and Options below the main fields of a new connection', async () => {
    await render();

    expect(field('#connection-name')).not.toBeNull();
    for (const label of ['TLS', 'SSH Tunnel', 'Options']) {
      expect(button(label).type).toBe('button');
      expect(isOpen(label)).toBe(false);
      expect(button(label).hasAttribute('aria-controls')).toBe(false);
    }
    expect(host.querySelector('#connection-tls')).toBeNull();

    await unfold('TLS');
    expect(button('TLS').getAttribute('aria-controls')).toBe('connection-tls-options');
    expect(field('#connection-tls')).not.toBeNull();
    expect(field('#connection-client-cert')).not.toBeNull();
    expect(field('#connection-client-key')).not.toBeNull();

    await unfold('Options');
    expect(field('#connection-timeout')).not.toBeNull();

    await fold('TLS');
    expect(host.querySelector('#connection-tls')).toBeNull();
  });

  it('opens TLS for a connection with a client certificate', async () => {
    await render({
      ...saved,
      tls: 'prefer',
      caFile: null,
      clientCertificate: { certFile: '/certs/app.crt', keyFile: '/certs/app.key' },
    });
    expect(isOpen('TLS')).toBe(true);
    expect(isOpen('SSH Tunnel')).toBe(false);
    expect(field('#connection-client-cert').value).toBe('/certs/app.crt');
    expect(field('#connection-client-key').value).toBe('/certs/app.key');
  });

  it('opens TLS when a URL fills in a client certificate', async () => {
    await render();
    expect(isOpen('TLS')).toBe(false);
    const url = field('#connection-url');
    url.value = 'postgres://app@db.example.com/shop?sslcert=/certs/app.crt&sslkey=/certs/app.key';
    url.dispatchEvent(new Event('input'));
    url.dispatchEvent(new Event('blur'));
    await settle();

    expect(isOpen('TLS')).toBe(true);
    expect(field('#connection-client-cert').value).toBe('/certs/app.crt');
  });

  it('hides the client certificate while TLS is off', async () => {
    await render();
    await unfold('TLS');
    expect(host.querySelector('#connection-client-cert')).not.toBeNull();

    const tls = host.querySelector<HTMLSelectElement>('#connection-tls')!;
    tls.value = 'disable';
    tls.dispatchEvent(new Event('input'));
    tls.dispatchEvent(new Event('change'));
    await settle();

    expect(host.querySelector('#connection-client-cert')).toBeNull();
    expect(host.querySelector('#connection-client-key')).toBeNull();
  });

  it('offers only Options for a file-based engine', async () => {
    await render();
    host
      .querySelector<HTMLInputElement>('input[value="sqlite"]')!
      .dispatchEvent(new Event('change'));
    await settle();

    expect(button('TLS')).toBeUndefined();
    expect(button('SSH Tunnel')).toBeUndefined();
    await unfold('Options');
    expect(field('#connection-timeout')).not.toBeNull();
  });

  it('opens TLS when Save finds half of the client certificate missing', async () => {
    await render();
    fillNew();
    await unfold('TLS');
    type('#connection-client-cert', '/certs/app.crt');
    await fold('TLS');
    expect(host.querySelector('#connection-client-key')).toBeNull();

    button('Save').click();
    await settle();

    expect(host.querySelector('#connection-client-key')).not.toBeNull();
    expect(host.textContent).toContain('Enter the path of the client certificate’s private key.');
    expect(commands()).toEqual([]);
  });

  it('says which half of the client certificate is missing instead of saving', async () => {
    await render();
    fillNew();
    await unfold('TLS');
    type('#connection-client-cert', '/certs/app.crt');

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter the path of the client certificate’s private key.');
    expect(commands()).toEqual([]);

    type('#connection-client-cert', '');
    type('#connection-client-key', '/certs/app.key');
    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter the path of the client certificate that goes');
    expect(commands()).toEqual([]);
  });

  it('saves the client certificate and its key as a pair', async () => {
    await render();
    fillNew();
    await unfold('TLS');
    type('#connection-client-cert', ' /certs/app.crt ');
    type('#connection-client-key', '/certs/app.key');

    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
      config: { clientCertificate: { certFile: '/certs/app.crt', keyFile: '/certs/app.key' } },
    });
  });

  it('opens TLS to show a client certificate failure under the client key', async () => {
    reply = (cmd) =>
      cmd === 'test_connection'
        ? Promise.reject({ kind: 'clientCertificate', message: 'the client key is encrypted' })
        : null;
    await render();
    fillNew();
    await unfold('TLS');
    type('#connection-client-cert', '/certs/app.crt');
    type('#connection-client-key', '/certs/app.key');
    await fold('TLS');

    button('Test Connection').click();
    await settle();

    const message = host.querySelector('ox-error-message')!;
    const follows = (first: Node, second: Node) =>
      (first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    expect(message.textContent).toContain('The client certificate couldn’t be used.');
    expect(follows(field('#connection-client-key'), message)).toBe(true);
    expect(isOpen('TLS')).toBe(true);
  });

  it('shows which fields are missing instead of saving an incomplete form', async () => {
    await render();
    type('#connection-host', '');

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter a name for this connection.');
    expect(host.textContent).toContain('Enter the server’s host name or IP address.');
    expect(host.textContent).toContain('Enter a user name.');
    expect(commands()).toEqual([]);
  });

  it('rejects a port out of range', async () => {
    await render();
    fillNew();
    type('input[aria-label="Port"]', '70000');

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter a port from 1 to 65535.');
  });

  it('keeps the query timeout under Options, open for a connection that has one', async () => {
    await render({ ...saved, queryTimeoutSeconds: 30 });
    expect(isOpen('Options')).toBe(true);
    expect(field('#connection-timeout').value).toBe('30');

    await render();
    expect(host.querySelector('#connection-timeout')).toBeNull();
  });

  it('opens Options when Save finds the query timeout invalid', async () => {
    await render();
    fillNew();
    await unfold('Options');
    type('#connection-timeout', '0');
    await fold('Options');

    button('Save').click();
    await settle();

    expect(field('#connection-timeout').value).toBe('0');
    expect(host.textContent).toContain('Enter a timeout from 1 to 86400 seconds');
    expect(commands()).toEqual([]);
  });

  it('saves no query timeout unless one is typed', async () => {
    await render();
    fillNew();

    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
      config: { queryTimeoutSeconds: null },
    });
  });

  it('saves Read Only and opens Options on a read-only connection', async () => {
    await render();
    fillNew();
    await unfold('Options');
    field('#connection-read-only').click();

    button('Save').click();
    await settle();

    const config = savedConfigs[0];
    expect(config.readOnly).toBe(true);

    await render(config);
    expect(field('#connection-read-only').checked).toBe(true);
  });

  it('saves the query timeout in seconds and shows a saved one', async () => {
    await render();
    fillNew();
    await unfold('Options');
    type('#connection-timeout', '45');

    button('Save').click();
    await settle();

    const config = savedConfigs[0];
    expect(config.queryTimeoutSeconds).toBe(45);

    await render(config);
    await unfold('Options');
    expect(field('#connection-timeout').value).toBe('45');
  });

  it('saves no query timeout after a typed one is cleared', async () => {
    await render();
    fillNew();
    await unfold('Options');
    type('#connection-timeout', '45');
    type('#connection-timeout', '');

    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
      config: { queryTimeoutSeconds: null },
    });
  });

  it('rejects a query timeout with a fraction of a second', async () => {
    await render();
    fillNew();
    await unfold('Options');
    type('#connection-timeout', '1.5');

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter a timeout from 1 to 86400 seconds');
    expect(commands()).toEqual([]);
  });

  it('rejects a query timeout out of range', async () => {
    await render();
    fillNew();
    await unfold('Options');
    type('#connection-timeout', '0');

    button('Save').click();
    await settle();

    expect(host.textContent).toContain('Enter a timeout from 1 to 86400 seconds');
    expect(commands()).toEqual([]);
  });

  it('tests the connection and says when it succeeded', async () => {
    await render();
    fillNew();

    button('Test Connection').click();
    await settle();

    expect(commands()).toEqual(['test_connection']);
    expect(calls.at(-1)?.args).toMatchObject({
      config: {
        name: 'Local',
        engine: 'postgres',
        host: 'localhost',
        port: 5432,
        user: 'oxbow',
        database: null,
      },
      password: 'secret',
    });
    expect(host.querySelector('.status')?.textContent).toContain('Connection succeeded.');
  });

  it('shows a failed test under the field that caused it, in plain words', async () => {
    reply = () =>
      Promise.reject({ kind: 'unreachable', message: 'connection refused', reason: 'refused' });
    await render();
    fillNew();

    button('Test Connection').click();
    await settle();

    const message = host.querySelector('ox-error-message');
    expect(message?.textContent).toContain('Nothing is listening on this port.');
    expect(message?.textContent).toContain('connection refused');
    expect(message?.previousElementSibling?.tagName).toBe('OX-FIELD-ERROR');
  });

  it('shows a rejected password under the password field', async () => {
    reply = () =>
      Promise.reject({ kind: 'authenticationFailed', message: 'password authentication failed' });
    await render();
    fillNew();

    button('Test Connection').click();
    await settle();

    const message = host.querySelector('ox-error-message');
    expect(message?.textContent).toContain('The server rejected the user name or password.');
    expect(message?.previousElementSibling?.querySelector('input')?.id).toBe('connection-password');
  });

  it('shows a missing database under the database field', async () => {
    reply = () =>
      Promise.reject({ kind: 'databaseNotFound', message: 'database "shop" does not exist' });
    await render();
    fillNew();

    button('Test Connection').click();
    await settle();

    const message = host.querySelector('ox-error-message');
    expect(message?.textContent).toContain('That database doesn’t exist.');
    expect(message?.previousElementSibling?.id).toBe('connection-database');
  });

  it('shows a login the server refuses under the user field', async () => {
    reply = () => Promise.reject({ kind: 'accessDenied', message: 'no pg_hba.conf entry' });
    await render();
    fillNew();

    button('Test Connection').click();
    await settle();

    const message = host.querySelector('ox-error-message');
    expect(message?.textContent).toContain('The server doesn’t let this user connect');
    expect(message?.previousElementSibling?.previousElementSibling?.id).toBe('connection-user');
  });

  it('clears the test result when the form changes', async () => {
    await render();
    fillNew();
    button('Test Connection').click();
    await settle();

    type('#connection-host', '127.0.0.1');
    await settle();

    expect(host.querySelector('.status')?.textContent).not.toContain('Connection succeeded.');
  });

  it('drops a test answer that arrives after another connection is chosen', async () => {
    let answer: (value: unknown) => void = () => undefined;
    reply = (cmd) => {
      if (cmd === 'test_connection') {
        return new Promise((resolve) => (answer = resolve));
      }
      return cmd === 'list_connections' ? [] : null;
    };
    await render();
    fillNew();
    button('Test Connection').click();
    await settle();

    fixture.componentRef.setInput('connection', saved);
    await settle();
    answer(null);
    await settle();

    expect(host.querySelector('.status')?.textContent ?? '').not.toContain('Connection succeeded.');
  });

  it('leaves the newly chosen connection alone when a save finishes after it', async () => {
    let answer: (value: unknown) => void = () => undefined;
    reply = (cmd) => {
      if (cmd === 'save_connection') {
        return new Promise((resolve) => (answer = resolve));
      }
      return cmd === 'list_connections' ? [] : null;
    };
    await render(saved);
    type('#connection-name', 'Edited');
    button('Save').click();
    await settle();

    fixture.componentRef.setInput('connection', null);
    await settle();
    answer(null);
    await settle();

    expect(commands()).toContain('save_connection');
    expect(savedConfigs).toEqual([]);
    expect(field('#connection-name').value).toBe('');
    expect(host.querySelector('h2')?.textContent).toBe('New Connection');
  });

  it('saves a new connection with its password and emits it', async () => {
    await render();
    fillNew();
    type('#connection-database', ' oxbow ');

    button('Save').click();
    await settle();

    const save = calls.find((call) => call.cmd === 'save_connection');
    expect(save?.args).toMatchObject({
      config: {
        name: 'Local',
        database: 'oxbow',
        tls: 'prefer',
        caFile: null,
        clientCertificate: null,
        secretRef: null,
      },
      password: 'secret',
    });
    expect(savedConfigs).toHaveLength(1);
    expect(savedConfigs[0].id).toMatch(/^[0-9a-f-]{36}$/);
  });

  it('edits a saved connection, showing its saved password and saving it back', async () => {
    reply = (cmd) => (cmd === 'connection_password' ? 'hunter2' : null);
    await render(saved);

    expect(host.querySelector('h2')?.textContent).toBe('Edit Connection');
    expect(field('#connection-name').value).toBe('Shop');
    expect(field('#connection-password').value).toBe('hunter2');
    expect(field('#connection-password').type).toBe('password');
    expect(field('#connection-ca-file').value).toBe('/etc/ca.pem');

    type('#connection-name', 'Shop (prod)');
    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'connection_password')?.args).toEqual({ id: 'c1' });
    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toEqual({
      config: { ...saved, name: 'Shop (prod)', secretRef: null },
      password: 'hunter2',
      sshSecret: null,
    });
    expect(savedConfigs[0].id).toBe('c1');
  });

  it('deletes the saved password when the field is cleared', async () => {
    reply = (cmd) => (cmd === 'connection_password' ? 'hunter2' : null);
    await render(saved);

    type('#connection-password', '');
    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
      password: '',
    });
  });

  it('names the credential store of the system it runs on', async () => {
    TestBed.configureTestingModule({ providers: [{ provide: PLATFORM, useValue: 'linux' }] });
    await render();

    expect(field('#connection-password').placeholder).toBe('Stored in your keyring');
  });

  it('keeps a saved password it could not read when the field is left empty', async () => {
    reply = (cmd) =>
      cmd === 'connection_password' ? Promise.reject({ kind: 'unavailable' }) : null;
    await render(saved);

    expect(field('#connection-password').value).toBe('');
    expect(field('#connection-password').placeholder).toBe(
      'Leave empty to keep the saved password',
    );

    button('Save').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
      password: null,
    });
  });

  it('shows why saving failed and stays open', async () => {
    reply = (cmd) => (cmd === 'save_connection' ? Promise.reject({ kind: 'unavailable' }) : []);
    await render();
    fillNew();

    button('Save').click();
    await settle();

    expect(host.querySelector('.status')?.textContent).toContain('The Keychain isn’t available.');
    expect(savedConfigs).toEqual([]);
  });

  it('has Test Connection, Save and Connect, and no Cancel', async () => {
    await render();

    const labels = Array.from(host.querySelectorAll('.actions button')).map((b) =>
      b.textContent?.trim(),
    );
    expect(labels).toEqual(['Test Connection', 'Save', 'Connect']);
  });

  it('Connect saves the connection first and then asks to connect to it', async () => {
    await render();
    fillNew();

    button('Connect').click();
    await settle();

    expect(commands()).toEqual(['save_connection']);
    expect(savedConfigs).toHaveLength(1);
    expect(connectRequests).toEqual(savedConfigs);
  });

  it('Connect does not save or connect an incomplete form', async () => {
    await render();

    button('Connect').click();
    await settle();

    expect(commands()).toEqual([]);
    expect(connectRequests).toEqual([]);
    expect(host.textContent).toContain('Enter a name for this connection.');
  });

  it('waits for a connection in progress before offering Connect again', async () => {
    await render();
    fixture.componentRef.setInput('connecting', true);
    await settle();

    expect(button('Connect').disabled).toBe(true);
  });

  it('does not put back the draft of a connection deleted while its form is open', async () => {
    await render(saved);
    type('#connection-name', 'Edited');
    await settle();
    const drafts = TestBed.inject(ConnectionDraftsService);
    expect(drafts.get('c1')?.name).toBe('Edited');

    drafts.delete('c1');
    await settle();

    expect(drafts.get('c1')).toBeUndefined();
  });

  it('starts a fresh form when another connection is chosen', async () => {
    await render(saved);
    type('#connection-name', 'Edited');

    fixture.componentRef.setInput('connection', null);
    await settle();

    expect(field('#connection-name').value).toBe('');
    expect(host.querySelector('h2')?.textContent).toBe('New Connection');
  });

  describe('SSH tunnel', () => {
    const tunneled: ConnectionConfig = {
      ...saved,
      tls: 'prefer',
      caFile: null,
      clientCertificate: null,
      ssh: {
        host: 'bastion.example.com',
        port: 2222,
        user: 'deploy',
        auth: { method: 'password' },
        secretRef: 'ssh-tunnel:c1',
      },
    };
    const toggleSsh = async () => {
      await unfold('SSH Tunnel');
      field('#connection-ssh').click();
      await settle();
    };
    const chooseAuth = async (method: string) => {
      host
        .querySelector<HTMLInputElement>(
          `ox-segmented-control[label="SSH Authentication"] input[value="${method}"]`,
        )!
        .dispatchEvent(new Event('change'));
      await settle();
    };
    const fillTunnel = () => {
      type('#connection-ssh-host', 'bastion.example.com');
      type('#connection-ssh-user', 'deploy');
    };

    it('is off by default and shows its fields only when switched on', async () => {
      await render();
      await unfold('SSH Tunnel');

      expect(field('#connection-ssh').getAttribute('role')).toBe('switch');
      expect(field('#connection-ssh').checked).toBe(false);
      expect(host.querySelector('#connection-ssh-host')).toBeNull();

      await toggleSsh();

      expect(host.querySelector('#connection-ssh-host')).not.toBeNull();
      expect(field('input[aria-label="SSH Port"]').value).toBe('22');
      expect(field('#connection-ssh-secret').type).toBe('password');
    });

    it('requires the SSH host and user only while the tunnel is on', async () => {
      await render();
      fillNew();
      await toggleSsh();

      button('Save').click();
      await settle();
      expect(host.textContent).toContain('Enter the SSH server’s host name or IP address.');
      expect(host.textContent).toContain('Enter the SSH user name.');
      expect(commands()).toEqual([]);

      await toggleSsh();
      button('Save').click();
      await settle();
      expect(commands()).toEqual(['save_connection']);
      expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
        config: { ssh: null },
        sshSecret: null,
      });
    });

    it('rejects an SSH port with a fraction', async () => {
      await render();
      fillNew();
      await toggleSsh();
      fillTunnel();
      type('input[aria-label="SSH Port"]', '22.5');

      button('Save').click();
      await settle();

      expect(host.textContent).toContain('Enter a port from 1 to 65535.');
      expect(commands()).toEqual([]);
    });

    it('saves the tunnel with its password, which goes to the Keychain separately', async () => {
      await render();
      fillNew();
      await toggleSsh();
      fillTunnel();
      type('#connection-ssh-secret', 'tunnel-pass');

      button('Save').click();
      await settle();

      expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
        config: {
          ssh: {
            host: 'bastion.example.com',
            port: 22,
            user: 'deploy',
            auth: { method: 'password' },
            secretRef: null,
          },
        },
        password: 'secret',
        sshSecret: 'tunnel-pass',
      });
    });

    it('takes a key file from the open panel and asks for its passphrase', async () => {
      reply = (cmd) => (cmd === 'plugin:dialog|open' ? '/Users/me/.ssh/id_ed25519' : null);
      await render();
      fillNew();
      await toggleSsh();
      fillTunnel();
      await chooseAuth('privateKey');

      expect(host.querySelector('label[for="connection-ssh-secret"]')?.textContent).toBe(
        'Passphrase',
      );
      field('#connection-ssh-key').parentElement!.querySelector('button')!.click();
      await vi.waitFor(() =>
        expect(field('#connection-ssh-key').value).toBe('/Users/me/.ssh/id_ed25519'),
      );
      button('Test Connection').click();
      await settle();

      expect(calls.find((call) => call.cmd === 'test_connection')?.args).toMatchObject({
        config: { ssh: { auth: { method: 'privateKey', keyFile: '/Users/me/.ssh/id_ed25519' } } },
        sshSecret: '',
      });
    });

    it('asks for no secret with ssh-agent', async () => {
      await render();
      fillNew();
      await toggleSsh();
      fillTunnel();
      await chooseAuth('agent');

      expect(host.querySelector('#connection-ssh-secret')).toBeNull();
      button('Save').click();
      await settle();

      expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
        config: { ssh: { auth: { method: 'agent' } } },
        sshSecret: null,
      });
    });

    it('shows the saved SSH password of a tunneled connection and saves it back', async () => {
      reply = (cmd) =>
        cmd === 'connection_password'
          ? 'hunter2'
          : cmd === 'connection_ssh_secret'
            ? 'tunnel'
            : null;
      await render(tunneled);
      expect(isOpen('SSH Tunnel')).toBe(true);

      expect(field('#connection-ssh').checked).toBe(true);
      expect(field('#connection-ssh-host').value).toBe('bastion.example.com');
      expect(field('#connection-ssh-secret').value).toBe('tunnel');

      button('Save').click();
      await settle();

      expect(calls.find((call) => call.cmd === 'connection_ssh_secret')?.args).toEqual({
        id: 'c1',
      });
      expect(calls.find((call) => call.cmd === 'save_connection')?.args).toMatchObject({
        config: { ssh: { host: 'bastion.example.com', port: 2222, secretRef: null } },
        sshSecret: 'tunnel',
      });
    });

    it('does not read an SSH secret for a connection without one', async () => {
      await render(saved);

      expect(commands()).not.toContain('connection_ssh_secret');
    });

    it('empties the secret when the authentication method changes', async () => {
      reply = (cmd) => (cmd === 'connection_ssh_secret' ? 'tunnel' : null);
      await render(tunneled);
      await unfold('SSH Tunnel');
      expect(field('#connection-ssh-secret').value).toBe('tunnel');

      await chooseAuth('privateKey');

      expect(field('#connection-ssh-secret').value).toBe('');
    });

    it('opens the SSH tunnel to show an SSH failure under it', async () => {
      reply = (cmd) =>
        cmd === 'test_connection'
          ? Promise.reject({
              kind: 'sshAuthFailed',
              message: 'the password for deploy was not accepted',
            })
          : null;
      await render(tunneled);

      button('Test Connection').click();
      await settle();

      const message = host.querySelector('ox-error-message');
      expect(message?.textContent).toContain('The SSH server rejected the credentials.');
      expect(message?.previousElementSibling?.querySelector('input')?.id).toBe(
        'connection-ssh-secret',
      );
    });

    it('offers to trust an unknown SSH server, then tests again', async () => {
      let trusted = false;
      reply = (cmd) => {
        if (cmd === 'trust_ssh_host_key') {
          trusted = true;
          return null;
        }
        if (cmd === 'test_connection' && !trusted) {
          return Promise.reject({
            kind: 'sshUnknownHostKey',
            host: 'bastion.example.com',
            port: 2222,
            algorithm: 'ssh-ed25519',
            fingerprint: 'SHA256:abc',
            publicKey: 'ssh-ed25519 AAAA',
          });
        }
        return null;
      };
      await render(tunneled);

      button('Test Connection').click();
      await settle();
      const prompt = host.querySelector('app-host-key-prompt');
      expect(prompt?.textContent).toContain('bastion.example.com:2222');
      expect(prompt?.textContent).toContain('ssh-ed25519 SHA256:abc');

      button('Trust and Test').click();
      await settle();

      expect(calls.find((call) => call.cmd === 'trust_ssh_host_key')?.args).toEqual({
        host: 'bastion.example.com',
        port: 2222,
        publicKey: 'ssh-ed25519 AAAA',
      });
      expect(commands().filter((cmd) => cmd === 'test_connection')).toHaveLength(2);
      expect(host.querySelector('.status')?.textContent).toContain('Connection succeeded.');
    });
  });

  describe('connection URL', () => {
    const paste = (text: string) => {
      const event = Object.assign(new Event('paste', { cancelable: true }), {
        clipboardData: { getData: () => text },
      });
      field('#connection-url').dispatchEvent(event);
      fixture.detectChanges();
    };

    it('fills the form from a pasted URL and shows it without the password', async () => {
      await render();

      paste('mysql://ana:secret@db.example.com:3307/shop?ssl-mode=REQUIRED');
      await fixture.whenStable();

      expect(field('#connection-host').value).toBe('db.example.com');
      expect(field('#connection-user').value).toBe('ana');
      expect(field('#connection-password').value).toBe('secret');
      expect(field('#connection-database').value).toBe('shop');
      expect(field('#connection-name').value).toBe('shop');
      expect(field('#connection-url').value).toBe(
        'mysql://ana@db.example.com:3307/shop?ssl-mode=REQUIRED',
      );
    });

    it('follows the other fields', async () => {
      await render();

      type('#connection-host', 'db.internal');
      type('#connection-user', 'ana');
      await fixture.whenStable();

      expect(field('#connection-url').value).toBe(
        'postgres://ana@db.internal:5432/?sslmode=prefer',
      );
    });

    it('keeps the password when a URL without one names the same server', async () => {
      await render();
      paste('postgres://ana:secret@h/shop');
      await fixture.whenStable();

      paste('postgres://ana@h/other');
      await fixture.whenStable();

      expect(field('#connection-password').value).toBe('secret');
    });

    it('never carries a password over to another server', async () => {
      await render();
      paste('postgres://ana:secret@h/shop');
      await fixture.whenStable();

      paste('postgres://ana@elsewhere/shop');
      await fixture.whenStable();

      expect(field('#connection-password').value).toBe('');
    });

    it('applies an edit when the field loses focus, and treats other pastes as edits', async () => {
      await render();
      paste('5433');
      type('#connection-url', 'postgres://ana@h:5433/shop');
      field('#connection-url').dispatchEvent(new Event('blur'));
      await fixture.whenStable();

      expect(field('#connection-host').value).toBe('h');
      expect(field('#connection-url').value).toBe('postgres://ana@h:5433/shop?sslmode=prefer');
    });

    it('starts empty on a new connection, and follows the form once it says something', async () => {
      await render();
      expect(field('#connection-url').value).toBe('');

      type('#connection-host', 'h');
      await fixture.whenStable();

      expect(field('#connection-url').value).toBe('postgres://h:5432/?sslmode=prefer');
    });

    it('goes back to following the form when emptied', async () => {
      await render();
      type('#connection-host', 'h');
      await fixture.whenStable();
      type('#connection-url', '');
      await fixture.whenStable();
      field('#connection-url').dispatchEvent(new Event('blur'));
      await fixture.whenStable();

      expect(field('#connection-url').value).toBe('postgres://h:5432/?sslmode=prefer');
      expect(host.querySelector('ox-error-message')).toBeNull();
    });

    it('keeps a name already typed', async () => {
      await render();
      type('#connection-name', 'Mine');

      paste('postgres://h/shop');
      await fixture.whenStable();

      expect(field('#connection-name').value).toBe('Mine');
    });

    it('shows the file field for a SQLite URL', async () => {
      await render();

      paste('sqlite:///data/app.db');
      await fixture.whenStable();

      expect(field('#connection-file').value).toBe('/data/app.db');
      expect(field('#connection-name').value).toBe('app.db');
    });

    it('keeps a URL it cannot read in its field, with the reason', async () => {
      await render();

      paste('mongodb://h/db');
      await fixture.whenStable();

      expect(field('#connection-url').value).toBe('mongodb://h/db');
      expect(host.textContent).toContain('can’t connect to “mongodb” URLs');
      expect(field('#connection-host').value).toBe('localhost');
    });

    it('fills from a typed URL with Enter, without saving', async () => {
      await render();
      type('#connection-url', 'postgres://ana@h/shop');
      field('#connection-url').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
      await fixture.whenStable();

      expect(field('#connection-user').value).toBe('ana');
      expect(savedConfigs).toEqual([]);
    });
  });
});
