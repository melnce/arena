/** A value with subscribers. The only state primitive in this client. */
import { useLayoutEffect, useReducer, useRef } from "preact/hooks";

export type Store<T> = {
  get(): T;
  set(patch: Partial<T>): void;
  subscribe(fn: () => void): () => void;
};

export function createStore<T extends object>(initial: T): Store<T> {
  let value = initial;
  const subs = new Set<() => void>();
  return {
    get: () => value,
    set(patch) {
      const next = { ...value, ...patch };
      if ((Object.keys(patch) as Array<keyof T>).every((k) => Object.is(value[k], next[k]))) return;
      value = next;
      for (const fn of [...subs]) fn();
    },
    subscribe(fn) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
  };
}

/** Re-renders the component only when the selected part changes. */
export function useStore<T, S>(store: Store<T>, select: (value: T) => S): S {
  const [, bump] = useReducer((n: number, _: void) => n + 1, 0);
  const selected = select(store.get());
  const last = useRef(selected);
  last.current = selected;
  const pick = useRef(select);
  pick.current = select;
  // Layout, not paint: a change in the same turn as first draw (load, then armBot)
  // must be seen before the browser test looks at the page.
  useLayoutEffect(() => {
    const compare = () => {
      if (!Object.is(last.current, pick.current(store.get()))) bump();
    };
    compare(); // it may have changed since the component was drawn
    return store.subscribe(compare);
  }, [store]);
  return selected;
}
