var _a, _b;
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
var env = (_b = (_a = globalThis.process) === null || _a === void 0 ? void 0 : _a.env) !== null && _b !== void 0 ? _b : {};
var host = env.TAURI_DEV_HOST;
export default defineConfig({
    plugins: [react()],
    clearScreen: false,
    server: {
        port: 1420,
        strictPort: true,
        host: host || false,
        hmr: host ? { protocol: "ws", host: host, port: 1421 } : undefined,
        watch: { ignored: ["**/src-tauri/**"] },
    },
    envPrefix: ["VITE_", "TAURI_"],
    build: {
        target: env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
        minify: env.TAURI_ENV_DEBUG ? false : "esbuild",
        sourcemap: Boolean(env.TAURI_ENV_DEBUG),
    },
});
