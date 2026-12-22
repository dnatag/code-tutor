import { defineConfig } from "vite";

// Tauri needs a fixed port, and its own output to stay on screen.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] } },
  build: { target: "es2023" },
});
