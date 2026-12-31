/** So many at a time. The others wait in the order they came. */
export class Room {
  private size = Infinity;
  private inside = 0;
  private readonly outside: Array<() => void> = [];

  /** With less room than before nobody is sent out, but the next one goes in only when enough have left. */
  resize(size: number): void {
    this.size = size;
    this.letIn();
  }

  async use<T>(work: () => Promise<T>): Promise<T> {
    await new Promise<void>((go) => {
      this.outside.push(go);
      this.letIn();
    });
    try {
      return await work();
    } finally {
      this.inside -= 1;
      this.letIn();
    }
  }

  private letIn(): void {
    while (this.inside < this.size && this.outside.length > 0) {
      this.inside += 1;
      this.outside.shift()!();
    }
  }
}
