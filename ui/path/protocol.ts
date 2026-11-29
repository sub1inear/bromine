import type { Library } from "../shared/libraries";

export interface TextRange {
  readonly start: number;
  readonly end: number;
  readonly line: number;
  readonly column: number;
}

export interface Length {
  readonly inches: number;
  readonly range: TextRange;
  readonly unit: string;
}

export interface Angle {
  readonly degrees: number;
  readonly range: TextRange;
  readonly unit: string;
}

export type MotionKind =
  | "setPose"
  | "moveToPoint"
  | "moveToPose"
  | "turnToAngle"
  | "turnToPoint"
  | "turnBy"
  | "swingToAngle"
  | "swingToPoint"
  | "swingBy"
  | "driveBy";

export type DriveSide = "left" | "right";

export type Target =
  | { readonly type: "point"; readonly x: Length; readonly y: Length }
  | { readonly type: "pose"; readonly x: Length; readonly y: Length; readonly heading: Angle }
  | { readonly type: "angle"; readonly angle: Angle }
  | { readonly type: "distance"; readonly distance: Length };

export interface Segment {
  readonly type: "segment";
  readonly kind: MotionKind;
  readonly function: string;
  readonly receiver: string;
  readonly access: string;
  readonly asynchronous: boolean;
  readonly editable: boolean;
  readonly target: Target | null;
  readonly side: DriveSide | null;
  readonly settings: string | null;
  readonly statement: TextRange;
  readonly wait: TextRange | null;
  readonly range: TextRange;
}

export interface Marker {
  readonly type: "marker";
  readonly text: string;
  readonly delay: number | null;
  readonly range: TextRange;
}

export type Item = Segment | Marker;

export interface Route {
  readonly name: string;
  readonly file: string;
  readonly range: TextRange;
  readonly items: readonly Item[];
}

export type Edit =
  | {
      readonly type: "moveWaypoint";
      readonly segment: number;
      readonly x: number;
      readonly y: number;
    }
  | { readonly type: "setHeading"; readonly segment: number; readonly heading: number }
  | { readonly type: "setDistance"; readonly segment: number; readonly distance: number }
  | {
      readonly type: "insert";
      readonly after: number;
      readonly kind: MotionKind;
      readonly asynchronous: boolean;
      readonly x?: number;
      readonly y?: number;
      readonly heading?: number;
      readonly distance?: number;
      readonly side?: DriveSide;
    }
  | { readonly type: "delete"; readonly segment: number }
  | { readonly type: "import"; readonly data: string };

export interface Position {
  readonly line: number;
  readonly character: number;
}

export interface TextEdit {
  readonly start: number;
  readonly end: number;
  readonly range: { readonly start: Position; readonly end: Position };
  readonly newText: string;
}

export interface EditResult {
  readonly edits: readonly TextEdit[];
  readonly route: Route | null;
}

export interface RouteEntry {
  readonly name: string;
  readonly file: string;
  readonly label: string;
  readonly line: number;
}

export interface SourceFile {
  readonly file: string;
  readonly label: string;
}

export interface ExportTarget {
  readonly to: string;
  readonly label: string;
}

export interface ExportResult {
  readonly code: string;
  readonly unconverted: readonly number[];
}

export type ToPath =
  | {
      readonly type: "route";
      readonly file: string;
      readonly name: string;
      readonly route: Route | null;
      readonly error: string | null;
    }
  | {
      readonly type: "routes";
      readonly routes: readonly RouteEntry[];
      readonly files: readonly SourceFile[];
      readonly exports: readonly ExportTarget[];
    }
  | ({
      readonly type: "exported";
      readonly to: string;
      readonly insert: boolean;
    } & ExportResult)
  | { readonly type: "history"; readonly canUndo: boolean; readonly canRedo: boolean }
  | { readonly type: "scratch"; readonly scratch: ScratchState | null }
  | { readonly type: "error"; readonly message: string };

export interface ScratchState {
  readonly library: Library;
  readonly code: string;
}

export type FromPath =
  | { readonly type: "edit"; readonly edit: Edit }
  | { readonly type: "open"; readonly file: string; readonly name: string }
  | { readonly type: "create"; readonly file: string; readonly name: string }
  | { readonly type: "export"; readonly to: string }
  | { readonly type: "insert"; readonly code: string }
  | { readonly type: "undo" }
  | { readonly type: "redo" }
  | { readonly type: "paste"; readonly code: string }
  | { readonly type: "library"; readonly library: Library };
