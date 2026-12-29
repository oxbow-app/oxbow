import { DOCUMENT } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { ContextMenusService } from '@shared/context-menu/context-menus.service';

describe('ContextMenusService', () => {
  let popup: ReturnType<typeof vi.fn<(items: readonly NativeMenuItem[]) => Promise<void>>>;
  let root: HTMLElement;

  beforeEach(() => {
    popup = vi.fn(async () => undefined);
    TestBed.configureTestingModule({
      providers: [{ provide: NativeMenuIpcService, useValue: { popup } }],
    });
    TestBed.inject(ContextMenusService).listen();
    root = TestBed.inject(DOCUMENT).body.appendChild(document.createElement('div'));
    root.innerHTML =
      '<input id="text"><input id="box" type="checkbox"><p id="plain">Rows</p><div id="own"></div>';
  });

  afterEach(() => root.remove());

  const rightClick = (id: string) => {
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    root.querySelector(`#${id}`)!.dispatchEvent(event);
    return event;
  };

  it('gives a text field the short edit menu instead of WebKit’s', () => {
    expect(rightClick('text').defaultPrevented).toBe(true);

    const commands = popup.mock.lastCall![0].map((item) =>
      item.kind === 'edit' ? item.command : item.kind,
    );
    expect(commands).toEqual([
      'Undo',
      'Redo',
      'separator',
      'Cut',
      'Copy',
      'Paste',
      'separator',
      'SelectAll',
    ]);
  });

  it('shows no menu elsewhere, a checkbox included, instead of Reload and Inspect Element', () => {
    expect(rightClick('plain').defaultPrevented).toBe(true);
    expect(rightClick('box').defaultPrevented).toBe(true);
    expect(popup).not.toHaveBeenCalled();
  });

  it('leaves alone a right-click a component already answered with its own menu', () => {
    root.querySelector('#own')!.addEventListener('contextmenu', (event) => event.preventDefault());

    rightClick('own');

    expect(popup).not.toHaveBeenCalled();
  });
});
