import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = process.cwd();

function read(p) {
  return fs.readFileSync(p, "utf8");
}
function write(p, s) {
  fs.writeFileSync(p, s, "utf8");
}

// Increment patch and write the version to every manifest that participates in
// the build/bundle, so the binary, the frontend, and the installer agree.
export function bump() {
  const pkgPath = path.join(root, "package.json");
  const pkg = JSON.parse(read(pkgPath));
  const cur = String(pkg.version || "1.0.0");
  const m = cur.match(/^(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/);
  if (!m) throw new Error(`Некорректная версия в package.json: ${cur}`);
  const next = `${m[1]}.${m[2]}.${Number(m[3]) + 1}`;
  pkg.version = next;
  write(pkgPath, JSON.stringify(pkg, null, 2) + "\n");

  // package-lock: root version + packages[""].version
  const lockPath = path.join(root, "package-lock.json");
  if (fs.existsSync(lockPath)) {
    const lock = JSON.parse(read(lockPath));
    lock.version = next;
    if (lock.packages && lock.packages[""]) lock.packages[""].version = next;
    write(lockPath, JSON.stringify(lock, null, 2) + "\n");
  }

  // Tauri bundle config: literal version used for installer metadata.
  const confPath = path.join(root, "src-tauri", "tauri.conf.json");
  const conf = JSON.parse(read(confPath));
  conf.version = next;
  write(confPath, JSON.stringify(conf, null, 2) + "\n");

  // Rust workspace version (msp-core and msp-ecp inherit it).
  const cargoPath = path.join(root, "Cargo.toml");
  let cargo = read(cargoPath);
  const re = /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")[^"]+(")/m;
  if (!re.test(cargo)) throw new Error("Не найден [workspace.package].version в Cargo.toml");
  cargo = cargo.replace(re, `$1${next}$2`);
  write(cargoPath, cargo);

  return next;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const v = bump();
  console.log(`Версия увеличена до ${v}`);
}
