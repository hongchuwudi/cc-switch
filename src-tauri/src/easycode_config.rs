//! Live config support for Easy Code (an in-house AI coding agent).
//!
//! Two files are managed, both under `~/.easycode-user/`:
//! - `custom-models.json`: an additive array of models under the `models` key.
//! - `settings.json`: only the `preferredModel` key is touched when switching.
//!
//! `settings.json` is read/written by the Easy Code CLI, desktop app and editor
//! extension, so it must never be round-tripped through `serde_json` as a whole.
//! Format-preserving edits go through [`JsoncDocument`] instead.

use crate::config::atomic_write_private;
use crate::error::AppError;
use crate::jsonc_document::JsoncDocument;
use crate::sync_utils::lock_file_operation;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MODELS_FILE: &str = "custom-models.json";
const SETTINGS_FILE: &str = "settings.json";

fn easycode_config_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn easycode_home() -> PathBuf {
    if let Some(dir) = crate::settings::get_easycode_override_dir() {
        return dir;
    }
    crate::config::get_home_dir().join(".easycode-user")
}

fn custom_models_path() -> PathBuf {
    easycode_home().join(MODELS_FILE)
}

/// Validate a provider config from the editor/import path.
pub fn validate_provider(config: &Value) -> Result<(), AppError> {
    let model = serde_json::from_value::<EasyCodeModel>(config.clone())
        .map_err(|e| AppError::InvalidInput(format!("Invalid Easy Code model config: {e}")))?;
    if model.display_name.trim().is_empty() {
        return Err(AppError::InvalidInput(
            "Easy Code displayName must not be empty".into(),
        ));
    }
    if model.model_id.trim().is_empty() {
        return Err(AppError::InvalidInput(
            "Easy Code modelId must not be empty".into(),
        ));
    }
    Ok(())
}

/// Easy Code 用户配置根目录（`~/.easycode-user`）。
pub fn data_dir() -> PathBuf {
    easycode_home()
}

fn user_settings_path() -> PathBuf {
    easycode_home().join(SETTINGS_FILE)
}

/// One entry of the `models` array in `custom-models.json`.
///
/// Mirrors Easy Code's `CustomModelConfig`. `extra` keeps fields we do not model
/// (e.g. `thinking`) so a read-modify-write never drops them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EasyCodeModel {
    pub display_name: String,
    pub provider: String,
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Replicates Easy Code's `generateCustomModelId` (customModel.ts:694).
///
/// JS `charCodeAt` yields UTF-16 code units, so `encode_utf16` is required here
/// (iterating `chars()` would be wrong for non-BMP characters). JS
/// `substring(0, 6)` takes the FIRST six digits.
pub fn generate_custom_model_id(provider: &str, model_id: &str, base_url: &str) -> String {
    let mut hash: i32 = 0;
    for unit in base_url.encode_utf16() {
        hash = hash
            .wrapping_shl(5)
            .wrapping_sub(hash)
            .wrapping_add(i32::from(unit));
    }
    let n = hash.wrapping_abs() as u32;

    let mut digits = Vec::new();
    if n == 0 {
        digits.push(b'0');
    }
    let mut remaining = n;
    while remaining > 0 {
        let d = (remaining % 36) as u8;
        digits.push(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        remaining /= 36;
    }
    digits.reverse();
    let suffix = String::from_utf8(digits.into_iter().take(6).collect()).unwrap_or_default();

    format!("custom:{provider}:{model_id}@{suffix}")
}

fn model_id_of(value: &Value) -> Option<String> {
    let parsed = serde_json::from_value::<EasyCodeModel>(value.clone()).ok()?;
    Some(generate_custom_model_id(
        &parsed.provider,
        &parsed.model_id,
        &parsed.base_url,
    ))
}

fn read_text(path: &Path) -> Result<Option<String>, AppError> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let text = std::str::from_utf8(&bytes).map_err(|e| {
                AppError::Config(format!("Invalid UTF-8 in {}: {e}", path.display()))
            })?;
            Ok(Some(text.trim_start_matches('\u{feff}').to_string()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(AppError::io(path, err)),
    }
}

fn write_text(path: &Path, contents: &str) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
    }
    atomic_write_private(path, contents.as_bytes())
}

