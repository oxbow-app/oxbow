import { computed, Signal } from '@angular/core';

/** A result whose grid has not been shown, or no longer is, has no edits. */
export const NO_UNSAVED_EDITS: Signal<boolean> = computed(() => false);
