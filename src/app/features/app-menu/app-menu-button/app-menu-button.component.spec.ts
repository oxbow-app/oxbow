import { signal } from '@angular/core';
import { MenuAction } from '@core/ipc/app/menu-action';
import { MenuActionsService } from '@app-menu/menu-actions.service';
import { TestBed } from '@angular/core/testing';
import { MenuIpcService } from '@core/ipc/app/menu-ipc.service';
import { AppMenuButtonComponent } from './app-menu-button.component';

describe('AppMenuButtonComponent', () => {
  const enabledActions = signal<readonly MenuAction[]>(['quit', 'checkForUpdates']);
  let openAppMenu: ReturnType<typeof vi.fn>;

  beforeEach(async () => {
    enabledActions.set(['quit', 'checkForUpdates']);
    openAppMenu = vi.fn().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [
        { provide: MenuIpcService, useValue: { openAppMenu } },
        { provide: MenuActionsService, useValue: { enabledActions } },
      ],
    });
    await TestBed.createComponent(AppMenuButtonComponent).whenStable();
  });

  const key = (type: 'keydown' | 'keyup', init: KeyboardEventInit): void => {
    document.dispatchEvent(new KeyboardEvent(type, { bubbles: true, cancelable: true, ...init }));
  };

  it('leaves the default of a mousedown anywhere alone, so inputs take focus under the pointer', () => {
    const mousedown = new MouseEvent('mousedown', { bubbles: true, cancelable: true });

    document.body.dispatchEvent(mousedown);

    expect(mousedown.defaultPrevented).toBe(false);
  });

  it('opens the menu when Alt is pressed and released alone', () => {
    key('keydown', { key: 'Alt' });
    key('keyup', { key: 'Alt' });

    expect(openAppMenu).toHaveBeenCalledTimes(1);
  });

  it('takes a fresh availability snapshot every time the menu opens', () => {
    key('keydown', { key: 'Alt' });
    key('keyup', { key: 'Alt' });
    expect(openAppMenu).toHaveBeenLastCalledWith(0, 0, ['quit', 'checkForUpdates']);
    enabledActions.set(['quit', 'checkForUpdates', 'transpose']);
    key('keydown', { key: 'Alt' });
    key('keyup', { key: 'Alt' });
    expect(openAppMenu).toHaveBeenLastCalledWith(0, 0, ['quit', 'checkForUpdates', 'transpose']);
  });

  it('does not open the menu when a click comes between Alt down and up', () => {
    key('keydown', { key: 'Alt' });
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    key('keyup', { key: 'Alt' });

    expect(openAppMenu).not.toHaveBeenCalled();
  });
});