fn get_providers_from(path: &Path) -> Result<Map<String, Value>, AppError> {
    let Some(text) = read_text(path)? else {
        return Ok(Map::new());
    };
    let root: Value = json5::from_str(&text)
        .map_err(|e| AppError::Config(format!("Invalid {}: {e}", path.display())))?;
    let Some(models) = root.get("models").and_then(Value::as_array) else {
        return Ok(Map::new());
    };

    let mut result = Map::new();
    for model in models {
        if let Some(id) = model_id_of(model) {
            result.insert(id, model.clone());
        }
    }
    Ok(result)
}

/// All models keyed by their Easy Code model id.
pub fn get_providers() -> Result<Map<String, Value>, AppError> {
    let _guard = lock_file_operation(easycode_config_lock());
    get_providers_from(&custom_models_path())
}

pub fn provider_key_exists(id: &str) -> bool {
    get_providers().map(|m| m.contains_key(id)).unwrap_or(false)
}

fn remove_provider_from(path: &Path, id: &str) -> Result<(), AppError> {
    let Some(text) = read_text(path)? else {
        return Ok(());
    };
    let mut document = JsoncDocument::parse(&text)?;
    let Some(models) = document.value().get("models").and_then(Value::as_array) else {
        return Ok(());
    };
    let original_len = models.len();
    let keep: Vec<Value> = models
        .iter()
        .filter(|model| model_id_of(model).as_deref() != Some(id))
        .cloned()
        .collect();
    if keep.len() == original_len {
        return Ok(());
    }

    let mut desired = document.value().clone();
    desired["models"] = json!(keep);
    if document.apply(&desired)? {
        let source = document.validated_source()?;
        write_text(path, &source)?;
    }
    Ok(())
}

/// Remove one model by its generated id, keeping every other entry as is.
pub fn remove_provider(id: &str) -> Result<(), AppError> {
    let _guard = lock_file_operation(easycode_config_lock());
    remove_provider_from(&custom_models_path(), id)
}

fn upsert_model_to(path: &Path, model: &EasyCodeModel) -> Result<(), AppError> {
    let mut new_entry = serde_json::to_value(model)
        .map_err(|e| AppError::Config(format!("Failed to serialize Easy Code model: {e}")))?;
    let text = read_text(path)?.unwrap_or_else(|| "{\n  \"models\": []\n}\n".to_string());
    let mut document = JsoncDocument::parse(&text)?;
    let mut desired = document.value().clone();
    let models = desired
        .get_mut("models")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            AppError::Config(format!("{} must contain a models array", path.display()))
        })?;

    // `displayName` is the unique identifier on the Easy Code side.
    let mut found = false;
    for existing in models.iter_mut() {
        if existing.get("displayName").and_then(Value::as_str) == Some(&model.display_name) {
            *existing = std::mem::take(&mut new_entry);
            found = true;
            break;
        }
    }
    if !found {
        models.push(new_entry);
    }

    if document.apply(&desired)? {
        let source = document.validated_source()?;
        write_text(path, &source)?;
    }
    Ok(())
}

/// Insert or update a model. An existing entry with the same `displayName` is replaced.
pub fn upsert_model(model: &EasyCodeModel) -> Result<(), AppError> {
    let _guard = lock_file_operation(easycode_config_lock());
    upsert_model_to(&custom_models_path(), model)
}

fn set_active_in(path: &Path, id: &str) -> Result<(), AppError> {
    let text = read_text(path)?.unwrap_or_else(|| "{}\n".to_string());
    let mut document = JsoncDocument::parse(&text)?;
    let mut desired = document.value().clone();
    desired["preferredModel"] = json!(id);
    if document.apply(&desired)? {
        let source = document.validated_source()?;
        write_text(path, &source)?;
    }
    Ok(())
}

