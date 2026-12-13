/** 方案 B 3 空间导航与路径常量（移除未实现占位页）。 */

export const INBOX_PATH = "/inbox";
export const SHARED_PATH = "/shared";
export const TIMEMACHINE_PATH = "/timemachine";
export const PROJECTS_PATH = "/projects";
export const WELCOME_PATH = "/welcome";

export function projectPath(projectRoot: string): string {
  return `${PROJECTS_PATH}/${encodeURIComponent(projectRoot)}`;
}
