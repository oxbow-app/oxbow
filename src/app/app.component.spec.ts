import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { AppComponent } from './app.component';

describe('AppComponent', () => {
  const settle = async (fixture: { whenStable(): Promise<unknown> }) => {
    for (let round = 0; round < 3; round++) {
      await fixture.whenStable();
      await new Promise((resolve) => setTimeout(resolve));
    }
  };

  afterEach(() => clearMocks());

  it('renders an explained error, not a blank page, in a plain browser without the backend', async () => {
    const fixture = TestBed.createComponent(AppComponent);
    await settle(fixture);

    const text = (fixture.nativeElement as HTMLElement).textContent ?? '';
    expect(text).toContain('Connections');
    expect(text).toContain('Oxbow is open in a browser');
    expect(text).toContain('Try Again');
  });

  it('switches to the window shell once connected, and back on disconnect', async () => {
    mockIPC((cmd) => {
      switch (cmd) {
        case 'list_connections':
          return [
            {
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
            },
          ];
        case 'open_session':
          return 'session-1';
        case 'session_time_zone':
          return 'UTC';
        case 'load_schema':
          return { schemas: [] };
        default:
          return null;
      }
    });
    const fixture = TestBed.createComponent(AppComponent);
    const host = fixture.nativeElement as HTMLElement;
    await settle(fixture);

    Array.from(host.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'Connect')
      ?.click();
    await settle(fixture);

    expect(host.querySelector('app-window-shell')).not.toBeNull();
    expect(host.querySelector('[role="tab"]')).toBeNull();
    expect(host.querySelector('app-no-tabs')?.textContent).toContain('No Open Tabs');
    expect(host.querySelector('app-status-bar')?.textContent).toContain('UTC');

    host.querySelector<HTMLButtonElement>('[aria-label="Disconnect"]')?.click();
    await settle(fixture);

    expect(host.querySelector('app-connections-home')).not.toBeNull();
  });

  it('creates a saved query from the tab bar "+" and from the empty state, listed in the sidebar at once', async () => {
    const created: unknown[] = [];
    mockIPC((cmd, args) => {
      switch (cmd) {
        case 'list_connections':
          return [
            {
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
            },
          ];
        case 'open_session':
          return 'session-1';
        case 'load_schema':
          return { schemas: [] };
        case 'save_query': {
          created.push(args);
          const { name, sql } = args as { name: string; sql: string };
          return {
            id: `q${created.length}`,
            connectionId: 'c1',
            name,
            sql,
            updatedAtMs: 1,
            folderId: null,
          };
        }
        case 'list_saved_queries':
          return [];
        default:
          return null;
      }
    });
    const fixture = TestBed.createComponent(AppComponent);
    const host = fixture.nativeElement as HTMLElement;
    await settle(fixture);
    Array.from(host.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'Connect')
      ?.click();
    await settle(fixture);

    host.querySelector<HTMLButtonElement>('app-no-tabs button')?.click();
    await vi.waitFor(() => expect(created).toHaveLength(1));
    await settle(fixture);
    host.querySelector<HTMLButtonElement>('[aria-label="New Query Tab"]')?.click();
    await vi.waitFor(() => expect(created).toHaveLength(2));

    await vi.waitFor(() => {
      fixture.detectChanges();
      const titles = (selector: string) =>
        Array.from(host.querySelectorAll(selector)).map((element) => element.textContent?.trim());
      expect(titles('[role="tab"] .title')).toEqual(['Untitled Query', 'Untitled Query 2']);
      expect(titles('app-saved-query-list [data-query-id] .label')).toEqual([
        'Untitled Query 2',
        'Untitled Query',
      ]);
    });
    expect(host.querySelector('app-saved-query-list input')).toBeNull();
  });

  it('marks the window inactive while it is not focused', async () => {
    const fixture = TestBed.createComponent(AppComponent);
    await settle(fixture);

    window.dispatchEvent(new Event('blur'));
    expect(document.documentElement.hasAttribute('data-window-inactive')).toBe(true);

    window.dispatchEvent(new Event('focus'));
    expect(document.documentElement.hasAttribute('data-window-inactive')).toBe(false);
  });
});
