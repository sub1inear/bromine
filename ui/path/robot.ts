const SECONDS_PER_MINUTE = 60;

export interface Drivetrain {
  readonly trackWidth: number;
  readonly wheelDiameter: number;
  readonly wheelRpm: number;
  readonly acceleration: number;
  readonly settle: number;
}

export const DRIVETRAIN: Drivetrain = {
  trackWidth: 12,
  wheelDiameter: 3.25,
  wheelRpm: 450,
  acceleration: 120,
  settle: 0.1,
};

export function maxSpeed(drivetrain: Drivetrain): number {
  return (drivetrain.wheelRpm / SECONDS_PER_MINUTE) * Math.PI * drivetrain.wheelDiameter;
}
