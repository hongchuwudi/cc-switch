# Easy Code 接入规格（面向 CC Switch 实现方）

> 本文是给 CC Switch 维护者的实现规格，不是 Easy Code 的产品说明。
> 目标：读完后可以直接实现"应用壳 + 供应商切换"，不需要再读 Easy Code 源码。
>
> 事实来源：Easy Code 公开仓库（`OrionStarAI/EasyCode`，Apache-2.0）源码 v1.1.96 + 实机配置验证。
> 附录 B 给出每个结论的源码位置，便于核对。

---

## 0. 摘要

| 项 | 值 |
|---|---|
| 需要写的文件 | **2 个**，都在 `~/.easycode-user/` |
| 供应商存储 | `custom-models.json` 的 `models[]` 数组（累加式，多条共存） |
| 当前生效模型 | `settings.json` 的 `preferredModel`（单键） |
| 是否有文件锁 | **没有**。必须遵守"只改自己的键 + 原子写" |
| 哪些改动立即生效 | `custom-models.json` 立即；`preferredModel` 需新会话 |
| 建议的 AppSpec | `additive: true`，其余能力位全 `false` |
| 最大的坑 | 桌面端新会话读 `defaultModel` 而非 `preferredModel`（见 §6） |

---

## 1. 要写的两个文件

### 1.1 `~/.easycode-user/custom-models.json`

**作用**：保存所有自带 key 的供应商。**多条目共存**，与 OpenCode / ZCode 的 additive 模型同构。

写入前（已有 2 条，用户自己的）：

```json
{
  "models": [
    { "displayName": "My Relay", "provider": "anthropic",
      "baseUrl": "https://relay.example.com", "apiKey": "sk-1",
      "modelId": "claude-x", "enabled": true,
      "thinking": { "mode": "auto" } }
  ]
}
```

写入后（新增一条 cc-switch 管理的，**其余条目逐字节不变**）：

```json
{
  "models": [
    { "displayName": "My Relay", "provider": "anthropic",
      "baseUrl": "https://relay.example.com", "apiKey": "sk-1",
      "modelId": "claude-x", "enabled": true,
      "thinking": { "mode": "auto" } },
    { "displayName": "CCS-DeepSeek", "provider": "openai",
      "baseUrl": "https://api.deepseek.com", "apiKey": "sk-2",
      "modelId": "deepseek-chat", "enabled": true }
  ]
}
```

### 1.2 `~/.easycode-user/settings.json`

**作用**：全局设置。cc-switch **只允许改 `preferredModel` 一个键**。

该文件由 Easy Code 的 CLI / 桌面端 / VS Code 插件**三方共写**，实测约 13 个顶层键（`theme`、`mcpServers`、`autoModels`、`cloudModels`、`hooks` 等）。

写入前：

```json
{
  "theme": "dark",
  "mcpServers": { "fs": { "command": "npx" } },
  "autoModels": ["glm-5.3-flash"],
  "preferredModel": "custom:anthropic:claude-x@ab12cd"
}
```

写入后（**只有 `preferredModel` 变化**）：

```json
{
  "theme": "dark",
  "mcpServers": { "fs": { "command": "npx" } },
  "autoModels": ["glm-5.3-flash"],
  "preferredModel": "custom:openai:deepseek-chat@ef34gh"
}
```

---

## 2. 供应商条目结构

字段定义见 Easy Code 的 `CustomModelConfig`（附录 B-2）。

| 字段 | 必填 | 类型 | 说明 |
|---|---|---|---|
| `displayName` | ✅ | string | 显示名，**同时是唯一标识符**。重名会互相覆盖 |
| `provider` | ✅ | enum | 见 §2.1 |
| `baseUrl` | ✅ | string | API 基址 |
| `apiKey` | ✅ | string | 支持 `${ENV_VAR}`；`ollama` 时可为空 |
| `modelId` | ✅ | string | 传给上游的实际模型名 |
| `maxTokens` | ❌ | number | 上下文窗口 |
| `maxOutputTokens` | ❌ | number | 单次输出上限，**≤ 50000**，超了会被删掉并回落 32000 |
| `enabled` | ❌ | boolean | `false` 时该条目**被完全跳过** |
| `headers` | ❌ | object | 额外 HTTP 头 |
| `timeout` | ❌ | number | 毫秒 |
| `thinking` | ❌ | object | 思考配置。**cc-switch 不解析，原样透传** |

