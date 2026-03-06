import { useEffect, useState, useCallback } from "react";
import type { AlertRule, RuleType, NewAlertRule } from "../types/alerts";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL || "http://localhost:3001";

const RULE_TYPES: { value: RuleType; label: string }[] = [
  { value: "price_divergence", label: "Price Divergence" },
  { value: "ratio_watchdog", label: "Ratio Watchdog" },
  { value: "throughput_breach", label: "Throughput Breach" },
];

const RATIO_OPTIONS = [
  { value: "pe", label: "P/E" },
  { value: "pb", label: "P/B" },
  { value: "ev_ebitda", label: "EV/EBITDA" },
  { value: "de", label: "D/E" },
  { value: "roe", label: "ROE" },
  { value: "roa", label: "ROA" },
  { value: "fcf_yield", label: "FCF Yield" },
  { value: "dividend_yield", label: "Dividend Yield" },
  { value: "current_ratio", label: "Current Ratio" },
  { value: "interest_coverage", label: "Interest Coverage" },
];

const OPERATOR_OPTIONS = [
  { value: "gt", label: ">" },
  { value: "lt", label: "<" },
  { value: "gte", label: ">=" },
  { value: "lte", label: "<=" },
];

const STRAIT_OPTIONS = [
  { value: "hormuz", label: "Strait of Hormuz" },
  { value: "malacca", label: "Strait of Malacca" },
  { value: "suez", label: "Suez Canal" },
  { value: "bab_el_mandeb", label: "Bab el-Mandeb" },
];

function ruleTypeBadgeClass(ruleType: string): string {
  switch (ruleType) {
    case "price_divergence": return "bg-blue-900/40 text-blue-400 border border-blue-800";
    case "ratio_watchdog": return "bg-amber-900/40 text-amber-400 border border-amber-800";
    case "throughput_breach": return "bg-red-900/40 text-red-400 border border-red-800";
    default: return "bg-zinc-800 text-zinc-400 border border-zinc-700";
  }
}

function formatRuleType(ruleType: string): string {
  switch (ruleType) {
    case "price_divergence": return "Price Divergence";
    case "ratio_watchdog": return "Ratio Watchdog";
    case "throughput_breach": return "Throughput Breach";
    default: return ruleType.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
  }
}

interface PriceDivergenceCondition {
  ticker: string;
  threshold_pct: number;
}

interface RatioWatchdogCondition {
  ticker: string;
  ratio: string;
  operator: string;
  threshold: number;
}

interface ThroughputBreachCondition {
  strait: string;
  baseline_window_days: number;
  drop_pct: number;
}

type ConditionForm =
  | ({ type: "price_divergence" } & PriceDivergenceCondition)
  | ({ type: "ratio_watchdog" } & RatioWatchdogCondition)
  | ({ type: "throughput_breach" } & ThroughputBreachCondition);

function buildDefaultCondition(ruleType: RuleType): ConditionForm {
  switch (ruleType) {
    case "price_divergence":
      return { type: "price_divergence", ticker: "", threshold_pct: 5 };
    case "ratio_watchdog":
      return { type: "ratio_watchdog", ticker: "", ratio: "pe", operator: "gt", threshold: 25 };
    case "throughput_breach":
      return { type: "throughput_breach", strait: "hormuz", baseline_window_days: 30, drop_pct: 20 };
  }
}

function conditionToPayload(cond: ConditionForm): Record<string, unknown> {
  const { type: _type, ...rest } = cond;
  return rest as Record<string, unknown>;
}

function RuleRow({
  rule,
  onToggle,
}: {
  rule: AlertRule;
  onToggle: (id: string, enabled: boolean) => void;
}) {
  const [toggling, setToggling] = useState(false);

  const handleToggle = async () => {
    if (toggling) return;
    setToggling(true);
    try {
      await onToggle(rule.id, !rule.enabled);
    } finally {
      setToggling(false);
    }
  };

  return (
    <div className={`p-3 rounded-lg border transition-colors ${rule.enabled ? "bg-zinc-900 border-zinc-800" : "bg-zinc-900/40 border-zinc-800 opacity-60"}`}>
      <div className="flex items-start justify-between gap-2">
        <div className="flex flex-col gap-1 min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-sm font-medium text-zinc-200 truncate">{rule.name}</span>
            <span className={`text-xs px-1.5 py-0.5 rounded-full font-medium shrink-0 ${ruleTypeBadgeClass(rule.rule_type)}`}>
              {formatRuleType(rule.rule_type)}
            </span>
          </div>
          {rule.ticker && (
            <span className="text-xs text-zinc-500 font-mono">{rule.ticker}</span>
          )}
          <span className="text-xs text-zinc-600">Cooldown: {rule.cooldown_hours}h</span>
        </div>

        {/* Toggle */}
        <button
          onClick={() => void handleToggle()}
          disabled={toggling}
          className={`relative inline-flex h-5 w-9 shrink-0 rounded-full border-2 border-transparent transition-colors focus:outline-none disabled:opacity-50 ${
            rule.enabled ? "bg-emerald-600" : "bg-zinc-700"
          }`}
          role="switch"
          aria-checked={rule.enabled}
          title={rule.enabled ? "Disable rule" : "Enable rule"}
        >
          <span
            className={`pointer-events-none inline-block h-4 w-4 rounded-full bg-white shadow-md transition-transform ${
              rule.enabled ? "translate-x-4" : "translate-x-0"
            }`}
          />
        </button>
      </div>
    </div>
  );
}

