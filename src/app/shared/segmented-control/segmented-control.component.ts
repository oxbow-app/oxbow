import { Component, input, model } from '@angular/core';
import { FormValueControl } from '@angular/forms/signals';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { Segment } from '@shared/segmented-control/models/segment';

/**
 * An AppKit segmented control for 2–4 exclusive options, built on native radio inputs (arrow keys move
 * and select). A Signal Forms control, so it binds with `[formField]`, or with `[(value)]`:
 * `<ox-segmented-control label="Engine" [segments]="engines" [(value)]="engine" />`. A click picks a segment
 * without taking the focus, like AppKit's, so it never blurs (and marks as touched) the field being typed in.
 */
@Component({
  selector: 'ox-segmented-control',
  templateUrl: './segmented-control.component.html',
  styleUrl: './segmented-control.component.css',
  hostDirectives: [KeepFocusDirective],
  host: {
    role: 'radiogroup',
    '[attr.aria-label]': 'label()',
  },
})
export class SegmentedControlComponent<T extends string> implements FormValueControl<T> {
  readonly value = model.required<T>();
  readonly segments = input.required<readonly Segment<T>[]>();
  /** Accessible name of the group. */
  readonly label = input.required<string>();
  readonly disabled = input(false);

  private readonly groupName = `ox-segmented-${crypto.randomUUID()}`;
}
