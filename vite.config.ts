import { defineConfig } from "vite";

// Tauri needs a fixed port, and its own output to stay on screen.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] } },
  // The content security policy allows no fonts from data URLs.
  build: { target: "es2023", assetsInlineLimit: 0 },
});
