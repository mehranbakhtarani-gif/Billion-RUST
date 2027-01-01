import { defineConfig } from "vite";

export default defineConfig({
  build: {
    lib: {
      entry: "src/index.ts",
      formats: ["es"],
      fileName: "billion-pwa"
    },
    target: "es2022",
    sourcemap: true
  }
});
