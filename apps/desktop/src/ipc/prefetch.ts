import type { QueryClient } from "@tanstack/react-query";
import { preloadAllRouteChunks, preloadRouteChunk } from "@/app/routeChunks";
import { kernel } from "./commands";
import { keys } from "./queries";
import type { ProjectSummaryExt, ToolId } from "./types";

const ALL_ACTIVITY_FILTER = { kind: null, project: null } as const;

function isJsdom(): boolean {
  return typeof navigator !== "undefined" && /jsdom/i.test(navigator.userAgent);
}

export function prefetchProject(client: QueryClient, root: string, tool: ToolId): void {
  preloadRouteChunk("/projects");
  void client.prefetchQuery({
    queryKey: keys.effectiveContext(root, tool),
    queryFn: () => kernel.effectiveContext(root, tool),
  });
}

export function prefetchIdleWarmup(client: QueryClient, tool: ToolId): () => void {
  if (typeof window === "undefined" || isJsdom()) {
    return () => {};
  }

  let cancelled = false;
  const run = () => {
    if (cancelled) return;
    preloadAllRouteChunks();
    void client.prefetchQuery({ queryKey: keys.tools, queryFn: kernel.tools });
    void client.prefetchQuery({ queryKey: keys.checkup, queryFn: kernel.checkup });
    void client.prefetchQuery({
      queryKey: keys.libraryOverview,
      queryFn: kernel.libraryOverview,
    });
    void client.prefetchQuery({
      queryKey: keys.activity(ALL_ACTIVITY_FILTER),
      queryFn: () => kernel.activity(ALL_ACTIVITY_FILTER),
    });
    const cachedProjects = client.getQueryData<ProjectSummaryExt[]>(keys.projects);
    const first = cachedProjects?.find((p) => p.registered);
    if (first) {
      prefetchProject(client, first.id, tool);
    }
  };

  const ric = window.requestIdleCallback;
  if (typeof ric === "function") {
    const id = ric(run, { timeout: 1200 });
    return () => {
      cancelled = true;
      window.cancelIdleCallback?.(id);
    };
  }
  const timer = window.setTimeout(run, 400);
  return () => {
    cancelled = true;
    window.clearTimeout(timer);
  };
}
