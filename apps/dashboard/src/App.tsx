import { useState } from "react";
import { Watchlist } from "./components/Watchlist";
import { RatioDisplay } from "./components/RatioDisplay";
import { DcfPanel } from "./components/DcfPanel";
import { HealthBar } from "./components/HealthBar";
import { ConversationPanel } from "./components/ConversationPanel";

function App() {
  const [selectedTicker, setSelectedTicker] = useState<string | null>(null);

  return (
    <div className="min-h-screen bg-zinc-950 text-white flex flex-col">
      <header className="border-b border-zinc-800 px-6 py-3 flex items-center justify-between">
        <h1 className="text-lg font-bold tracking-tight">JARVIS</h1>
        <span className="text-xs text-zinc-600">Phase 2 — Intelligence</span>
      </header>

      <div className="flex flex-1 overflow-hidden">
        {/* Left: Watchlist with P&L */}
        <aside className="w-72 border-r border-zinc-800 p-4 overflow-y-auto">
          <Watchlist onSelectTicker={setSelectedTicker} />
        </aside>

        {/* Center: Analysis panels */}
        <main className="flex-1 p-6 overflow-y-auto space-y-6">
          <RatioDisplay ticker={selectedTicker} />
          <DcfPanel ticker={selectedTicker} />
        </main>

        {/* Right: Conversation */}
        <aside className="w-96 border-l border-zinc-800 flex flex-col">
          <ConversationPanel selectedTicker={selectedTicker} />
        </aside>
      </div>

      <footer className="border-t border-zinc-800 px-6 py-2">
        <HealthBar />
      </footer>
    </div>
  );
}

export default App;
