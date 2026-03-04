import { useState } from "react";
import { Watchlist } from "./components/Watchlist";
import { RatioDisplay } from "./components/RatioDisplay";
import { IngestionStatus } from "./components/IngestionStatus";

function App() {
  const [selectedTicker, setSelectedTicker] = useState<string | null>(null);

  return (
    <div className="min-h-screen bg-zinc-950 text-white flex flex-col">
      {/* Header */}
      <header className="border-b border-zinc-800 px-6 py-3 flex items-center justify-between">
        <h1 className="text-lg font-bold tracking-tight">JARVIS</h1>
        <span className="text-xs text-zinc-600">Phase 0 — Foundation</span>
      </header>

      {/* Main layout */}
      <div className="flex flex-1 overflow-hidden">
        {/* Left: Watchlist */}
        <aside className="w-64 border-r border-zinc-800 p-4 overflow-y-auto">
          <Watchlist onSelectTicker={setSelectedTicker} />
        </aside>

        {/* Center: Analysis panel */}
        <main className="flex-1 p-6 overflow-y-auto">
          <RatioDisplay ticker={selectedTicker} />
        </main>
      </div>

      {/* Footer: Feed status */}
      <footer className="border-t border-zinc-800 px-6 py-2">
        <IngestionStatus />
      </footer>
    </div>
  );
}

export default App;
