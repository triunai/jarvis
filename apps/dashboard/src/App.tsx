import { useState } from "react";
import { Watchlist } from "./components/Watchlist";
import { RatioDisplay } from "./components/RatioDisplay";
import { DcfPanel } from "./components/DcfPanel";
import { HealthBar } from "./components/HealthBar";
import { ConversationPanel } from "./components/ConversationPanel";
import { ResearchPanel } from "./components/ResearchPanel";
import { NewsFeed } from "./components/NewsFeed";
import { AlertsPanel } from "./components/AlertsPanel";
import { AlertRulesManager } from "./components/AlertRulesManager";
import { StraitThroughput } from "./components/StraitThroughput";

type CenterTab = "analysis" | "research";
type RightTab = "alerts" | "news" | "rules";

function App() {
  const [selectedTicker, setSelectedTicker] = useState<string | null>(null);
  const [centerTab, setCenterTab] = useState<CenterTab>("analysis");
  const [rightTab, setRightTab] = useState<RightTab>("alerts");
  const [researchQuery, setResearchQuery] = useState<string | null>(null);

  // When a news item is clicked: switch to research tab and pre-fill query
  const handleNewsResearch = (query: string) => {
    setCenterTab("research");
    setResearchQuery(query);
  };

  return (
    <div className="min-h-screen bg-zinc-950 text-white flex flex-col">
      {/* Header */}
      <header className="border-b border-zinc-800 px-6 py-3 flex items-center justify-between shrink-0">
        <h1 className="text-lg font-bold tracking-tight">JARVIS</h1>
        <span className="text-xs text-zinc-600">Phase 4 — Alerts</span>
      </header>

      {/* Main 3-column layout */}
      <div className="flex flex-1 overflow-hidden">

        {/* Left: Watchlist with P&L */}
        <aside className="w-72 border-r border-zinc-800 p-4 overflow-y-auto shrink-0">
          <Watchlist onSelectTicker={setSelectedTicker} />
        </aside>

        {/* Center: Tabbed panel (Analysis | Research) */}
        <main className="flex-1 flex flex-col overflow-hidden border-r border-zinc-800">
          {/* Tab bar */}
          <div className="flex items-center gap-1 px-6 pt-4 pb-0 border-b border-zinc-800 shrink-0">
            {(["analysis", "research"] as CenterTab[]).map((tab) => (
              <button
                key={tab}
                onClick={() => setCenterTab(tab)}
                className={`px-4 py-2 text-sm font-medium rounded-t-lg transition-colors border-b-2 -mb-px ${
                  centerTab === tab
                    ? "text-white border-blue-500 bg-zinc-900"
                    : "text-zinc-500 border-transparent hover:text-zinc-300 hover:bg-zinc-900/50"
                }`}
              >
                {tab === "analysis" ? "Analysis" : "Research"}
              </button>
            ))}
          </div>

          {/* Tab content */}
          <div className="flex-1 overflow-y-auto p-6">
            {centerTab === "analysis" && (
              <div className="space-y-6">
                <RatioDisplay ticker={selectedTicker} />
                <DcfPanel ticker={selectedTicker} />
              </div>
            )}

            {centerTab === "research" && (
              <div className="space-y-6">
                <ResearchPanel
                  onSendQuery={(q) => setResearchQuery(q)}
                  key={researchQuery ?? "research"}
                />
                <div className="border-t border-zinc-800 pt-6">
                  <StraitThroughput />
                </div>
              </div>
            )}
          </div>
        </main>

        {/* Right: Alerts & News */}
        <aside className="w-96 flex flex-col shrink-0">
          {/* Right tab bar */}
          <div className="flex items-center gap-1 px-4 pt-4 pb-0 border-b border-zinc-800 shrink-0">
            {(["alerts", "news", "rules"] as RightTab[]).map((tab) => (
              <button
                key={tab}
                onClick={() => setRightTab(tab)}
                className={`px-3 py-2 text-xs font-medium rounded-t-lg transition-colors border-b-2 -mb-px ${
                  rightTab === tab
                    ? "text-white border-amber-500 bg-zinc-900"
                    : "text-zinc-500 border-transparent hover:text-zinc-300 hover:bg-zinc-900/50"
                }`}
              >
                {tab === "alerts" ? "Alerts" : tab === "news" ? "News" : "Rules"}
              </button>
            ))}
          </div>

          {/* Right tab content */}
          <div className="flex-1 overflow-hidden flex flex-col p-4">
            {rightTab === "alerts" && (
              <AlertsPanel />
            )}
            {rightTab === "news" && (
              <NewsFeed onResearch={handleNewsResearch} />
            )}
            {rightTab === "rules" && (
              <div className="overflow-y-auto flex-1">
                <AlertRulesManager />
              </div>
            )}
          </div>
        </aside>
      </div>

      {/* Bottom: ConversationPanel + HealthBar */}
      <footer className="border-t border-zinc-800 shrink-0">
        {/* Conversation panel as a bottom drawer */}
        <div className="flex flex-col" style={{ height: "280px" }}>
          <ConversationPanel
            selectedTicker={selectedTicker}
            initialQuery={researchQuery}
          />
        </div>
        <div className="border-t border-zinc-800 px-6 py-2">
          <HealthBar />
        </div>
      </footer>
    </div>
  );
}

export default App;