function AddRuleForm({ onAdded }: { onAdded: () => void }) {
  const [name, setName] = useState("");
  const [ruleType, setRuleType] = useState<RuleType>("price_divergence");
  const [condition, setCondition] = useState<ConditionForm>(buildDefaultCondition("price_divergence"));
  const [cooldown, setCooldown] = useState(24);
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const handleTypeChange = (type: RuleType) => {
    setRuleType(type);
    setCondition(buildDefaultCondition(type));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || submitting) return;
    setSubmitting(true);
    setFormError(null);

    const payload: NewAlertRule = {
      name: name.trim(),
      rule_type: ruleType,
      condition: conditionToPayload(condition),
      cooldown_hours: cooldown,
    };

    try {
      const res = await fetch(`${CORE_URL}/alerts/rules`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (!res.ok) throw new Error(await res.text());
      setName("");
      setRuleType("price_divergence");
      setCondition(buildDefaultCondition("price_divergence"));
      setCooldown(24);
      onAdded();
    } catch (e) {
      setFormError(e instanceof Error ? e.message : "Failed to create rule");
    } finally {
      setSubmitting(false);
    }
  };

  const updateConditionField = <K extends keyof Omit<ConditionForm, "type">>(
    key: K,
    value: ConditionForm[K]
  ) => {
    setCondition((prev) => ({ ...prev, [key]: value } as ConditionForm));
  };

  return (
    <form onSubmit={(e) => void handleSubmit(e)} className="flex flex-col gap-3 p-3 bg-zinc-900 rounded-lg border border-zinc-700">
      <h3 className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">Add Rule</h3>

      {/* Name */}
      <div>
        <label className="text-xs text-zinc-500 block mb-1">Rule Name</label>
        <input
          type="text"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. CVX P/E Watchdog"
          className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm placeholder-zinc-600 focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
          required
        />
      </div>

      {/* Rule Type */}
      <div>
        <label className="text-xs text-zinc-500 block mb-1">Rule Type</label>
        <select
          value={ruleType}
          onChange={(e) => handleTypeChange(e.target.value as RuleType)}
          className="w-full bg-zinc-800 text-zinc-300 rounded-md px-3 py-1.5 text-sm border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
        >
          {RULE_TYPES.map((rt) => (
            <option key={rt.value} value={rt.value}>{rt.label}</option>
          ))}
        </select>
      </div>

      {/* Dynamic condition fields */}
      {condition.type === "price_divergence" && (
        <>
          <div>
            <label className="text-xs text-zinc-500 block mb-1">Ticker</label>
            <input
              type="text"
              value={condition.ticker}
              onChange={(e) => updateConditionField("ticker", e.target.value.toUpperCase())}
              placeholder="CVX"
              className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm uppercase placeholder-zinc-600 focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
            />
          </div>
          <div>
            <label className="text-xs text-zinc-500 block mb-1">
              Threshold % ({condition.threshold_pct}%)
            </label>
            <input
              type="range"
              min={1}
              max={50}
              step={1}
              value={condition.threshold_pct}
              onChange={(e) => updateConditionField("threshold_pct", Number(e.target.value))}
              className="w-full accent-blue-500"
            />
          </div>
        </>
      )}

      {condition.type === "ratio_watchdog" && (
        <>
          <div>
            <label className="text-xs text-zinc-500 block mb-1">Ticker</label>
            <input
              type="text"
              value={condition.ticker}
              onChange={(e) => updateConditionField("ticker", e.target.value.toUpperCase())}
              placeholder="CVX"
              className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm uppercase placeholder-zinc-600 focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
            />
          </div>
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="text-xs text-zinc-500 block mb-1">Ratio</label>
              <select
                value={condition.ratio}
                onChange={(e) => updateConditionField("ratio", e.target.value)}
                className="w-full bg-zinc-800 text-zinc-300 rounded-md px-2 py-1.5 text-sm border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
              >
                {RATIO_OPTIONS.map((r) => (
                  <option key={r.value} value={r.value}>{r.label}</option>
                ))}
              </select>
            </div>
            <div>
              <label className="text-xs text-zinc-500 block mb-1">Operator</label>
              <select
                value={condition.operator}
                onChange={(e) => updateConditionField("operator", e.target.value)}
                className="w-full bg-zinc-800 text-zinc-300 rounded-md px-2 py-1.5 text-sm border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
              >
                {OPERATOR_OPTIONS.map((op) => (
                  <option key={op.value} value={op.value}>{op.label}</option>
                ))}
              </select>
            </div>
          </div>
          <div>
            <label className="text-xs text-zinc-500 block mb-1">Threshold</label>
            <input
              type="number"
              value={condition.threshold}
              onChange={(e) => updateConditionField("threshold", Number(e.target.value))}
              step="0.01"
              className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
            />
          </div>
        </>
      )}

      {condition.type === "throughput_breach" && (
        <>
          <div>
            <label className="text-xs text-zinc-500 block mb-1">Strait</label>
            <select
              value={condition.strait}
              onChange={(e) => updateConditionField("strait", e.target.value)}
              className="w-full bg-zinc-800 text-zinc-300 rounded-md px-3 py-1.5 text-sm border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
            >
              {STRAIT_OPTIONS.map((s) => (
                <option key={s.value} value={s.value}>{s.label}</option>
              ))}
            </select>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="text-xs text-zinc-500 block mb-1">Baseline Window (days)</label>
              <input
                type="number"
                value={condition.baseline_window_days}
                onChange={(e) => updateConditionField("baseline_window_days", Number(e.target.value))}
                min={7}
                max={365}
                className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
              />
            </div>
            <div>
              <label className="text-xs text-zinc-500 block mb-1">Drop % trigger</label>
              <input
                type="number"
                value={condition.drop_pct}
                onChange={(e) => updateConditionField("drop_pct", Number(e.target.value))}
                min={1}
                max={100}
                className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
              />
            </div>
          </div>
        </>
      )}

      {/* Cooldown */}
      <div>
        <label className="text-xs text-zinc-500 block mb-1">Cooldown (hours)</label>
        <input
          type="number"
          value={cooldown}
          onChange={(e) => setCooldown(Number(e.target.value))}
          min={1}
          max={720}
          className="w-full bg-zinc-800 text-white rounded-md px-3 py-1.5 text-sm focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
        />
      </div>

      {formError && (
        <p className="text-xs text-red-400">{formError}</p>
      )}

      <button
        type="submit"
        disabled={!name.trim() || submitting}
        className="w-full bg-blue-600 hover:bg-blue-500 disabled:opacity-50 disabled:cursor-not-allowed text-white py-1.5 rounded-md text-sm font-medium transition-colors"
      >
        {submitting ? "Creating..." : "Create Rule"}
      </button>
    </form>
  );
}

