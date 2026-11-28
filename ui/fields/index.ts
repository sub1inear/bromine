import type { FieldDescription } from "../shared/field/description";
import blank from "./blank.json";
import override from "./override.json";

export const DEFAULT_FIELD: FieldDescription = override as FieldDescription;

export const FIELDS: readonly FieldDescription[] = [DEFAULT_FIELD, blank];
