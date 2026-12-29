import { ComponentFixture, TestBed } from '@angular/core/testing';
import { ParameterEntry } from '@query-parameters/models/parameter-entry';
import { ParametersPanelComponent } from './parameters-panel.component';

describe('ParametersPanelComponent', () => {
  let fixture: ComponentFixture<ParametersPanelComponent>;
  let ran: ParameterEntry[][];

  const element = (): HTMLElement => fixture.nativeElement as HTMLElement;
  const inputs = (): HTMLInputElement[] => [...element().querySelectorAll('input')];
  const submit = async (): Promise<void> => {
    element()
      .querySelector('form')
      ?.dispatchEvent(new Event('submit', { cancelable: true }));
    await fixture.whenStable();
  };

  beforeEach(async () => {
    ran = [];
    fixture = TestBed.createComponent(ParametersPanelComponent);
    fixture.componentRef.setInput('names', ['id', '1']);
    fixture.componentRef.setInput(
      'remembered',
      new Map([['id', { name: 'id', type: 'number', value: '7' } satisfies ParameterEntry]]),
    );
    fixture.componentInstance.run.subscribe((entries) => ran.push(entries));
    await fixture.whenStable();
  });

  it('lists each parameter as written, starting from the values the tab used last', () => {
    const labels = [...element().querySelectorAll('label')].map((label) =>
      label.textContent?.trim(),
    );

    expect(labels).toEqual([':id', '?1']);
    expect(inputs().map((input) => input.value)).toEqual(['7', '']);
  });

  it('runs with the values typed', async () => {
    inputs()[1].value = 'abc';
    inputs()[1].dispatchEvent(new Event('input'));

    await submit();

    expect(ran).toEqual([
      [
        { name: 'id', type: 'number', value: '7' },
        { name: '1', type: 'text', value: 'abc' },
      ],
    ]);
  });

  it('does not run while a number is not one, and says why', async () => {
    inputs()[0].value = 'seven';
    inputs()[0].dispatchEvent(new Event('input'));

    await submit();
    fixture.detectChanges();

    expect(ran).toEqual([]);
    expect(element().textContent).toContain('Enter a number, or send it as text.');
  });
});
