import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["tests/**/*.test.ts"]
  },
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
