import { defineConfig } from 'vite'

// public は felty の Assets パッケージへ別途配置するため、dist には含めない
export default defineConfig({
  publicDir: false,
  server: {
    port: 5173,
  },
})
