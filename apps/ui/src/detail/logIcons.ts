// One icon per level (DESIGN §2 "Iconography"); the level's word always goes beside it.

import { CircleAlert, Info, TriangleAlert } from "lucide-solid";

export const LEVEL_ICONS = { info: Info, warning: TriangleAlert, error: CircleAlert } as const;
