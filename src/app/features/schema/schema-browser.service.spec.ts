import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { SchemaBrowserService } from '@schema/schema-browser.service';

describe('SchemaBrowserService', () => {
  beforeEach(() => {
    mockIPC((cmd) => (cmd === 'load_schema' ? { schemas: [] } : null));
    TestBed.configureTestingModule({ providers: [SchemaBrowserService] });
  });

  afterEach(() => clearMocks());

  it('forgets the selected table when the session changes', () => {
    const browser = TestBed.inject(SchemaBrowserService);
    const sessionId = signal('session-1');
    browser.bind(sessionId, signal(''));
    browser.selectedId.set('public.orders');

    sessionId.set('session-2');

    expect(browser.selectedId()).toBeNull();
  });
});
