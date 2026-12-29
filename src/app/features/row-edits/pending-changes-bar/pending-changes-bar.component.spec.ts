import { ComponentFixture, TestBed } from '@angular/core/testing';
import { PendingChangesBarComponent } from './pending-changes-bar.component';

describe('PendingChangesBarComponent', () => {
  let fixture: ComponentFixture<PendingChangesBarComponent>;
  let element: HTMLElement;

  beforeEach(async () => {
    fixture = TestBed.createComponent(PendingChangesBarComponent);
    fixture.componentRef.setInput('count', 3);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const buttons = () => [...element.querySelectorAll<HTMLButtonElement>('button')];

  it('counts the changes', async () => {
    expect(element.querySelector('.count')!.textContent).toBe('3 changes');
    fixture.componentRef.setInput('count', 1);
    await fixture.whenStable();
    expect(element.querySelector('.count')!.textContent).toBe('1 change');
  });

  it('counts rows changed when it counts rows', async () => {
    fixture.componentRef.setInput('counting', 'rows');
    await fixture.whenStable();
    expect(element.querySelector('.count')!.textContent).toBe('3 rows changed');
    fixture.componentRef.setInput('count', 1);
    await fixture.whenStable();
    expect(element.querySelector('.count')!.textContent).toBe('1 row changed');
  });

  it('emits Discard and Save', () => {
    const events: string[] = [];
    fixture.componentInstance.discard.subscribe(() => events.push('discard'));
    fixture.componentInstance.save.subscribe(() => events.push('save'));
    buttons()[0].click();
    buttons()[1].click();
    expect(buttons().map((button) => button.textContent!.trim())).toEqual(['Discard', 'Save']);
    expect(events).toEqual(['discard', 'save']);
  });

  it('shows every statement Save would run with Preview SQL', async () => {
    let loads = 0;
    fixture.componentRef.setInput('sql', {
      engine: 'postgres',
      load: () => {
        loads++;
        return Promise.resolve('S0;\nS1;');
      },
    });
    await fixture.whenStable();
    expect(buttons().map((button) => button.textContent!.trim())).toEqual([
      'Preview SQL',
      'Discard',
      'Save',
    ]);
    expect(loads).toBe(0);

    const panel = element.querySelector('.panel')!;
    panel.dispatchEvent(Object.assign(new Event('toggle'), { newState: 'open' }));
    await fixture.whenStable();
    expect(loads).toBe(1);
    expect(panel.querySelector('app-sql-preview ox-sql-viewer')).not.toBeNull();
    expect(
      fixture.debugElement.query((node) => node.name === 'app-sql-preview').componentInstance.sql(),
    ).toBe('S0;\nS1;');
  });

  it('says why Preview SQL has nothing to show when the backend refuses', async () => {
    fixture.componentRef.setInput('sql', {
      engine: 'mySql',
      load: () =>
        Promise.reject({ kind: 'invalidChange', index: 0, error: { kind: 'missingKey' } }),
    });
    await fixture.whenStable();
    const panel = element.querySelector('.panel')!;
    panel.dispatchEvent(Object.assign(new Event('toggle'), { newState: 'open' }));
    await fixture.whenStable();
    expect(panel.querySelector('.message')!.textContent).toBe(
      'Change 1 can’t be saved. Nothing was committed.',
    );
  });

  it('says nothing runs when the script is empty', async () => {
    fixture.componentRef.setInput('sql', { engine: 'postgres', load: () => Promise.resolve('') });
    await fixture.whenStable();
    const panel = element.querySelector('.panel')!;
    panel.dispatchEvent(Object.assign(new Event('toggle'), { newState: 'open' }));
    await fixture.whenStable();
    expect(panel.querySelector('.message')!.textContent).toBe('No change to run.');
  });

  it('names the action as its owner asks', async () => {
    fixture.componentRef.setInput('actionLabel', 'Apply');
    fixture.componentRef.setInput('busyLabel', 'Applying…');
    await fixture.whenStable();
    expect(buttons()[1].textContent!.trim()).toBe('Apply');
    fixture.componentRef.setInput('saving', true);
    await fixture.whenStable();
    expect(buttons()[1].textContent!.trim()).toBe('Applying…');
  });

  it('disables both buttons while saving', async () => {
    fixture.componentRef.setInput('saving', true);
    await fixture.whenStable();
    expect(buttons().every((button) => button.disabled)).toBe(true);
    expect(buttons()[1].textContent!.trim()).toBe('Saving…');
  });
});
