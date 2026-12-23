import { describe, expect, it } from "vitest";
import { IpcError } from "@/ipc/client";
import { describeWriteFailure } from "./format";

const err = (code: string, message: string) => new IpcError({ code, message });

describe("写入失败文案（7.8）", () => {
  it("内核已经写明磁盘现状时不重复", () => {
    const text = describeWriteFailure("写入失败", err("io", "读写 a 失败：拒绝。磁盘没有变化"));
    expect(text).toBe("写入失败：读写 a 失败：拒绝。磁盘没有变化");
  });

  it("内核没写时补上：内核失败会按快照还原", () => {
    expect(describeWriteFailure("写入失败", err("out-of-scope", "不在写入范围里：a"))).toBe(
      "写入失败：不在写入范围里：a。磁盘没有变化",
    );
  });

  it("补偿失败时原样转述，不声称磁盘没变", () => {
    const text = describeWriteFailure(
      "写入失败",
      err("blocked", "x；部分回退补偿失败，请检查当前状态：a 恢复失败"),
    );
    expect(text).not.toContain("磁盘没有变化");
  });

  it("不是内核给的错误时不声称磁盘状态", () => {
    expect(describeWriteFailure("写入失败", err("internal", "线程退出"))).toBe(
      "写入失败：线程退出。磁盘是否已改动未知，请到时光机核对",
    );
  });
});
