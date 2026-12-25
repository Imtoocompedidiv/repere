import { defineConfig } from "vite";
export default defineConfig({ base: "/repere/", build: { target: "es2022" }, worker: { format: "es" } });
