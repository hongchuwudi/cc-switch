# Easy Code 接入 CC Switch 可行性总结与技术方案

# Easy Code 接入 CC Switch —— 执行工作单（给 AI Agent）

> 编写时间：2026\-12\-09
> 目标仓库：`D:/code/cc-switch`（分支建议 `feat/easycode`）
> 参考实现仓库：`D:/code/easycodeclient`（Easy Code 源码，Apache\-2\.0；只读，**不要修改它**）
> 本文所有路径、行号、算法、字段均已实际核对过源码。行号会随分支变化，**以「关键字搜索」为准，行号仅作快速定位**。
> 
> 

---

## 0\. 给执行 Agent 的元指令（先读完再做）

### 0\.1 你的任务范围

**只做阶段 1：应用壳 \+ 供应商切换。** 明确不做：MCP、Skills、提示词、会话、官方账号、用量统计、本地路由、统一供应商同步。

对应能力位全部为 `false`：

```
localProxy=false  routeMode=false  stack=false  additive=true
skills=false  mcp=false  prompts=false  plugins=false
managedAccount=false  piFamily=false  editorView=false  officialSubscription=false
```

**只设 ****`additive: true`****，其余九项全 false。** 这个约束极其重要：任意一项误设 `true` 会让编译器与测试把 MCP/Skills/会话等一整套模块的改动都要求到位，工作量翻数倍。

### 0\.2 核心工作方法：编译器驱动

**不要靠人肉找改动点。** 正确流程是：

```
1. 先写完 easycode_config.rs（纯 Rust，可独立单测）
2. 加 AppType::EasyCode 变体
3. cargo check --all-targets  →  编译器把每一处缺分支的地方都报出来
4. 逐个补，补完再 check，直到不再报 AppType::EasyCode
```

查缺口的命令：

```bash
cd src-tauri
cargo check --all-targets 2>&1 | grep -c "AppType::EasyCode"
```

这个数字降到 0 才算 Rust 侧补完。

**为什么必须用这个方法**：`AppType::` 在 **121 个 Rust 文件**中出现，`src-tauri/src/services/provider/mod.rs` 一个文件就有 **569 处**，`live.rs` 有 **186 处**。人肉列举必漏。

### 0\.3 每一步的完成定义

每一步结束时**必须**跑通该步的验证命令，全绿才进下一步。任何一步红了就停下修，不要往下堆积。

### 0\.4 红线（违反即返工）

|\#|红线|原因|
|---|---|---|
|1|**绝不整份覆盖 ****`~/.easycode-user/settings.json`**|它由 Easy Code 的 CLI / Desktop / VSCode 三端共读共写，整份写会抹掉 `theme`、`mcpServers`、`autoModels`、`customThemes`、`hooks` — 属于用户数据丢失|
|2|**不要给 ****`AppType::spec()`**** 加 ****`_ =>`**** 分支**|源码注释明确禁止；加了就失去「新增应用必须写全」的编译期保护|
|3|**不要改 ****`SCHEMA_VERSION`**|CONTRIBUTING 规定：非协作者改这个，PR 被自动关闭|
|4|**不要碰 ****`cloudModels`**** / ****`defaultModel`**** / ****`autoModels`**** / ****`selectedAuthType`**|这些属于 Easy Code 官方托管模型线，与 CC Switch 无关|
|5|**不要用 ****`serde_json`**** 直接 round\-trip ****`settings.json`**|会丢掉 JSONC 注释与 BOM，并重排整个文件|
|6|**不要修改 ****`D:/code/easycodeclient`**|它是只读参考实现|
|7|**不要引入新的 crate 依赖**|现有依赖已够用（`indexmap`、`serde_json`、`json5` 等）|

---

## 1\. 环境与基线

### 1\.1 基线检查（动手前先跑一遍，确认起点是绿的）

```bash
cd /d/code/cc-switch

# 全新克隆时必需，否则 cargo 编译失败
mkdir -p dist

pnpm install
pnpm typecheck

cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
export CC_SWITCH_TEST_HOME="$(mktemp -d)"   # 隔离测试，避免写坏真实 ~/.cc-switch
cargo test
```

### 1\.2 分支

```bash
git checkout -b feat/easycode upstream/main   # 若无 upstream 则用 origin/main
```

### 1\.3 提交规范（Conventional Commits）

```
feat(easycode): add Easy Code agent support
```

---

## 2\. 不可变输入：Easy Code 配置事实

以下事实来自 Easy Code 源码与本机真实配置，**直接照用，不要自行推测**。

### 2\.1 数据目录