### 2.1 `provider` 枚举（5 个值）

```
openai             OpenAI 兼容（/chat/completions）
openai-responses   OpenAI Responses API（/responses）
anthropic          Anthropic Messages
gemini             Google GenAI 原生
ollama             Ollama 原生（唯一不要求 apiKey）
```

### 2.2 cc-switch 侧映射建议

| cc-switch Provider 字段 | Easy Code 字段 |
|---|---|
| `name` | `displayName`（保持一致，便于对账） |
| `settings_config.baseUrl` | `baseUrl` |
| `settings_config.apiKey` | `apiKey` |
| `settings_config.model` | `modelId` |
| 协议（下拉选择） | `provider` |
| `id` | **不落盘**。Easy Code 没有独立 id，用 `displayName` 作键 |

> **注意**：`displayName` 既是显示名又是主键。这意味着在 Easy Code 里改名 = 改主键，cc-switch 应把它当作不可变键处理（改名后旧条目会残留）。

---

## 3. 当前生效模型指针

### 3.1 格式

```
custom:{provider}:{modelId}@{hash6}
```

其中 `hash6` 是 **`baseUrl`** 的 32 位字符串哈希取 base36 前 6 位。

### 3.2 算法（Easy Code 的 `generateCustomModelId`）

```js
let hash = 0;
for (let i = 0; i < str.length; i++) {
  hash = (hash << 5) - hash + str.charCodeAt(i);   // charCodeAt = UTF-16 码元
  hash = hash & hash;                              // 强制 32 位有符号
}
const hash6 = Math.abs(hash).toString(36).substring(0, 6);
return `custom:${provider}:${modelId}@${hash6}`;
```

### 3.3 Rust 实现（可直接用）

```rust
/// 复刻 Easy Code 的 generateCustomModelId 哈希部分。
///
/// JS 的 `charCodeAt` 取的是 UTF-16 码元，所以这里用 `encode_utf16()`，
/// 不能用 `chars()`。`hash & hash` 在 JS 里是强制转 int32，对应 wrapping 运算。
fn easycode_base_url_hash(base_url: &str) -> String {
    let mut hash: i32 = 0;
    for unit in base_url.encode_utf16() {
        hash = hash
            .wrapping_shl(5)
            .wrapping_sub(hash)
            .wrapping_add(i32::from(unit));
    }

    let mut n = hash.wrapping_abs() as u32;
    let mut digits: Vec<u8> = Vec::new();
    if n == 0 {
        digits.push(b'0');
    }
    while n > 0 {
        let d = (n % 36) as u8;
        digits.push(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        n /= 36;
    }
    digits.reverse();

    // JS 的 substring(0, 6) 取前 6 位
    String::from_utf8(digits.into_iter().take(6).collect()).unwrap_or_default()
}

pub fn easycode_model_id(provider: &str, model_id: &str, base_url: &str) -> String {
    format!("custom:{provider}:{model_id}@{}", easycode_base_url_hash(base_url))
}
```

### 3.4 验证向量（必须写进单测）

```
easycode_base_url_hash("https://chatgpt.com/backend-api/codex") == "tvbeu3"
easycode_model_id("openai-responses", "gpt-6.2-sol",
                  "https://chatgpt.com/backend-api/codex")
  == "custom:openai-responses:gpt-6.2-sol@tvbeu3"
```

此向量取自实机 `settings.json` 的真实值，已复算验证。

### 3.5 容错：写错也不会完全失效

Easy Code 解析时有三层回退（附录 B-4）：

```
① 精确匹配      generateCustomModelId(model) === preferredModel
② 旧格式        "custom:{displayName}"
③ stale-hash    provider + modelId 精确 / 前缀匹配 / 同 provider 唯一配置兜底
```

所以哈希算错不会导致模型不可用，只会让选择器高亮不准。但**仍应算对**。

---

## 4. 写入纪律（四条硬规则）

Easy Code **不加任何文件锁**。并发安全完全依赖约定，源码注释里有历史事故记录：曾经因为整份回写，导致某个键（`tui: true`）隔一段时间自己消失。

### 规则 1：只改自己的键，绝不整份回写 `settings.json`

```rust
// ❌ 会抹掉 theme / mcpServers / autoModels，并丢失注释
let mut v: Value = serde_json::from_str(&text)?;
v["preferredModel"] = json!(new_id);
fs::write(path, serde_json::to_string_pretty(&v)?)?;
```

