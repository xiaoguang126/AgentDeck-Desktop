type Props = {
  value: string;
  models: string[];
  onChange: (value: string) => void;
};

function groupModels(models: string[]): Record<string, string[]> {
  const groups: Record<string, string[]> = {};
  for (const model of models) {
    const provider = model.split("/")[0] || "other";
    (groups[provider] ??= []).push(model);
  }
  const preferred = ["openrouter", "opencode"];
  const providers = Object.keys(groups).sort((a, b) => {
    const ia = preferred.indexOf(a);
    const ib = preferred.indexOf(b);
    if (ia !== -1 || ib !== -1) {
      return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
    }
    return a.localeCompare(b);
  });
  const ordered: Record<string, string[]> = {};
  for (const provider of providers) {
    ordered[provider] = groups[provider].sort();
  }
  return ordered;
}

export function ModelSelect({ value, models, onChange }: Props) {
  const groups = groupModels(models);
  const known = models.includes(value);

  return (
    <select value={value} onChange={(event) => onChange(event.target.value)}>
      <option value="">默认模型（不指定）</option>
      {!known && value !== "" && <option value={value}>{value}（当前）</option>}
      {Object.entries(groups).map(([provider, list]) => (
        <optgroup key={provider} label={provider}>
          {list.map((model) => (
            <option key={model} value={model}>
              {model.slice(provider.length + 1)}
            </option>
          ))}
        </optgroup>
      ))}
    </select>
  );
}