```
~/.easycode-user/                      # 全局
├── custom-models.json                 ★ 供应商数组（本任务主战场）
├── settings.json                      ★ 全局设置（只改 preferredModel 一个键）
├── client-features.json               服务端下发开关（含 disableCustomModels）
├── skills/<name>/SKILL.md             阶段 2 才用
├── DEEPV.md                           阶段 2 才用
├── jwt-token.json                     官方账号（不接）
└── chats/  history/                   会话（不接）

<项目>/.easycode/settings.json         项目级设置（不接）
```

路径常量（Easy Code 源码 `customModelsStorage.ts:23`、`userSettingsPatch.ts:12`、`clientFeatures.ts:34` 三处一致）：

```typescript
const SETTINGS_DIRECTORY_NAME = '.easycode-user';
```

### 2\.2 `custom-models.json` 结构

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
      "enabled": true,
      "headers": { "chatgpt-account-id": "...", "originator": "codex_cli_rs" }
    }
  ]
}
```

字段表（来源 `customModel.ts:549interface CustomModelConfig`）：

|字段|类型|必填|说明|
|---|---|---|---|
|`displayName`|string|✅|显示名，**同时是唯一标识符**|
|`provider`|enum|✅|见 2\.3|
|`baseUrl`|string|✅|API 基础地址|
|`apiKey`|string|✅|支持 `${ENV_VAR}` 替换；ollama 可为空|
|`modelId`|string|✅|实际模型名|
|`maxTokens`|number|❌|上下文窗口|
|`maxOutputTokens`|number|❌|单次输出上限，**上限 50000**，超了会被 Easy Code 加载时删掉并回落 32K|
|`enabled`|boolean|❌|`false` 的条目被跳过|
|`headers`|Record\<string,string\>|❌|额外 HTTP 头|
|`timeout`|number|❌|毫秒|
|`thinking`|object|❌|`{mode, effort, budgetTokens}`，本任务可整体透传不解析|

### 2\.3 `provider` 枚举（5 个值）

```
openai             OpenAI 兼容
openai-responses   OpenAI Responses API
anthropic          Anthropic Messages
gemini             Google GenAI 原生
ollama             Ollama 原生（唯一不要求 apiKey）
```

来源：`customModel.ts:17type CustomModelProvider`。

### 2\.4 `settings.json` 的顶层键（本机实测 13 个）

```
cloudModels  selectedAuthType  customThemes  defaultModel  autoModels
modelOverrides  preferredModel  mcpServers  theme  hooks
preferredLanguage  terminalShell  computerUseEnabled  lastHistoryCleanupCheck
```

**本任务只读写 ****`preferredModel`****，其它 12 个键一律不许增删改。**

### 2\.5 当前生效模型指针

```
preferredModel = "custom:{provider}:{modelId}@{baseUrlHash}"
```

哈希算法（`customModel.ts:694generateCustomModelId`）：

```javascript
const hashString = (str) => {
  let hash = 0;
  for (let i = 0; i < str.length; i++) {
    const char = str.charCodeAt(i);
    hash = (hash << 5) - hash + char;
    hash = hash & hash;                              // 转 32 位有符号
  }
  return Math.abs(hash).toString(36).substring(0, 6); // 取前 6 位
};
`custom:${provider}:${modelId}@${hashString(baseUrl)}`
```

**强制测试向量（必须写进单测）**：

```
hashString("https://chatgpt.com/backend-api/codex") === "tvbeu3"
```

此向量已用本机真实配置验证一致。

### 2\.6 容错语义（决定写入策略）

Easy Code 读取模型 ID 时有三层回退（`config.ts:1090getCustomModelConfig`）：

1. 精确匹配：`generateCustomModelId(model) === modelId`

2. 旧格式：`custom:{displayName}`

3. Stale\-hash 回退：按 `provider + modelId` 精确 / 前缀匹配 / 同 provider 唯一配置兜底

**含义**：hash 写错不会导致「完全不可用」，但我们仍要写对，因为要保证模型选择器高亮正确。

### 2\.7 两个会「让配置看起来无效」的坑

**坑 1：服务端软开关**

`clientFeatures.ts` 定义了 `disableCustomModels: boolean`，经 `GET /api/config/features` 下发，落盘 `~/.easycode-user/client-features.json`。

为 `true` 时 Easy Code **完全不加载 ****`custom-models.json`**（文件不动，但不读）。

→ 实现「切换后验证」逻辑时必须先检查这个文件；否则会把「服务端禁用」误判成「我们写错了」。

**坑 2：****`maxOutputTokens`**** 超限被静默清理**

超过 `MAX_CUSTOM_MODEL_OUTPUT_TOKENS`（50000）的值，Easy Code 加载时按非法值删除该项并回落 32K 兜底。

→ 前端表单必须把 `maxOutputTokens` 校验到 ≤ 50000。

---

## 3\. 步骤 1：写 `src-tauri/src/easycode_config.rs`（纯 Rust，可独立验证）

**这一步不碰任何现有文件**，先把这个文件写对、单测跑绿。

### 3\.1 参考范式

|参考文件|行数|学什么|
|---|---|---|
|`src-tauri/src/zcode_config.rs`|1965|头部文档注释风格、进程级写锁、`atomic_write_private`、`IndexMap` 用法|
|`src-tauri/src/opencode_config.rs`|1536|`get_providers() -> Result<Map<String, Value>, AppError>` 形态|

### 3\.2 数据结构

```rust
use crate::config::atomic_write_private;
use crate::error::AppError;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// `~/.easycode-user/custom-models.json` 里的一条模型
///
/// 字段与 Easy Code 的 `CustomModelConfig`（packages/core/src/types/customModel.ts:549）一一对应。
/// `extra` 兜住我们没建模的字段（如 `thinking`），保证读-改-写不丢数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EasyCodeModel {
    pub display_name: String,
    pub provider: String,
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    /// 未建模的字段原样保留（thinking 等）
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
```

> `#[serde(flatten)] extra` 是**必需**的，不是可选优化。Easy Code 侧还有 `thinking` 等字段，不保留会在我们写回时丢配置。
> 
> 

