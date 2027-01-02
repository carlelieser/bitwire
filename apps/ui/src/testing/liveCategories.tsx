// What a window does for the forms in a test: one live category list, given to everything below.

import type { JSX } from "solid-js";

import { CategoriesProvider } from "../categories/context";
import { createLiveCategories } from "../categories/live";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";

export function LiveCategoriesWindow(props: { api: EngineApi; transport: EngineTransport; children: JSX.Element }) {
  const { categories } = createLiveCategories(props.api, props.transport);
  return <CategoriesProvider value={categories}>{props.children}</CategoriesProvider>;
}
