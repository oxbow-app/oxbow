import { DOCUMENT, DestroyRef, Injector, Service, effect, inject } from '@angular/core';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { PLATFORM } from '@shared/platform/platform.token';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { StoredPreference } from '@shared/preferences/stored-preference';
import { storedNumber } from '@shared/preferences/stored-number';
import { ZOOM_LEVELS } from './zoom-levels';
import { ZoomStep } from './zoom-step';
import { zoomShortcutFor } from './zoom-shortcut-for';

/**
 * How big the whole interface is drawn, the same in every window: View > Zoom In, Zoom Out and Actual Size, their
 * shortcuts, and Settings > General. The webview scales everything, so layouts stay as they are, only larger.
 */
@Service()
export class ZoomService {
  private readonly windows = inject(WindowIpcService);
  private readonly injector = inject(Injector);
  private readonly document = inject(DOCUMENT);
  private readonly destroyRef = inject(DestroyRef);
  private readonly preference = new StoredPreference('oxbow.zoom', storedNumber(ZOOM_LEVELS, 1));

  /** The scale factor, 1 for actual size. */
  readonly zoom = this.preference.value;

  constructor() {
    effect(() => {
      const zoom = this.zoom();
      void this.windows.setZoom(zoom).catch(() => undefined);
    });
  }

  /**
   * Handles the zoom keys in this window on Windows and Linux, where the ≡ menu registers no shortcuts. On macOS the
   * menu bar takes them in every window. Call once per window.
   */
  start(): void {
    // Read here, not on creation: the native menus read the zoom too, and need no platform for it.
    const platform = this.injector.get(PLATFORM);
    if (platform === 'macos') {
      return;
    }
    const onKeydown = (event: KeyboardEvent): void => {
      const step = zoomShortcutFor(event, platform);
      if (step !== null) {
        event.preventDefault();
        this.step(step);
      }
    };
    listenUntilDestroyed(this.document, 'keydown', onKeydown, { destroyRef: this.destroyRef });
  }

  set(zoom: number): void {
    this.preference.set(zoom);
  }

  /** Moves to the next level up or down, or back to actual size; past the last level nothing changes. */
  step(step: ZoomStep): void {
    if (step === 'actualSize') {
      this.set(1);
      return;
    }
    const current = this.zoom();
    const next =
      step === 'zoomIn'
        ? ZOOM_LEVELS.find((level) => level > current)
        : [...ZOOM_LEVELS].reverse().find((level) => level < current);
    if (next !== undefined) {
      this.set(next);
    }
  }
}