### 3\.3 哈希与 ID 生成（可直接粘贴）

```rust
/// 复刻 Easy Code 的 `generateCustomModelId`（customModel.ts:694）。
///
/// JS 原实现：
/// ```js
/// let hash = 0;
/// for (let i = 0; i < str.length; i++) {
///   hash = (hash << 5) - hash + str.charCodeAt(i);
///   hash = hash & hash;                     // 强制 32 位有符号
/// }
/// Math.abs(hash).toString(36).substring(0, 6);
/// ```
/// `charCodeAt` 取的是 UTF-16 码元，所以这里用 `encode_utf16`，不能用 `chars()`。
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

    // JS 的 substring(0, 6) 取前 6 位，不是后 6 位
    String::from_utf8(digits.into_iter().take(6).collect()).unwrap_or_default()
}

/// `custom:{provider}:{modelId}@{baseUrlHash}`
pub fn generate_custom_model_id(provider: &str, model_id: &str, base_url: &str) -> String {
    format!(
        "custom:{}:{}@{}",
        provider,
        model_id,
        easycode_base_url_hash(base_url)
    )
}
```

**必须写的单测**：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_hash_matches_easy_code() {
        // 与本机真实 preferredModel 一致的向量
        assert_eq!(
            easycode_base_url_hash("https://chatgpt.com/backend-api/codex"),
            "tvbeu3"
        );
    }

    #[test]
    fn model_id_format_matches_easy_code() {
        assert_eq!(
            generate_custom_model_id(
                "openai-responses",
                "gpt-6.2-sol",
                "https://chatgpt.com/backend-api/codex"
            ),
            "custom:openai-responses:gpt-6.2-sol@tvbeu3"
        );
    }
}
```

### 3\.4 路径解析

参照 `settings.rs:1391` 的 `get_zcode_override_dir()` 写法，在 `settings.rs` 中新增：

```rust
pub fn get_easycode_override_dir() -> Option<PathBuf> {
    read_settings()
        .easycode_config_dir
        .as_deref()
        .map(resolve_override_path)
}
```

并在 `Settings` 结构体加字段 `easycode_config_dir: Option<String>`（与 `zcode_config_dir` 同款，含 serde rename 规则照抄）。

```rust
fn easycode_home() -> PathBuf {
    if let Some(dir) = crate::settings::get_easycode_override_dir() {
        return dir;
    }
    dirs::home_dir()
        .unwrap_or_default()
        .join(".easycode-user")
}

fn custom_models_path() -> PathBuf {
    easycode_home().join("custom-models.json")
}

fn user_settings_path() -> PathBuf {
    easycode_home().join("settings.json")
}
```

> 若仓库里没有 `dirs` crate，看 `zcode_config.rs` / `config.rs` 里现成的家目录获取写法，照抄那一个，**不要新加依赖**。
> 
> 

### 3\.5 进程级写锁

照抄 `zcode_config.rs:46` 的模式（写锁是必需的，因为 `custom-models.json` 与 `settings.json` 都是「读\-改\-写」）：

```rust
fn easycode_config_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}
```

### 3\.6 读写函数

