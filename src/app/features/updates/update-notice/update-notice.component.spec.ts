import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { UpdateState } from '@updates/models/update-state';
import { UpdatesService } from '@updates/updates.service';
import { Platform } from '@shared/platform/platform';
import { PLATFORM } from '@shared/platform/platform.token';
import { UpdateNoticeComponent } from './update-notice.component';

const UPDATE = { version: '0.11.0', currentVersion: '0.10.0', notes: null };
const KEYCHAIN_NOTE = 'Choose Always Allow.';

describe('UpdateNoticeComponent', () => {
  function render(platform: Platform, state: UpdateState): ComponentFixture<UpdateNoticeComponent> {
    TestBed.configureTestingModule({
      providers: [
        { provide: PLATFORM, useValue: platform },
        { provide: UpdatesService, useValue: { state: signal(state) } },
      ],
    });
    const fixture = TestBed.createComponent(UpdateNoticeComponent);
    fixture.detectChanges();
    return fixture;
  }

  function text(fixture: ComponentFixture<UpdateNoticeComponent>): string {
    return (fixture.nativeElement as HTMLElement).textContent ?? '';
  }

  it('tells Mac users to choose Always Allow when an update is available', () => {
    expect(text(render('macos', { kind: 'available', update: UPDATE }))).toContain(KEYCHAIN_NOTE);
  });

  it('tells Mac users to choose Always Allow when an update is ready to restart', () => {
    expect(text(render('macos', { kind: 'ready', update: UPDATE }))).toContain(KEYCHAIN_NOTE);
  });

  it('says nothing about the password on other systems', () => {
    expect(text(render('windows', { kind: 'available', update: UPDATE }))).not.toContain(
      KEYCHAIN_NOTE,
    );
  });
});
