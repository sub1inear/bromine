export type ValueListener<T> = (value: T) => void;

export class Observable<T> {
  private readonly listeners = new Set<ValueListener<T>>();

  constructor(private current: T) {}

  get value(): T {
    return this.current;
  }

  set(value: T): void {
    if (value === this.current) {
      return;
    }
    this.current = value;
    for (const listener of this.listeners) {
      listener(value);
    }
  }

  onChange(listener: ValueListener<T>): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }
}

export interface TimeRange {
  readonly start: number;
  readonly end: number;
}

export class TimeCursor extends Observable<number | null> {
  constructor() {
    super(null);
  }

  get time(): number | null {
    return this.value;
  }
}

export class RangeSelection extends Observable<TimeRange | null> {
  constructor() {
    super(null);
  }
}
