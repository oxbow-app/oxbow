import { DestroyRef, EnvironmentInjector, createEnvironmentInjector } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SchemaChangesService } from './schema-changes.service';

describe('SchemaChangesService', () => {
  it('tells each listener who changed the schema, until the listener is destroyed', () => {
    const changes = TestBed.inject(SchemaChangesService);
    const owner = createEnvironmentInjector([], TestBed.inject(EnvironmentInjector));
    const origins: (object | null)[] = [];
    const applier = {};
    changes.onChange((origin) => origins.push(origin), owner.get(DestroyRef));

    changes.notify();
    changes.notify(applier);
    owner.destroy();
    changes.notify();

    expect(origins).toEqual([null, applier]);
    expect(changes.generation()).toBe(3);
  });
});
