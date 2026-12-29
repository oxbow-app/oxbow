import { TestBed } from '@angular/core/testing';
import { SegmentedControlComponent } from './segmented-control.component';

describe('SegmentedControlComponent', () => {
  const create = () => {
    const fixture = TestBed.createComponent(SegmentedControlComponent<'contains' | 'exact'>);
    fixture.componentRef.setInput('label', 'Match');
    fixture.componentRef.setInput('segments', [
      { value: 'contains', label: 'Contains' },
      { value: 'exact', label: 'Exact' },
    ]);
    fixture.componentRef.setInput('value', 'contains');
    fixture.detectChanges();
    return fixture;
  };

  it('does not take the focus on a press, so the field being typed in keeps it', () => {
    const fixture = create();
    const press = new MouseEvent('mousedown', { bubbles: true, cancelable: true });

    fixture.nativeElement.querySelector('label').dispatchEvent(press);

    expect(press.defaultPrevented).toBe(true);
  });

  it('still picks the clicked segment', () => {
    const fixture = create();

    fixture.nativeElement.querySelectorAll('input')[1].click();
    fixture.detectChanges();

    expect(fixture.componentInstance.value()).toBe('exact');
  });
});