```rust
/// 读所有模型。返回 id → 模型 JSON 的映射，id 用 `generate_custom_model_id` 生成。
pub fn get_providers() -> Result<Map<String, Value>, AppError>

/// 该 id 是否已存在于 native 文件
pub fn provider_key_exists(id: &str) -> bool

/// 从 native 文件移除（只删目标条目，其余原样保留）
pub fn remove_provider(id: &str) -> Result<(), AppError>

/// 把一条模型写入/更新到 custom-models.json
/// - 按 displayName 定位已有条目；不存在则追加
/// - 整份写回前先读原文件，保留其它条目与未知字段
pub fn upsert_model(model: &EasyCodeModel) -> Result<(), AppError>

/// 切换生效模型：**只改 settings.json 的 preferredModel 一个键**
pub fn set_active(id: &str) -> Result<(), AppError>
```

### 3\.7 `set_active` 的实现纪律（最关键的一段）

**必须**用 `src-tauri/src/jsonc_document.rs` 的 `JsoncDocument`，它是保留格式的 JSONC/JSON5 编辑器：

```rust
// src-tauri/src/jsonc_document.rs:1
//! Format-preserving JSONC/JSON5 editing shared by config business layers.
//! File selection, locking, snapshots and rollback belong to the caller.
```

正确流程：

```
1. 读 settings.json 文本（不存在则视为 {}）
2. JsoncDocument::parse(&text)
3. 只把 preferredModel 设为新值（其它键一律不动）
4. 序列化回文本，用 atomic_write_private 写入（0600）
```

**禁止做法**：

```rust
// ❌ 绝对不要这样：会抹掉 theme / mcpServers / autoModels / 注释 / BOM
let mut v: Value = serde_json::from_str(&text)?;
v["preferredModel"] = json!(new_id);
fs::write(path, serde_json::to_string_pretty(&v)?)?;
```

**验收断言**（写进单测）：

```
构造一份含以下内容的 settings.json：
  - 一个 // 行注释
  - 一个 /* 块注释 */
  - theme / mcpServers / autoModels / cloudModels 四个键
调用 set_active 后：
  - preferredModel 变成新值
  - 四个键内容逐字节不变
  - 两个注释仍在
```

### 3\.8 步骤 1 的验证

```bash
cd src-tauri
cargo fmt
cargo clippy --all-targets -- -D warnings
CC_SWITCH_TEST_HOME="$(mktemp -d)" cargo test easycode
```

全绿才进步骤 2。

---

## 4\. 步骤 2：加 `AppType::EasyCode` 变体，然后让编译器带你补完

### 4\.1 已知必改的 5 个位置（`src-tauri/src/app_config.rs`）

**① 枚举（约 :324）**

```rust
pub enum AppType {
    // ... 现有 19 个
    Qoder,
    EasyCode,     // ← 新增
}
```

**② ****`spec()`****（约 :370）—— 绝不加 ****`_ =>`**

```rust
AppType::EasyCode => AppSpec {
    id: "easycode",
    additive: true,        // 供应商共存于 custom-models.json
    local_proxy: false,
    route_mode: false,
    stack: false,
},
```

**③ ****`display_name()`****（约 :516）—— 每个变体都要写全**

```rust
AppType::EasyCode => "Easy Code",
```

**④ ****`ALL`****（约 :541）—— 数组长度必须同步改**

```rust
pub const ALL: [AppType; 20] = [    // ← 19 改成 20
    // ...
    AppType::Qoder,
    AppType::EasyCode,
];
```

**⑤ ****`FromStr`****（约 :600）—— 唯一别名表**

```rust
"easycode" | "easy-code" | "easy_code" => Ok(AppType::EasyCode),
```

> `app_specs_match_shared_fixture` 测试里有一条 `app.as_str().parse::<AppType>().unwrap() == app`，别名表漏了会直接红。
> 
> 

### 4\.2 编译器驱动补完

```bash
cd src-tauri
cargo check --all-targets 2>&1 | grep "AppType::EasyCode" | head -50
```

逐条处理。**大部分错误是「加进已有的分组臂」**，例如：

```rust
// 改前
AppType::Claude | AppType::Codex | AppType::Gemini => Ok(false),

// 改后（Easy Code 走这一支：无 native 单文件 provider 语义）
AppType::Claude | AppType::Codex | AppType::Gemini | AppType::EasyCode => Ok(false),
```

### 4\.3 已知必改的落点：`src-tauri/src/services/provider/live.rs`

两个 match（约 :26 与 :69）：

```rust
// 读取分支
AppType::EasyCode => crate::easycode_config::get_providers()
                          .map(|m| m.contains_key(provider_id)),

// 移除分支
AppType::EasyCode => crate::easycode_config::remove_provider(provider_id),
```

**注意返回类型要对齐**：`get_providers()` 返回 `Map<String, Value>`，而该 match 的兄弟分支有的是 `Ok(bool)`、有的是 `Result<Map<..>>`。**打开文件看清该 match 的返回类型再写**，不要直接抄上面两行。

