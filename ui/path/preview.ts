import type { Point, Pose } from "../shared/field/description";
import { toDegrees } from "../shared/units";
import { boundHeading, direction, distance, headingBetween } from "./geometry";
import type { DriveSide, MotionKind, Route, Segment, Target } from "./protocol";
import { DRIVETRAIN, type Drivetrain, maxSpeed } from "./robot";

const HALF_TURN = 180;
const FULL_TURN = 360;
const QUARTER_TURN = 90;
const CURVE_LEAD = 0.5;
const CURVE_SAMPLES = 48;
const BEZIER_ORDER = 3;
const MIN_TRAVEL_IN = 1e-6;
const SWING_KINDS: ReadonlySet<MotionKind> = new Set(["swingToAngle", "swingToPoint", "swingBy"]);
const TURN_KINDS: ReadonlySet<MotionKind> = new Set(["turnToAngle", "turnToPoint", "turnBy"]);

interface Rates {
  readonly speed: number;
  readonly acceleration: number;
}

interface Model {
  readonly drive: Rates;
  readonly turn: Rates;
  readonly swing: Rates;
  readonly trackWidth: number;
  readonly settle: number;
}

interface Piece {
  readonly duration: number;
  readonly pose: (elapsed: number) => Pose;
}

interface State {
  position: Point | undefined;
  heading: number | undefined;
}

interface Profile {
  readonly duration: number;
  readonly at: (elapsed: number) => number;
}

export interface Phase {
  readonly segment: number;
  readonly start: number;
  readonly duration: number;
  readonly pose: (elapsed: number) => Pose;
}

export interface Timeline {
  readonly duration: number;
  readonly phases: readonly Phase[];
  readonly skipped: number;
}

export interface Frame {
  readonly pose: Pose;
  readonly segment: number;
}

function modelOf(drivetrain: Drivetrain): Model {
  const speed = maxSpeed(drivetrain);
  const acceleration = drivetrain.acceleration;
  const angular = (radius: number): Rates => ({
    speed: toDegrees(speed / radius),
    acceleration: toDegrees(acceleration / radius),
  });
  return {
    drive: { speed, acceleration },
    turn: angular(drivetrain.trackWidth / 2),
    swing: angular(drivetrain.trackWidth),
    trackWidth: drivetrain.trackWidth,
    settle: drivetrain.settle,
  };
}

function profile(span: number, rates: Rates): Profile {
  const { speed, acceleration } = rates;
  const rampTime = Math.min(speed / acceleration, Math.sqrt(span / acceleration));
  const peak = acceleration * rampTime;
  const ramp = (peak * rampTime) / 2;
  const cruiseTime = peak > 0 ? (span - 2 * ramp) / peak : 0;
  const duration = 2 * rampTime + cruiseTime;
  return {
    duration,
    at: (elapsed) => {
      const time = Math.min(Math.max(elapsed, 0), duration);
      if (time < rampTime) {
        return (acceleration * time * time) / 2;
      }
      if (time < rampTime + cruiseTime) {
        return ramp + peak * (time - rampTime);
      }
      const left = duration - time;
      return span - (acceleration * left * left) / 2;
    },
  };
}

function shortest(from: number, to: number): number {
  const delta = boundHeading(to - from);
  return delta > HALF_TURN ? delta - FULL_TURN : delta;
}

function settled(motion: Profile, model: Model, pose: (travel: number) => Pose): Piece {
  return {
    duration: motion.duration + (motion.duration > 0 ? model.settle : 0),
    pose: (elapsed) => pose(motion.at(elapsed)),
  };
}

function turnPiece(position: Point, from: number, delta: number, model: Model): Piece {
  const sign = Math.sign(delta);
  return settled(profile(Math.abs(delta), model.turn), model, (turned) => ({
    ...position,
    heading: boundHeading(from + sign * turned),
  }));
}

function drivePiece(from: Point, to: Point, heading: number, model: Model): Piece {
  const span = distance(from, to);
  return settled(profile(span, model.drive), model, (travel) => {
    const fraction = span > 0 ? travel / span : 1;
    return {
      x: from.x + (to.x - from.x) * fraction,
      y: from.y + (to.y - from.y) * fraction,
      heading,
    };
  });
}

