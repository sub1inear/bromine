import type {
  DeviceSnapshot,
  LogRecord,
  Source,
  TimelineEvent,
  Topic,
  TopicValue,
  ToScope,
} from "./model";

export interface Sample {
  readonly time: number;
  readonly value: TopicValue;
}

export interface Column {
  readonly times: number[];
  readonly values: TopicValue[];
}

export type DataListener = () => void;

export function lastIndexAtOrBefore<T>(
  list: readonly T[],
  time: number,
  timeOf: (item: T) => number,
): number {
  let low = 0;
  let high = list.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    const item = list[middle];
    if (item !== undefined && timeOf(item) <= time) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low - 1;
}

function identity(time: number): number {
  return time;
}

export function lastAtOrBefore(times: readonly number[], time: number): number {
  return lastIndexAtOrBefore(times, time, identity);
}

function insertSorted<T>(list: T[], item: T, timeOf: (item: T) => number): void {
  const time = timeOf(item);
  const last = list[list.length - 1];
  if (last === undefined || timeOf(last) <= time) {
    list.push(item);
    return;
  }
  list.splice(lastIndexAtOrBefore(list, time, timeOf) + 1, 0, item);
}

function recordTime(record: LogRecord): number {
  return record.time;
}

function snapshotTime(snapshot: DeviceSnapshot): number {
  return snapshot.time;
}

export class ScopeData {
  source: Source | null = null;
  live = false;
  topicsVersion = 0;
  private readonly topicMap = new Map<string, Topic>();
  private readonly columns = new Map<string, Column>();
  private readonly recordList: LogRecord[] = [];
  private readonly snapshots: DeviceSnapshot[] = [];
  private readonly eventMap = new Map<string, TimelineEvent>();
  private readonly listeners = new Set<DataListener>();
  private earliest = Number.POSITIVE_INFINITY;
  private latest = Number.NEGATIVE_INFINITY;
  private frame: number | undefined;

  get topics(): readonly Topic[] {
    return [...this.topicMap.values()];
  }

  get records(): readonly LogRecord[] {
    return this.recordList;
  }

  get events(): readonly TimelineEvent[] {
    return [...this.eventMap.values()];
  }

  get empty(): boolean {
    return this.latest < this.earliest;
  }

  get start(): number {
    return this.empty ? 0 : this.earliest;
  }

  get end(): number {
    return this.empty ? 0 : this.latest;
  }

  topic(name: string): Topic | undefined {
    return this.topicMap.get(name);
  }

  column(name: string): Column | undefined {
    return this.columns.get(name);
  }

  sampleAt(name: string, time: number | null): Sample | null {
    const column = this.columns.get(name);
    if (!column) {
      return null;
    }
    const index = time === null ? column.times.length - 1 : lastAtOrBefore(column.times, time);
    const at = column.times[index];
    const value = column.values[index];
    return at === undefined || value === undefined ? null : { time: at, value };
  }

  devicesAt(time: number | null): DeviceSnapshot | null {
    const index =
      time === null
        ? this.snapshots.length - 1
        : lastIndexAtOrBefore(this.snapshots, time, snapshotTime);
    return this.snapshots[index] ?? null;
  }

  recordIndexAt(time: number): number {
    return lastIndexAtOrBefore(this.recordList, time, recordTime);
  }

  onChange(listener: DataListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  receive(message: ToScope): void {
    switch (message.type) {
      case "session":
        this.reset();
        this.source = message.source;
        this.live = message.live;
        this.topicsVersion++;
        break;
      case "topics":
        for (const topic of message.topics) {
          this.topicMap.set(topic.name, topic);
        }
        this.topicsVersion++;
        break;
      case "samples":
        for (const series of message.series) {
          this.addSeries(series.topic, series.times, series.values);
        }
        break;
      case "records":
        for (const record of message.records) {
          insertSorted(this.recordList, record, recordTime);
          this.extend(record.time);
        }
        break;
      case "devices":
        insertSorted(
          this.snapshots,
          { time: message.time, devices: message.devices },
          snapshotTime,
        );
        this.extend(message.time);
        break;
      case "events":
        for (const event of message.events) {
          this.eventMap.set(event.id, event);
          this.extend(event.start);
          if (event.end !== null) {
            this.extend(event.end);
          }
        }
        break;
    }
    this.notify();
  }

  private reset(): void {
    this.topicMap.clear();
    this.columns.clear();
    this.recordList.length = 0;
    this.snapshots.length = 0;
    this.eventMap.clear();
    this.earliest = Number.POSITIVE_INFINITY;
    this.latest = Number.NEGATIVE_INFINITY;
  }

  private addSeries(name: string, times: readonly number[], values: readonly TopicValue[]): void {
    let column = this.columns.get(name);
    if (!column) {
      column = { times: [], values: [] };
      this.columns.set(name, column);
    }
    const count = Math.min(times.length, values.length);
    for (let index = 0; index < count; index++) {
      const time = times[index];
      const value = values[index];
      if (time === undefined || value === undefined) {
        continue;
      }
      const position = lastAtOrBefore(column.times, time) + 1;
      if (position === column.times.length) {
        column.times.push(time);
        column.values.push(value);
      } else {
        column.times.splice(position, 0, time);
        column.values.splice(position, 0, value);
      }
      this.extend(time);
    }
  }

  private extend(time: number): void {
    this.earliest = Math.min(this.earliest, time);
    this.latest = Math.max(this.latest, time);
  }

  private notify(): void {
    if (this.frame !== undefined) {
      return;
    }
    this.frame = requestAnimationFrame(() => {
      this.frame = undefined;
      for (const listener of this.listeners) {
        listener();
      }
    });
  }
}
