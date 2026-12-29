import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SplitHandleDirective } from '@shared/split-handle/split-handle.directive';

@Component({
  imports: [SplitHandleDirective],
  template: `<div><div oxSplitHandle [(fraction)]="fraction"></div></div>`,
})
class Host {
  readonly fraction = signal(0.5);
}

describe('SplitHandleDirective', () => {
  it('measures the parent once and sets the fraction once per frame, then where the drag ends', async () => {
    const fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
    const handle: HTMLElement = fixture.nativeElement.querySelector('[oxSplitHandle]');
    const parent = handle.parentElement!;
    handle.setPointerCapture = () => undefined;
    handle.releasePointerCapture = () => undefined;
    const measure = vi
      .spyOn(parent, 'getBoundingClientRect')
      .mockReturnValue(new DOMRect(0, 100, 400, 1000));
    const pointer = (type: string, y: number) =>
      handle.dispatchEvent(new PointerEvent(type, { button: 0, clientY: y, pointerId: 1 }));

    pointer('pointerdown', 600);
    pointer('pointermove', 400);
    pointer('pointermove', 500);
    expect(fixture.componentInstance.fraction()).toBe(0.5);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(fixture.componentInstance.fraction()).toBe(0.4);

    pointer('pointermove', 700);
    pointer('pointerup', 700);
    expect(fixture.componentInstance.fraction()).toBe(0.6);
    expect(measure).toHaveBeenCalledTimes(1);
  });
});
