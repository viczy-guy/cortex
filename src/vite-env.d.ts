/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Set only for local test builds: `VITE_CORTEX_COMMIT=<commit> npm run bundle`. */
  readonly VITE_CORTEX_COMMIT?: string;
  /** Set by `npm run lab`: Ferlo Lab says its own name. */
  readonly VITE_LAB?: string;
}
