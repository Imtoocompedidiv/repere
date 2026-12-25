// A browser: the one named by BROWSER_PATH, or the one playwright-core has installed.

import * as playwright from "playwright-core";

export const open = (engine) => playwright[engine].launch({ executablePath: (engine === "chromium" && process.env.BROWSER_PATH) || undefined });
