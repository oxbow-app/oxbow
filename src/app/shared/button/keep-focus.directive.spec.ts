import { Component } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';

@Component({
  imports: [KeepFocusDirective],
  template: `
    <button oxKeepFocus>Keep</button>
    <button>Plain</button>
  `,
})
class Host {}

describe('KeepFocusDirective', () => {
  const press = (button: HTMLButtonElement): MouseEvent => {
    const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    button.dispatchEvent(event);
    return event;
  };

  it('cancels the mousedown default, which is what moves the focus', async () => {
    const fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
    const [keep, plain] = fixture.nativeElement.querySelectorAll('button');

    expect(press(keep).defaultPrevented).toBe(true);
    expect(press(plain).defaultPrevented).toBe(false);
  });
});
