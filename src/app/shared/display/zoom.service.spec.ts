import { TestBed } from '@angular/core/testing';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { PLATFORM } from '@shared/platform/platform.token';
import { ZoomService } from '@shared/display/zoom.service';
import { zoomShortcutFor } from '@shared/display/zoom-shortcut-for';

describe('ZoomService', () => {
  let setZoom: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    localStorage.removeItem('oxbow.zoom');
    setZoom = vi.fn().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [
        { provide: WindowIpcService, useValue: { setZoom } },
        { provide: PLATFORM, useValue: 'windows' },
      ],
    });
  });

  afterEach(() => localStorage.removeItem('oxbow.zoom'));

  it('steps through the levels, stops at the ends and goes back to actual size', () => {
    const zoom = TestBed.inject(ZoomService);
    expect(zoom.zoom()).toBe(1);

    zoom.step('zoomIn');
    zoom.step('zoomIn');
    expect(zoom.zoom()).toBe(1.25);
    for (let step = 0; step < 10; step++) {
      zoom.step('zoomOut');
    }
    expect(zoom.zoom()).toBe(0.75);
    zoom.step('actualSize');
    expect(zoom.zoom()).toBe(1);
  });

  it('keeps the level for the next start and draws the window at it', () => {
    TestBed.inject(ZoomService).set(1.5);
    TestBed.tick();

    expect(localStorage.getItem('oxbow.zoom')).toBe('1.5');
    expect(setZoom).toHaveBeenLastCalledWith(1.5);
  });

  it('ignores a stored level it does not offer', () => {
    localStorage.setItem('oxbow.zoom', '7');

    expect(TestBed.inject(ZoomService).zoom()).toBe(1);
  });

  it('handles the zoom keys itself on Windows and Linux', () => {
    const zoom = TestBed.inject(ZoomService);
    zoom.start();

    const event = new KeyboardEvent('keydown', { key: '=', ctrlKey: true, cancelable: true });
    document.dispatchEvent(event);

    expect(zoom.zoom()).toBe(1.1);
    expect(event.defaultPrevented).toBe(true);
  });
});

describe('zoomShortcutFor', () => {
  const key = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);

  it('reads ⌘= and ⌘+ as zoom in, ⌘- as zoom out and ⌘0 as actual size on macOS', () => {
    expect(zoomShortcutFor(key({ key: '=', metaKey: true }), 'macos')).toBe('zoomIn');
    expect(zoomShortcutFor(key({ key: '+', metaKey: true, shiftKey: true }), 'macos')).toBe(
      'zoomIn',
    );
    expect(zoomShortcutFor(key({ key: '-', metaKey: true }), 'macos')).toBe('zoomOut');
    expect(zoomShortcutFor(key({ key: '0', metaKey: true }), 'macos')).toBe('actualSize');
  });

  it('uses Ctrl on Windows and Linux, and no other modifier', () => {
    expect(zoomShortcutFor(key({ key: '-', ctrlKey: true }), 'linux')).toBe('zoomOut');
    expect(zoomShortcutFor(key({ key: '-', metaKey: true }), 'windows')).toBeNull();
    expect(zoomShortcutFor(key({ key: '0', ctrlKey: true, altKey: true }), 'windows')).toBeNull();
    expect(zoomShortcutFor(key({ key: '0' }), 'windows')).toBeNull();
  });
});