function rotateClockwise(vector: Point, degrees: number): Point {
  const radians = (degrees * Math.PI) / HALF_TURN;
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  return { x: vector.x * cos + vector.y * sin, y: -vector.x * sin + vector.y * cos };
}

function swingPiece(pose: Pose, delta: number, locked: DriveSide, model: Model): Piece {
  const sideHeading = pose.heading + (locked === "left" ? -QUARTER_TURN : QUARTER_TURN);
  const toSide = direction(sideHeading);
  const radius = model.trackWidth / 2;
  const pivot = { x: pose.x + toSide.x * radius, y: pose.y + toSide.y * radius };
  const arm = { x: pose.x - pivot.x, y: pose.y - pivot.y };
  const sign = Math.sign(delta);
  return settled(profile(Math.abs(delta), model.swing), model, (turned) => {
    const rotated = rotateClockwise(arm, sign * turned);
    return {
      x: pivot.x + rotated.x,
      y: pivot.y + rotated.y,
      heading: boundHeading(pose.heading + sign * turned),
    };
  });
}

function bezier(points: readonly Point[], t: number): Point {
  const [p0, p1, p2, p3] = points;
  if (!p0 || !p1 || !p2 || !p3) {
    return { x: 0, y: 0 };
  }
  const u = 1 - t;
  const a = u * u * u;
  const b = BEZIER_ORDER * u * u * t;
  const c = BEZIER_ORDER * u * t * t;
  const d = t * t * t;
  return {
    x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
    y: a * p0.y + b * p1.y + c * p2.y + d * p3.y,
  };
}

function curvePiece(from: Pose, to: Pose, model: Model): Piece {
  const lead = distance(from, to) * CURVE_LEAD;
  const out = direction(from.heading);
  const back = direction(to.heading);
  const controls = [
    from,
    { x: from.x + out.x * lead, y: from.y + out.y * lead },
    { x: to.x - back.x * lead, y: to.y - back.y * lead },
    to,
  ];
  const samples: Point[] = [];
  const lengths: number[] = [];
  let total = 0;
  for (let index = 0; index <= CURVE_SAMPLES; index++) {
    const point = bezier(controls, index / CURVE_SAMPLES);
    const previous = samples[samples.length - 1];
    total += previous ? distance(previous, point) : 0;
    samples.push(point);
    lengths.push(total);
  }
  return settled(profile(total, model.drive), model, (travel) => {
    let index = 1;
    while (index < CURVE_SAMPLES && (lengths[index] ?? total) < travel) {
      index++;
    }
    const start = samples[index - 1] ?? from;
    const end = samples[index] ?? to;
    const before = lengths[index - 1] ?? 0;
    const step = (lengths[index] ?? total) - before;
    const fraction = step > 0 ? (travel - before) / step : 1;
    if (travel >= total) {
      return to;
    }
    return {
      x: start.x + (end.x - start.x) * fraction,
      y: start.y + (end.y - start.y) * fraction,
      heading: distance(start, end) > 0 ? headingBetween(start, end) : from.heading,
    };
  });
}

function positionOf(target: Target | null): Point | undefined {
  return target?.type === "point" || target?.type === "pose"
    ? { x: target.x.inches, y: target.y.inches }
    : undefined;
}

function headingOf(target: Target | null): number | undefined {
  if (target?.type === "pose") {
    return target.heading.degrees;
  }
  return target?.type === "angle" ? target.angle.degrees : undefined;
}

function forget(segment: Segment, state: State): void {
  state.heading = undefined;
  if (!TURN_KINDS.has(segment.kind)) {
    state.position = undefined;
  }
}

function moveTo(target: Point, state: State, model: Model): Piece[] | undefined {
  const from = state.position;
  state.position = target;
  if (!from) {
    return undefined;
  }
  if (distance(from, target) < MIN_TRAVEL_IN) {
    return [];
  }
  const travel = headingBetween(from, target);
  const pieces: Piece[] = [];
  if (state.heading !== undefined) {
    pieces.push(turnPiece(from, state.heading, shortest(state.heading, travel), model));
  }
  pieces.push(drivePiece(from, target, travel, model));
  state.heading = travel;
  return pieces;
}

