import { spawnSync } from "node:child_process";
import path from "node:path";
import { bump } from "./bump-version.mjs";

// Auto-increment only for release builds (`tauri build`), never for `dev`.
const args = process.argv.slice(2);
if (args[0] === "build") {
  const v = bump();
  console.log(`[version] ${v}`);
}

const bin = path.join(
  process.cwd(),
  "node_modules",
  ".bin",
  process.platform === "win32" ? "tauri.cmd" : "tauri",
);
const r = spawnSync(bin, args, { stdio: "inherit", shell: process.platform === "win32" });
process.exit(r.status ?? 1);
