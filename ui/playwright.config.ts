import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests",
  reporter: "list",
  timeout: 90_000,
  fullyParallel: false,
  workers: process.env.CI ? 1 : undefined,
  retries: 0,
  projects: [
    {
      name: "chromium",
      testIgnore: /bot-pool(-kill-done)?\.spec\.ts$|pool-determinism.*\.spec\.ts$/,
      // The flake lives here. Pool projects must not record traces: both ui jobs
      // of this PR hung ~25m after pool-determinism-max-rounds and hit 70m.
      use: { trace: { mode: "retain-on-failure", screenshots: false, snapshots: true, sources: false } },
    },
    {
      name: "chromium-bot-pool",
      testMatch: /bot-pool\.spec\.ts$/,
      timeout: 360_000,
    },
    {
      name: "chromium-bot-pool-kill-done",
      testMatch: /bot-pool-kill-done\.spec\.ts$/,
      timeout: 720_000,
    },
    {
      name: "chromium-pool-determinism",
      testMatch: /pool-determinism.*\.spec\.ts$/,
      timeout: 1_800_000,
    },
  ],
  use: {
    baseURL: "http://127.0.0.1:4173",
    browserName: "chromium",
    headless: true,
    screenshot: "only-on-failure",
    trace: "off",
  },
  webServer: {
    command: "npm run preview -- --host 127.0.0.1 --port 4173",
    port: 4173,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