function moveToPose(target: Pose, state: State, model: Model): Piece[] | undefined {
  const from = state.position;
  const heading = state.heading;
  state.position = target;
  state.heading = target.heading;
  if (!from) {
    return undefined;
  }
  if (distance(from, target) < MIN_TRAVEL_IN) {
    return heading === undefined
      ? []
      : [turnPiece(from, heading, shortest(heading, target.heading), model)];
  }
  const start = heading ?? headingBetween(from, target);
  return [curvePiece({ ...from, heading: start }, target, model)];
}

function turn(segment: Segment, state: State, model: Model, angle: number): Piece[] | undefined {
  const { position, heading } = state;
  const relative = segment.kind === "turnBy" || segment.kind === "swingBy";
  const swing = SWING_KINDS.has(segment.kind);
  const side = segment.side;
  if (heading === undefined || position === undefined || (swing && !side)) {
    state.heading = relative ? undefined : angle;
    if (swing) {
      state.position = undefined;
    }
    return undefined;
  }
  const delta = relative ? angle : shortest(heading, angle);
  if (!side || !swing) {
    state.heading = boundHeading(heading + delta);
    return [turnPiece(position, heading, delta, model)];
  }
  const piece = swingPiece({ ...position, heading }, delta, side, model);
  const end = piece.pose(piece.duration);
  state.position = { x: end.x, y: end.y };
  state.heading = end.heading;
  return [piece];
}

function pieces(segment: Segment, state: State, model: Model): Piece[] | undefined {
  const target = segment.target;
  const position = positionOf(target);
  const heading = headingOf(target);
  switch (segment.kind) {
    case "setPose": {
      if (!position) {
        forget(segment, state);
        return undefined;
      }
      state.position = position;
      state.heading = heading ?? state.heading;
      const set = state.heading;
      return set === undefined
        ? []
        : [{ duration: 0, pose: () => ({ ...position, heading: set }) }];
    }
    case "moveToPoint":
      return position ? moveTo(position, state, model) : (forget(segment, state), undefined);
    case "moveToPose":
      if (position && heading !== undefined) {
        return moveToPose({ ...position, heading }, state, model);
      }
      return position ? moveTo(position, state, model) : (forget(segment, state), undefined);
    case "turnToAngle":
    case "swingToAngle":
    case "turnBy":
    case "swingBy":
      if (heading === undefined) {
        forget(segment, state);
        return undefined;
      }
      return turn(segment, state, model, heading);
    case "turnToPoint":
    case "swingToPoint":
      if (!position || !state.position) {
        forget(segment, state);
        return undefined;
      }
      return turn(segment, state, model, headingBetween(state.position, position));
    case "driveBy": {
      const from = state.position;
      if (target?.type !== "distance" || !from || state.heading === undefined) {
        forget(segment, state);
        return undefined;
      }
      const along = direction(state.heading);
      const travel = target.distance.inches;
      const to = { x: from.x + along.x * travel, y: from.y + along.y * travel };
      state.position = to;
      return [drivePiece(from, to, state.heading, model)];
    }
  }
}

export function timelineOf(route: Route, drivetrain: Drivetrain = DRIVETRAIN): Timeline {
  const model = modelOf(drivetrain);
  const phases: Phase[] = [];
  const state: State = { position: undefined, heading: undefined };
  let now = 0;
  let motionEnd = 0;
  let skipped = 0;
  let segment = 0;
  for (const item of route.items) {
    if (item.type === "marker") {
      now += item.delay ?? 0;
      continue;
    }
    const start = Math.max(now, motionEnd);
    const found = pieces(item, state, model);
    if (!found) {
      skipped++;
    }
    let at = start;
    for (const piece of found ?? []) {
      phases.push({ segment, start: at, duration: piece.duration, pose: piece.pose });
      at += piece.duration;
    }
    motionEnd = at;
    now = item.asynchronous ? start : at;
    segment++;
  }
  return { duration: Math.max(now, motionEnd), phases, skipped };
}

export function frameAt(timeline: Timeline, time: number): Frame | undefined {
  let current: Phase | undefined;
  for (const phase of timeline.phases) {
    if (phase.start > time) {
      break;
    }
    current = phase;
  }
  if (!current) {
    const first = timeline.phases[0];
    return first ? { pose: first.pose(0), segment: first.segment } : undefined;
  }
  return { pose: current.pose(time - current.start), segment: current.segment };
}