### 4\.4 直到这个数字变成 0

```bash
cd src-tauri
cargo check --all-targets 2>&1 | grep -c "AppType::EasyCode"
# 期望输出：0
```

然后跑全量：

```bash
cargo clippy --all-targets -- -D warnings
CC_SWITCH_TEST_HOME="$(mktemp -d)" cargo test
```

---

## 5\. 步骤 3：命令层

### 5\.1 新增命令

`src-tauri/src/commands/` 下新建 `easycode.rs`（或按现有 config 命令的组织方式并入）：

```rust
#[tauri::command]
pub async fn easycode_get_providers() -> Result<...> 
#[tauri::command]
pub async fn easycode_upsert_model(model: EasyCodeModel) -> Result<()>
#[tauri::command]
pub async fn easycode_remove_provider(id: String) -> Result<()>
#[tauri::command]
pub async fn easycode_set_active(id: String) -> Result<()>
```

### 5\.2 必须注册

在 `src-tauri/src/lib.rs` 的 `generate_handler![...]` 里加上这些函数名。

**漏了会怎样**：`tests/lib/registeredCommands.test.ts` 会扫描 `generate_handler!` 并反查前端 `invoke`，两侧不一致直接失败。

### 5\.3 前端封装

在 `src/lib/api/` 下加调用封装（参考现有 `src/lib/api/qoder.ts` 的组织方式）。

---

## 6\. 步骤 4：前端

### 6\.1 `src/lib/api/types.ts` —— `AppId` 联合类型

`:2` 处的 19 项联合类型末尾加：

```typescript
export type AppId =
  | "claude"
  // ... 现有 19 个
  | "zcode"
  | "qoder"
  | "easycode";   // ← 新增
```

### 6\.2 `src/config/appSpecs.ts` —— `APP_SPECS`

在 `APP_SPECS` 对象里加一项（12 项必须全写，`satisfies` 会校验漏项）：

```typescript
easycode: {
  localProxy: false,
  routeMode: false,
  stack: false,
  additive: true,
  skills: false,
  mcp: false,
  prompts: false,
  plugins: false,
  managedAccount: false,
  piFamily: false,
  editorView: false,
  officialSubscription: false,
},
```

键的顺序 = 默认应用顺序（侧栏、应用页）。`APP_IDS`（`:327`）由 `Object.keys(APP_SPECS)` 自动派生，**不要手写应用清单**。

### 6\.3 `src/config/directoryApps.ts` —— 配置目录

```typescript
{
  app: "easycode",
  field: "easycodeConfigDir",
  defaultFolder: ".easycode-user",
  placeholderKey: "settings.browsePlaceholderEasycode",
  syncsLive: true,
},
```

同步在 `Settings` 类型里加 `easycodeConfigDir?: string`。

### 6\.4 `src/config/appConfig.tsx` —— `APP_ICON_MAP`（约 :51）

```typescript
easycode: {
  label: "Easy Code",
  icon: (
    <ProviderIcon icon="easycode" name="Easy Code" size={14} showFallback={false} />
  ),
  activeClass:
    "bg-teal-500/10 ring-1 ring-teal-500/20 hover:bg-teal-500/20 text-teal-600 dark:text-teal-400",
  badgeClass:
    "bg-teal-500/10 text-teal-700 dark:text-teal-300 hover:bg-teal-500/20 border-0 gap-1.5",
},
```

> 颜色选一个现有应用没占用的（cyan/indigo/rose 等已被占用）。
> 
> 

### 6\.5 图标

- 新增 `src/icons/extracted/easycode.svg`

- 在 `src/icons/extracted/metadata.ts` 加条目

- 在 `src/icons/extracted/index.ts` 导出

参照最近一次新增应用（ZCode）的提交里这三处改法。

### 6\.6 `src/components/providers/forms/ProviderForm.tsx` —— 表单分派

**这是最容易漏的地方。** 文件里有一条按 `appId` 的 if 链（约 :395\-400）：

```typescript
if (props.appId === "kimi")      return <KimiProviderForm {...props} />;
if (props.appId === "copilot")   return <CopilotProviderForm {...props} />;
if (props.appId === "mcode" || props.appId === "dsh") ...
if (props.appId === "workbuddy") return <WorkBuddyProviderForm {...props} />;
if (props.appId === "codebuddy") return <CodebuddyProviderForm {...props} />;
```

在链上加入：

```typescript
if (props.appId === "easycode")  return <EasyCodeProviderForm {...props} />;
```

**同时检查同文件后面的三元链**（约 :552\-580，决定 baseUrl / apiKey 字段如何提取），按 `zcode` 那一支的写法补上 `easycode` 分支。

