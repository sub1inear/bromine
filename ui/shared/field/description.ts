export type ElementColor = "red" | "blue" | "neutral";

export interface Point {
  readonly x: number;
  readonly y: number;
}

export interface Pose extends Point {
  readonly heading: number;
}

export type ElementShape =
  | { readonly type: "circle"; readonly radius: number }
  | { readonly type: "polygon"; readonly points: readonly Point[] };

export interface FieldElement extends Pose {
  readonly kind: string;
  readonly color: ElementColor;
}

export interface FieldImage {
  readonly file: string;
  readonly size: number;
}

export interface FieldDescription {
  readonly id: string;
  readonly name: string;
  readonly size: number;
  readonly wall: number;
  readonly tiles: number;
  readonly image?: FieldImage;
  readonly shapes: Readonly<Record<string, ElementShape>>;
  readonly elements: readonly FieldElement[];
}
