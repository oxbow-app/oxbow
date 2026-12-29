/** Awaits every hook, whether or not another one fails. */
export async function runHooks<T>(
  hooks: readonly ((argument: T) => Promise<void>)[],
  argument: T,
): Promise<void> {
  await Promise.allSettled(hooks.map((hook) => hook(argument)));
}