### 6\.7 新建 `src/components/providers/forms/EasyCodeProviderForm.tsx`

参照 `ZCodeProviderForm` / `OpencodeProviderForm` 的结构。字段清单：

|字段|控件|校验|
|---|---|---|
|`displayName`|文本|必填；**全局唯一**，重名时提示用户改名|
|`provider`|Select（5 选项）|必填|
|`baseUrl`|文本|必填，URL 格式|
|`apiKey`|密码框|`provider === "ollama"` 时可空，其余必填|
|`modelId`|文本|必填|
|`maxTokens`|数字|可选，正整数|
|`maxOutputTokens`|数字|可选，**≤ 50000**（超了 Easy Code 会删掉）|
|`enabled`|开关|默认 true|
|`headers`|KV 编辑器|可选|

**不要**在表单里暴露 `thinking`（本阶段整体透传，解析留给阶段 2）。

### 6\.8 i18n：8 个语言文件全改

```
src/i18n/locales/{zh,zh-TW,en,de,ja,ko,tr,ru}.json
```

**找齐所有需要加的 key 的方法**（不要凭猜）：

```bash
cd /d/code/cc-switch
grep -rn "browsePlaceholderZcode\|\"zcode\"" src/i18n/locales/en.json
```

把 ZCode / Qoder 用到的每一类 key 逐条复制、改名为 Easy Code 版本。至少覆盖：

- 应用显示名

- 设置页目录占位文案（`settings.browsePlaceholderEasycode`）

- 供应商表单的字段标签与错误提示

- 空状态文案

**硬约束**（`tests/config/localeParity.test.ts` 会红）：

- 8 个文件必须**全都有**这个 key

- `{{variables}}` 与 `<1></1>` 富文本标签在所有语言中保持原样

- 技术字面量（文件名、命令）不翻译

### 6\.9 步骤 4 的验证

```bash
pnpm typecheck      # 严格模式：未使用变量即报错
pnpm format:check
pnpm knip           # 会揪出「加了但没接上」的导出
pnpm test:unit
```

`knip` 报未使用导出时，说明某处接线漏了，**不要通过删导出来消警**，去找该接的地方。

---

## 7\. 步骤 5：重新生成两份 golden 文件

改动 `AppType::spec()` 和有顺序的应用清单后，两份 fixture 必须重新生成。

```bash
cd src-tauri

# 1) tests/config/appSpecs.json （来自 AppType::spec）
CC_SWITCH_UPDATE_GOLDEN=1 cargo test app_specs_match_shared_fixture

# 2) tests/config/backendConstants.json （含 appOrder）
CC_SWITCH_UPDATE_GOLDEN=1 cargo test backend_constants_match_shared_fixture
```

然后：

```bash
git diff tests/config/appSpecs.json tests/config/backendConstants.json
```

**人工确认**：diff 里只应出现 `easycode` 相关的新增行，不应该有其它应用的值被改。出现意外改动说明改错了，回滚重来。

最后跑前端对拍：

```bash
cd /d/code/cc-switch
pnpm test:unit --project=node-unisolated tests/config/appSpecs.test.ts tests/config/backendConstants.test.ts
```

---

## 8\. 步骤 6：全量验收

### 8\.1 命令

```bash
cd /d/code/cc-switch
pnpm typecheck && pnpm format:check && pnpm knip && pnpm test:unit && pnpm build:renderer

cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
CC_SWITCH_TEST_HOME="$(mktemp -d)" cargo test
```

### 8\.2 手工功能验收（必须实际跑，不能只看测试绿）

在 `~/.easycode-user/` 下**备份**两份文件，然后逐条验证：

```bash
cp ~/.easycode-user/custom-models.json ~/.easycode-user/custom-models.json.bak
cp ~/.easycode-user/settings.json      ~/.easycode-user/settings.json.bak
```

|\#|操作|期望|
|---|---|---|
|1|启动 CC Switch|侧栏出现 Easy Code，图标正常|
|2|打开 Easy Code 供应商页|列出 native 文件里的现有模型（本机应为 12 条）|
|3|添加一个新供应商并保存|`custom-models.json` 多一条；**其余 11 条逐字节不变**|
|4|切换到该供应商|`settings.json` 的 `preferredModel` 变成 `custom:{provider}:{modelId}@{hash}`|
|5|检查 `settings.json`|`theme`、`mcpServers`、`autoModels`、`cloudModels`、`customThemes`、`hooks` 全部还在|
|6|手工在 `settings.json` 里加一行 `// test` 注释，再切换一次|注释仍在|
|7|删除该供应商|只删目标条目；其它条目不变|
|8|打开 Easy Code 客户端|模型选择器里能看到/选中该模型|
|9|8 种语言切换|无缺 key、无显示原始 key|

