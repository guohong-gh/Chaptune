// 样例：应被 chaptune.ts-dynamic-invoke 命中
import { invoke } from "@tauri-apps/api/core";

export async function load(name: string) {
  return invoke(`plugin:${name}`, {});
}
