import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { ColumnChipComponent } from './column-chip.component';
import { ChipOption } from './models/chip-option';

@Component({
  imports: [ColumnChipComponent],
  template: `<app-column-chip label="Type of price" custom [options]="options" [(value)]="type" />`,
})
class HostComponent {
  readonly options: ChipOption[] = [
    { value: 'numeric', label: 'numeric' },
    { value: 'text', label: 'text' },
  ];
  readonly type = signal('numeric');
}

describe('ColumnChipComponent', () => {
  let fixture: ComponentFixture<HostComponent>;

  const popup = (): HTMLSelectElement => fixture.nativeElement.querySelector('select');
  const field = (): HTMLInputElement | null => fixture.nativeElement.querySelector('input');
  const choose = async (value: string): Promise<void> => {
    popup().value = value;
    popup().dispatchEvent(new Event('change'));
    fixture.detectChanges();
    await fixture.whenStable();
  };

  beforeEach(async () => {
    fixture = TestBed.createComponent(HostComponent);
    fixture.detectChanges();
    await fixture.whenStable();
  });

  it('sets the value picked from its menu', async () => {
    await choose('text');

    expect(fixture.componentInstance.type()).toBe('text');
  });

  it('turns into a field on Custom…, and keeps what is typed on Enter', async () => {
    const custom = [...popup().options].find((option) => option.text === 'Custom…')!;
    await choose(custom.value);

    const input = field()!;
    expect(input.getAttribute('aria-label')).toBe('Type of price');
    input.value = 'decimal(8,2)';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    fixture.detectChanges();
    await fixture.whenStable();

    expect(fixture.componentInstance.type()).toBe('decimal(8,2)');
    expect(field()).toBeNull();
    expect(popup().options[0].text).toBe('decimal(8,2)');
    expect(popup().value).toBe('decimal(8,2)');
  });

  it('puts the chip back as it was on Esc, without letting the sheet close', async () => {
    const custom = [...popup().options].find((option) => option.text === 'Custom…')!;
    await choose(custom.value);

    const input = field()!;
    input.value = 'whatever';
    const escape = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
    input.dispatchEvent(escape);
    fixture.detectChanges();
    await fixture.whenStable();

    expect(escape.defaultPrevented).toBe(true);
    expect(fixture.componentInstance.type()).toBe('numeric');
    expect(field()).toBeNull();
  });
});
