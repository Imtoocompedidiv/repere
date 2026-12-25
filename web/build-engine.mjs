// Compile the engine twice for the page: to read an index, and to index documents as well.
import { execFileSync } from "node:child_process";
import { copyFileSync } from "node:fs";

const built = "../target/wasm32-unknown-unknown/page/repere_wasm.wasm";
for (const [name, features] of [["reader", []], ["writer", ["--features", "bring"]]]) {
  const options = ["build", "--profile", "page", "--target", "wasm32-unknown-unknown", "-p", "repere-wasm", ...features];
  execFileSync("cargo", options, { cwd: "..", stdio: "inherit" });
  copyFileSync(built, `src/${name}.wasm`);
}