cc-switch 已有合适工具：`src-tauri/src/jsonc_document.rs`（保留格式的 JSONC 编辑器，基于 json5 运行时 parser）。

```rust
// ✅ 只动一个键，保留注释与其它键
let mut doc = JsoncDocument::parse(&text)?;
let mut desired = doc.value().clone();
desired["preferredModel"] = json!(new_id);
if doc.apply(&desired)? {
    atomic_write_private(&path, doc.validated_source()?.as_bytes())?;
}
```

### 规则 2：原子写 + 唯一临时名

`custom-models.json` 由 CLI / 桌面端 / VS Code 三方共写，**固定临时名会互相踩**。

用现有 `atomic_write_private`（`src-tauri/src/config.rs`，0600 权限、唯一临时名、temp→rename）即可。

### 规则 3：容忍 JSONC 注释与 BOM

Easy Code 读取时会 `stripJsonComments` + 去 BOM（附录 B-2）。写入方也必须容忍，否则遇到带注释的文件会解析失败，导致**整份配置不加载**。

### 规则 4：不要写 `settings.customModels`

`settings.json` 里有同名遗留字段（附录 B-3），仅作为旧版本兜底。写了会与 `custom-models.json` 语义冲突。

---

## 5. 生效时机

| 改动 | 何时生效 | 依据 |
|---|---|---|
| `custom-models.json` 增删改 | **立即**（后端 500ms 轮询并重载） | 附录 B-5 |
| `settings.json` 的 `preferredModel` | **新会话生效**，进行中的会话不变 | 附录 B-5、B-6 |
| `settings.json` 的 `autoModels` | 立即 | 唯一热更新的设置项 |
| 其它 settings 键 | 重启生效 | — |

### 5.1 客户端差异（重要）

| 客户端 | 新会话用哪个值 |
|---|---|
| 桌面端 | `settings.json` 的 **`defaultModel`**（云模型 id 空间），失效时回落 `auto` |
| Shell / Web | 未显式传 `--model` 时回落 `preferredModel` |
| CLI / TUI | `preferredModel` |

进程启动时模型值的优先级是 `--model 参数 > preferredModel`（附录 B-6）。

**含义：只写 `preferredModel`，桌面端新会话不会切过去。** 这一点在 §6 讨论。

---

## 6. 需要维护者判断的一个设计问题

Easy Code 桌面端在"未指定会话级模型"时，用 `defaultModel` 播种：

```ts
// desktop/src/main/sessionHub.ts:1831
private seedModelFor(perSessionModel: string | undefined): string {
  return perSessionModel?.trim() || usableDefaultModel(getUserSettings()) || 'auto';
}

// desktop/src/main/defaultModel.ts:16
export function usableDefaultModel(settings) {
  if (settings.defaultModelUnavailable) return undefined;
  return settings.defaultModel?.trim() || undefined;
}
```

三种处理方式，各有代价：

| 方案 | 效果 | 代价 |
|---|---|---|
| A. cc-switch 只写 `preferredModel` | CLI 正确，**桌面端不变** | 桌面是主力端，等于半残 |
| B. cc-switch 同时写 `defaultModel` | 两端都正确 | `defaultModel` 属云模型 id 空间，且有 `defaultModelUnavailable` 失效判定；等于修改用户的"默认模型"偏好 |
| C. Easy Code 侧把回落顺序改为 `defaultModel → preferredModel → 'auto'` | 最干净，cc-switch 只需写 `preferredModel` | 需要 Easy Code 改一行 |

**建议由维护者裁定 B 还是 C。** 如果选 C，cc-switch 的实现范围可以收窄到"只写 `preferredModel`"。

---

## 7. 范围外（本规格不涉及）

| 能力 | 状态 | 原因 |
|---|---|---|
| MCP 服务器管理 | 不做 | Easy Code 的 `mcpServers` 在 `settings.json` 里，与用户设置同文件，改动风险高于收益 |
| Skills | 不做 | 目录结构与 Claude 一致，但属独立功能 |
| 提示词 / 全局记忆 | 不做 | — |
| 会话历史 | 不做 | 需要独立解析器 |
| 官方账号 / 订阅额度 | **不做** | Easy Code 有自建账号体系（JWT + LDAP），与"提供商切换"是两条产品线 |
| 本地路由 / 代理 | 不做 | Easy Code 自身就是多协议客户端，无需中间层 |
| 统一供应商投射 | 暂不做 | 可作为第二阶段 |

