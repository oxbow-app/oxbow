import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { MenuIpcService } from '@core/ipc/app/menu-ipc.service';
import { PAGE_ZOOM } from '@core/ipc/app/page-zoom.token';

describe('MenuIpcService', () => {
  afterEach(() => clearMocks());

  it('sends the current enabled actions with the popup position', async () => {
    const invoke = vi.fn().mockResolvedValue(undefined);
    mockIPC(invoke);
    await TestBed.inject(MenuIpcService).openAppMenu(12, 48, ['newTab', 'transpose']);
    expect(invoke).toHaveBeenCalledWith('open_app_menu', {
      x: 12,
      y: 48,
      enabledActions: ['newTab', 'transpose'],
    });
  });

  it('places the popup in window pixels at the page zoom', async () => {
    TestBed.configureTestingModule({ providers: [{ provide: PAGE_ZOOM, useValue: () => 2 }] });
    const invoke = vi.fn().mockResolvedValue(undefined);
    mockIPC(invoke);
    await TestBed.inject(MenuIpcService).openAppMenu(12, 48, []);
    expect(invoke).toHaveBeenCalledWith('open_app_menu', { x: 24, y: 96, enabledActions: [] });
  });
});