export function AlertRulesManager() {
  const [rules, setRules] = useState<AlertRule[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [showForm, setShowForm] = useState(false);

  const fetchRules = useCallback(() => {
    setError(null);
    fetch(`${CORE_URL}/alerts/rules`)
      .then(async (res) => {
        if (!res.ok) throw new Error(await res.text());
        return res.json() as Promise<AlertRule[]>;
      })
      .then((data) => {
        setRules(data);
        setLoading(false);
      })
      .catch((e: unknown) => {
        setError(e instanceof Error ? e.message : "Failed to load rules");
        setLoading(false);
      });
  }, []);

  useEffect(() => {
    fetchRules();
  }, [fetchRules]);

  const handleToggle = useCallback(async (id: string, enabled: boolean) => {
    const res = await fetch(`${CORE_URL}/alerts/rules/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled }),
    });
    if (!res.ok) {
      console.error("Failed to toggle rule:", await res.text());
      return;
    }
    setRules((prev) => prev.map((r) => (r.id === id ? { ...r, enabled } : r)));
  }, []);

  return (
    <div className="flex flex-col gap-3">
      {/* Header */}
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">
          Alert Rules
        </h2>
        <button
          onClick={() => setShowForm((v) => !v)}
          className="text-xs px-2 py-1 rounded-md bg-zinc-800 hover:bg-zinc-700 text-zinc-300 border border-zinc-700 transition-colors"
        >
          {showForm ? "Cancel" : "+ Add Rule"}
        </button>
      </div>

      {/* Add form */}
      {showForm && (
        <AddRuleForm
          onAdded={() => {
            setShowForm(false);
            fetchRules();
          }}
        />
      )}

      {/* Rules list */}
      {loading && (
        <div className="text-center py-4 text-zinc-500 text-sm">Loading rules...</div>
      )}
      {error && (
        <div className="p-3 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-xs">
          {error}
        </div>
      )}
      {!loading && !error && rules.length === 0 && !showForm && (
        <div className="text-center py-4 text-zinc-600 text-sm">No rules configured</div>
      )}
      {!loading && rules.map((rule) => (
        <RuleRow key={rule.id} rule={rule} onToggle={handleToggle} />
      ))}
    </div>
  );
}
