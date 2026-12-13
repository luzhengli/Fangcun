import { createHashRouter, Navigate, type RouteObject } from "react-router";
import { ProjectPage } from "@/pages/project/ProjectPage";
import { WelcomePage } from "@/pages/welcome/WelcomePage";
import { AppShell } from "@/shell/AppShell";
import { PROJECTS_PATH } from "@/shell/nav";
import { loadInboxPage, loadSharedPage, loadTimeMachinePage } from "./routeChunks";

/** 生产路由表：默认落地项目工作台（无已接入项目时自动展示空态欢迎台），次要页面按路由拆包。 */
const lazyRoutes: RouteObject[] = [
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to={PROJECTS_PATH} replace /> },
      { path: "projects", element: <ProjectPage /> },
      { path: "projects/:projectId", element: <ProjectPage /> },
      { path: "welcome", element: <WelcomePage /> },
      {
        path: "inbox",
        lazy: async () => ({ Component: (await loadInboxPage()).InboxPage }),
      },
      {
        path: "checkup",
        lazy: async () => ({ Component: (await loadInboxPage()).InboxPage }),
      },
      {
        path: "shared",
        lazy: async () => ({ Component: (await loadSharedPage()).SharedPage }),
      },
      {
        path: "global",
        lazy: async () => ({ Component: (await loadSharedPage()).SharedPage }),
      },
      {
        path: "library",
        lazy: async () => ({ Component: (await loadSharedPage()).SharedPage }),
      },
      {
        path: "timemachine",
        lazy: async () => ({ Component: (await loadTimeMachinePage()).TimeMachinePage }),
      },
      {
        path: "activity",
        lazy: async () => ({ Component: (await loadTimeMachinePage()).TimeMachinePage }),
      },
      { path: "*", element: <Navigate to={PROJECTS_PATH} replace /> },
    ],
  },
];

export function createAppRouter() {
  return createHashRouter(lazyRoutes);
}
