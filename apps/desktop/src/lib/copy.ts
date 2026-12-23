import { useToast } from "@/state/toast";
import { copyText } from "./format";

/** 复制并照实报结果：复制不了时把原文写出来，让人自己选中复制。 */
export async function copyAndReport(text: string, done: string) {
  const { show, showError } = useToast.getState();
  if (await copyText(text)) show(done);
  else showError(`复制失败，请手动复制：${text}`);
}
