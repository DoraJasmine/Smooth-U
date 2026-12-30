# Smooth U Bridge (Kettu Companion Plugin)

MIT-licensed Tier 2 companion plugin for **Kettu** (`>=0.1.100`) that exposes a local loopback `BridgeState` v1 feed and optional permission approval relay for **Smooth U**.

## Permissions

- `sessions.summary` — session metadata, activity, plan progress, background counts, and turn outcomes (no conversation content).
- `usage.read` — cached subscription quota snapshots via `usage.limits.list()` (zero provider requests).
- `background` — keeps the loopback HTTP listener active while Kettu runs.
- `network.listen` — loopback-only `127.0.0.1` HTTP server with Kettu's persistent secret URL prefix.
- `requests.answer` — optional remote `allow_once` / `deny` relay for plain permission requests sent to the `smooth-u` channel.

## Setup (English)

1. Load `D:\Smooth-U\kettu-plugin` as a local plugin in Kettu and grant the requested permissions.
2. Open the **Smooth U Bridge** plugin page in Kettu and copy the loopback URL from Kettu's built-in **Listener** section. (The plugin itself never displays or logs the secret URL.)
3. Paste that address into **Smooth U → Settings → Alerts → Kettu → Bridge address**.
4. *(Optional)* Enable permission notices for the **Smooth U Approvals** channel on the plugin page to allow once or deny plain permission requests from the taskbar.
5. If the bridge address is empty or unreachable, Smooth U automatically falls back to reading Kettu's read-only `island-snapshot.json`.

## 配置说明（中文）

1. 在 Kettu 中加载 `D:\Smooth-U\kettu-plugin` 本地插件并授予所申请权限。
2. 打开 Kettu 中的 **Smooth U 桥接** 插件页面，在 Kettu 内置的 **监听（Listener）** 区域复制回环地址（插件页面本身不会显示或记录该密钥 URL）。
3. 将该地址粘贴到 **Smooth U → 设置 → 提醒 → Kettu → 桥接地址**。
4. *（可选）* 在插件页开启 **Smooth U 审批** 渠道的权限通知开关，即可在任务栏上对普通权限请求执行“允许一次”或“拒绝”。
5. 若桥接地址留空或不可达，Smooth U 会自动回退读取 Kettu 的只读 `island-snapshot.json`。

## Endpoints

All paths are relative to Kettu's persistent secret listener URL:

- `GET /health` — `{ ok, version: 1, rev, canAnswer }`
- `GET /state` — `BridgeState` v1 JSON (`?since=<rev>` and `If-None-Match` return `304 Not Modified`)
- `GET /events` — Server-Sent Events (`event: state`)
- `POST /answer` — `{ "request": "<id>", "decision": "allow_once" | "deny" }`

## Test

```powershell
cd D:\Smooth-U\kettu-plugin
node --test
```

Set `KETTU_PLUGIN_API` if your `@kettuai/plugin-api` directory is located elsewhere (defaults to `E:\Downloads\Kettu-main\packages\plugin-api`).

## License

MIT — see [LICENSE](./LICENSE).