### 8\.3 若第 8 步失败（Easy Code 看不到新模型）

按顺序排查：

1. **服务端软开关**：看 `~/.easycode-user/client-features.json` 的 `disableCustomModels` 是否为 `true`。为 `true` 则根本不加载，属预期行为，不是 bug

2. **是否需要重启**：Easy Code 可能在启动时读一次配置。杀掉进程重开再试

3. **JSON 结构坏了**：Easy Code 遇到解析失败会**什么都不加载**。用 `node -e "JSON.parse(require('fs').readFileSync(path,'utf8'))"` 确认

4. **`enabled`**** 为 false**：该条目会被跳过

5. **hash 算错**：比对 `preferredModel` 与 `generate_custom_model_id` 的输出

> 第 2 条若确认为「必须重启」，按 `src/types/proxy.ts:110` 的 `CodexStaleClients` 模式加提示，**并在 PR 描述里说明**。
> 
> 

---

## 9\. 已知坑清单（每条都有源码依据）

|\#|坑|依据|应对|
|---|---|---|---|
|1|`settings.json` 三端共写，整份覆盖会丢用户数据|Easy Code `customModelsStorage.ts:60-70` 注释：「CLI、桌面端、VS Code 都写这份文件」|只用 `JsoncDocument` 改单键|
|2|固定的 `.tmp` 文件名会互相踩|同上注释提到 `#16`|用 `atomic_write_private`（仓库已有唯一临时名机制）|
|3|`displayName` 是唯一标识，重名会互相覆盖|`customModel.ts:550` 注释「同时作为唯一标识符」|写入前查重，冲突时加后缀|
|4|`maxOutputTokens` \> 50000 被静默删除|`customModelsStorage.tsdropIllegalOutputCap`|表单校验 ≤ 50000|
|5|`ollama` 不要求 apiKey|`customModel.tsproviderRequiresApiKey`|表单条件校验|
|6|`enabled: false` 的条目被完全跳过|`config.ts:1096if (model.enabled === false) return false;`|切换时确保写 `enabled: true`|
|7|文件损坏时 Easy Code 会把原文件改名留底再写|`customModelsStorage.tspreserveExistingBeforeOverwrite`|我们写之前也要先确认能解析，坏了就报错不覆盖|
|8|`AppType::spec()` 加 `_ =>` 会破坏编译期保护|`app_config.rs:369` 注释|不加|
|9|`AppType::ALL` 的数组长度是硬编码的 `[AppType; 19]`|`app_config.rs:541`|同步改 20|
|10|命令没注册会被契约测试拦|`tests/lib/registeredCommands.test.ts`|改完 `generate_handler!`|

---

## 10\. 需要人工确认的事项（Agent 不要自行决定）

|\#|事项|为什么不能自动决定|
|---|---|---|
|1|`AppType` 在 `ALL` 里的位置|决定侧栏默认顺序，是产品决策|
|2|图标 SVG 内容与选中态配色|视觉决策|
|3|Easy Code 是否需要「重启生效」提示|取决于 8\.3 第 2 条实测结果|
|4|是否要接入「统一供应商」同步|属于阶段 2\+ 范围，超出本工作单|
|5|是否提交上游 PR|CONTRIBUTING 要求先开 issue；且 121 文件规模会被判 large PR|

---

## 附录 A：文件改动总表

### 新增

```
src-tauri/src/easycode_config.rs
src-tauri/src/commands/easycode.rs
src/components/providers/forms/EasyCodeProviderForm.tsx
src/config/easycodeProviderPresets.ts
src/icons/extracted/easycode.svg
```

### 修改（Rust）

```
src-tauri/src/app_config.rs                     枚举 / spec / display_name / ALL(19→20) / FromStr
src-tauri/src/settings.rs                       easycode_config_dir 字段 + get_easycode_override_dir()
src-tauri/src/services/provider/live.rs         两个 match 分支
src-tauri/src/commands/mod.rs                   模块声明
tauri src-tauri/src/lib.rs                      generate_handler! 注册
src-tauri/src/services/provider/mod.rs          编译器报出的缺分支
tests/config/appSpecs.json                      golden 重新生成
src-tauri/tests/config/backendConstants.json    golden 重新生成
```

### 修改（前端）

```
src/lib/api/types.ts                            AppId 联合类型 + Settings 字段
src/config/appSpecs.ts                          APP_SPECS
src/config/directoryApps.ts                     DIRECTORY_APPS
src/config/appConfig.tsx                        APP_ICON_MAP
src/components/providers/forms/ProviderForm.tsx if 链 + 三元链
src/icons/extracted/metadata.ts                 图标元数据
src/icons/extracted/index.ts                    导出
src/i18n/locales/*.json                         8 个文件
src/lib/api/                                    调用封装
```