对应 AppSpec 建议：

```rust
AppSpec {
    id: "easycode",
    additive: true,       // 供应商共存于 custom-models.json
    local_proxy: false,
    route_mode: false,
    stack: false,
}
```

---

## 8. 验收清单

本地可直接验证（不依赖 Easy Code 客户端）：

- [ ] 新增供应商 → `custom-models.json` 多一条，**其余条目逐字节不变**
- [ ] 切换 → `settings.json` 只有 `preferredModel` 变化，`theme` / `mcpServers` / `autoModels` 全在
- [ ] 手工在 `settings.json` 加一行 `// test` 注释，再切换一次 → 注释仍在
- [ ] 删除供应商 → 只删目标条目
- [ ] `displayName` 重名 → 有明确提示，不静默覆盖
- [ ] `maxOutputTokens > 50000` → 被拒绝或钳制
- [ ] `provider` 不在 5 个枚举内 → 被拒绝
- [ ] 哈希单测通过验证向量 `tvbeu3`

---

## 附录 A：完整字段表与样例

见 Easy Code 的 `CustomModelConfig`（附录 B-2）。完整样例：

```json
{
  "models": [
    {
      "displayName": "GPT-6.2-Sol (Codex)",
      "provider": "openai-responses",
      "baseUrl": "https://chatgpt.com/backend-api/codex",
      "apiKey": "eyJhbGciOi...",
      "modelId": "gpt-6.2-sol",
      "maxTokens": 500000,
      "maxOutputTokens": 32000,
      "enabled": true,
      "headers": {
        "chatgpt-account-id": "...",
        "originator": "codex_cli_rs"
      },
      "timeout": 600000,
      "thinking": { "mode": "auto" }
    }
  ]
}
```

---

## 附录 B：源码位置（供核对）

| # | 结论 | 位置 |
|---|---|---|
| B-1 | 配置目录 `~/.easycode-user/` | `packages/core/src/config/customModelsStorage.ts:23`、`clientFeatures.ts:34`、`packages/desktop/src/main/userSettings.ts:148`、`packages/cli/src/config/settings.ts:30` |
| B-2 | 条目结构 / 协议枚举 / 读写容错 / 原子写 / 0600 | `packages/core/src/types/customModel.ts:549`、`:17`；`packages/core/src/config/customModelsStorage.ts`（`stripJsonComments` :18/:70、损坏备份 :99、`chmodOwnerOnlySync` :146、临时名唯一说明 :60） |
| B-3 | 遗留 `settings.customModels` 字段 | `packages/cli/src/config/settings.ts:148`；兜底读取 `packages/cli/src/ui/commands/modelCommand.ts:452` |
| B-4 | 三层回退解析 | `packages/cli/src/config/config.ts:1090` |
| B-5 | 监听器与热更新边界 | `packages/cli/src/acp/acpStdioTransport.ts:151`（custom-models）、`:156-160`（settings 仅 `autoModels`） |
| B-6 | 模型值优先级 | `packages/cli/src/config/config.ts:716`（`argv.model \|\| settings.preferredModel`）；`packages/desktop/src/main/sessionHub.ts:1831`；`packages/desktop/src/main/defaultModel.ts:16` |
| B-7 | `preferredModel` 写入方（均为 User 作用域） | `packages/cli/src/acp/acpSession.ts:2527`、`configCommand.ts:375`、`feishuCommand.ts:1346/1365` |
| B-8 | 服务端"禁用自定义模型"软开关 | `packages/core/src/config/clientFeatures.ts:31`、`:83` |
| B-9 | 输出上限清理 | `packages/core/src/config/customModelsStorage.ts:116`（`dropIllegalOutputCap`）、`:122`（`MAX_CUSTOM_MODEL_OUTPUT_TOKENS`）、`packages/core/src/core/customModelAdapter.ts:264`（回落 32000） |
| B-10 | 四端共用同一份用户配置 | `packages/desktop/src/main/auth.ts:10`、`packages/vscode-ui-plugin/src/extension.ts:1298`、`packages/shell/src/backend/auth.ts:9` |
| B-11 | 历史目录迁移 | `packages/core/src/utils/paths.ts:438`（`.deepv → .easycode-user` 等三条） |
