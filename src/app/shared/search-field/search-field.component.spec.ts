import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SearchFieldComponent } from '@shared/search-field/search-field.component';

@Component({
  imports: [SearchFieldComponent],
  template: `<ox-search-field label="Search" shortcut="⌘F" [(value)]="query" />`,
})
class Host {
  readonly query = signal('');
}

describe('SearchFieldComponent', () => {
  async function render() {
    const fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
    const element: HTMLElement = fixture.nativeElement;
    const input = element.querySelector('input')!;
    const clear = () => element.querySelector<HTMLButtonElement>('button.clear');
    return { fixture, element, input, clear };
  }

  it('shows the shortcut while empty and a clear button once it holds text', async () => {
    const { fixture, element, input, clear } = await render();
    expect(element.querySelector('kbd')?.textContent).toBe('⌘F');
    expect(clear()).toBeNull();

    input.value = 'art_pol';
    input.dispatchEvent(new Event('input'));
    await fixture.whenStable();

    expect(fixture.componentInstance.query()).toBe('art_pol');
    expect(element.querySelector('kbd')).toBeNull();
    expect(clear()?.getAttribute('aria-label')).toBe('Clear Search');
  });

  it('clears the text and keeps focus in the field', async () => {
    const { fixture, input, clear } = await render();
    fixture.componentInstance.query.set('orders');
    await fixture.whenStable();

    clear()!.click();
    await fixture.whenStable();

    expect(fixture.componentInstance.query()).toBe('');
    expect(input.value).toBe('');
    expect(document.activeElement).toBe(input);
    expect(clear()).toBeNull();
  });
});