---

## 附录 B：关键类型速查

### CC Switch 的 `Provider`（`src-tauri/src/provider.rs:35`）

```rust
pub struct Provider {
    pub id: String,
    pub name: String,
    #[serde(rename = "settingsConfig")]
    pub settings_config: Value,          // ← Easy Code 的一条模型存这里
    pub website_url: Option<String>,
    pub category: Option<String>,
    pub created_at: Option<i64>,
    pub sort_index: Option<usize>,
    pub notes: Option<String>,
    pub meta: Option<ProviderMeta>,     // 不写入 live 配置，仅存于 ~/.cc-switch/config.json
    pub icon: Option<String>,
    pub icon_color: Option<String>,
    pub in_failover_queue: bool,
}
```

### 累加式配置模块的公开签名范式

```rust
// opencode_config.rs:186 / zcode_config.rs:1176
pub fn get_providers() -> Result<Map<String, Value>, AppError>

// opencode_config.rs:566 / zcode_config.rs:1228
pub fn remove_provider(id: &str) -> Result<(), AppError>
```

### 原子写

```rust
// src-tauri/src/config.rs:482 —— 0600 权限，唯一临时名，temp + rename
pub fn atomic_write_private(path: &Path, data: &[u8]) -> Result<(), AppError>
```

### Easy Code 的测试环境变量（写集成测试时用）

```
EASYCODE_CUSTOM_MODELS_FILE   把 custom-models.json 指到别处
EASYCODE_USER_SETTINGS_FILE   把 settings.json 指到别处
```

在 CC Switch 侧做端到端测试时，通过 env 把 Easy Code 的路径指到临时目录，**绝不碰真实家目录**。

---

## 附录 C：一句话进度表

```
[ ] 步骤 1  easycode_config.rs + 哈希单测          cargo test easycode 绿
[ ] 步骤 2  AppType 变体 + 编译器补完              cargo check 中 AppType::EasyCode 计数 = 0
[ ] 步骤 3  命令层 + generate_handler! 注册        registeredCommands 测试绿
[ ] 步骤 4  前端（表单/图标/i18n 8 份）            typecheck + knip + test:unit 绿
[ ] 步骤 5  golden 重新生成                        git diff 只有 easycode 行
[ ] 步骤 6  全量验收 + 手工 9 条验收               全绿
```

---

## 附录 D：事实来源索引

|结论|来源|
|---|---|
|AppType 19 变体|`src-tauri/src/app_config.rs:324`|
|spec\(\) 无 `_ =>`|`app_config.rs:369` 注释|
|display\_name\(\) 每变体必写|`app_config.rs:516`|
|`ALL: [AppType; 19]`|`app_config.rs:541`|
|FromStr 唯一别名表|`app_config.rs:600`|
|appSpecs golden 测试名|`app_config.rs:1183app_specs_match_shared_fixture`|
|backendConstants golden|`frontend_parity_tests.rs:5` 注释|
|Provider 结构体|`provider.rs:35`|
|atomic\_write\_private 0600|`config.rs:482`|
|目录覆盖模式|`settings.rs:1391get_zcode_override_dir`|
|JSONC 保留格式编辑|`jsonc_document.rs:1`|
|AppId 19 项联合类型|`src/lib/api/types.ts:2`|
|APP\_IDS 由 APP\_SPECS 派生|`src/config/appSpecs.ts:327`|
|APP\_ICON\_MAP|`src/config/appConfig.tsx:51`|
|表单 if 链|`src/components/providers/forms/ProviderForm.tsx:395-400`|
|AppType:: 出现 121 文件|`grep -rl "AppType::" src-tauri/src | wc -l`|
|mod\.rs 569 处 / live\.rs 186 处|同上逐文件统计|
|Easy Code 目录 `.easycode-user`|`packages/core/src/config/customModelsStorage.ts:23` 等三处|
|CustomModelConfig 字段|`packages/core/src/types/customModel.ts:549`|
|5 种协议枚举|`customModel.ts:17`|
|ID 哈希算法|`customModel.ts:694`|
|三层回退容错|`packages/core/src/config/config.ts:1090`|
|disableCustomModels 软开关|`clientFeatures.ts:33`|
|三端共写 / \.tmp 互踩|`customModelsStorage.ts:60-70` 注释|
|50K 上限清理|`customModelsStorage.tsdropIllegalOutputCap`|
|测试环境变量|`customModelsStorage.ts:35`、`userSettingsPatch.ts:24`|
|CLI 可执行名 `easycode`|`packages/cli/package.json` bin|
|hash 验证 tvbeu3|本地 node 复算 \+ 本机 settings\.json 实测|

