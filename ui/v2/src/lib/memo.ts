/** Skips a render when the props are the same. */
import { Component, h, type ComponentType, type VNode } from "preact";

export function memo<P extends object>(Inner: ComponentType<P>): ComponentType<P> {
  return class Memo extends Component<P> {
    override shouldComponentUpdate(next: P): boolean {
      const keys = new Set([...Object.keys(next), ...Object.keys(this.props)]) as Set<keyof P>;
      return [...keys].some((k) => !Object.is((this.props as P)[k], next[k]));
    }
    render(): VNode {
      return h(Inner as ComponentType<object>, this.props);
    }
  };
}
