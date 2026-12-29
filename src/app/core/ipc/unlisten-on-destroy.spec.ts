import { DestroyRef, EnvironmentInjector, createEnvironmentInjector } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { unlistenOnDestroy } from './unlisten-on-destroy';

describe('unlistenOnDestroy', () => {
  function ownInjector(): EnvironmentInjector {
    return createEnvironmentInjector([], TestBed.inject(EnvironmentInjector));
  }

  it('stops the subscription when its owner is destroyed', async () => {
    const injector = ownInjector();
    const off = vi.fn();
    injector.runInContext(() => unlistenOnDestroy(Promise.resolve(off)));
    await Promise.resolve();

    expect(off).not.toHaveBeenCalled();
    injector.destroy();
    expect(off).toHaveBeenCalledTimes(1);
  });

  it('stops a subscription that resolves after its owner is gone', async () => {
    const injector = ownInjector();
    const off = vi.fn();
    let resolve!: (stop: () => void) => void;
    unlistenOnDestroy(new Promise((done) => (resolve = done)), injector.get(DestroyRef));

    injector.destroy();
    resolve(off);
    await Promise.resolve();
    await Promise.resolve();

    expect(off).toHaveBeenCalledTimes(1);
  });

  it('ignores a subscription that failed', async () => {
    const injector = ownInjector();
    injector.runInContext(() => unlistenOnDestroy(Promise.reject(new Error('no backend'))));
    await Promise.resolve();

    expect(() => injector.destroy()).not.toThrow();
  });
});
