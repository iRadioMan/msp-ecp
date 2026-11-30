import { invoke } from "@tauri-apps/api/core";

export interface AppError { code: string; message: string; details?: string }

export async function api<T = any>(cmd: string, args?: Record<string, any>): Promise<T> {
  return await invoke<T>(cmd, args ?? {});
}

export function errMsg(e: unknown): string {
  const x = e as any;
  if (x && typeof x === "object" && "message" in x) {
    return x.details ? `${x.message} (${x.details})` : String(x.message);
  }
  return String(e);
}
