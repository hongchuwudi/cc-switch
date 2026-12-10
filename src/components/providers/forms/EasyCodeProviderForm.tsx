import { useEffect, useMemo, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Form,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from "@/components/ui/form";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { ProviderFormData } from "@/lib/schemas/provider";
import type { ProviderFormProps, ProviderFormValues } from "./ProviderForm";
import { BasicFormFields } from "./BasicFormFields";

const PROVIDERS = [
  "openai",
  "openai-responses",
  "anthropic",
  "gemini",
  "ollama",
] as const;

type ModelConfig = {
  displayName: string;
  provider: string;
  baseUrl: string;
  apiKey: string;
  modelId: string;
  maxTokens?: number;
  maxOutputTokens?: number;
  enabled: boolean;
};

function emptyConfig(): ModelConfig {
  return {
    displayName: "",
    provider: "anthropic",
    baseUrl: "",
    apiKey: "",
    modelId: "",
    enabled: true,
  };
}

function fromSettingsConfig(raw: unknown): ModelConfig {
  const base = emptyConfig();
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return base;
  const value = raw as Record<string, unknown>;
  return {
    displayName: typeof value.displayName === "string" ? value.displayName : "",
    provider:
      typeof value.provider === "string" ? value.provider : base.provider,
    baseUrl: typeof value.baseUrl === "string" ? value.baseUrl : "",
    apiKey: typeof value.apiKey === "string" ? value.apiKey : "",
    modelId: typeof value.modelId === "string" ? value.modelId : "",
    maxTokens:
      typeof value.maxTokens === "number" ? value.maxTokens : undefined,
    maxOutputTokens:
      typeof value.maxOutputTokens === "number"
        ? value.maxOutputTokens
        : undefined,
    enabled: value.enabled !== false,
  };
}

export function EasyCodeProviderForm({
  initialData,
  onSubmit,
  onCancel,
  submitLabel,
  showButtons = true,
  onSubmittingChange,
  onSubmitReadyChange,
}: ProviderFormProps) {
  const { t } = useTranslation();
  const [config, setConfig] = useState<ModelConfig>(() =>
    fromSettingsConfig(initialData?.settingsConfig),
  );
  const form = useForm<ProviderFormData>({
    defaultValues: {
      name: initialData?.name ?? "",
      websiteUrl: initialData?.websiteUrl ?? "",
      notes: initialData?.notes ?? "",
      icon: initialData?.icon ?? "easycode",
      iconColor: initialData?.iconColor ?? "",
      settingsConfig: "",
    },
  });

  const isOllama = config.provider === "ollama";
  const ready = useMemo(() => {
    const name = form.getValues("name").trim();
    return Boolean(
      name &&
        config.provider &&
        config.baseUrl.trim() &&
        /^https?:\/\//.test(config.baseUrl.trim()) &&
        config.modelId.trim() &&
        (isOllama || config.apiKey.trim()) &&
        (config.maxOutputTokens === undefined ||
          config.maxOutputTokens <= 50000),
    );
  }, [config, isOllama, form]);

  useEffect(() => {
    onSubmitReadyChange?.(ready);
  }, [ready, onSubmitReadyChange]);

  const update = (patch: Partial<ModelConfig>) =>
    setConfig((current) => ({ ...current, ...patch }));

  const submit = form.handleSubmit(async (identity) => {
    if (!ready) return;
    onSubmittingChange?.(true);
    try {
      const finalized: ModelConfig = {
        ...config,
        displayName: identity.name.trim(),
        baseUrl: config.baseUrl.trim(),
        apiKey: config.apiKey.trim(),
        modelId: config.modelId.trim(),
      };
      const values: ProviderFormValues = {
        ...identity,
        name: identity.name.trim(),
        websiteUrl: identity.websiteUrl?.trim() ?? "",
        notes: identity.notes?.trim() ?? "",
        meta: initialData?.meta,
        settingsConfig: JSON.stringify(finalized),
      };
      await onSubmit(values);
    } finally {
      onSubmittingChange?.(false);
    }
  });

  return (
    <Form {...form}>
      <form id="provider-form" className="space-y-6" onSubmit={submit}>
        <BasicFormFields form={form} />

        <div className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="easycode-provider">
              {t("easycode.provider", "API Provider")}
            </Label>
            <Select
              value={config.provider}
              onValueChange={(value) => update({ provider: value })}
            >
              <SelectTrigger id="easycode-provider">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {PROVIDERS.map((provider) => (
                  <SelectItem key={provider} value={provider}>
                    {provider}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <FormField
            control={form.control}
            name="name"
            render={({ field }) => (
              <FormItem className="hidden">
                <FormLabel>
                  {t("easycode.displayName", "Display name")}
                </FormLabel>
                <Input {...field} />
                <FormMessage />
              </FormItem>
            )}
          />

          <div className="space-y-2">
            <Label htmlFor="easycode-base-url">
              {t("easycode.baseUrl", "Base URL")}
            </Label>
            <Input
              id="easycode-base-url"
              value={config.baseUrl}
              placeholder="https://api.example.com"
              onChange={(event) => update({ baseUrl: event.target.value })}
            />
          </div>

          <div className="space-y-2">
            <Label htmlFor="easycode-model-id">
              {t("easycode.modelId", "Model ID")}
            </Label>
            <Input
              id="easycode-model-id"
              value={config.modelId}
              onChange={(event) => update({ modelId: event.target.value })}
            />
          </div>

          <div className="space-y-2">
            <Label htmlFor="easycode-api-key">
              {t("easycode.apiKey", "API Key")}
              {isOllama ? ` (${t("easycode.optional", "optional")})` : ""}
            </Label>
            <Input
              id="easycode-api-key"
              type="password"
              value={config.apiKey}
              onChange={(event) => update({ apiKey: event.target.value })}
            />
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="easycode-max-tokens">
                {t("easycode.maxTokens", "Max tokens")}
              </Label>
              <Input
                id="easycode-max-tokens"
                type="number"
                min={1}
                value={config.maxTokens ?? ""}
                onChange={(event) =>
                  update({
                    maxTokens: event.target.value
                      ? Number(event.target.value)
                      : undefined,
                  })
                }
              />
            </div>
            <div className="space-y-2">
              <Label htmlFor="easycode-max-output-tokens">
                {t("easycode.maxOutputTokens", "Max output tokens")}
              </Label>
              <Input
                id="easycode-max-output-tokens"
                type="number"
                min={1}
                max={50000}
                value={config.maxOutputTokens ?? ""}
                onChange={(event) =>
                  update({
                    maxOutputTokens: event.target.value
                      ? Number(event.target.value)
                      : undefined,
                  })
                }
              />
              {config.maxOutputTokens !== undefined &&
                config.maxOutputTokens > 50000 && (
                  <p className="text-sm text-destructive">
                    {t(
                      "easycode.maxOutputTokensError",
                      "Must be at most 50000",
                    )}
                  </p>
                )}
            </div>
          </div>

          <div className="flex items-center gap-2">
            <Switch
              id="easycode-enabled"
              checked={config.enabled}
              onCheckedChange={(checked) => update({ enabled: checked })}
            />
            <Label htmlFor="easycode-enabled">
              {t("easycode.enabled", "Enabled")}
            </Label>
          </div>
        </div>

        {showButtons && (
          <div className="flex justify-end gap-2">
            <Button type="button" variant="outline" onClick={onCancel}>
              {t("common.cancel", "Cancel")}
            </Button>
            <Button type="submit" disabled={!ready}>
              {submitLabel}
            </Button>
          </div>
        )}
      </form>
    </Form>
  );
}
