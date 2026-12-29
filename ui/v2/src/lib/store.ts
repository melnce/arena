/** A value with subscribers. The only state primitive in this client. */
import { useEffect, useReducer, useRef } from "preact/hooks";

export type Store<T> = {
  get(): T;
  set(patch: Partial<T>): void;
  subscribe(fn: () => void): () => void;
  /** Several changes that are one for whoever has subscribed. */
  atOnce(changes: () => void): void;
};

export function createStore<T extends object>(initial: T): Store<T> {
  let value = initial;
  let held = false;
  const subs = new Set<() => void>();
  const tell = () => {
    if (!held) for (const fn of [...subs]) fn();
  };
  return {
    get: () => value,
    set(patch) {
      const next = { ...value, ...patch };
      if ((Object.keys(patch) as Array<keyof T>).every((k) => Object.is(value[k], next[k]))) return;
      value = next;
      tell();
    },
    subscribe(fn) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
    atOnce(changes) {
      const [before, outer] = [value, held];
      held = true;
      try {
        changes();
      } finally {
        held = outer;
        if (value !== before) tell();
      }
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
  useEffect(() => {
    const compare = () => {
      if (!Object.is(last.current, pick.current(store.get()))) bump();
    };
    compare(); // it may have changed since the component was drawn
    return store.subscribe(compare);
  }, [store]);
  return selected;
}
