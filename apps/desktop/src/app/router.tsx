import { Navigate, type RouteObject } from "react-router";
import { InboxPage } from "@/pages/inbox/InboxPage";
import { ProjectPage } from "@/pages/project/ProjectPage";
import { SharedPage } from "@/pages/shared/SharedPage";
import { TimeMachinePage } from "@/pages/timemachine/TimeMachinePage";
import { WelcomePage } from "@/pages/welcome/WelcomePage";
import { AppShell } from "@/shell/AppShell";
import { PROJECTS_PATH } from "@/shell/nav";

export { createAppRouter } from "./appRouter";
export { preloadAllRouteChunks, preloadRouteChunk } from "./routeChunks";

/** 同步路由表（供单元测试与内存路由使用）。默认落地项目上下文工作台。 */
export const routes: RouteObject[] = [
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to={PROJECTS_PATH} replace /> },
      { path: "welcome", element: <WelcomePage /> },
      { path: "projects", element: <ProjectPage /> },
      { path: "projects/:projectId", element: <ProjectPage /> },
      { path: "inbox", element: <InboxPage /> },
      { path: "checkup", element: <InboxPage /> },
      { path: "shared", element: <SharedPage /> },
      { path: "global", element: <SharedPage /> },
      { path: "library", element: <SharedPage /> },
      { path: "timemachine", element: <TimeMachinePage /> },
      { path: "activity", element: <TimeMachinePage /> },
      { path: "*", element: <Navigate to={PROJECTS_PATH} replace /> },
    ],
  },
];
