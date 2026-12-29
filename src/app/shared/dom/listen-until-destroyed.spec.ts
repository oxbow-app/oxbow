import { DestroyRef, EnvironmentInjector, createEnvironmentInjector } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { listenUntilDestroyed } from './listen-until-destroyed';

describe('listenUntilDestroyed', () => {
  function ownInjector(): EnvironmentInjector {
    return createEnvironmentInjector([], TestBed.inject(EnvironmentInjector));
  }

  it('calls the handler until its owner is destroyed', () => {
    const injector = ownInjector();
    let calls = 0;
    injector.runInContext(() => listenUntilDestroyed(document, 'keydown', () => calls++));

    document.dispatchEvent(new KeyboardEvent('keydown'));
    injector.destroy();
    document.dispatchEvent(new KeyboardEvent('keydown'));

    expect(calls).toBe(1);
  });

  it('takes the DestroyRef to use outside an injection context', () => {
    const injector = ownInjector();
    let calls = 0;
    listenUntilDestroyed(window, 'focus', () => calls++, {
      destroyRef: injector.get(DestroyRef),
    });

    window.dispatchEvent(new FocusEvent('focus'));
    injector.destroy();
    window.dispatchEvent(new FocusEvent('focus'));

    expect(calls).toBe(1);
  });

  it('refuses to listen with nothing to end it', () => {
    expect(() => listenUntilDestroyed(document, 'keydown', () => undefined)).toThrow();
  });
});
