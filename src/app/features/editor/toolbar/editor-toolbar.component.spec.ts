import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { EditorToolbarComponent } from './editor-toolbar.component';

@Component({
  imports: [EditorToolbarComponent],
  template: `<ox-editor-toolbar
    [running]="running()"
    [canStop]="canStop()"
    [empty]="empty()"
    (format)="events.push('format')"
    (run)="events.push('run')"
    (runAll)="events.push('runAll')"
    (stop)="events.push('stop')"
    ><span class="crumb">shop_dev</span></ox-editor-toolbar
  >`,
})
class Host {
  readonly running = signal(false);
  readonly canStop = signal(false);
  readonly empty = signal(false);
  readonly events: string[] = [];
}

describe('EditorToolbarComponent', () => {
  let fixture: ComponentFixture<Host>;

  function button(label: string): HTMLButtonElement {
    const buttons = Array.from<HTMLButtonElement>(fixture.nativeElement.querySelectorAll('button'));
    return buttons.find((candidate) => candidate.textContent?.includes(label))!;
  }

  beforeEach(async () => {
    fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
  });

  it('emits run, runAll and stop', async () => {
    fixture.componentInstance.running.set(false);
    button('Run All').click();
    button('Run ⌘↵').click();
    fixture.componentInstance.running.set(true);
    fixture.componentInstance.canStop.set(true);
    await fixture.whenStable();
    button('Stop').click();

    expect(fixture.componentInstance.events).toEqual(['runAll', 'run', 'stop']);
  });

  it('shows the keyboard hints', () => {
    expect(button('Run All').textContent).toContain('⇧⌘↵');
    expect(button('Stop').textContent).toContain('⌘.');
  });

  it('only allows Stop while something can stop, and running only while nothing runs', async () => {
    expect(button('Stop').disabled).toBe(true);
    expect(button('Run All').disabled).toBe(false);

    fixture.componentInstance.running.set(true);
    fixture.componentInstance.canStop.set(true);
    await fixture.whenStable();

    expect(button('Stop').disabled).toBe(false);
    expect(button('Run All').disabled).toBe(true);
    expect(button('Run ⌘↵').disabled).toBe(true);
  });

  it('allows Stop during a fetch past the row cap, while Run stays available', async () => {
    fixture.componentInstance.canStop.set(true);
    await fixture.whenStable();

    expect(button('Stop').disabled).toBe(false);
    expect(button('Run ⌘↵').disabled).toBe(false);
  });

  it('disables running an empty script', async () => {
    fixture.componentInstance.empty.set(true);
    await fixture.whenStable();

    expect(button('Run ⌘↵').disabled).toBe(true);
  });

  it('projects content into the start slot', () => {
    expect(fixture.nativeElement.querySelector('.start .crumb')?.textContent).toBe('shop_dev');
  });

  it('formats from a button that names its shortcut in a tooltip', () => {
    const format = fixture.nativeElement.querySelector(
      'button[aria-label="Format SQL"]',
    ) as HTMLButtonElement;

    format.click();

    expect(fixture.componentInstance.events).toEqual(['format']);
    expect(format.title).toBe('Format SQL (⌥⇧F)');
  });

  it('disables Format when there is nothing to format', async () => {
    fixture.componentInstance.empty.set(true);
    await fixture.whenStable();

    expect(fixture.nativeElement.querySelector('button[aria-label="Format SQL"]').disabled).toBe(
      true,
    );
  });
});
