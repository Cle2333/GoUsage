/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** 设为 "1" 时前端完全跑假数据，用于浏览器里调样式。 */
  readonly VITE_MOCK?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
