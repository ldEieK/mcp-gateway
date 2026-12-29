# mobile_chat admin

管理后台，基于 **Next.js + React + TypeScript + Tailwind CSS + shadcn/ui + Radix UI + Recharts**。

## 本地运行

```bash
npm install
npm run admin:dev      # http://localhost:3000
npm run admin:build
npm run admin:start
npm run admin:lint
```

## 目录结构

```text
src/
├── app/          # Next.js App Router 页面
├── components/   # UI 组件（layout / ui / charts / glass / shared）
├── contexts/     # 主题等全局上下文
└── lib/          # mock 数据、导航配置与工具函数
```

## 当前状态

- 页面数据仍为本地 mock 数据（`src/lib/mock-data.ts`），尚未接入 `server` 接口。
- 主题与玻璃拟态外观配置保存在浏览器 localStorage。
