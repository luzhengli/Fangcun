import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";
import { RouterProvider } from "react-router";
import { createAppRouter } from "./appRouter";

/** 桌面端常驻会话的只读缓存回收时长（30 分钟），切回已访问项目 0ms 命中缓存。 */
const SESSION_GC_MS = 30 * 60_000;

function createQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: {
        // 数据在本机，内核有变化时会推事件让查询失效，不需要按时间重取或自动重试。
        staleTime: Number.POSITIVE_INFINITY,
        gcTime: SESSION_GC_MS,
        retry: false,
        refetchOnWindowFocus: false,
        // 查的是本机内核，断网时也照常查。默认值会在离线时暂停，页面一直停在读取中。
        networkMode: "always",
      },
      mutations: { networkMode: "always" },
    },
  });
}

export function App() {
  const [queryClient] = useState(createQueryClient);
  const [router] = useState(createAppRouter);

  return (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  );
}
