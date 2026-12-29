import { TestBed } from '@angular/core/testing';
import { ThirdPartyLicensesSheetComponent } from '@settings/third-party-licenses/third-party-licenses-sheet.component';

describe('ThirdPartyLicensesSheetComponent', () => {
  it('shows the notices of the crates and packages Oxbow ships, and closes on Done', async () => {
    const fixture = TestBed.createComponent(ThirdPartyLicensesSheetComponent);
    const dismissed = vi.fn();
    fixture.componentInstance.dismissed.subscribe(dismissed);
    const host: HTMLElement = fixture.nativeElement;

    await vi.waitFor(async () => {
      await fixture.whenStable();
      expect(host.querySelector('pre')?.textContent).toContain('RUST CRATES');
    });
    expect(host.querySelector('pre')?.textContent).toContain('JAVASCRIPT PACKAGES');

    host.querySelector<HTMLButtonElement>('[sheetActions] button')?.click();
    expect(dismissed).toHaveBeenCalledOnce();
  });
});