/// Switch the active model by changing ONLY `preferredModel` in `settings.json`.
pub fn set_active(id: &str) -> Result<(), AppError> {
    let _guard = lock_file_operation(easycode_config_lock());
    set_active_in(&user_settings_path(), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("easycode-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn base_url_hash_matches_easy_code() {
        // Verified against a real local preferredModel value.
        assert_eq!(
            generate_custom_model_id(
                "openai-responses",
                "gpt-6.2-sol",
                "https://chatgpt.com/backend-api/codex"
            ),
            "custom:openai-responses:gpt-6.2-sol@tvbeu3"
        );
    }

    #[test]
    fn model_id_uses_utf16_code_units() {
        // Non-BMP characters count as two UTF-16 units, matching JS charCodeAt.
        let id = generate_custom_model_id("anthropic", "m", "https://example.com/\u{1F600}");
        assert!(id.starts_with("custom:anthropic:m@"));
    }

    fn sample_model(name: &str) -> EasyCodeModel {
        EasyCodeModel {
            display_name: name.to_string(),
            provider: "anthropic".to_string(),
            base_url: "https://api.example.com".to_string(),
            api_key: "sk-test".to_string(),
            model_id: "claude-test".to_string(),
            max_tokens: None,
            max_output_tokens: None,
            enabled: None,
            headers: None,
            timeout: None,
            extra: Map::new(),
        }
    }

    #[test]
    fn upsert_preserves_metadata_and_unknown_fields() {
        let dir = temp_dir("upsert");
        let file = dir.join(MODELS_FILE);
        std::fs::write(
            &file,
            r#"{
  "_metadata": { "version": 3 },
  "models": [
    {
      "displayName": "keep",
      "provider": "openai",
      "baseUrl": "https://keep.example.com",
      "apiKey": "k",
      "modelId": "keep-model",
      "thinking": { "mode": "enabled" }
    }
  ]
}"#,
        )
        .unwrap();

        upsert_model_to(&file, &sample_model("added")).unwrap();

        let result: Value = json5::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(result["_metadata"]["version"], 3);
        assert_eq!(result["models"][0]["thinking"]["mode"], "enabled");
        assert_eq!(result["models"][1]["displayName"], "added");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_replaces_same_display_name() {
        let dir = temp_dir("replace");
        let file = dir.join(MODELS_FILE);
        upsert_model_to(&file, &sample_model("dup")).unwrap();
        let mut changed = sample_model("dup");
        changed.model_id = "new-model".to_string();
        upsert_model_to(&file, &changed).unwrap();

        let result: Value = json5::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let models = result["models"].as_array().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["modelId"], "new-model");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_only_targets_one_entry() {
        let dir = temp_dir("remove");
        let file = dir.join(MODELS_FILE);
        upsert_model_to(&file, &sample_model("one")).unwrap();
        let mut two = sample_model("two");
        two.model_id = "other-model".to_string();
        upsert_model_to(&file, &two).unwrap();

        let id = generate_custom_model_id(&two.provider, &two.model_id, &two.base_url);
        remove_provider_from(&file, &id).unwrap();

        let result: Value = json5::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let models = result["models"].as_array().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["displayName"], "one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_active_preserves_comments_and_other_keys() {
        let dir = temp_dir("settings");
        let file = dir.join(SETTINGS_FILE);
        let original = "{\n  // a line comment\n  /* a block comment */\n  \"theme\": \"dark\",\n  \"preferredModel\": \"old\",\n  \"mcpServers\": {},\n  \"autoModels\": [\"a\"]\n}\n";
        std::fs::write(&file, original).unwrap();

        set_active_in(&file, "custom:anthropic:new@abc123").unwrap();

        let result = std::fs::read_to_string(&file).unwrap();
        assert!(result.contains("// a line comment"));
        assert!(result.contains("/* a block comment */"));
        assert!(result.contains("\"theme\": \"dark\""));
        assert!(result.contains("\"mcpServers\": {}"));
        assert!(result.contains("\"autoModels\": [\"a\"]"));
        assert!(result.contains("custom:anthropic:new@abc123"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
