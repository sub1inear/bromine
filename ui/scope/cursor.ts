export type CursorListener = (time: number | null) => void;

export class TimeCursor {
  private current: number | null = null;
  private readonly listeners = new Set<CursorListener>();

  get time(): number | null {
    return this.current;
  }

  set(time: number | null): void {
    if (time === this.current) {
      return;
    }
    this.current = time;
    for (const listener of this.listeners) {
      listener(time);
    }
  }

  onChange(listener: CursorListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }
}
