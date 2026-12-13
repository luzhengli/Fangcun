export const loadInboxPage = () => import("@/pages/inbox/InboxPage");
export const loadSharedPage = () => import("@/pages/shared/SharedPage");
export const loadTimeMachinePage = () => import("@/pages/timemachine/TimeMachinePage");

const preloaded = new Set<string>();

function preloadOnce(key: string, loader: () => Promise<unknown>): void {
  if (preloaded.has(key)) return;
  preloaded.add(key);
  void loader().catch(() => {
    preloaded.delete(key);
  });
}

export function preloadRouteChunk(path: string): void {
  if (path.startsWith("/inbox") || path.startsWith("/checkup")) {
    preloadOnce("inbox", loadInboxPage);
  } else if (
    path.startsWith("/shared") ||
    path.startsWith("/global") ||
    path.startsWith("/library")
  ) {
    preloadOnce("shared", loadSharedPage);
  } else if (path.startsWith("/timemachine") || path.startsWith("/activity")) {
    preloadOnce("timemachine", loadTimeMachinePage);
  }
}

export function preloadAllRouteChunks(): void {
  preloadOnce("inbox", loadInboxPage);
  preloadOnce("shared", loadSharedPage);
  preloadOnce("timemachine", loadTimeMachinePage);
}
