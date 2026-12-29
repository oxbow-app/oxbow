import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { WidthHandleDirective } from '@shared/width-handle/width-handle.directive';

@Component({
  imports: [WidthHandleDirective],
  template: `<div oxWidthHandle [(width)]="width" [min]="220" [max]="480" [initial]="280"></div>`,
})
class Host {
  readonly width = signal(300);
}

@Component({
  imports: [WidthHandleDirective],
  template: `
    <div #pane [style.--sidebar-width.px]="width()">
      <div oxWidthHandle [(width)]="width" [liveTarget]="pane"></div>
    </div>
  `,
})
class LiveHost {
  readonly width = signal(300);
}

@Component({
  imports: [WidthHandleDirective],
  template: `
    <div style="width: 300px">
      <div oxWidthHandle edge="start" [(width)]="width"></div>
    </div>
  `,
})
class StartEdgeHost {
  readonly width = signal(300);
}

describe('WidthHandleDirective', () => {
  it('ends a drag at the width it ends on, also when that is where it started', async () => {
    const fixture = TestBed.createComponent(LiveHost);
    await fixture.whenStable();
    const handle: HTMLElement = fixture.nativeElement.querySelector('[oxWidthHandle]');
    const pane = handle.parentElement!;
    handle.setPointerCapture = () => undefined;
    handle.releasePointerCapture = () => undefined;
    const left = pane.getBoundingClientRect().left;
    const pointer = (type: string, x: number) =>
      handle.dispatchEvent(
        new PointerEvent(type, { button: 0, clientX: left + x, pointerId: 1, bubbles: true }),
      );

    pointer('pointerdown', 300);
    pointer('pointermove', 360);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(pane.style.getPropertyValue('--sidebar-width')).toBe('360px');
    pointer('pointermove', 300);
    pointer('pointerup', 300);
    await fixture.whenStable();

    expect(fixture.componentInstance.width()).toBe(300);
    expect(pane.style.getPropertyValue('--sidebar-width')).toBe('300px');
  });

  async function render() {
    const fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
    const handle: HTMLElement = fixture.nativeElement.querySelector('[oxWidthHandle]');
    const key = async (key: string) => {
      handle.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
      await fixture.whenStable();
    };
    return { fixture, handle, key };
  }

  it('is a vertical separator that reports its width', async () => {
    const { handle } = await render();

    expect(handle.getAttribute('role')).toBe('separator');
    expect(handle.getAttribute('aria-orientation')).toBe('vertical');
    expect(handle.getAttribute('aria-valuenow')).toBe('300');
    expect(handle.getAttribute('aria-valuemin')).toBe('220');
    expect(handle.getAttribute('aria-valuemax')).toBe('480');
  });

  it('moves with the arrow keys and stays within its bounds', async () => {
    const { fixture, key } = await render();

    await key('ArrowRight');
    expect(fixture.componentInstance.width()).toBe(316);
    await key('ArrowLeft');
    await key('ArrowLeft');
    expect(fixture.componentInstance.width()).toBe(284);

    fixture.componentInstance.width.set(470);
    await fixture.whenStable();
    await key('ArrowRight');
    expect(fixture.componentInstance.width()).toBe(480);
    fixture.componentInstance.width.set(225);
    await fixture.whenStable();
    await key('ArrowLeft');
    expect(fixture.componentInstance.width()).toBe(220);
  });

  it('goes back to its initial width on double-click', async () => {
    const { fixture, handle } = await render();

    handle.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await fixture.whenStable();

    expect(fixture.componentInstance.width()).toBe(280);
  });

  it('on the start edge, grows as it moves left, by pointer and by key', async () => {
    const fixture = TestBed.createComponent(StartEdgeHost);
    await fixture.whenStable();
    const handle: HTMLElement = fixture.nativeElement.querySelector('[oxWidthHandle]');
    handle.setPointerCapture = () => undefined;
    handle.releasePointerCapture = () => undefined;
    const right = handle.parentElement!.getBoundingClientRect().right;
    const pointer = (type: string, x: number) =>
      handle.dispatchEvent(
        new PointerEvent(type, { button: 0, clientX: x, pointerId: 1, bubbles: true }),
      );

    pointer('pointerdown', right - 300);
    pointer('pointermove', right - 360);
    pointer('pointerup', right - 360);
    await fixture.whenStable();
    expect(fixture.componentInstance.width()).toBe(360);

    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    await fixture.whenStable();
    expect(fixture.componentInstance.width()).toBe(376);
  });
});
